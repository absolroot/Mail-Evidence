"""Map full-window screenshots and measured clicks into README close-ups."""
from PIL import Image


def output_size(width, layout=None):
    height = (layout or {}).get("height", 240)
    if not isinstance(height, int) or height <= 0:
        raise ValueError("Expected a positive display height")
    return width, round(width*height/390)


def regions(view, basis, source, size):
    """A single crop, or aligned strips from the same captured frame."""
    columns = isinstance(view, dict) and "columns" in view
    if columns:
        view = view["columns"]
    if not view or not isinstance(view, list) or not isinstance(basis, int) or basis <= 0:
        raise ValueError("Missing focus view or reference width")
    if isinstance(view[0], list):
        strips = view
    else:
        x, y, width = view
        strips = [[x, y, width, round(width * size[1] / size[0])]]
    scale = source[0] / basis
    axis = 0 if columns else 1
    total = sum(rect[2+axis] for rect in strips)
    cross = strips[0][3-axis]
    width, height = (total, cross) if columns else (cross, total)
    if (width > basis * .7 and height*scale > source[1] * .75) or abs(height - width*size[1]/size[0]) > 1:
        raise ValueError(f"Invalid aspect ratio for close-up: {view}")
    boxes = []
    offset = 0
    for x, y, w, h in strips:
        left, top, right, bottom = (round(v*scale) for v in (x, y, x+w, y+h))
        if not ((w, h)[1-axis] == cross and 0 <= left < right <= source[0] and 0 <= top < bottom <= source[1]):
            raise ValueError(f"Focus outside capture or unequal strip sizes: {view} on {source}")
        start = round(offset * size[axis] / total)
        offset += (w, h)[axis]
        finish = round(offset * size[axis] / total)
        if finish <= start:
            raise ValueError("Empty focus strip")
        dest = (start, 0, finish, size[1]) if columns else (0, start, size[0], finish)
        boxes.append(((left, top, right, bottom), dest))
    return boxes


def render(image, boxes, size):
    out = Image.new("RGB", size)
    for box, (x, y, right, bottom) in boxes:
        piece = image.crop(box).convert("RGB")
        out.paste(piece.resize((right-x, bottom-y), Image.Resampling.LANCZOS), (x, y))
    return out


def project(click, boxes, source):
    x, y = (n*f for n, f in zip(source, click))
    matches = []
    for (l, t, r, b), (u, v, right, bottom) in boxes:
        if l <= x < r and t <= y < b:
            px = round(u + (x-l)*(right-u)/(r-l))
            py = round(v + (y-t)*(bottom-v)/(b-t))
            if min(px-u, py-v, right-px, bottom-py) >= 18:
                matches.append((px, py))
    if len(matches) != 1:
        raise ValueError(f"Click {click} must be inside one focus area with room for its ring")
    return matches[0]


def full_window(names, steps, source, size):
    boxes = [((0, 0, *source), (0, 0, *size))]
    return [(boxes, boxes, project(steps[name], boxes, source) if i and steps[name] else None)
            for i, name in enumerate(names)]


def storyboard(focus, names, steps, source, size):
    views = focus["views"]
    actions = focus.get("actions", {})
    if focus.get("locked") and (len(views) != 1 or actions):
        raise ValueError("Locked tab sequence requires a single fixed crop")
    if names[0] not in views or set(views) - set(names):
        raise ValueError("Missing initial view or unknown focus step")
    if set(actions) - {key for key in names[1:] if steps[key]}:
        raise ValueError("Action view requires a measured click")
    shots = []
    previous = None
    for index, name in enumerate(names):
        try:
            view = regions(views[name], focus["basis"], source, size) if name in views else previous
            action = regions(actions[name], focus["basis"], source, size) if name in actions else previous
            click = project(steps[name], action, source) if index and steps[name] else None
        except ValueError as exc:
            raise ValueError(f"{name}: {exc}") from exc
        shots.append((view, action, click))
        previous = view
    return shots
