using EvidenceImage;
using MailViewer.App;
using MailViewer.Core;
using System.Text.Json;

[assembly: System.Runtime.Versioning.SupportedOSPlatform("windows")]

if (args is ["--offline-html"])
{
    if (!Console.IsInputRedirected) return;
    var reader = new Thread(() => new System.Windows.Application().Run(new OfflineReader()));
    reader.SetApartmentState(ApartmentState.STA);
    reader.Start();
    reader.Join();
    return;
}
if (args.Length != 0 || !Console.IsInputRedirected) return;

// A session owns the read-only handles for the lifetime of this child.
// Frames use a little-endian u32 length followed by a type octet and payload.
using var input = new BinaryReader(Console.OpenStandardInput());
using var output = new BinaryWriter(Console.OpenStandardOutput());
var json = new JsonSerializerOptions { PropertyNamingPolicy = JsonNamingPolicy.SnakeCaseLower };
EvidenceSession? session = null;
var marksRoot = Environment.GetEnvironmentVariable("FORENSIC_TEST_MARKS")
    ?? Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "Absolroot", "MailEvidence", "Preview", "Marks");
var marks = new MailboxMarks(marksRoot);
try
{
    while (true)
    {
        int size;
        try { size = input.ReadInt32(); }
        catch (EndOfStreamException) { break; }
        if (size is <= 0 or > 1048576) break;
        var frame = input.ReadBytes(size);
        if (frame.Length != size) break;
        try
        {
            var request = JsonSerializer.Deserialize<Request>(frame, json);
            if (request == null || request.Version != 1) { SendError("protocol"); break; }
            if (request.Op is "image_scan" or "image_extract" && session == null)
            {
                Send(await DiskMail.Read(request));
                continue;
            }
            if (request.Op == "locations" && session == null)
            {
                Send(OutlookSourceDiscovery.Find());
                continue;
            }
            if (request.Op == "scan" && session == null)
            {
                if (request.Targets is not { Length: > 0 }) throw new InvalidDataException();
                var scan = FolderSourceSearch.Scan(request.Targets, request.OutlookOnly, CancellationToken.None);
                Send(new { hits = scan.Hits.Select(hit => new { hit.Path, hit.Root, length = CandidateLength(hit.Path) }), scan.Issues });
                continue;
            }
            if (request.Op is "open" or "prepare" && session == null)
            {
                session = EvidenceSession.Open(request.Paths, request.Origins, CancellationToken.None);
                if (request.Op == "open" && (session.Sources.Count == 0 || session.Sources.Count != request.Paths.Length))
                {
                    SendError("source");
                    break;
                }
                var loaded = session.Sources.Select(s => s.SelectedPath ?? s.Path).ToHashSet(StringComparer.OrdinalIgnoreCase);
                var failures = session.Issues.Where(i => i.SourcePath != null)
                    .ToLookup(i => i.SourcePath!, StringComparer.OrdinalIgnoreCase);
                var skipped = request.Paths.Select(NormalizeSelection).Where(path => !loaded.Remove(path)).Select(path => new
                {
                    path, code = failures[path].FirstOrDefault()?.Code, reason = failures[path].FirstOrDefault()?.Detail ?? "이미 열린 원본과 같은 파일입니다."
                }).ToArray();
                var issuesBySource = session.Issues.ToLookup(i => i.SourceId);
                var messagesBySource = session.Records.ToLookup(m => m.SourceId);
                Send(new
                {
                    version = 1, engine = typeof(EvidenceSession).Assembly.GetName().Version!.ToString(),
                    total = session.Records.Count, issues = session.Sources.Sum(s => issuesBySource[s.Id].Count()),
                    skipped,
                    folders = session.PstFolders.Select(f => new { f.SourceId, f.NodeId, f.ParentNodeId, f.Name, f.Path }),
                    sources = session.Sources.Select(s => new {
                        s.Id, s.Path, s.SelectedPath, s.Length, s.Sha256, s.ImageOrigin,
                        first_issue = issuesBySource[s.Id].FirstOrDefault()?.Detail,
                        format = s.DetectedFormat ?? s.Format.ToString().ToUpperInvariant(),
                        rows = messagesBySource[s.Id].Count(), issues = issuesBySource[s.Id].Count(),
                        file_issues = issuesBySource[s.Id].Count(i => i.RecordId == null),
                        rule = s.BoundaryRule, engine = typeof(EvidenceSession).Assembly.GetName().Version!.ToString()
                    })
                });
                continue;
            }
            if (session is null) { SendError("session"); break; }
            switch (request.Op)
            {
                case "problems":
                    if (!session.Sources.Any(s => s.Id == request.Source) || request.Start < 0 || request.Limit is < 1 or > 100)
                        throw new InvalidDataException();
                    var issues = session.Issues.Where(i => i.SourceId == request.Source).Skip(request.Start).Take(request.Limit).ToArray();
                    var linked = issues.Where(i => i.RecordId != null).Select(i => i.RecordId!).ToHashSet(StringComparer.Ordinal);
                    linked.IntersectWith(session.Records.Where(m => m.SourceId == request.Source).Select(m => m.Id));
                    Send(issues.Select(i => new {
                        i.Code, i.Detail, i.RecordId, i.Range, folder = i.PstFolderNodeId,
                        field = i.Field?.ToString(), can_open = i.RecordId != null && linked.Contains(i.RecordId)
                    }));
                    break;
                case "pin":
                case "bookmark":
                    var item = session.GetRecord(request.Id);
                    bool pin = request.Op == "pin";
                    marks.Set(item.Id, pinned: pin, enabled: request.Enabled);
                    Send(pin ? marks.IsPinned(item.Id) : marks.IsBookmarked(item.Id));
                    break;
                case "batch":
                case "search":
                    if (!Enum.TryParse<SearchField>(request.Field, out var scope) || !Enum.IsDefined(scope))
                        throw new InvalidDataException();
                    InvestigationKey? exact = null;
                    if (request.KeyKind is { } kind)
                    {
                        if (!Enum.TryParse<InvestigationKeyKind>(kind, out var parsed) || !Enum.IsDefined(parsed)
                            || string.IsNullOrWhiteSpace(request.KeyValue)) throw new InvalidDataException();
                        exact = new(parsed, request.KeyValue);
                    }
                    var search = new SearchRequest(
                        request.Query, scope, request.Source, request.FromDate, request.UntilDate,
                        request.HasAttachment, request.Sender, request.Recipient, request.Subject)
                    {
                        PstFolderNodeId = request.Folder,
                        IncludePstSubfolders = request.IncludeChildren,
                        AnomaliesOnly = request.Anomalies,
                        Exact = exact,
                        BookmarkRecordIds = request.Bookmarks ? marks.Bookmarks.ToArray() : null,
                        Clues = (InvestigationClue)request.Clues
                    };
                    var result = session.Search(search);
                    IEnumerable<MailRecord> rows = result.Hits.Select(h => h.Record);
                    rows = request.Sort switch
                    {
                        "date+" => rows.OrderBy(m => m.Date),
                        "date-" => rows.OrderByDescending(m => m.Date),
                        "name+" => rows.OrderBy(m => m.Subject, StringComparer.OrdinalIgnoreCase),
                        "name-" => rows.OrderByDescending(m => m.Subject, StringComparer.OrdinalIgnoreCase),
                        _ => rows
                    };
                    // Apply the same stable ordering to pagination, selection anchors and exports.
                    if (marks.HasPins) rows = rows.OrderByDescending(m => marks.IsPinned(m.Id));
                    if (request.Op == "batch")
                    {
                        var format = request.Format switch
                        {
                            "csv" => ExportKind.Csv, "messages" => ExportKind.MessageBytes,
                            "pst" => ExportKind.PstEvidence, "ost" => ExportKind.OstEvidence,
                            _ => throw new InvalidDataException()
                        };
                        var targets = rows.ToArray();
                        if (targets.Length != request.Expected || targets.Length == 0)
                        {
                            Send(new { error = "검색 결과가 달라졌습니다. 목록을 새로 확인하세요.", errorCode = "results-changed" });
                            break;
                        }
                        try
                        {
                            var exported = ExportService.Export(session, new ExportRequest(
                                request.Destination, format, ExportScope.SearchResults,
                                targets.Select(m => m.Id).ToArray(), Search: search,
                                SearchIssues: result.Issues, ExaminedCount: result.ExaminedCount,
                                DateUnknownCount: result.DateUnknownCount, DateTimeZone: "UTC"));
                            Send(new { exported.PackageDirectory, exported.JobId, messages = targets.Length, files = exported.Items.Count });
                        }
                        catch (InvalidOperationException invalid) { Send(new {error = invalid.Message}); }
                        catch (UnauthorizedAccessException) { Send(new {error = "지정한 폴더에 저장할 권한이 없습니다.", errorCode = "export-denied"}); }
                        catch (IOException) { Send(new {error = "파일을 저장하거나 검증하지 못했습니다. 폴더와 여유 공간을 확인하세요.", errorCode = "export-io"}); }
                        break;
                    }
                    int start = request.Start;
                    if (request.Anchor is { } anchor)
                    {
                        var ordered = rows.ToList();
                        int rank = ordered.FindIndex(m => m.Id == anchor);
                        if (rank < 0) throw new InvalidDataException();
                        start = rank / request.Limit * request.Limit;
                        rows = ordered;
                    }
                    Send(new
                    {
                        start, total = result.Hits.Count, unavailable = result.InvestigationUnavailableCount,
                        rows = rows.Skip(start).Take(Math.Clamp(request.Limit, 1, 500)).Select(Describe)
                    });
                    break;
                case "observations":
                    var owner = session.GetRecord(request.Id);
                    var inspection = session.Inspect(owner.Id);
                    Send(inspection.Observations.Select(o => new {
                        o.Field, o.Value, o.RawValue, o.SourceNote,
                        key = o.Key == null ? null : new { kind = o.Key.Kind.ToString(), o.Key.Value },
                        range = OriginalRange(owner, o),
                        related = o.EvidenceRecordId != null && o.EvidenceRecordId != owner.Id ? o.EvidenceRecordId : null,
                        clue = o.Clue.ToString()
                    }));
                    break;
                case "conversation":
                    Send(Conversation(session, session.GetRecord(request.Id)));
                    break;
                case "single":
                    {
                        var record = session.GetRecord(request.Id);
                        var selectedKind = request.Format switch
                        {
                            "attachment" => ExportKind.Attachments,
                            "one-csv" => ExportKind.Csv,
                            "one-message" when record.Format == MailFormat.Pst => ExportKind.PstEvidence,
                            "one-message" when record.Format == MailFormat.Ost => ExportKind.OstEvidence,
                            "one-message" when record.CanReadMessage => ExportKind.MessageBytes,
                            _ => throw new InvalidDataException("Unsupported selection")
                        };
                        bool attachment = selectedKind == ExportKind.Attachments;
                        try
                        {
                            var receipt = ExportService.Export(session, new ExportRequest(
                                request.Destination, selectedKind, attachment ? ExportScope.SelectedAttachments : ExportScope.SelectedMessages,
                                [record.Id], attachment ? [new AttachmentSelection(record.Id, request.Attachment)] : null, DateTimeZone: "UTC"));
                            Send(new { receipt.PackageDirectory, receipt.JobId, messages = 1, files = receipt.Items.Count });
                        }
                        catch (InvalidOperationException invalid) { Send(new { error = invalid.Message }); }
                        catch (UnauthorizedAccessException) { Send(new { error = "Access denied.", errorCode = "export-denied" }); }
                        catch (IOException) { Send(new { error = "Export failed.", errorCode = "export-io" }); }
                        break;
                    }
                case "html_window":
                    HtmlReader.OpenWindow(session, request.Id, request.Start, request.English);
                    Send(new { opened = true });
                    break;
                case "html":
                    Send(HtmlReader.Read(session, request.Id, request.Start));
                    break;
                case "detail":
                    var mail = session.GetRecord(request.Id);
                    var report = session.Inspect(request.Id);
                    Send(new
                    {
                        mail.To, mail.DateRaw, mail.MessageId, related = session.GetRelatedMessageCount(mail.Id),
                        stored = mail.StoredFields.Select(f => new {f.Name,f.Value, locator=f.Stream?.DisplayPath ?? f.Property?.TagHex,length=f.Stream?.Length ?? f.Property?.Length}),
                        htmlParts = mail.BodyParts.Count(HtmlReader.IsHtml),
                        body = string.Join("\n", mail.BodyParts.Select(p => p.Text)),
                        headers = mail.Headers.Select(h => new { h.Name, h.Value, h.Range }),
                        attachments = mail.Attachments.Select(a => new { a.Id, a.Name, a.MediaType, size = a.DecodedLength, a.Sha256, a.Issue }),
                        unavailable = report.Unavailable.ToString(),
                        findings = report.Observations.Where(o => o.Clue != InvestigationClue.None)
                            .GroupBy(o => (o.Clue, o.Finding)).Select(group =>
                            {
                                var o = group.FirstOrDefault(x => x.DecodedAttachmentId != null) ?? group.First();
                                var range = o.Boundary?.Range ?? o.DecodedPeHeader;
                                return new
                                {
                                    kind = o.Boundary?.Kind.ToString() ?? o.Clue.ToString(),
                                    value = o.Value, attachment = o.DecodedAttachmentId,
                                    offset = range?.Offset, length = range?.Length,
                                    o.Boundary?.Expected, o.Boundary?.Observed,
                                    o.Boundary?.LengthComparison,
                                    fields = group.Select(v => new { name = v.Field, v.Value, range = OriginalRange(mail,v) })
                                };
                            })
                    });
                    break;
                case "property":
                    var parent = session.GetRecord(request.Id);
                    if (request.Limit is < 1 or > 131072 || request.Offset < 0)
                        throw new InvalidDataException();
                    var rangeToRead = new ByteRange(request.Offset, request.Limit);
                    if (request.FieldIndex == null)
                    {
                        if (parent.TransportHeaderProperty == null && parent.TransportHeaderStream == null)
                            throw new InvalidDataException();
                        SendBytes(1, session.ReadRecordedHeader(request.Id,rangeToRead));
                    }
                    else
                    {
                        var prop = parent.StoredFields[request.FieldIndex.Value];
                        if (prop.Stream is { } stream)
                            SendBytes(1,session.ReadCompoundRange(parent.SourceId,stream,rangeToRead));
                        else if (prop.Property is { } locator)
                            SendBytes(1,session.ReadPstPropertyRange(parent.SourceId,locator,rangeToRead));
                        else throw new InvalidDataException();
                    }
                    break;
                case "raw":
                    var selected = session.GetRecord(request.Id);
                    if (selected.Format is not (MailFormat.Mbox or MailFormat.Eml) || selected.ContainerMessage != null
                        || request.Offset < selected.MessageRange.Offset || request.Limit is < 1 or > 131072
                        || checked(request.Offset + request.Limit) > checked(selected.MessageRange.Offset + selected.MessageRange.Length))
                        throw new InvalidDataException();
                    SendBytes(1, session.ReadRange(selected.SourceId, new ByteRange(request.Offset, request.Limit)));
                    break;
                case "preview":
                    SendBytes(1, await PreviewAttachment(session, request));
                    break;
                case "attachment":
                case "message":
                    var bytes = request.Op == "message" ? session.ReadRecordedMessage(request.Id)
                        : session.ReadAttachment(request.Id, request.Attachment);
                    if (request.Start < 0 || request.Start > bytes.Length || request.Limit < 1)
                        throw new InvalidDataException();
                    SendBytes(1, bytes.AsSpan(request.Start, Math.Min(bytes.Length - request.Start, Math.Min(24 * 1024 * 1024, request.Limit))));
                    break;
                default:
                    SendError("protocol");
                    break;
            }
        }
        catch (Exception ex) when (ex is not OutOfMemoryException)
        {
            SendError(ex.GetType().Name);
        }
    }
}
finally { session?.Dispose(); }

