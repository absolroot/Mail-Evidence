"""Build localized GitHub README sections from real Windows screenshots. Python 3.12, Pillow 11."""
import argparse
from datetime import datetime, timezone
from hashlib import sha256
from html import escape
import json
import os
from pathlib import Path
import re
import shutil
import tempfile
from uuid import uuid4

from PIL import Image, ImageDraw, ImageChops

import focus
import guide

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
OUTPUT = Path("docs/media/features")
RING = (72, 202, 255)
ARROW = [(0, 0), (0, 21), (5, 16), (10, 25), (14, 23), (10, 14), (17, 14)]


def require(ok, reason):
    if not ok:
        raise ValueError(reason)


def slug(value):
    require(re.fullmatch("[a-z0-9][a-z0-9-]*", value), f"Unsafe ID {value!r}")
    return value


def digest(path):
    return sha256(path.read_bytes()).hexdigest()


def trace(folder):
    steps = {}
    for line in (folder / "steps.txt").read_text(encoding="utf8").splitlines():
        key, *xy = line.split()
        slug(key)
        require(key not in steps and len(xy) in (0, 2), f"Invalid step {line}")
        xy = tuple(map(float, xy))
        require(all(0 < x < 1 for x in xy), f"Click outside window {line}")
        steps[key] = xy
    return steps


def verify_gif(path, expected):
    with Image.open(path) as gif:
        require(gif.format == "GIF" and gif.info.get("loop") == 0 and list(gif.size) == expected["size"], path)
        elapsed, clicks = 0, list(expected["clicks"])
        for index in range(gif.n_frames):
            gif.seek(index)
            end = elapsed + gif.info["duration"]
            while clicks and clicks[0][0] < end:
                instant, x, y = clicks.pop(0)
                box = gif.crop((x-15, y-15, x+16, y+16)).convert("RGB")
                require(instant >= elapsed and list(box.getdata()).count(RING) > 20,
                        f"{path.name} missing click at {instant}ms")
            elapsed = end
        require(not clicks and elapsed == expected["ms"] and gif.n_frames == expected["frames"], path)


def playback_times(times, speed):
    # GIF delays are centiseconds. Rounding each 40 ms mouse frame independently drifts.
    require(type(speed) in (float, int) and 0 < speed < float("inf"), "Expected a positive playback speed")
    delays = []
    original = previous = 0
    for duration in times:
        original += duration
        end = round(original / (speed * 10)) * 10
        require(20 <= end - previous <= 655350, "Playback speed outside GIF delay range")
        delays.append(end - previous)
        previous = end
    return delays


