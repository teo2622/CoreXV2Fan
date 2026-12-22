"""Generates the fan drawing (SVG) of the main window and writes it into .fan-box in ui/index.html.

The blade shape comes from measurements of a real 9-blade 120 mm case fan: the start and end
angle of the gap between two blades at each radius. No brand or logo.
Seen from the front (struts at the back): the rotor turns counterclockwise, so the blur trails
clockwise (+). The direction is set in ui/app.js, in drawRotor.
Usage: py tools\\draw_fan.py
"""
import math
import pathlib
import re

N, STEP, OUTER = 9, 40, 9.75
LAYERS = 24  # shading steps on the blade
# (radius, start of the gap, end of the gap) in degrees
PROFILE = [(3.7, 25, 27.6), (4.4, 24.4, 28.2), (5.1, 24.3, 29.6), (5.8, 23.4, 30.4), (6.5, 21.4, 29.9),
           (7.2, 18.6, 27.6), (7.9, 15.2, 24.3), (8.6, 10.4, 19.4), (9.3, 3.8, 13), (OUTER, -.6, 8.6)]


def point(r, a):
    return r * math.cos(math.radians(a)), r * math.sin(math.radians(a))


def fmt(p):
    return " ".join(f"{v:.2f}".rstrip("0").rstrip(".") for v in p)


def curve(p):
    """Catmull-Rom curve through the points (as cubic Beziers)."""
    s = ""
    for i in range(len(p) - 1):
        a, b, c = p[max(0, i - 1)], p[i], p[i + 1]
        d = p[min(len(p) - 1, i + 2)]
        k1 = b[0] + (c[0] - a[0]) / 6, b[1] + (c[1] - a[1]) / 6
        k2 = c[0] - (d[0] - b[0]) / 6, c[1] - (d[1] - b[1]) / 6
        s += f"C{fmt(k1)} {fmt(k2)} {fmt(c)}"
    return s


def line_at(ratio, r0, r1):
    p = [point(r, b + (a + STEP - b) * ratio) for r, a, b in PROFILE if r0 <= r <= r1]
    return f"M{fmt(p[0])}{curve(p)}"


def slice_from(ratio):
    """The part of the blade from the given ratio to the trailing edge (0 = all of it)."""
    start = [point(r, b + (a + STEP - b) * ratio) for r, a, b in PROFILE]
    end = [point(r, a + STEP) for r, a, _ in PROFILE][::-1]
    return f"M{fmt(start[0])}{curve(start)}A{OUTER} {OUTER} 0 0 1 {fmt(end[0])}{curve(end)}Z"


