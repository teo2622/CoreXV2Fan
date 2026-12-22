"""Uygulama simgesini ve arayuzdeki logoyu tek cizimden uretir.

Kullanim: py araclar\\simge_uret.py
Gerekli: Pillow. Yazdiklari:
  src-tauri/icons/{simge.svg,32x32.png,128x128.png,128x128@2x.png,icon.ico}  (Klasik temanin yesili)
  src-tauri/icons/tema_<boy>.png   solda kutu, sagda logonun ortusu; `simge.rs` bunlari tema rengine boyar
  ui/index.html                    `id="logo"` satiri

Cizim: onden gorunen kutu ve uc kollu katmanli sarmal. Marka logosu kullanilmaz. Buyuk simgede
(256) logo kutu genisliginin %38'i; altindaki boylarda okunsun diye buyur ve sadelesir. Ara boylar
(72, 96, 128) %150-%200 olcekli masaustu icindir: yoksa Windows 256'yi kucultur, ince cizgiler solar.
"""

import math
import re
from pathlib import Path

from PIL import Image, ImageChops, ImageDraw, ImageFilter

KOK = Path(__file__).resolve().parent.parent
HEDEF = KOK / "src-tauri" / "icons"
SAYFA = KOK / "ui" / "index.html"

RENK = "#4fd15a"
ORAN = 0.38
KUCUK_ORAN = {128: 0.45, 96: 0.5, 72: 0.5, 64: 0.52, 48: 0.52, 40: 0.55, 32: 0.6, 24: 0.7, 20: 0.75, 16: 0.8}
BOYLAR = [16, 20, 24, 32, 40, 48, 64, 72, 96, 128, 256]  # `simge.rs`deki KAYNAKLAR ile ayni


# ---------------------------------------------------------------- sarmal (birim: dis yaricap ~100)

def kutupsal(r: float, derece: float) -> tuple[float, float]:
    return r * math.cos(math.radians(derece)), r * math.sin(math.radians(derece))


def serit(m, genislik):
    """Orta cizgi `m` boyunca, yari genisligi `genislik(t)` olan kapali sekil."""
    n = len(m)
    a, b = [], []
    for i, (x, y) in enumerate(m):
        (x0, y0), (x1, y1) = m[max(0, i - 1)], m[min(n - 1, i + 1)]
        u = math.hypot(x1 - x0, y1 - y0) or 1
        nx, ny, w = -(y1 - y0) / u, (x1 - x0) / u, genislik(i / (n - 1))
        a.append((x + nx * w, y + ny * w))
        b.append((x - nx * w, y - ny * w))
    return a + b[::-1]


def yay(c, r0, r1, a0, a1, genislik, n):
    """Yukari bakan kolun bir yayi: merkezi `c` uzakta, yaricapi r0'dan r1'e giden cember parcasi."""
    m = []
    for i in range(n + 1):
        t = i / n
        x, y = kutupsal(r0 + (r1 - r0) * t, 90 + a0 + (a1 - a0) * t)
        m.append((x, y - c))
    return serit(m, genislik)


def igne(w, p):
    return lambda t: w * max(0.0, math.sin(math.pi * t**p)) ** 0.8 + 0.5


def govde(w, e, u):
    return lambda t: w * (1 - t**e) + u


CIZGI = {"cok": 8, "sayfa": 11}  # oyuk govdenin kenar cizgisi


def kol(ayrinti: str, n: int = 60):
    """Bir kolun sekilleri: (tur, noktalar, saydamlik). "oyuk": ici bos, kenari CIZGI kalinliginda.
    "sayfa": arayuzdeki kucuk kutu icin ayni katmanlar, daha kalin cizgilerle."""
    if ayrinti == "az":
        return [("dolu", yay(50, 50, 28, 0, 225, govde(15, 1.6, 4), n), 1.0)]
    if ayrinti == "orta":
        return [("dolu", yay(47, 47, 27, 0, 235, govde(14, 1.6, 2), n), 1.0),
                ("dolu", yay(47, 76, 64, 66, 192, igne(7.5, 1.1), n), 1.0)]
    oyuk = ("oyuk", yay(47, 47, 25, 0, 255, govde(13, 1.7, 1.5), n), 1.0)
    if ayrinti == "sayfa":
        return [oyuk,
                ("dolu", yay(47, 47, 29, 22, 205, igne(4.5, 0.7), n), 1.0),
                ("dolu", yay(47, 72, 58, 62, 196, igne(6.5, 1.2), n), 1.0)]
    return [oyuk,
            ("dolu", yay(47, 47, 29, 22, 205, igne(3.4, 0.7), n), 0.95),
            ("dolu", yay(47, 69, 55, 62, 196, igne(4.6, 1.2), n), 1.0),
            ("dolu", yay(47, 81, 72, 96, 178, igne(2.6, 1.1), n), 0.65)]


def dondur(noktalar, derece):
    c, s = math.cos(math.radians(derece)), math.sin(math.radians(derece))
    return [(x * c - y * s, x * s + y * c) for x, y in noktalar]


