namespace MailViewer.App;

internal sealed record ReaderPayload(string BodyUri, byte[] Html,
    IReadOnlyDictionary<string, HtmlBodyPreview.ImageData> Images, int BlockedImages,
    string Part, bool English)
{
    internal const int Limit = 32 * 1024 * 1024;
}
