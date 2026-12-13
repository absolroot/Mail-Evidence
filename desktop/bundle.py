"""Assemble Windows packages using the verified Classic build and the GPUI release profile."""
import hashlib
import json
from pathlib import Path
import struct
import subprocess
import sys
import tomllib
from zipfile import ZipFile, ZIP_DEFLATED

desktop = Path(__file__).resolve().parent
base = desktop.parent
mail = (desktop / "apps/mail-desktop").is_dir()
version = tomllib.loads((desktop / "Cargo.toml").read_text())["workspace"]["package"]["version"]
app = "mail-desktop.exe" if mail else "ntfs-desktop.exe"
legacy = "MailEvidence.exe" if mail else "NtfsTracer.exe"


def checksum(file):
    with file.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def notices():
    metadata = json.loads(subprocess.check_output([
        "cargo", "metadata", "--locked", "--format-version=1",
        "--filter-platform", "x86_64-pc-windows-msvc"
    ], cwd=desktop))
    # Keep the attribution texts from the exact crate versions in Cargo.lock.
    chunks = []
    for crate in sorted(metadata["packages"], key=lambda c: (c["name"], c["version"])):
        if not crate["source"]:
            continue
        title = f"{crate['name']} {crate['version']}"
        source = Path(crate["manifest_path"]).parent
        chunks.extend(["=" * 70, title, str(crate["license"] or crate["license_file"]),
                       f"https://crates.io/crates/{crate['name']}/{crate['version']}"])
        for file in sorted(source.iterdir()):
            if file.is_file() and file.name.upper().startswith(("LICENSE", "COPYING", "NOTICE", "COPYRIGHT")):
                chunks.extend([file.name, file.read_text(encoding="utf8", errors="replace")])
    return "\n\n".join(chunks).encode()


def contains_profile(stream, header):
    profile = str(Path.home()) + "\\"
    markers = [profile.encode(codec) for codec in ("utf-8", "utf-16-le")]
    overlap = max(map(len, markers)) - 1
    data = header
    while True:
        if any(marker in data for marker in markers):
            return True
        chunk = stream.read(1024 * 1024)
        if not chunk:
            return False
        data = data[-overlap:] + chunk


def validate(path, expected):
    with ZipFile(path) as z:
        names = z.namelist()
        if z.testzip() or not expected.issubset(names) or len({n.lower() for n in names}) != len(names):
            raise ValueError(f"Invalid ZIP or incomplete package: {path.name}")
        for name in names:
            entry = Path(name)
            if (entry.suffix.lower() in {".pdb", ".tmp", ".log", ".dmp", ".pyc", ".bak", ".pfx", ".key"}
                    or entry.name.lower() in {".env", "thumbs.db", ".ds_store"}
                    or ".." in entry.parts or entry.is_absolute()):
                raise ValueError(name)
            if name.endswith(".exe") or name == "NtfsTracer.libewf.dll":
                with z.open(name) as stream:
                    header = stream.read(4096)
                    if contains_profile(stream, header):
                        print(f"Warning: {name} embeds a Windows user profile path. "
                              "Rebuild from a neutral checkout, Cargo home and target directory.", file=sys.stderr)
                offset = struct.unpack_from("<I", header, 60)[0]
                machine = struct.unpack_from("<H", header, offset + 4)[0]
                if machine != (0x14C if "Windows-x86" in path.name else 0x8664):
                    raise ValueError(f"Invalid architecture {name}")
    print(path.name, path.stat().st_size, "bytes", len(names), "files", flush=True)


def main():
    classic, binaries, output = map(Path, sys.argv[1:])
    output.mkdir(parents=True, exist_ok=False)
    rust_notices = notices()
    if mail:
        pairs = [("compact", False), ("standalone", True)]
    else:
        manifest = (classic / "SHA256SUMS.txt").read_text().splitlines()
        pairs = []
        for entry in manifest:
            sha, name = entry.split()
            src = classic / name
            if not name.startswith(f"NTFS-Tracer-v{version}-") or checksum(src) != sha:
                raise ValueError(name)
            if "Windows-x64" in name:
                pairs.append((name, False))
            else:
                (output / name).write_bytes(src.read_bytes())
                validate(output / name, {"CMakeLists.txt"} if "source" in name else
                         {legacy, "ntfstracer-cli.exe", "NtfsTracer.libewf.dll"})
        if len(manifest) != 5 or len(pairs) != 2:
            raise ValueError("Missing NTFS release variants")
    for variant, standalone in pairs:
        name = f"Mail-Evidence-v{version}-win-x64-{variant}.zip" if mail else variant
        path = output / name
        expected = {app, legacy, "NtfsTracer.libewf.dll", "DESKTOP.md", "Notices/GPUI-dependencies.txt"}
        if not mail:
            (output / name).write_bytes((classic / name).read_bytes())
            expected.add("ntfstracer-cli.exe")
        with ZipFile(path, "a" if not mail else "w", compression=ZIP_DEFLATED, compresslevel=6, strict_timestamps=False) as z:
            z.write(binaries / app, app)
            z.write(desktop / "README.md", "DESKTOP.md")
            z.writestr("Notices/GPUI-dependencies.txt", rust_notices)
            if mail:
                expected.update(["MailBridge.exe", "mailviewer-engine.exe", "mail-evidence-preview.exe", "LICENSE"])
                for file in ["mailviewer-engine.exe", "mail-evidence-preview.exe"]:
                    z.write(binaries / file, file)
                added = {}
                for folder in [classic / variant, classic / ("bridge-" + variant)]:
                    for file in sorted(folder.rglob("*")):
                        if not file.is_file():
                            continue
                        target = file.relative_to(folder).as_posix()
                        if target in added:
                            if checksum(file) != checksum(added[target]):
                                raise ValueError(f"Conflicting file {target}")
                            continue
                        added[target] = file
                        z.write(file, target)
                z.write(base / "src/MailViewer.Core/ThirdParty/XstReader/NOTICE.md", "Notices/XstReader.md")
                if standalone:
                    expected.add("Notices/runtime/dotnet-THIRD-PARTY-NOTICES.txt")
                    for file in (classic / "runtime").iterdir():
                        z.write(file, "Notices/runtime/" + file.name)
        validate(path, expected)
    hashes = "".join(f"{checksum(file)}  {file.name}\n" for file in sorted(output.glob("*.zip")))
    (output / "SHA256SUMS.txt").write_text(hashes, encoding="ascii", newline="\n")


if __name__ == "__main__":
    main()
