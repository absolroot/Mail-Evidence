"""Presentation cues for the shared English Windows captures."""
from functools import lru_cache
from pathlib import Path
import os

from PIL import Image, ImageDraw, ImageFont

PANEL = (17, 24, 33)
ACCENT = (113, 207, 255)
TEXT = (241, 246, 252)


def video_size(size):
    w, h = size
    return w, h + round(w*36/720)


@lru_cache
def font(px):
    fonts = Path(os.getenv("WINDIR", "C:/Windows")) / "Fonts"
    for face in ("seguisb.ttf", "segoeui.ttf", "arial.ttf"):
        if (fonts/face).exists():
            return ImageFont.truetype(str(fonts/face), px)
    return ImageFont.load_default(size=px)


def timeline(cues, names):
    if names[0] not in cues or set(cues) - set(names) or not 2 <= len(cues) <= 9:
        raise ValueError("Provide two to nine captioned steps starting with the opening scene")
    number = 0
    result = []
    for name in names:
        if name in cues:
            number += 1
            text = cues[name]
            if not isinstance(text, str) or not text.strip() or "\n" in text:
                raise ValueError(f"Invalid caption at {name}")
        result.append((number, len(cues), text))
    return result


def caption(image, cue):
    number, count, title = cue
    w, h = image.size
    scale = w / 720
    out = Image.new("RGB", video_size(image.size), PANEL)
    out.paste(image)
    pen = ImageDraw.Draw(out)
    cy = (h + out.height) // 2
    pen.line((0, h, w, h), fill=(60, 75, 91), width=max(1, round(scale/2)))
    pen.text((round(12*scale), cy), f"{number} / {count}", font=font(round(12*scale)), fill=ACCENT, anchor="lm")
    start = round(55*scale)
    face = font(round(13*scale))
    if start + pen.textlength(title, font=face) > w - 10*scale:
        raise ValueError(f"Shorten caption: {title}")
    pen.text((start, cy), title, font=face, fill=TEXT, anchor="lm")
    return out


def at_time(image, ms):
    elapsed = 0
    for frame in range(image.n_frames):
        image.seek(frame)
        elapsed += image.info["duration"]
        if ms < elapsed:
            return image.convert("RGB")
    raise ValueError(f"No frame at {ms}ms")
