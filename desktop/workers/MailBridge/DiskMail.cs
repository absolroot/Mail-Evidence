using EvidenceImage;
using MailViewer.Core;

internal static class DiskMail
{
    static readonly string[] Locations = [@"AppData\Local\Microsoft\Outlook", @"Documents\Outlook Files",
        @"OneDrive\Documents\Outlook Files", @"AppData\Local\Microsoft\Olk", "Desktop", "Downloads"];

    internal static async Task<object> Read(Request request)
    {
        var probe = await ImageEvidence.ProbeAsync(request.Image, CancellationToken.None);
        if (probe.Format.Contains("Logical", StringComparison.OrdinalIgnoreCase))
            return new {error = "물리 디스크의 NTFS 볼륨을 선택하세요. 논리 이미지 검색은 지원하지 않습니다.", errorCode = "physical-ntfs"};
        var volume = request.VolumeId == null ? probe.Volumes.FirstOrDefault()
            : probe.Volumes.SingleOrDefault(v => v.Id == request.VolumeId);
        if (volume == null)
            return new {error = "선택한 이미지에서 읽을 수 있는 NTFS 볼륨을 찾지 못했습니다.", errorCode = "ntfs-missing"};
        if (request.Op == "image_scan")
        {
            var results = await ImageEvidence.SearchNtfsFilesAsync(request.Image, volume.Id,
                EvidenceSession.MailFileExtensions.ToArray(), request.Entire ? null : Locations,
                request.Entire ? null : @"\Users");
            return new {probe.Volumes, probe.Format, probe.Warnings, volume.Id,
                results.Files, results.UnreadEntries, request.Entire};
        }
        if (request.Chosen.Length == 0) throw new InvalidDataException();
        var items = request.Chosen.Select((entry,i) => {
            string key = $"mail-{i+1}";
            string extension = Path.GetExtension(entry.Path);
            if (!EvidenceSession.MailFileExtensions.Contains(extension, StringComparer.OrdinalIgnoreCase))
                throw new InvalidDataException();
            return new ArtifactRequest(key, entry.Path, null, key + extension) { ExpectedFileReference = entry.FileReference };
        }).ToArray();
        var result = await ImageEvidence.ExtractArtifactsAsync(request.Image, volume.Id, request.Destination, items);
        return items.Select(item => new {
            path = result.Files[item.Key],
            origin = new DiskImageOrigin(request.Image, volume.Offset, item.NtfsPath, item.ExpectedFileReference!.Value,
                result.ManifestPath, result.Sha256ByKey[item.Key])
        }).ToArray();
    }
}
