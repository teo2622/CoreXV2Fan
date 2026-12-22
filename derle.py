"""
Kaynaklardan dagitim dosyalarini uretir:

    src/arka_uc.py + src/arayuz.html   ->  dist/corex_v2_fan.py          (tek dosya uygulama)
    dist/corex_v2_fan.py + src/kurulum_govde.py  ->  dist/CoreXV2Fan_Kurulum.bat  (tek dosya kurulum)

Kullanim:  py derle.py
"""

import base64
import os
import re
import zlib

KOK = os.path.dirname(os.path.abspath(__file__))


def oku(yol):
    with open(os.path.join(KOK, yol), encoding="utf-8") as f:
        return f.read()


def main():
    arka = oku("src/arka_uc.py")
    html = oku("src/arayuz.html")
    if "'''" in html or "__ARAYUZ_HTML__" not in arka:
        raise SystemExit("arayuz.html ''' iceremez ve arka_uc.py __ARAYUZ_HTML__ yer tutucusunu icermeli")
    uygulama = arka.replace("__ARAYUZ_HTML__", html)
    compile(uygulama, "corex_v2_fan.py", "exec")
    os.makedirs(os.path.join(KOK, "dist"), exist_ok=True)
    with open(os.path.join(KOK, "dist", "corex_v2_fan.py"), "w", encoding="utf-8", newline="\n") as f:
        f.write(uygulama)

    versiyon = re.search(r'^VERSIYON = "([^"]+)"', uygulama, re.M).group(1)
    veri = base64.b85encode(zlib.compress(uygulama.encode("utf-8"), 9)).decode("ascii")
    gomulu = "(\n" + "\n".join(f'    "{veri[i:i + 100]}"' for i in range(0, len(veri), 100)) + "\n)"
    govde = oku("src/kurulum_govde.py").replace('"__KAYNAK__"', gomulu).replace("__VERSIYON__", versiyon)
    compile(govde, "kurulum", "exec")
    ilk = ('@echo off & chcp 65001 >nul & where py >nul 2>nul && (py -3 -x "%~f0" %*) || '
           "(echo Python bulunamadi. https://www.python.org/downloads/ adresinden Python'u kurup tekrar dene. & pause) & exit /b")
    # .bat dosyasi CRLF olmali; ilk satir sadece ASCII
    with open(os.path.join(KOK, "dist", "CoreXV2Fan_Kurulum.bat"), "w", encoding="utf-8", newline="\r\n") as f:
        f.write(ilk + "\n" + govde)
    print(f"Tamam: surum {versiyon} -> dist/corex_v2_fan.py, dist/CoreXV2Fan_Kurulum.bat")


if __name__ == "__main__":
    main()
