"""Validate Classic captures and export the stills used by the documentation."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory

from PIL import Image

SCENES = (
    "01-mail.png",
    "02-typing.png",
    "03-search.png",
    "04-attachments.png",
    "05-preview.png",
    "06-expanded.png",
    "06b-image.png",
    "07-restored.png",
    "08-all.png",
    "09-anomaly-mailbox.png",
    "11-anomaly.png",
    "12-hex.png",
    "13-return.png",
)
TARGETS = {"search", "attachments", "preview", "expand", "file-info", "restore", "reset", "anomaly-mailbox", "png-length", "hex", "back"}


def render(captures, output):
    result = json.loads((captures / "flow-result.json").read_text(encoding="utf-8"))
    if result != {
        "Language": "en-US", "Messages": 24, "Preview": "market-stall-map.png",
        "Findings": 4, "Offset": "0x21",
    }:
        raise RuntimeError(f"Unexpected README demo result: {result}")

    points = json.loads((captures / "clicks.json").read_text(encoding="utf-8"))
    if set(points) != TARGETS:
        raise RuntimeError("Unexpected Classic capture targets.")
    for target, point in points.items():
        if not (0 <= point["X"] < 1 and 0 <= point["Y"] < 1):
            raise RuntimeError(f"Click target outside the capture: {target}")
    screenshots = {}
    sizes = set()
    for name in SCENES:
        with Image.open(captures / name) as raw:
            if raw.width < 1000 or raw.height < 600:
                raise RuntimeError(f"README capture is too small: {name}")
            screen = raw.convert("RGB")
            screen.thumbnail((1280, 860), Image.Resampling.LANCZOS)
            sizes.add(screen.size)
            if name in ("05-preview.png", "11-anomaly.png"):
                screenshots[name] = screen
    if len(sizes) != 1:
        raise RuntimeError("The capture changed size during the demo.")
    output.mkdir(parents=True, exist_ok=True)
    screenshots["05-preview.png"].save(output / "attachment-preview-dark.png", optimize=True)
    screenshots["11-anomaly.png"].save(output / "anomaly-evidence-dark.png", optimize=True)


def main():
    root = Path(__file__).resolve().parents[1]
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=root / "docs/media")
    parser.add_argument("--frames-output", type=Path, help="Save the individual demo scenes as PNGs.")
    args = parser.parse_args()
    if sys.platform != "win32":
        parser.error("README media capture requires Windows.")
    with TemporaryDirectory(prefix="mail-evidence-readme-") as temporary:
        scratch = Path(temporary)
        artifacts = scratch / "build"
        subprocess.run(
            ["dotnet", "build", "tools/FlowSmoke/FlowSmoke.csproj", "-c", "Release",
             "--artifacts-path", str(artifacts)], cwd=root, check=True
        )
        captures = scratch / "captures"
        env = dict(os.environ, WEBVIEW2_USER_DATA_FOLDER=str(scratch / "webview"))
        run = subprocess.run(
            [sys.executable, str(root / "tools/run-flow-smoke.py"), str(captures),
             "--scenario", "readme-demo", "--executable",
             str(artifacts / "bin/FlowSmoke/release/FlowSmoke.exe"), "--theme", "dark"],
            cwd=root, env=env
        )
        if run.returncode:
            failure = captures / "failure.txt"
            if failure.exists():
                print(failure.read_text(encoding="utf-8"), file=sys.stderr)
            run.check_returncode()
        render(captures, args.output.resolve())
        if args.frames_output is not None:
            args.frames_output.mkdir(parents=True, exist_ok=True)
            for name in SCENES:
                with Image.open(captures / name) as scene:
                    scene.save(args.frames_output / name, optimize=True)


if __name__ == "__main__":
    main()
