using System.Text;
using MailViewer.Core;
using MimeKit.Text;

using System.Diagnostics;
using System.Text.Json;
using MailViewer.App;

internal static class HtmlReader
{
    internal static bool IsHtml(MailBodyPart p) =>
        string.Equals(p.MediaType, "text/html", StringComparison.OrdinalIgnoreCase);

    internal sealed record Block(string Style, string Text);

    // Only the selected, sanitized part and embedded images cross the pipe.
    internal static void OpenWindow(EvidenceSession session, string id, int index, bool english)
    {
        var part = session.GetRecord(id).BodyParts.Where(IsHtml).ElementAt(index);
        var markup = session.ReadHtmlBody(id, part.PartPath);
        if (markup is null || markup.Length > 2 * 1024 * 1024) throw new InvalidDataException();
        var preview = HtmlBodyPreview.Create(markup, session, id, CancellationToken.None);
        var payload = new ReaderPayload(preview.BodyUri, preview.Html, preview.LocalImages,
            preview.RemoteImageCount, part.PartPath, english);
        var bytes = JsonSerializer.SerializeToUtf8Bytes(payload);
        if (bytes.Length > ReaderPayload.Limit) throw new InvalidDataException();
        var start = new ProcessStartInfo(Path.Combine(AppContext.BaseDirectory, "MailEvidence.exe"), "--offline-html")
        {
            UseShellExecute = false,
            RedirectStandardInput = true
        };
        using var viewer = Process.Start(start) ?? throw new IOException("Cannot open the HTML viewer.");
        using var input = viewer.StandardInput.BaseStream;
        using var timeout = new CancellationTokenSource(TimeSpan.FromSeconds(30));
        input.WriteAsync(bytes, timeout.Token).AsTask().GetAwaiter().GetResult();
    }

    internal static object Read(EvidenceSession session, string id, int index)
    {
        var part = session.GetRecord(id).BodyParts.Where(IsHtml).ElementAt(index);
        var blocks = new List<Block>();
        int images = 0;
        bool limited = false, active = false;
        try
        {
            var markup = session.ReadHtmlBody(id, part.PartPath);
            if (markup == null || markup.Length > 2 * 1024 * 1024) throw new InvalidDataException();
            var tokenizer = new HtmlTokenizer(new StringReader(markup)) { DecodeCharacterReferences = true };
            var line = new StringBuilder();
            string style = "text";
            string? hidden = null;
            while (tokenizer.ReadNextToken(out var token))
            {
                if (blocks.Count >= 240) { limited = true; break; }
                if (token is HtmlTagToken tag)
                {
                    string name = tag.Name.ToLowerInvariant();
                    if (name is "script" or "iframe" or "embed" or "object" or "form" or "svg") active = true;
                    if (hidden != null)
                    {
                        if (tag.IsEndTag && name == hidden) hidden = null;
                        continue;
                    }
                    if (name is "script" or "style" or "head" or "iframe" or "object" or "svg" or "template")
                    {
                        if (!tag.IsEndTag && !tag.IsEmptyElement) hidden = name;
                        continue;
                    }
                    if (name == "img" && !tag.IsEndTag) images++;
                    if (name is "td" or "th")
                    {
                        if (!tag.IsEndTag && line.Length > 0) line.Append("   |   ");
                        continue;
                    }
                    if (name is "p" or "div" or "br" or "li" or "tr" or "blockquote" or "hr"
                        or "h1" or "h2" or "h3" or "h4" or "h5" or "h6")
                    {
                        Flush();
                        style = tag.IsEndTag ? "text" : name switch
                        {
                            "h1" or "h2" or "h3" or "h4" or "h5" or "h6" => "heading",
                            "li" => "item", "blockquote" => "quote", _ => "text"
                        };
                    }
                }
                else if (hidden == null && token is HtmlDataToken data && token.Kind == HtmlTokenKind.Data)
                {
                    if (line.Length + data.Data.Length > 32768) { limited = true; break; }
                    line.Append(data.Data);
                }
            }
            Flush();
            void Flush()
            {
                var text = line.ToString().Trim();
                if (text.Length > 0) blocks.Add(new(style, text));
                line.Clear();
            }
        }
        catch (Exception e) when (e is IOException or InvalidDataException or FormatException or ArgumentException)
        {
            blocks.Clear();
            limited = true;
        }
        return new
        {
            index, part.PartPath, blocks, images, active, limited,
            links = part.Links.Take(64).Select(link => new
            {
                link.Display, link.Target, link.Host, link.Key, link.Line, link.Column,
                link.DomainMismatch, link.DomainComparisonUnavailable
            }),
            linkCount = part.Links.Count
        };
    }
}