def olcu(ayrinti):
    """(dis yaricap, gorsel orta x, y): sarmal kutunun ortasina bu orta noktayla oturur."""
    p = [q for _, ps, _ in kol(ayrinti) for a in (0, 120, 240) for q in dondur(ps, a)]
    xs, ys = [x for x, _ in p], [y for _, y in p]
    return max(math.hypot(x, y) for x, y in p), (min(xs) + max(xs)) / 2, (min(ys) + max(ys)) / 2


def ortu(ayrinti, n, merkez, yaricap):
    """Sarmalin n x n boyunda ortusu (0-255)."""
    dis, ox, oy = olcu(ayrinti)
    o = yaricap / dis
    sonuc = Image.new("L", (n, n), 0)
    for tur, ps, saydam in kol(ayrinti):
        kat = Image.new("L", (n, n), 0)
        d = ImageDraw.Draw(kat)
        kollar = [[(merkez[0] + (x - ox) * o, merkez[1] + (y - oy) * o) for x, y in dondur(ps, a)] for a in (0, 120, 240)]
        if tur == "oyuk":
            w = CIZGI[ayrinti] * o
            for p in kollar:
                d.line(p + [p[0]], fill=255, width=max(1, round(w)))
                for x, y in p:
                    d.ellipse((x - w / 2, y - w / 2, x + w / 2, y + w / 2), fill=255)
            for p in kollar:
                d.polygon(p, fill=0)
        else:
            for p in kollar:
                d.polygon(p, fill=round(255 * saydam))
        sonuc = ImageChops.lighter(sonuc, kat)
    return sonuc


# ---------------------------------------------------------------- simge

def gecis(n, ust, alt, y0, y1, egik=0.35):
    """Yukaridan asagi (biraz capraz) renk gecisi."""
    g = Image.new("L", (64, 64))
    g.putdata([min(255, max(0, round(255 * ((y / 63 + (x / 63 - 0.5) * egik) * n - y0) / (y1 - y0))))
               for y in range(64) for x in range(64)])
    g = g.resize((n, n), Image.BICUBIC)
    return Image.composite(Image.new("RGB", (n, n), alt), Image.new("RGB", (n, n), ust), g)