def encode(folder, card, target, width, *, whole=False, speed=1):
    steps = trace(folder)
    keys = list(steps)
    start, end, still = card["scenes"]
    names = keys[keys.index(start):keys.index(end)+1]
    require(still in names and len(names) >= 2, f"{card['id']} needs an ordered range and a still inside it")
    screens, actions = [], {}
    with Image.open(folder / (start + ".png")) as first:
        source = first.size
    if whole:
        size = (width, round(width*source[1]/source[0]))
        shots = focus.full_window(names, steps, source, size)
    else:
        size = focus.output_size(width, card["focus"])
        shots = focus.storyboard(card["focus"], names, steps, source, size)
    for i, name in enumerate(names):
        view = shots[i][0]
        with Image.open(folder / (name + ".png")) as image:
            require(image.size == source, "Window changed size during " + card["id"])
            screens.append(focus.render(image, view, size))
            if i+1 < len(names) and shots[i+1][1] != view:
                actions[i+1] = focus.render(image, shots[i+1][1], size)
    require(any(ImageChops.difference(screens[0], f).getbbox() for f in screens[1:]), "No state change")
    if not whole:
        cues = guide.timeline(card["cues"], names)
        screens = [guide.caption(screen, cue) for screen, cue in zip(screens, cues)]
        actions = {i: guide.caption(image, cues[i-1]) for i, image in actions.items()}
        size = guide.video_size(size)
    # Include close-ups of off-panel actions in the shared palette.
    samples = Image.new("RGB", (size[0] // 2, size[1] // 2 * (len(names)+len(actions))))
    for i, image in enumerate([*screens, *actions.values()]):
        samples.paste(image.resize((size[0]//2, size[1]//2), Image.Resampling.NEAREST), (0, i*(size[1]//2)))
    palette = Image.new("P", (1, 1))
    colors = samples.quantize(253).getpalette()[:759]
    # A limited-color scene may use fewer than 253 entries. Keep cursor indices fixed.
    palette.putpalette(colors + [0] * (759-len(colors)) + [255, 255, 255, 12, 20, 29, *RING])
    screens = [im.quantize(palette=palette, dither=Image.Dither.NONE) for im in screens]
    actions = {i: im.quantize(palette=palette, dither=Image.Dither.NONE) for i, im in actions.items()}
    # Always play the real action before showing the outcome, including on the first loop.
    holds = card.get("hold", {})
    require(set(holds) <= set(names), "Unknown hold step")
    frames, times, clicks = [], [], []

    def append(frame, ms):
        frames.append(frame)
        times.append(ms)

    rests = {}
    position = None

    def draw(screen, duration, radius=0):
        frame = screen.copy()
        x, y = position
        pen = ImageDraw.Draw(frame)
        if radius:
            pen.ellipse((x-radius, y-radius, x+radius, y+radius), outline=255, width=3)
        pen.polygon([(x+a, y+b) for a, b in ARROW], fill=253, outline=254, width=2)
        append(frame, duration)

    for i, name in enumerate(names):
        view, action, dest = shots[i]
        if dest:
            before = actions.get(i, screens[i-1])
            if i in actions:
                append(before, 450)
                position = None
            dx, dy = dest
            origin = position or (dx + (125 if dx < width/2 else -125),
                                  dy + (76 if dy < size[1]/2 else -76))
            for k in range(1, 9):
                t = k/8
                t = t*t*(3-2*t)
                position = tuple(round(a+(b-a)*t) for a, b in zip(origin, dest))
                draw(before, 40)
            clicks.append([sum(times)+50, *dest])
            draw(before, 130, 12)
            if view == action:
                draw(screens[i], 110, 17)
            else:
                draw(before, 80, 17)
        if view != action:
            position = None
        default = 2400 if name == end else 1750 if name == still else 1250 if i == 0 else 1560
        if whole:
            default = 1650 if name == end else 840 if i == 0 else 660
        hold = holds.get(name, default)
        require(100 <= hold <= 5000 and hold % 10 == 0, f"Invalid hold for {name}")
        rests[name] = sum(times) + hold//2
        append(screens[i], hold)
    require(clicks, "Missing click coordinates for " + card["id"])
    times = playback_times(times, speed)
    clicks = [[round(t/speed), x, y] for t, x, y in clicks]
    rests = {name: round(t/speed) for name, t in rests.items()}
    gif = target / (card["id"] + ".gif")
    png = gif.with_suffix(".png")
    frames[0].save(gif, save_all=True, append_images=frames[1:], duration=times, loop=0, optimize=True)
    shutil.copyfile(folder / (still + ".png"), png)
    with Image.open(gif) as result:
        info = dict(size=list(size), frames=result.n_frames, ms=sum(times), clicks=clicks,
                    gif=digest(gif), png=digest(png), scenes=card["scenes"], hold=holds,
                    cover=shots[names.index(still)][0], rests=rests, poster_ms=rests[still])
        if speed != 1:
            info["playback_speed"] = speed
        if not whole:
            info.update(focus=card["focus"], cues=card["cues"])
    with Image.open(gif) as rendered:
        cover = screens[names.index(still)].convert("RGB")
        poster = guide.at_time(rendered, rests[still])
        require(ImageChops.difference(cover, poster).getbbox() is None, "Missing result frame")
    verify_gif(gif, info)
    print(f"{gif.name}  {info['frames']} frames  {info['ms']} ms  {len(clicks)} clicks  {gif.stat().st_size} bytes")
    return info


def badge(label, active, dark):
    bg, ink, border = (("#1b3549", "#91d2ff", "#4686b4") if dark else ("#e5f2ff", "#075a99", "#6dabe2")) if active else (
        ("#21262d", "#c9d1d9", "#3d444d") if dark else ("#f6f8fa", "#394452", "#d1d9e0"))
    return (f'<svg xmlns="http://www.w3.org/2000/svg" width="104" height="32" viewBox="0 0 104 32">'
            f'<rect x=".5" y=".5" width="103" height="31" rx="7" fill="{bg}" stroke="{border}"/>'
            f'<text x="52" y="21" text-anchor="middle" font-family="Segoe UI,Malgun Gothic,Meiryo,sans-serif" '
            f'font-weight="{650 if active else 500}" font-size="14" fill="{ink}">{escape(label)}</text></svg>\n')


def relative(doc, dest):
    return Path(os.path.relpath(dest, doc.parent)).as_posix()


def languages(doc, current, config, stage):
    parts = ['<p align="center">']
    for code, language in config["languages"].items():
        slug(code)
        active = code == current
        key = code + ("-active" if active else "")
        for mode in ("dark", "light"):
            filename = f"{key}-{mode}.svg"
            (stage / filename).write_text(badge(language["name"], active, mode == "dark"), encoding="utf8", newline="\n")
        url = relative(doc, OUTPUT / key)
        label = escape(language["name"])
        element = (f'<picture><source media="(prefers-color-scheme: dark)" srcset="{url}-dark.svg">'
                   f'<img src="{url}-light.svg" alt="{label}" height="32"></picture>')
        link = relative(doc, Path(language["file"]))
        parts.append(f'  <strong>{element}</strong>' if active else f'  <a href="{link}">{element}</a>')
    return "\n".join(parts + ["</p>"])


def overview_path(demo):
    if "file" in demo:
        name = demo["file"]
        require(re.fullmatch(r"[a-z0-9-]+\.gif", name), "Invalid walkthrough file")
        return OUTPUT.parent / name
    return OUTPUT / (slug(demo["id"]) + ".gif")


def build_overviews(args, config, assets, feature_ids):
    speed = config.get("playback_speed", 1)
    destination = "overviews.json"
    prior = ROOT/OUTPUT/destination
    existing = json.loads(prior.read_text(encoding="utf8")) if prior.exists() else {}
    index = {}
    for group in config["groups"]:
        demo = group["overview"]
        require(set(demo["copy"]) == set(config["languages"]), "Incomplete overview translation")
        path = overview_path(demo)
        if "file" in demo:
            require(path.name in config["walkthrough"], "Unknown walkthrough")
            source = args.frames/"whole"/path.name if args.walkthrough else ROOT/path
            with Image.open(source) as gif:
                require(gif.format == "GIF" and gif.n_frames > 1 and gif.width >= 1000, source)
            continue
        key = demo["id"]
        require(key not in feature_ids and key not in index, "Duplicate overview " + key)
        if args.frames and not args.only:
            index[key] = encode(args.frames/group["capture"], demo, assets, demo["width"], whole=True, speed=speed)
        else:
            meta = existing[key]
            require(meta.get("playback_speed", 1) == speed and
                    meta["scenes"] == demo["scenes"] and meta["hold"] == demo.get("hold", {}) and
                    meta["size"][0] == demo["width"], "Full capture required for " + key)
            for ext in ("gif", "png"):
                require(digest((ROOT/path).with_suffix("."+ext)) == meta[ext], "Corrupt overview " + key)
            verify_gif(ROOT/path, meta)
            index[key] = meta
    if index:
        (assets/destination).write_text(json.dumps(index, indent=2)+"\n", encoding="utf8", newline="\n")


def overview(doc, code, demo):
    url = relative(doc, overview_path(demo))
    alt = escape(demo["copy"][code].strip())
    require(alt, "Missing overview alternative text")
    return f'<p align="center"><a href="{url}"><img src="{url}" width="900" alt="{alt}"></a></p>'


def gallery(doc, code, group):
    rows = []
    if "overview" in group and not group.get("overview_block"):
        rows.append(overview(doc, code, group["overview"]))
    for card in group["features"]:
        title, desc, alt = (escape(value.strip()) for value in card["copy"][code])
        require(title and desc and alt, f"Missing translation {code}/{card['id']}")
        url = relative(doc, OUTPUT / card["id"])
        width = card.get("display_width", 720)
        require(isinstance(width, int) and 680 <= width <= 900, "Invalid feature width")
        rows.extend([f"### {title}", desc,
                     f'<p align="center"><a href="{url}.png"><img src="{url}.gif" width="{width}" alt="{alt}"></a></p>'])
    return "\n\n".join(rows)


def embed_recordings(body, doc, code, group):
    # The product README owns all prose. Only the five image slots are generated.
    directory = OUTPUT
    if linked := group.get("linked_media"):
        directory /= slug(linked)
        pictures = json.loads((ROOT/directory/"media.json").read_text(encoding="utf8"))
        for key, entry in pictures.items():
            for suffix in ("gif", "png"):
                if suffix in entry:
                    file = ROOT/directory/(slug(key)+"."+suffix)
                    require(digest(file) == entry[suffix], f"Corrupt recording {file}")
    else:
        demo = group["overview"]
        pictures = {demo["id"]: {"alt": demo["copy"], "whole": True}}
        for card in group["features"]:
            pictures[card["id"]] = {"alt": {k: v[2] for k, v in card["copy"].items()},
                                     "width": card.get("display_width", 720)}
    for key, entry in pictures.items():
        url = relative(doc, directory / slug(key))
        whole = entry.get("whole")
        href = url + (".gif" if whole else ".png")
        width = 900 if whole else entry.get("width", 720)
        alt = escape(entry["alt"][code].strip())
        require(alt and isinstance(width, int) and 680 <= width <= 900, f"Invalid image {key}")
        image = f'<p align="center"><a href="{href}"><img src="{url}.gif" width="{width}" alt="{alt}"></a></p>'
        body = block(body, key, image)
    return body


def editions(config):
    yield config
    for group in config["groups"]:
        if "manual" in group:
            folder = Path(group["manual"])
            localized = {code: {"name": lang["name"], "file": (folder/lang["file"]).as_posix()}
                         for code, lang in config["languages"].items()}
            yield {"languages": localized, "groups": [group]}


def block(body, name, html):
    start, end = f"<!-- showcase:{name} -->", f"<!-- /showcase:{name} -->"
    require(body.count(start) == body.count(end) == 1, f"Expected one README block {name}")
    a, b = body.index(start) + len(start), body.index(end)
    require(a < b, f"Invalid marker order in {name}")
    return body[:a] + "\n" + html + "\n" + body[b:]


def publish(root, stage, files):
    # Roll back only files already replaced, including a failed write midway through the batch.
    def changed_file(p):
        if not (root/p).is_file():
            return True
        if p.suffix in {".md", ".json", ".svg"}:
            return (root/p).read_text(encoding="utf8") != (stage/p).read_text(encoding="utf8")
        return digest(root/p) != digest(stage/p)

    changed = [p for p in files if changed_file(p)]
    originals = {}
    try:
        for path in changed:
            dest = root/path
            dest.parent.mkdir(parents=True, exist_ok=True)
            originals[path] = dest.read_bytes() if dest.is_file() else None
            tmp = dest.with_name(dest.name + "." + uuid4().hex + ".tmp")
            try:
                shutil.copyfile(stage/path, tmp)
                tmp.replace(dest)
            finally:
                tmp.unlink(missing_ok=True)
    except BaseException:
        for path, old in originals.items():
            if old is None:
                (root/path).unlink(missing_ok=True)
            else:
                (root/path).write_bytes(old)
        raise
    return changed


def generate(args, stage):
    config = json.loads((HERE/"gallery.json").read_text(encoding="utf8"))
    speed = config.get("playback_speed", 1)
    assets = stage/OUTPUT
    assets.mkdir(parents=True)
    index = {}
    prior = ROOT/OUTPUT/"manifest.json"
    existing = json.loads(prior.read_text(encoding="utf8")) if prior.exists() else {}
    docs = []
    for group in config["groups"]:
        slug(group["id"])
        folder = slug(group["capture"])
        require(group["features"], "Empty gallery")
        for item in group["features"]:
            key = slug(item["id"])
            require(key not in index, "Duplicate GIF " + key)
            require(set(item["copy"]) == set(config["languages"]), "Language mismatch in " + key)
            if args.frames and (not args.only or args.only == key):
                index[key] = encode(args.frames/folder, item, assets, config["width"], speed=speed)
            else:
                meta = existing[key]
                require(meta.get("playback_speed", 1) == speed and
                        meta["scenes"] == item["scenes"] and meta["hold"] == item.get("hold", {}) and
                        meta.get("focus") == item["focus"] and meta.get("cues") == item["cues"] and
                        tuple(meta["size"]) == guide.video_size(focus.output_size(config["width"], item["focus"])),
                        "Re-capture required for " + key)
                for ext in ("png", "gif"):
                    file = ROOT/OUTPUT/(key+"."+ext)
                    require(digest(file) == meta[ext], f"Corrupt asset {file.name}")
                verify_gif(ROOT/OUTPUT/(key+".gif"), meta)
                index[key] = meta
    require(not args.only or args.only in index, "Unknown --only feature")
    build_overviews(args, config, assets, index)
    (assets/"manifest.json").write_text(json.dumps(index, indent=2)+"\n", encoding="utf8", newline="\n")
    for edition in editions(config):
        for code, language in edition["languages"].items():
            doc = Path(language["file"])
            require(not doc.is_absolute() and ".." not in doc.parts and doc.suffix == ".md" and doc not in docs, doc)
            body = (ROOT/doc).read_text(encoding="utf-8-sig")
            body = block(body, "languages", languages(doc, code, edition, assets))
            for group in edition["groups"]:
                if group.get("inline_media"):
                    body = embed_recordings(body, doc, code, group)
                    continue
                if marker := group.get("overview_block"):
                    body = block(body, slug(marker), overview(doc, code, group["overview"]))
                body = block(body, group["id"], gallery(doc, code, group))
            for output in (doc, *(Path(a) for a in language.get("aliases", []))):
                require(output.parent == doc.parent and output.suffix == ".md" and output not in docs, output)
                (stage/output).parent.mkdir(parents=True, exist_ok=True)
                (stage/output).write_text(body, encoding="utf8", newline="\n")
                docs.append(output)
    files = [f.relative_to(stage) for f in assets.iterdir()] + docs
    if args.walkthrough:
        for name in config["walkthrough"]:
            require(re.fullmatch(r"[a-z0-9-]+\.(gif|png)", name), "Invalid walkthrough file")
            dest = OUTPUT.parent / name
            with Image.open(args.frames/"whole"/name) as im:
                im.verify()
            shutil.copyfile(args.frames/"whole"/name, stage/dest)
            files.append(dest)
    if args.check:
        for file in files:
            # Windows checkouts can use CRLF for tracked text.
            require((ROOT/file).read_text(encoding="utf8") == (stage/file).read_text(encoding="utf8"), f"Stale {file}")
        changed = []
    else:
        changed = publish(ROOT, stage, files)
    print(f"PASS {len(index)} GIFs, {len(docs)} pages, {len(changed)} files changed")
    return [p.as_posix() for p in changed]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--frames", type=Path, help="Root containing a subfolder per capture")
    mode.add_argument("--check", action="store_true", help="Verify existing files without writing")
    parser.add_argument("--only", help="Re-encode a single feature from a fresh capture")
    parser.add_argument("--walkthrough", action="store_true", help="Include the existing full walkthrough")
    args = parser.parse_args()
    require(not args.walkthrough or (args.frames and not args.only), "Full build required for --walkthrough")
    require(not args.only or args.frames, "Use --only with --frames")
    run = uuid4().hex
    print(f"README run={run} start={datetime.now(timezone.utc).isoformat()} pillow={Image.__version__}")
    status = "failed"
    try:
        with tempfile.TemporaryDirectory(prefix="readme-gallery-") as folder:
            changed = generate(args, Path(folder))
        status = "changed" if changed else "unchanged"
    finally:
        print(f"README run={run} end={datetime.now(timezone.utc).isoformat()} status={status}")


if __name__ == "__main__":
    main()
