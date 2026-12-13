using System.IO;
using MailViewer.Core;

namespace MailViewer.App;

internal static class AttachmentPreviewPolicy
{
    internal static PreviewState AttachmentPreviewAvailability(MailAttachment attachment)
    {
        if (attachment.Issue is not null || attachment.DecodedLength is null || attachment.Sha256 is null
            || (attachment.DecodedLength == 0 && !IsTextPreviewCandidate(attachment)))
            return PreviewState.Unreadable;
        if (!CanPreviewAttachment(attachment))
            return PreviewState.Unsupported;
        if (attachment.DecodedLength > AttachmentPreviewRenderer.MaxInputBytes ||
            attachment.EncodedRange is { Length: > AttachmentPreviewRenderer.MaxInputBytes * 3L })
            return PreviewState.Limit;
        return PreviewState.Ready;
    }

    internal static bool CanPreviewAttachment(MailAttachment attachment) => IsTextPreviewCandidate(attachment) ||
        Path.GetExtension(attachment.Name).ToLowerInvariant() is ".pdf" or ".hwp" or ".hwpx" or ".docx"
            or ".jpg" or ".jpeg" or ".png"
        || IsStructuredPreviewCandidate(attachment)
        || attachment.MediaType.ToLowerInvariant() is "application/pdf" or "application/x-hwp" or "application/haansofthwp"
            or "application/hwp+zip" or "application/vnd.openxmlformats-officedocument.wordprocessingml.document"
            or "image/jpeg" or "image/png";

    internal static bool IsStructuredPreviewCandidate(MailAttachment attachment) =>
        Path.GetExtension(attachment.Name).ToLowerInvariant() is ".doc" or ".pptx" or ".ppt" or ".xlsx" or ".xls"
            or ".zip" or ".tar" or ".7z"
        || attachment.MediaType.ToLowerInvariant() is "application/msword" or "application/vnd.ms-powerpoint" or "application/vnd.ms-excel"
            or "application/vnd.openxmlformats-officedocument.presentationml.presentation"
            or "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"
            or "application/zip" or "application/x-zip-compressed" or "application/x-tar" or "application/x-7z-compressed";

    internal static bool IsTextPreviewCandidate(MailAttachment attachment) =>
        Path.GetExtension(attachment.Name).ToLowerInvariant() is ".txt" or ".bin" or ".dat" or ".log" or ".csv" or ".tsv"
            or ".json" or ".xml" or ".md" or ".ini" or ".cfg" or ".yaml" or ".yml"
        || attachment.MediaType.StartsWith("text/", StringComparison.OrdinalIgnoreCase);
}