static string NormalizeSelection(string path)
{
    try { return Path.GetFullPath(path); }
    catch (Exception e) when (e is IOException or ArgumentException or NotSupportedException) { return path; }
}

static long? CandidateLength(string path)
{
    try { return new FileInfo(path).Length; }
    catch (Exception ex) when (ex is IOException or UnauthorizedAccessException or ArgumentException or NotSupportedException) { return null; }
}

object Describe(MailRecord m) => new
{
    bookmarked = marks.IsBookmarked(m.Id),
    pinned = marks.IsPinned(m.Id),
    m.Id, source = m.SourceId, name = m.Subject, sender = m.From, date = m.Date?.ToUniversalTime().ToString("yyyy-MM-dd HH:mm:ss"),
    count = m.Attachments.Count, format = m.Format.ToString(), m.CanReadMessage,
    original = m.Format is MailFormat.Mbox or MailFormat.Eml && m.ContainerMessage == null ? (ByteRange?)m.MessageRange :
        m.TransportHeaderStream != null || m.TransportHeaderProperty != null ? m.HeaderRange : null,
    headerProperty = m.TransportHeaderStream?.DisplayPath ?? m.TransportHeaderProperty?.TagHex,
    headerState = m.TransportHeaderState?.ToString(), m.FolderPath,
    messageNid = m.PstMessage?.MessageNodeId, folderNid = m.PstMessage?.FolderNodeId
};

