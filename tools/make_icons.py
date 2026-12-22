"""Generates the app icon and the logo in the UI from one drawing.

Usage: py tools\\make_icons.py
Needs: Pillow. It writes:
  src-tauri/icons/{logo.svg,32x32.png,128x128.png,128x128@2x.png,icon.ico}  (green of the Classic theme)
  src-tauri/icons/theme_<size>.png  the enclosure on the left, the logo mask on the right; `icon.rs` paints them
  ui/index.html                     the `id="logo"` line

Drawing: the enclosure from the front and a layered spiral with three arms. No brand logo is used.
In the large icon (256) the logo is 38% of the enclosure's width; at smaller sizes it grows and gets
simpler so that it stays readable. The in-between sizes (72, 96, 128) are for desktops scaled to
150%-200%: otherwise Windows shrinks the 256 one and the thin lines fade.
"""

import math
import re
from pathlib import Path

from PIL import Image, ImageChops, ImageDraw, ImageFilter

ROOT = Path(__file__).resolve().parent.parent
TARGET = ROOT / "src-tauri" / "icons"
PAGE = ROOT / "ui" / "index.html"

COLOR = "#4fd15a"
RATIO = 0.38
SMALL_RATIO = {128: 0.45, 96: 0.5, 72: 0.5, 64: 0.52, 48: 0.52, 40: 0.55, 32: 0.6, 24: 0.7, 20: 0.75, 16: 0.8}
SIZES = [16, 20, 24, 32, 40, 48, 64, 72, 96, 128, 256]  # same as SOURCES in `icon.rs`


# ---------------------------------------------------------------- spiral (unit: outer radius ~100)

def polar(r: float, degrees: float) -> tuple[float, float]:
    return r * math.cos(math.radians(degrees)), r * math.sin(math.radians(degrees))


def band(m, width):
    """Closed shape along the center line `m` with the half width `width(t)`."""
    n = len(m)
    a, b = [], []
    for i, (x, y) in enumerate(m):
        (x0, y0), (x1, y1) = m[max(0, i - 1)], m[min(n - 1, i + 1)]
        u = math.hypot(x1 - x0, y1 - y0) or 1
        nx, ny, w = -(y1 - y0) / u, (x1 - x0) / u, width(i / (n - 1))
        a.append((x + nx * w, y + ny * w))
        b.append((x - nx * w, y - ny * w))
    return a + b[::-1]


def arc(c, r0, r1, a0, a1, width, n):
    """One arc of the arm that points up: part of a circle whose center is `c` away and whose radius goes from r0 to r1."""
    m = []
    for i in range(n + 1):
        t = i / n
        x, y = polar(r0 + (r1 - r0) * t, 90 + a0 + (a1 - a0) * t)
        m.append((x, y - c))
    return band(m, width)


def needle(w, p):
    return lambda t: w * max(0.0, math.sin(math.pi * t**p)) ** 0.8 + 0.5


def body(w, e, u):
    return lambda t: w * (1 - t**e) + u


STROKE = {"full": 8, "page": 11}  # outline of the hollow body


def arm(detail: str, n: int = 60):
    """The shapes of one arm: (kind, points, opacity). "cutout": empty inside, with an outline of STROKE width.
    "page": the same layers with thicker lines, for the small enclosure in the UI."""
    if detail == "simple":
        return [("solid", arc(50, 50, 28, 0, 225, body(15, 1.6, 4), n), 1.0)]
    if detail == "medium":
        return [("solid", arc(47, 47, 27, 0, 235, body(14, 1.6, 2), n), 1.0),
                ("solid", arc(47, 76, 64, 66, 192, needle(7.5, 1.1), n), 1.0)]
    cutout = ("cutout", arc(47, 47, 25, 0, 255, body(13, 1.7, 1.5), n), 1.0)
    if detail == "page":
        return [cutout,
                ("solid", arc(47, 47, 29, 22, 205, needle(4.5, 0.7), n), 1.0),
                ("solid", arc(47, 72, 58, 62, 196, needle(6.5, 1.2), n), 1.0)]
    return [cutout,
            ("solid", arc(47, 47, 29, 22, 205, needle(3.4, 0.7), n), 0.95),
            ("solid", arc(47, 69, 55, 62, 196, needle(4.6, 1.2), n), 1.0),
            ("solid", arc(47, 81, 72, 96, 178, needle(2.6, 1.1), n), 0.65)]


def rotate(points, degrees):
    c, s = math.cos(math.radians(degrees)), math.sin(math.radians(degrees))
    return [(x * c - y * s, x * s + y * c) for x, y in points]


