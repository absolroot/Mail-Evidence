"""Assemble Windows packages using the verified workers and the GPUI release profile."""
import hashlib
import json
import os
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
helper = "MailBridge.exe" if mail else "ntfs-image-worker.exe"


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


def build_markers():
    paths = [str(Path.home()), str(base), *os.environ.get("FORENSIC_BUILD_ROOTS", "").split(";")]
    paths += [os.environ.get(key, "") for key in ("CARGO_HOME", "RUSTUP_HOME", "GITHUB_WORKSPACE", "RUNNER_TEMP")]
    # Account for both Rust file!() and wide C/C++ assertion strings, even from a different builder.
    paths += [":/Users/", ":/Documents and Settings/", ":/actions-runner/", ":/a/_temp/"]
    return {path.replace("\\", "/").replace("/", sep).lower().encode(encoding)
            for path in paths if len(path) > 3
            for sep in ("/", "\\") for encoding in ("utf-8", "utf-16-le")}


def check_stream(stream, name):
    markers = build_markers()
    overlap = max(map(len, markers)) - 1
    # Signed .NET runtime code carries Microsoft's CI root. It is not the
    # publisher's checkout. Match our own GITHUB_WORKSPACE above regardless.
    vendors = (":\\a\\_work\\1\\s\\src\\runtime\\", ":\\a\\_work\\1\\s\\third_party\\edge_webview2\\")
    overlap = max(overlap, max(map(len, vendors)) * 2)
    tail = b""
    while chunk := stream.read(1024 * 1024):
        data = tail + chunk.lower()
        for codec in ("ascii", "utf-16-le"):
            prefix = ":\\a\\_work\\".encode(codec)
            if prefix in data:
                # Check complete matches now, leave boundary-spanning matches for the next chunk.
                known = tuple(root.encode(codec) for root in vendors)
                start = data.find(prefix)
                while start >= 0:
                    if not any(k.startswith(data[start:start+len(k)]) for k in known):
                        raise ValueError(f"Unexpected CI checkout path in {name}")
                    start = data.find(prefix, start + len(prefix))
        if any(marker in data for marker in markers):
            raise ValueError(f"Build path found in {name}. Rebuild with release-env.ps1.")
        tail = data[-overlap:]


def check_files(paths):
    for path in paths:
        with path.open("rb") as stream:
            check_stream(stream, path.name)


def test_build_paths():
    from io import BytesIO
    for encoding in ("utf-8", "utf-16-le"):
        for path in (r"C:\Users\Example\src\case.rs", "D:/USERS/기록/cache", str(base / "desktop")):
            sample = path.encode(encoding)
            for prefix in (0, 1024 * 1024 - 9):
                try:
                    check_stream(BytesIO(b"x" * prefix + sample), "sample")
                except ValueError as error:
                    assert path not in str(error)
                else:
                    raise AssertionError("Missed a build path")
        check_stream(BytesIO("cargo/registry/src/crate/file.rs".encode(encoding)), "sample")
    print("Build path checks passed: both encodings, both separators and split paths.")


def validate(path, expected):
    with ZipFile(path) as z:
        names = z.namelist()
        if z.testzip() or not expected.issubset(names) or len({n.lower() for n in names}) != len(names):
            raise ValueError(f"Invalid ZIP or incomplete package: {path.name}")
        for name in names:
            entry = Path(name)
            if entry.suffix.lower() == ".exe" and entry.name.lower() not in {
                app, helper.lower(), *({"mailviewer-engine.exe", "mail-evidence-preview.exe"} if mail else {"ntfstracer-cli.exe"})
            }:
                raise ValueError(f"Unexpected executable {name}")
            if (entry.suffix.lower() in {".pdb", ".tmp", ".log", ".dmp", ".pyc", ".bak", ".pfx", ".key"}
                    or entry.name.lower() in {".env", "thumbs.db", ".ds_store"}
                    or ".." in entry.parts or entry.is_absolute()):
                raise ValueError(name)
            with z.open(name) as stream:
                check_stream(stream, name)
            if name.lower().endswith((".exe", ".dll")):
                with z.open(name) as stream:
                    header = stream.read(4096)
                offset = struct.unpack_from("<I", header, 60)[0]
                machine = struct.unpack_from("<H", header, offset + 4)[0]
                if machine != (0x14C if "Windows-x86" in path.name else 0x8664):
                    raise ValueError(f"Invalid architecture {name}")
    print(path.name, path.stat().st_size, "bytes", len(names), "files", flush=True)