object Conversation(EvidenceSession session, MailRecord selected)
{
    var thread = session.GetConversation(selected.Id);
    var comparison = thread.ReplyComparison;
    var links = thread.Previous.Concat(thread.Later).ToArray();
    var members = links.SelectMany(l => new[] { l.ReferencingMail, l.ReferencedMail })
        .OfType<MailRecord>().Append(selected).DistinctBy(m => m.Id)
        .OrderBy(m => m.Date == null).ThenBy(m => m.Date).ThenBy(m => m.Id, StringComparer.Ordinal);
    object? ComparisonSide(ReplyHistoryMail? side)
    {
        if (side is null) return null;
        var mail = session.GetRecord(side.RecordId);
        return new
        {
            mail.Id, date = side.Date.ToUniversalTime().ToString("yyyy-MM-dd HH:mm:ss"),
            fields = new[] { side.From, side.ReplyTo, side.DateHeader }.Select(o =>
                new { name = o.Field, o.Value, raw = o.RawValue, range = OriginalRange(mail, o) })
        };
    }
    return new
    {
        members = members.Select(Describe),
        links = links.Select((l, i) => new
        {
            previous = i < thread.Previous.Count,
            owner = l.ReferencingMail.Id,
            related = i < thread.Previous.Count ? l.ReferencedMail?.Id : l.ReferencingMail.Id,
            l.CandidateCount, l.Reference.MessageId, field = l.Reference.Header.Name, raw = l.Reference.Header.Value,
            range = OriginalRange(l.ReferencingMail, new(l.Reference.Header.Name, l.Reference.MessageId, l.Reference.Location)),
            basis = i < thread.Previous.Count && comparison.Basis?.Contains(l.Reference) == true
        }),
        status = comparison.Status.ToString(), issue = comparison.CurrentIssue.ToString(),
        comparable = comparison.ComparableMailCount, unresolved = comparison.UnresolvedReferenceCount,
        current = ComparisonSide(comparison.Current), earlier = ComparisonSide(comparison.Earlier)
    };
}