def katmanlar(boy: int) -> tuple[Image.Image, Image.Image]:
    """(kutu RGBA, logonun ortusu L); buyuk cizilip kucultulur."""
    kat = max(4, 1024 // boy)
    n = boy * kat
    o = n / 256
    kutu = Image.new("RGBA", (n, n), (0, 0, 0, 0))

    def dikdortgen(a, b, c, d, q):
        m = Image.new("L", (n, n), 0)
        ImageDraw.Draw(m).rounded_rectangle([a * o, b * o, c * o, d * o], q * o, fill=255)
        return m

    # Kucuk boyda kenar cizgisi en az ~1 piksel olur ve kutu tuvali doldurur.
    e = max(2.2, 256 / boy * 0.95) if boy < 64 else 2.2
    x0, x1, y0, y1 = (16, 240, 4, 244) if boy >= 28 else (10, 246, 2, 242)
    kose = 9 if boy >= 64 else 16
    ayak = (x1 - x0) * 0.095
    kutu.paste(gecis(n, (52, 58, 70), (30, 34, 42), y1 * o, (y1 + 9) * o, 0), (0, 0),
               dikdortgen(x0 + ayak, y1 - 10, x1 - ayak, min(255, y1 + 9), 3))
    kutu.paste(gecis(n, (112, 122, 140), (62, 69, 82), y0 * o, y1 * o), (0, 0), dikdortgen(x0, y0, x1, y1, kose))
    ic = dikdortgen(x0 + e, y0 + e, x1 - e, y1 - e, max(2, kose - e))
    kutu.paste(gecis(n, (34, 39, 49), (19, 22, 29), y0 * o, y1 * o), (0, 0), ic)

    r = (x1 - x0) * KUCUK_ORAN.get(boy, ORAN) / 2 * 1.06
    piksel = 2 * r * boy / 256
    ayrinti = "cok" if piksel >= 84 else "orta" if piksel >= 26 else "az"
    logo = ortu(ayrinti, n, ((x0 + x1) / 2 * o, (y0 + y1) / 2 * o), r * o)
    if boy >= 64:  # isik panele hafifce vurur
        isilti = ImageChops.multiply(logo.filter(ImageFilter.GaussianBlur(r * 0.16 * o)).point(lambda q: int(q * 0.45)), ic)
        logo = ImageChops.screen(logo, isilti)
    kucuk = (boy, boy)
    return (kutu.convert("RGBa").resize(kucuk, Image.LANCZOS).convert("RGBA"), logo.resize(kucuk, Image.LANCZOS))


def boya(kutu: Image.Image, logo: Image.Image, renk: str) -> Image.Image:
    """`simge.rs`deki `boya` ile ayni islem: logo kutunun dolu yerinde durur, saydamlik degismez."""
    duz = Image.new("RGB", kutu.size, renk)
    sonuc = Image.composite(duz, kutu.convert("RGB"), logo)
    sonuc.putalpha(kutu.getchannel("A"))
    return sonuc


# ---------------------------------------------------------------- SVG

def yol(noktalar) -> str:
    """Kapali yumusak yol: noktalarin orta yerlerinden gecen ikinci derece egriler."""
    def s(v):
        return f"{v:.2f}".rstrip("0").rstrip(".").replace("-0.", "-.").removeprefix("0") or "0"

    n = len(noktalar)
    orta = [((noktalar[i][0] + noktalar[(i + 1) % n][0]) / 2, (noktalar[i][1] + noktalar[(i + 1) % n][1]) / 2) for i in range(n)]
    parca = [f"M{s(orta[-1][0])} {s(orta[-1][1])}"]
    parca += [f"Q{s(x)} {s(y)} {s(mx)} {s(my)}" for (x, y), (mx, my) in zip(noktalar, orta)]
    return "".join(parca) + "Z"


def logo_svg(ayrinti: str, mx: float, my: float, genislik: float, renk: str, onek: str) -> str:
    """Sarmal: bir kol cizilir, digerleri dondurulmus kopyasidir."""
    dis, ox, oy = olcu(ayrinti)
    o = genislik / 2 * 1.06 / dis
    sekiller = [(t, yol([(x * o, y * o) for x, y in ps]), a) for t, ps, a in kol(ayrinti, 14)]
    oyuk = next(d for t, d, _ in sekiller if t == "oyuk")
    dolu = "".join(f'<path d="{d}"' + (f' opacity="{a:g}"' if a < 1 else "") + "/>" for t, d, a in sekiller if t == "dolu")
    uc = lambda kimlik, ek="": "".join(f'<use href="#{kimlik}"{ek}' + (f' transform="rotate({a})"' if a else "") + "/>" for a in (0, 120, 240))
    k = genislik
    return (f'<defs><path id="{onek}oyuk" d="{oyuk}"/><g id="{onek}kol">{dolu}</g>'
            f'<mask id="{onek}ortu" maskUnits="userSpaceOnUse" x="{-k:g}" y="{-k:g}" width="{2 * k:g}" height="{2 * k:g}">'
            f'<g stroke="#fff" stroke-width="{CIZGI[ayrinti] * o:.2f}" stroke-linejoin="round">{uc(onek + "oyuk")}</g>{uc(onek + "oyuk")}</mask></defs>'
            f'<g fill="{renk}" transform="translate({mx - ox * o:.2f} {my - oy * o:.2f})">'
            f'<rect x="{-k:g}" y="{-k:g}" width="{2 * k:g}" height="{2 * k:g}" mask="url(#{onek}ortu)"/>{uc(onek + "kol")}</g>')


def simge_svg() -> str:
    return ('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256" width="256" height="256">\n'
            '<rect x="37.3" y="234" width="181.4" height="19" rx="3" fill="#2a303a"/>\n'
            '<rect x="17.1" y="5.1" width="221.8" height="237.8" rx="8" fill="#1a1e27" stroke="#5a6374" stroke-width="2.2"/>\n'
            + logo_svg("cok", 128, 124, 224 * ORAN, RENK, "") + "\n</svg>\n")


def sayfayi_guncelle() -> None:
    metin = SAYFA.read_bytes().decode("utf-8")
    satir = '     <g class="nefes" id="logo" opacity=".6">' + logo_svg("sayfa", 60, 73, 104 * ORAN, "var(--vurgu)", "logo-") + "</g>"
    yeni, n = re.subn(r'[ \t]*<g class="nefes" id="logo"[^\r\n]*', lambda _: satir, metin)
    if n != 1:
        raise SystemExit("ui/index.html icinde logo satiri bulunamadi")
    SAYFA.write_bytes(yeni.encode("utf-8"))


def main() -> None:
    HEDEF.mkdir(parents=True, exist_ok=True)
    (HEDEF / "simge.svg").write_text(simge_svg(), encoding="utf-8", newline="\n")
    resim = {}
    for b in BOYLAR:
        kutu, logo = katmanlar(b)
        resim[b] = boya(kutu, logo, RENK)
        ikili = Image.new("RGBA", (2 * b, b), (0, 0, 0, 255))
        ikili.paste(kutu, (0, 0))
        ikili.paste(Image.merge("RGBA", (logo, logo, logo, Image.new("L", logo.size, 255))), (b, 0))
        ikili.save(HEDEF / f"tema_{b}.png", optimize=True)
    resim[32].save(HEDEF / "32x32.png")
    resim[128].save(HEDEF / "128x128.png")
    resim[256].save(HEDEF / "128x128@2x.png")
    resim[256].save(HEDEF / "icon.ico", sizes=[(b, b) for b in BOYLAR], append_images=[resim[b] for b in BOYLAR[:-1]])
    sayfayi_guncelle()
    print("simgeler yazildi:", HEDEF)


if __name__ == "__main__":
    main()