def measure(detail):
    """(outer radius, visual center x, y): the spiral sits in the middle of the enclosure by this center."""
    p = [q for _, ps, _ in arm(detail) for a in (0, 120, 240) for q in rotate(ps, a)]
    xs, ys = [x for x, _ in p], [y for _, y in p]
    return max(math.hypot(x, y) for x, y in p), (min(xs) + max(xs)) / 2, (min(ys) + max(ys)) / 2


def mask(detail, n, center, radius):
    """The n x n mask of the spiral (0-255)."""
    outer, ox, oy = measure(detail)
    o = radius / outer
    result = Image.new("L", (n, n), 0)
    for kind, ps, alpha in arm(detail):
        layer = Image.new("L", (n, n), 0)
        d = ImageDraw.Draw(layer)
        arms = [[(center[0] + (x - ox) * o, center[1] + (y - oy) * o) for x, y in rotate(ps, a)] for a in (0, 120, 240)]
        if kind == "cutout":
            w = STROKE[detail] * o
            for p in arms:
                d.line(p + [p[0]], fill=255, width=max(1, round(w)))
                for x, y in p:
                    d.ellipse((x - w / 2, y - w / 2, x + w / 2, y + w / 2), fill=255)
            for p in arms:
                d.polygon(p, fill=0)
        else:
            for p in arms:
                d.polygon(p, fill=round(255 * alpha))
        result = ImageChops.lighter(result, layer)
    return result


# ---------------------------------------------------------------- icon

def gradient(n, top, bottom, y0, y1, slant=0.35):
    """Color gradient from top to bottom (slightly diagonal)."""
    g = Image.new("L", (64, 64))
    g.putdata([min(255, max(0, round(255 * ((y / 63 + (x / 63 - 0.5) * slant) * n - y0) / (y1 - y0))))
               for y in range(64) for x in range(64)])
    g = g.resize((n, n), Image.BICUBIC)
    return Image.composite(Image.new("RGB", (n, n), bottom), Image.new("RGB", (n, n), top), g)