static ByteRange? OriginalRange(MailRecord mail, InvestigationObservation observation)
{
    if (observation.Location is not { Container: null } location || location.Range.Length < 1 ||
        observation.EvidenceRecordId is { } other && other != mail.Id) return null;
    if (location.Stream is { } stream)
        return stream == mail.TransportHeaderStream ? location.Range : null;
    if (location.Property is { } property)
        return property == mail.TransportHeaderProperty ? location.Range : null;
    if (mail.Format is not (MailFormat.Mbox or MailFormat.Eml) || mail.ContainerMessage != null) return null;
    return location.Range.Offset >= mail.MessageRange.Offset && location.Range.End <= mail.MessageRange.End
        ? location.Range : null;
}

void Send(object data)
{
    var bytes = JsonSerializer.SerializeToUtf8Bytes(data, json);
    if (bytes.Length > 32 * 1024 * 1024) { SendError("limit"); return; }
    SendBytes(0, bytes);
}
void SendError(string code) => SendBytes(2, System.Text.Encoding.UTF8.GetBytes(code));
async Task<byte[]> PreviewAttachment(EvidenceSession evidence, Request request)
{
    var attachment = evidence.GetRecord(request.Id).Attachments.Single(a => a.Id == request.Attachment);
    var state = AttachmentPreviewPolicy.AttachmentPreviewAvailability(attachment);
    if (state != PreviewState.Ready) return [Status(state)];
    byte[] source = evidence.ReadAttachment(request.Id, attachment.Id);
    if (source.Length != attachment.DecodedLength) return [2];
    if (AttachmentPreviewPolicy.IsTextPreviewCandidate(attachment) &&
        !AttachmentPreviewPolicy.IsStructuredPreviewCandidate(attachment))
        return Text(AttachmentTextPreview.Create(source));

    using var renderer = new AttachmentPreviewRenderer();
    var result = await renderer.RenderAsync(source, CancellationToken.None);
    if (result.Text is { } text) return Text(text);
    if (result.Frame is not { } image) return [Status(result.State)];
    using var stream = new MemoryStream(10 + image.Pixels.Length);
    using var writer = new BinaryWriter(stream);
    writer.Write((byte)0);
    writer.Write((byte)image.Kind);
    writer.Write(image.Width);
    writer.Write(image.Height);
    writer.Write(image.Pixels);
    return stream.GetBuffer();

    byte[] Text(AttachmentTextPreview value) => [4, .. JsonSerializer.SerializeToUtf8Bytes(value, json)];
    static byte Status(PreviewState state) => state switch
    {
        PreviewState.Unsupported => 1,
        PreviewState.Limit => 3,
        PreviewState.PasswordRequired => 5,
        PreviewState.TimedOut => 6,
        PreviewState.Unavailable => 7,
        _ => 2
    };
}

