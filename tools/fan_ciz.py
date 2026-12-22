"""Ana penceredeki fan cizimini (SVG) uretir ve ui/index.html icindeki .fankutu'ya yazar.

Kanat formu, 9 kanatli gercek bir 120 mm kasa faninin olculerinden: her yaricapta
iki kanat arasindaki boslugun baslangic ve bitis acisi. Marka/logo yok.
On yuzden gorunus (kollar arkada): pervane saat yonunun tersine doner, iz bu yuzden
saat yonunde (+) geride kalir. Donme yonu ui/uygulama.js, pervaneCiz icinde.
Kullanim: py araclar\\fan_ciz.py
"""
import math
import pathlib
import re

N, ADIM, DIS = 9, 40, 9.75
KAT = 24  # kanat yuzeyindeki golge basamagi
# (yaricap, bosluk baslangici, bosluk bitisi) derece
OLCU = [(3.7, 25, 27.6), (4.4, 24.4, 28.2), (5.1, 24.3, 29.6), (5.8, 23.4, 30.4), (6.5, 21.4, 29.9),
        (7.2, 18.6, 27.6), (7.9, 15.2, 24.3), (8.6, 10.4, 19.4), (9.3, 3.8, 13), (DIS, -.6, 8.6)]


def nokta(r, a):
    return r * math.cos(math.radians(a)), r * math.sin(math.radians(a))


def y(p):
    return " ".join(f"{v:.2f}".rstrip("0").rstrip(".") for v in p)


def egri(p):
    """Noktalardan gecen Catmull-Rom egrisi (kubik Bezier olarak)."""
    s = ""
    for i in range(len(p) - 1):
        a, b, c = p[max(0, i - 1)], p[i], p[i + 1]
        d = p[min(len(p) - 1, i + 2)]
        k1 = b[0] + (c[0] - a[0]) / 6, b[1] + (c[1] - a[1]) / 6
        k2 = c[0] - (d[0] - b[0]) / 6, c[1] - (d[1] - b[1]) / 6
        s += f"C{y(k1)} {y(k2)} {y(c)}"
    return s


def cizgi(oran, r0, r1):
    p = [nokta(r, b + (a + ADIM - b) * oran) for r, a, b in OLCU if r0 <= r <= r1]
    return f"M{y(p[0])}{egri(p)}"


def dilim(oran):
    """Kanadin, verilen orandan arka kenara kadar olan parcasi (0 = tamami)."""
    bas = [nokta(r, b + (a + ADIM - b) * oran) for r, a, b in OLCU]
    son = [nokta(r, a + ADIM) for r, a, _ in OLCU][::-1]
    return f"M{y(bas[0])}{egri(bas)}A{DIS} {DIS} 0 0 1 {y(son[0])}{egri(son)}Z"