def layers(size: int) -> tuple[Image.Image, Image.Image]:
    """(enclosure RGBA, logo mask L); drawn large and scaled down."""
    factor = max(4, 1024 // size)
    n = size * factor
    o = n / 256
    enclosure = Image.new("RGBA", (n, n), (0, 0, 0, 0))

    def rectangle(a, b, c, d, q):
        m = Image.new("L", (n, n), 0)
        ImageDraw.Draw(m).rounded_rectangle([a * o, b * o, c * o, d * o], q * o, fill=255)
        return m

    # At small sizes the outline is at least ~1 pixel and the enclosure fills the canvas.
    e = max(2.2, 256 / size * 0.95) if size < 64 else 2.2
    x0, x1, y0, y1 = (16, 240, 4, 244) if size >= 28 else (10, 246, 2, 242)
    corner = 9 if size >= 64 else 16
    foot = (x1 - x0) * 0.095
    enclosure.paste(gradient(n, (52, 58, 70), (30, 34, 42), y1 * o, (y1 + 9) * o, 0), (0, 0),
               rectangle(x0 + foot, y1 - 10, x1 - foot, min(255, y1 + 9), 3))
    enclosure.paste(gradient(n, (112, 122, 140), (62, 69, 82), y0 * o, y1 * o), (0, 0), rectangle(x0, y0, x1, y1, corner))
    inner = rectangle(x0 + e, y0 + e, x1 - e, y1 - e, max(2, corner - e))
    enclosure.paste(gradient(n, (34, 39, 49), (19, 22, 29), y0 * o, y1 * o), (0, 0), inner)

    r = (x1 - x0) * SMALL_RATIO.get(size, RATIO) / 2 * 1.06
    pixels = 2 * r * size / 256
    detail = "full" if pixels >= 84 else "medium" if pixels >= 26 else "simple"
    logo = mask(detail, n, ((x0 + x1) / 2 * o, (y0 + y1) / 2 * o), r * o)
    if size >= 64:  # the light falls softly on the panel
        glow = ImageChops.multiply(logo.filter(ImageFilter.GaussianBlur(r * 0.16 * o)).point(lambda q: int(q * 0.45)), inner)
        logo = ImageChops.screen(logo, glow)
    small = (size, size)
    return (enclosure.convert("RGBa").resize(small, Image.LANCZOS).convert("RGBA"), logo.resize(small, Image.LANCZOS))


def paint(enclosure: Image.Image, logo: Image.Image, color: str) -> Image.Image:
    """Same as `paint` in `icon.rs`: the logo shows where the enclosure is solid; the transparency does not change."""
    flat = Image.new("RGB", enclosure.size, color)
    result = Image.composite(flat, enclosure.convert("RGB"), logo)
    result.putalpha(enclosure.getchannel("A"))
    return result


# ---------------------------------------------------------------- SVG

def path(points) -> str:
    """Closed smooth path: quadratic curves through the midpoints of the points."""
    def s(v):
        return f"{v:.2f}".rstrip("0").rstrip(".").replace("-0.", "-.").removeprefix("0") or "0"

    n = len(points)
    middle = [((points[i][0] + points[(i + 1) % n][0]) / 2, (points[i][1] + points[(i + 1) % n][1]) / 2) for i in range(n)]
    parts = [f"M{s(middle[-1][0])} {s(middle[-1][1])}"]
    parts += [f"Q{s(x)} {s(y)} {s(mx)} {s(my)}" for (x, y), (mx, my) in zip(points, middle)]
    return "".join(parts) + "Z"


def logo_svg(detail: str, mx: float, my: float, width: float, color: str, prefix: str) -> str:
    """The spiral: one arm is drawn, the others are rotated copies."""
    outer, ox, oy = measure(detail)
    o = width / 2 * 1.06 / outer
    shapes = [(t, path([(x * o, y * o) for x, y in ps]), a) for t, ps, a in arm(detail, 14)]
    cutout = next(d for t, d, _ in shapes if t == "cutout")
    solid = "".join(f'<path d="{d}"' + (f' opacity="{a:g}"' if a < 1 else "") + "/>" for t, d, a in shapes if t == "solid")
    three = lambda ref, extra="": "".join(f'<use href="#{ref}"{extra}' + (f' transform="rotate({a})"' if a else "") + "/>" for a in (0, 120, 240))
    k = width
    return (f'<defs><path id="{prefix}cutout" d="{cutout}"/><g id="{prefix}arm">{solid}</g>'
            f'<mask id="{prefix}overlap" maskUnits="userSpaceOnUse" x="{-k:g}" y="{-k:g}" width="{2 * k:g}" height="{2 * k:g}">'
            f'<g stroke="#fff" stroke-width="{STROKE[detail] * o:.2f}" stroke-linejoin="round">{three(prefix + "cutout")}</g>{three(prefix + "cutout")}</mask></defs>'
            f'<g fill="{color}" transform="translate({mx - ox * o:.2f} {my - oy * o:.2f})">'
            f'<rect x="{-k:g}" y="{-k:g}" width="{2 * k:g}" height="{2 * k:g}" mask="url(#{prefix}overlap)"/>{three(prefix + "arm")}</g>')


def icon_svg() -> str:
    return ('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256" width="256" height="256">\n'
            '<rect x="37.3" y="234" width="181.4" height="19" rx="3" fill="#2a303a"/>\n'
            '<rect x="17.1" y="5.1" width="221.8" height="237.8" rx="8" fill="#1a1e27" stroke="#5a6374" stroke-width="2.2"/>\n'
            + logo_svg("full", 128, 124, 224 * RATIO, COLOR, "") + "\n</svg>\n")


def update_page() -> None:
    text = PAGE.read_bytes().decode("utf-8")
    line = '     <g class="breath" id="logo" opacity=".6">' + logo_svg("page", 60, 73, 104 * RATIO, "var(--accent)", "logo-") + "</g>"
    new, n = re.subn(r'[ \t]*<g class="breath" id="logo"[^\r\n]*', lambda _: line, text)
    if n != 1:
        raise SystemExit("logo line not found in ui/index.html")
    PAGE.write_bytes(new.encode("utf-8"))


def main() -> None:
    TARGET.mkdir(parents=True, exist_ok=True)
    (TARGET / "logo.svg").write_text(icon_svg(), encoding="utf-8", newline="\n")
    images = {}
    for b in SIZES:
        enclosure, logo = layers(b)
        images[b] = paint(enclosure, logo, COLOR)
        pair = Image.new("RGBA", (2 * b, b), (0, 0, 0, 255))
        pair.paste(enclosure, (0, 0))
        pair.paste(Image.merge("RGBA", (logo, logo, logo, Image.new("L", logo.size, 255))), (b, 0))
        pair.save(TARGET / f"theme_{b}.png", optimize=True)
    images[32].save(TARGET / "32x32.png")
    images[128].save(TARGET / "128x128.png")
    images[256].save(TARGET / "128x128@2x.png")
    images[256].save(TARGET / "icon.ico", sizes=[(b, b) for b in SIZES], append_images=[images[b] for b in SIZES[:-1]])
    update_page()
    print("icons written:", TARGET)


if __name__ == "__main__":
    main()