def build():
    # Light comes from the top left and the front. The leading (concave) edge is bright; the blade leans
    # back toward its trailing edge and gets darker: overlapping transparent slices make that smooth.
    shadow = "".join(f'<path d="{slice_from(k / LAYERS)}"/>' for k in range(4, LAYERS))
    edge = line_at(0, PROFILE[0][0], OUTER)
    back = line_at(1, PROFILE[0][0], OUTER)
    groove = line_at(.62, 6.8, 9) + line_at(.8, 7.4, 9.4)
    hub = lambda k: "".join(f"M{fmt(point(1.3, a + k + 30))}Q{fmt(point(2.3, a + k + 20))} {fmt(point(3.3, a + k))}" for a in range(0, 360, 40))
    spin = lambda ref: "".join(f'<use href="#{ref}" transform="rotate({i * STEP})"/>' for i in range(N))
    tone = lambda percent: f"color-mix(in srgb,var(--muted) {percent}%,var(--surface))"
    dark = lambda percent: f"color-mix(in srgb,color-mix(in srgb,var(--muted) 55%,var(--surface)) {percent}%,#000)"
    light = lambda percent: f"color-mix(in srgb,var(--muted) {percent}%,#fff)"
    stops = lambda *d: "".join(f'<stop offset="{o}" stop-color="{r}"' + (f' stop-opacity="{s}"' if s != 1 else "") + "/>" for o, r, s in d)
    holes = ((-1, -1), (1, -1), (1, 1), (-1, 1))
    screws = "".join(f'<circle cx="{a * 9.7}" cy="{b * 9.7}" r=".8"/>' for a, b in holes)
    screw_shine = "".join(f'<path d="M{a * 9.7 + .82} {b * 9.7 - .3:.2f}A.87 .87 0 0 1 {a * 9.7 - .3:.2f} {b * 9.7 + .82:.2f}"/>' for a, b in holes)
    corners = "".join(f'<path d="M-11.5-5.9V-9.6A1.9 1.9 0 0 1-9.6-11.5H-5.9L-6.7-9.9Q-8.6-8.6-9.9-6.7Z" transform="rotate({a})"/>' for a in range(0, 360, 90))
    struts = "".join(f'<path d="M3 0H10" transform="rotate({a})"/>' for a in range(57, 360, 90))
    blur = "".join(f'<use href="#fan-blades" transform="rotate({g})" opacity="{.2 * (1 - g / 21):.3f}"/>' for g in range(2, 19, 2))
    return f'''    <svg viewBox="-12 -12 24 24">
     <defs>
      <linearGradient id="fan-frame" x1="0" y1="0" x2="1" y2="1">{stops((0, tone(46), 1), (.35, tone(26), 1), (1, tone(12), 1))}</linearGradient>
      <linearGradient id="fan-wall" x1=".15" y1=".1" x2=".85" y2=".9">{stops((0, dark(22), 1), (.5, dark(60), 1), (1, dark(100), 1))}</linearGradient>
      <radialGradient id="fan-floor">{stops((.3, dark(18), 1), (.8, dark(36), 1), (1, dark(16), 1))}</radialGradient>
     </defs>
     <rect x="-11.5" y="-11.5" width="23" height="23" rx="1.9" fill="url(#fan-frame)"/>
     <g fill="#fff" fill-opacity=".07" stroke="#000" stroke-opacity=".35" stroke-width=".12">{corners}</g>
     <rect x="-11.4" y="-11.4" width="22.8" height="22.8" rx="1.8" fill="none" stroke="url(#fan-shine)" stroke-width=".2"/>
     <g fill="{dark(10)}">{screws}</g><g fill="none" stroke="#fff" stroke-opacity=".4" stroke-width=".14" stroke-linecap="round">{screw_shine}</g>
     <circle r="10.75" fill="#000" fill-opacity=".45"/><circle r="10.6" fill="url(#fan-wall)"/><circle r="9.95" fill="url(#fan-floor)"/>
     <g stroke="{dark(34)}" stroke-width="1.1">{struts}</g>
    </svg>
    <svg id="rotor" viewBox="-12 -12 24 24">
     <defs>
      <radialGradient id="fan-length" gradientUnits="userSpaceOnUse" cx="0" cy="0" r="9.8">{stops((.38, "#000", .62), (.52, "#000", .12), (.66, "#000", 0), (.84, "#000", .04), (1, "#000", .36))}</radialGradient>
      <path id="fan-blade" d="{slice_from(0)}"/><g id="fan-shadow">{shadow}</g><path id="fan-edge" d="{edge}"/><path id="fan-back" d="{back}"/><path id="fan-groove" d="{groove}"/>
      <g id="fan-blades">{spin("fan-blade")}</g>
     </defs>
     <use href="#fan-blades" fill="#000" opacity=".4" transform="rotate(5)"/><use href="#fan-blades" fill="#000" opacity=".3" transform="rotate(2.5)"/>
     <g id="rotor-blur" fill="{tone(62)}" opacity="0">{blur}</g>
     <use href="#fan-blades" fill="{light(82)}"/>
     <g fill="#000" fill-opacity=".042">{spin("fan-shadow")}</g>
     <use href="#fan-blades" fill="url(#fan-length)"/>
     <g fill="none" stroke="#000" stroke-width=".16" opacity=".5">{spin("fan-back")}</g>
     <g fill="none" stroke="#fff" stroke-width=".15" stroke-linecap="round" opacity=".6">{spin("fan-edge")}</g>
     <g id="rotor-grooves" fill="none" stroke="#fff" stroke-width=".1" stroke-linecap="round" opacity=".45">{spin("fan-groove")}</g>
     <circle r="4" fill="{dark(22)}"/><circle r="3.75" fill="{tone(64)}"/>
     <g fill="none" stroke-width=".16" stroke-linecap="round"><path d="{hub(0)}" stroke="#000" stroke-opacity=".38"/><path d="{hub(5)}" stroke="#fff" stroke-opacity=".3"/></g>
    </svg>
    <svg viewBox="-12 -12 24 24">
     <defs>
      <linearGradient id="fan-light" x1=".15" y1=".05" x2=".85" y2=".95">{stops((0, "#fff", .22), (.42, "#fff", 0), (.6, "#000", 0), (1, "#000", .34))}</linearGradient>
      <radialGradient id="fan-dome" cx=".34" cy=".28" r=".8">{stops((0, "#fff", .5), (.4, "#fff", .06), (.62, "#000", .08), (1, "#000", .6))}</radialGradient>
      <linearGradient id="fan-shine" x1="0" y1="0" x2="1" y2="1">{stops((0, "#fff", .55), (.45, "#fff", .05), (.6, "#000", .05), (1, "#000", .5))}</linearGradient>
      <radialGradient id="fan-inner">{stops((.86, "#000", 0), (1, "#000", .5))}</radialGradient>
     </defs>
     <circle r="9.8" fill="url(#fan-light)"/><circle cx=".35" cy=".45" r="10.3" fill="url(#fan-inner)"/>
     <circle r="3.75" fill="url(#fan-dome)"/><circle r="3.7" fill="none" stroke="url(#fan-shine)" stroke-width=".22"/>
     <circle r=".34" fill="#000" fill-opacity=".45"/>
    </svg>
'''


if __name__ == "__main__":
    path = pathlib.Path(__file__).resolve().parent.parent / "ui" / "index.html"
    text = path.read_bytes().decode("utf-8")
    newline = "\r\n" if "\r\n" in text else "\n"
    new, n = re.subn(r'(<div class="fan-box"[^>]*>\r?\n).*?([ \t]*</div>)',
                      lambda m: m[1] + build().replace("\n", newline) + m[2], text, count=1, flags=re.S)
    if n != 1:
        raise SystemExit(".fan-box not found in index.html")
    path.write_bytes(new.encode("utf-8"))
    print("written:", path)