def uret():
    # Isik sol ustten ve onden. On (icbukey) kenar parlak; kanat arka kenara dogru geriye
    # yattigi icin kararir: ust uste binen saydam dilimler gecisi yumusak yapar.
    golge = "".join(f'<path d="{dilim(k / KAT)}"/>' for k in range(4, KAT))
    kenar = cizgi(0, OLCU[0][0], DIS)
    arka = cizgi(1, OLCU[0][0], DIS)
    yiv = cizgi(.62, 6.8, 9) + cizgi(.8, 7.4, 9.4)
    gobek = lambda k: "".join(f"M{y(nokta(1.3, a + k + 30))}Q{y(nokta(2.3, a + k + 20))} {y(nokta(3.3, a + k))}" for a in range(0, 360, 40))
    cevir = lambda kimlik: "".join(f'<use href="#{kimlik}" transform="rotate({i * ADIM})"/>' for i in range(N))
    ton = lambda yuzde: f"color-mix(in srgb,var(--soluk) {yuzde}%,var(--yuzey))"
    koyu = lambda yuzde: f"color-mix(in srgb,color-mix(in srgb,var(--soluk) 55%,var(--yuzey)) {yuzde}%,#000)"
    acik = lambda yuzde: f"color-mix(in srgb,var(--soluk) {yuzde}%,#fff)"
    durak = lambda *d: "".join(f'<stop offset="{o}" stop-color="{r}"' + (f' stop-opacity="{s}"' if s != 1 else "") + "/>" for o, r, s in d)
    delik = ((-1, -1), (1, -1), (1, 1), (-1, 1))
    vida = "".join(f'<circle cx="{a * 9.7}" cy="{b * 9.7}" r=".8"/>' for a, b in delik)
    vida_isik = "".join(f'<path d="M{a * 9.7 + .82} {b * 9.7 - .3:.2f}A.87 .87 0 0 1 {a * 9.7 - .3:.2f} {b * 9.7 + .82:.2f}"/>' for a, b in delik)
    kose = "".join(f'<path d="M-11.5-5.9V-9.6A1.9 1.9 0 0 1-9.6-11.5H-5.9L-6.7-9.9Q-8.6-8.6-9.9-6.7Z" transform="rotate({a})"/>' for a in range(0, 360, 90))
    kol = "".join(f'<path d="M3 0H10" transform="rotate({a})"/>' for a in range(57, 360, 90))
    iz = "".join(f'<use href="#fan-kanatlar" transform="rotate({g})" opacity="{.2 * (1 - g / 21):.3f}"/>' for g in range(2, 19, 2))
    return f'''    <svg viewBox="-12 -12 24 24">
     <defs>
      <linearGradient id="fan-govde" x1="0" y1="0" x2="1" y2="1">{durak((0, ton(46), 1), (.35, ton(26), 1), (1, ton(12), 1))}</linearGradient>
      <linearGradient id="fan-duvar" x1=".15" y1=".1" x2=".85" y2=".9">{durak((0, koyu(22), 1), (.5, koyu(60), 1), (1, koyu(100), 1))}</linearGradient>
      <radialGradient id="fan-dip">{durak((.3, koyu(18), 1), (.8, koyu(36), 1), (1, koyu(16), 1))}</radialGradient>
     </defs>
     <rect x="-11.5" y="-11.5" width="23" height="23" rx="1.9" fill="url(#fan-govde)"/>
     <g fill="#fff" fill-opacity=".07" stroke="#000" stroke-opacity=".35" stroke-width=".12">{kose}</g>
     <rect x="-11.4" y="-11.4" width="22.8" height="22.8" rx="1.8" fill="none" stroke="url(#fan-parlak)" stroke-width=".2"/>
     <g fill="{koyu(10)}">{vida}</g><g fill="none" stroke="#fff" stroke-opacity=".4" stroke-width=".14" stroke-linecap="round">{vida_isik}</g>
     <circle r="10.75" fill="#000" fill-opacity=".45"/><circle r="10.6" fill="url(#fan-duvar)"/><circle r="9.95" fill="url(#fan-dip)"/>
     <g stroke="{koyu(34)}" stroke-width="1.1">{kol}</g>
    </svg>
    <svg id="pervane" viewBox="-12 -12 24 24">
     <defs>
      <radialGradient id="fan-boy" gradientUnits="userSpaceOnUse" cx="0" cy="0" r="9.8">{durak((.38, "#000", .62), (.52, "#000", .12), (.66, "#000", 0), (.84, "#000", .04), (1, "#000", .36))}</radialGradient>
      <path id="fan-kanat" d="{dilim(0)}"/><g id="fan-golge">{golge}</g><path id="fan-kenar" d="{kenar}"/><path id="fan-arka" d="{arka}"/><path id="fan-yiv" d="{yiv}"/>
      <g id="fan-kanatlar">{cevir("fan-kanat")}</g>
     </defs>
     <use href="#fan-kanatlar" fill="#000" opacity=".4" transform="rotate(5)"/><use href="#fan-kanatlar" fill="#000" opacity=".3" transform="rotate(2.5)"/>
     <g id="pervaneiz" fill="{ton(62)}" opacity="0">{iz}</g>
     <use href="#fan-kanatlar" fill="{acik(82)}"/>
     <g fill="#000" fill-opacity=".042">{cevir("fan-golge")}</g>
     <use href="#fan-kanatlar" fill="url(#fan-boy)"/>
     <g fill="none" stroke="#000" stroke-width=".16" opacity=".5">{cevir("fan-arka")}</g>
     <g fill="none" stroke="#fff" stroke-width=".15" stroke-linecap="round" opacity=".6">{cevir("fan-kenar")}</g>
     <g id="pervaneyiv" fill="none" stroke="#fff" stroke-width=".1" stroke-linecap="round" opacity=".45">{cevir("fan-yiv")}</g>
     <circle r="4" fill="{koyu(22)}"/><circle r="3.75" fill="{ton(64)}"/>
     <g fill="none" stroke-width=".16" stroke-linecap="round"><path d="{gobek(0)}" stroke="#000" stroke-opacity=".38"/><path d="{gobek(5)}" stroke="#fff" stroke-opacity=".3"/></g>
    </svg>
    <svg viewBox="-12 -12 24 24">
     <defs>
      <linearGradient id="fan-isik" x1=".15" y1=".05" x2=".85" y2=".95">{durak((0, "#fff", .22), (.42, "#fff", 0), (.6, "#000", 0), (1, "#000", .34))}</linearGradient>
      <radialGradient id="fan-kubbe" cx=".34" cy=".28" r=".8">{durak((0, "#fff", .5), (.4, "#fff", .06), (.62, "#000", .08), (1, "#000", .6))}</radialGradient>
      <linearGradient id="fan-parlak" x1="0" y1="0" x2="1" y2="1">{durak((0, "#fff", .55), (.45, "#fff", .05), (.6, "#000", .05), (1, "#000", .5))}</linearGradient>
      <radialGradient id="fan-ic">{durak((.86, "#000", 0), (1, "#000", .5))}</radialGradient>
     </defs>
     <circle r="9.8" fill="url(#fan-isik)"/><circle cx=".35" cy=".45" r="10.3" fill="url(#fan-ic)"/>
     <circle r="3.75" fill="url(#fan-kubbe)"/><circle r="3.7" fill="none" stroke="url(#fan-parlak)" stroke-width=".22"/>
     <circle r=".34" fill="#000" fill-opacity=".45"/>
    </svg>
'''


if __name__ == "__main__":
    yol = pathlib.Path(__file__).resolve().parent.parent / "ui" / "index.html"
    metin = yol.read_bytes().decode("utf-8")
    satir = "\r\n" if "\r\n" in metin else "\n"
    yeni, n = re.subn(r'(<div class="fankutu"[^>]*>\r?\n).*?([ \t]*</div>)',
                      lambda m: m[1] + uret().replace("\n", satir) + m[2], metin, count=1, flags=re.S)
    if n != 1:
        raise SystemExit("index.html icinde .fankutu bulunamadi")
    yol.write_bytes(yeni.encode("utf-8"))
    print("yazildi:", yol)