void SendBytes(byte type, ReadOnlySpan<byte> bytes)
{
    output.Write(bytes.Length + 1);
    output.Write(type);
    output.Write(bytes);
    output.Flush();
}

sealed class Request
{
    public int Version { get; set; }
    public string Op { get; set; } = "";
    public FolderSearchTarget[] Targets { get; set; } = [];
    public bool OutlookOnly { get; set; }
    public string[] Paths { get; set; } = [];
    public bool English { get; set; }
    public string Image { get; set; } = "";
    public string? VolumeId { get; set; }
    public bool Entire { get; set; }
    public ImageFileEntry[] Chosen { get; set; } = [];
    public Dictionary<string,DiskImageOrigin>? Origins { get; set; }
    public string Id { get; set; } = "";
    public string Attachment { get; set; } = "";
    public string? KeyKind {get;set;}
    public string? KeyValue {get;set;}
    public string Query { get; set; } = "";
    public string? Source { get; set; }
    public uint? Folder { get; set; }
    public bool IncludeChildren { get; set; }
    public string? Anchor { get; set; }
    public string Sort { get; set; } = "";
    public string Destination {get;set;} = "";
    public string Format {get;set;} = "";
    public int Expected {get;set;}
    public string Field { get; set; } = "Any";
    public string Sender { get; set; } = "";
    public string Recipient { get; set; } = "";
    public string Subject { get; set; } = "";
    public DateTimeOffset? FromDate { get; set; }
    public DateTimeOffset? UntilDate { get; set; }
    public bool? HasAttachment { get; set; }
    public byte Clues { get; set; }
    public bool Enabled {get;set;}
    public bool Bookmarks {get;set;}
    public bool Anomalies { get; set; }
    public int? FieldIndex {get;set;}
    public long Offset { get; set; }
    public int Start { get; set; }
    public int Limit { get; set; }
}