def clean_preview(worker):
    # rhwp 0.9.1 embeds the 524-byte LinkDoc template from its blank document.
    # Only the path field of that exact pinned template in our unsigned build
    # copy is cleared. Never touch Cargo sources, user files or arbitrary data.
    metadata = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--locked", "--format-version=1", "--manifest-path", str(base/"preview/Cargo.toml")],
        cwd=desktop))
    crate, = [Path(p["manifest_path"]).parent for p in metadata["packages"]
              if p["name"] == "rhwp" and p["version"] == "0.9.1"]
    template = (crate/"src/parser/hwpx/blank2010_assets/doc_options_link_doc.bin").read_bytes()
    if hashlib.sha256(template).hexdigest() != "0fab9be824f6540b15651edfcbbf1bb8f5af1b5cf78dbc80e38a1a23d8a9930c":
        raise ValueError("Unexpected LinkDoc template")
    blob = worker.read_bytes()
    if blob.count(template) != 1:
        raise ValueError("Expected one unmodified LinkDoc template in the preview worker")
    cleared = bytes(106) + template[106:]
    worker.write_bytes(blob.replace(template, cleared))
    print("Removed the upstream blank document's LinkDoc path.")


def main():
    workers_dir, binaries, output = map(Path, sys.argv[1:])
    output.mkdir(parents=True, exist_ok=False)
    rust_notices = notices()
    # Also inspect inputs which .NET compresses inside single-file executables.
    workers = ["mail-evidence-preview.exe", "mailviewer-engine.exe"] if mail else ["ntfstracer-cli.exe"]
    check_files(binaries / worker for worker in workers)
    if mail:
        pairs = [("compact", False), ("standalone", True)]
    else:
        manifest = (workers_dir / "SHA256SUMS.txt").read_text().splitlines()
        pairs = []
        for entry in manifest:
            sha, name = entry.split()
            src = workers_dir / name
            if not name.startswith(f"NTFS-Tracer-v{version}-") or checksum(src) != sha:
                raise ValueError(name)
            if "Windows-x64" in name:
                pairs.append((name, False))
            else:
                (output / name).write_bytes(src.read_bytes())
                validate(output / name, {"CMakeLists.txt"} if "source" in name else
                         {helper, "ntfstracer-cli.exe", "NtfsTracer.libewf.dll"})
        if len(manifest) != 5 or len(pairs) != 2:
            raise ValueError("Missing NTFS release variants")
    for variant, standalone in pairs:
        name = f"Mail-Evidence-v{version}-win-x64-{variant}.zip" if mail else variant
        path = output / name
        expected = {app, helper, "NtfsTracer.libewf.dll", "DESKTOP.md", "Notices/GPUI-dependencies.txt"}
        if not mail:
            (output / name).write_bytes((workers_dir / name).read_bytes())
            expected.add("ntfstracer-cli.exe")
        with ZipFile(path, "a" if not mail else "w", compression=ZIP_DEFLATED, compresslevel=6, strict_timestamps=False) as z:
            z.write(binaries / app, app)
            z.write(desktop / "README.md", "DESKTOP.md")
            z.writestr("Notices/GPUI-dependencies.txt", rust_notices)
            if mail:
                expected.update(["MailBridge.exe", "mailviewer-engine.exe", "mail-evidence-preview.exe", "LICENSE"])
                for file in ["mailviewer-engine.exe", "mail-evidence-preview.exe"]:
                    z.write(binaries / file, file)
                z.write(base / "LICENSE", "LICENSE")
                for notice in sorted((base / "licenses").glob("*.txt")):
                    z.write(notice, "licenses/" + notice.name)
                added = {}
                for folder in [workers_dir / ("bridge-" + variant)]:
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
                    for file in (workers_dir / "runtime").iterdir():
                        z.write(file, "Notices/runtime/" + file.name)
        validate(path, expected)
    hashes = "".join(f"{checksum(file)}  {file.name}\n" for file in sorted(output.glob("*.zip")))
    (output / "SHA256SUMS.txt").write_text(hashes, encoding="ascii", newline="\n")


if __name__ == "__main__":
    if sys.argv[1:] == ["--self-test"]:
        test_build_paths()
    elif len(sys.argv) > 2 and sys.argv[1] == "--check-files":
        check_files(map(Path, sys.argv[2:]))
    elif len(sys.argv) == 3 and sys.argv[1] == "--prepare-preview":
        clean_preview(Path(sys.argv[2]))
    else:
        main()
