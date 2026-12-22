"""
Razer Core X V2 - cihaz bulucu (SADECE OKUMA)

Bu betik cihaza hicbir komut gondermez; yalnizca Windows'un gordugu
Razer (VID 0x1532) cihazlarini listeler ve sonucu bir dosyaya yazar.

Kurulum (bir kez):
    pip install hidapi

Calistirma:
    python corex_bul.py

Cikti hem ekrana basilir hem de ayni klasore "corex_rapor.txt" olarak kaydedilir.
"""

import datetime
import platform
import subprocess
import sys

RAZER_VID = 0x1532
RAPOR = "corex_rapor.txt"

satirlar = []


def yaz(metin=""):
    print(metin)
    satirlar.append(metin)


def hid_cihazlari():
    yaz("=" * 60)
    yaz("1) HID cihazlari (VID 0x1532)")
    yaz("=" * 60)
    try:
        import hid
    except ImportError:
        yaz("! 'hid' modulu yok. Once su komutu calistir:  pip install hidapi")
        return

    try:
        cihazlar = hid.enumerate(RAZER_VID, 0)
    except Exception as e:
        yaz(f"! HID listelenemedi: {e}")
        return

    if not cihazlar:
        yaz("Hic Razer HID cihazi bulunamadi.")
        return

    for i, c in enumerate(cihazlar, 1):
        yaz(f"--- #{i} ---")
        yaz(f"  Urun adi      : {c.get('product_string')}")
        yaz(f"  Uretici       : {c.get('manufacturer_string')}")
        yaz(f"  PID           : 0x{c.get('product_id', 0):04x}")
        yaz(f"  Arayuz no     : {c.get('interface_number')}")
        yaz(f"  Usage page    : 0x{c.get('usage_page', 0):04x}")
        yaz(f"  Usage         : 0x{c.get('usage', 0):04x}")
        yaz(f"  Surum         : 0x{c.get('release_number', 0):04x}")
        yol = c.get("path")
        if isinstance(yol, bytes):
            yol = yol.decode(errors="replace")
        yaz(f"  Yol           : {yol}")
    yaz()


def pnp_cihazlari():
    yaz("=" * 60)
    yaz("2) Windows'un gordugu tum Razer aygitlari (HID olmayanlar dahil)")
    yaz("=" * 60)
    if platform.system() != "Windows":
        yaz("Bu bolum yalnizca Windows'ta calisir, atlandi.")
        return

    komut = (
        "Get-PnpDevice -PresentOnly | "
        "Where-Object { $_.InstanceId -match 'VID_1532' } | "
        "Select-Object Status, Class, FriendlyName, InstanceId | "
        "Format-List"
    )
    try:
        sonuc = subprocess.run(
            ["powershell", "-NoProfile", "-Command", komut],
            capture_output=True,
            text=True,
            timeout=30,
        )
        cikti = sonuc.stdout.strip()
        yaz(cikti if cikti else "PnP listesinde Razer aygiti bulunamadi.")
        if sonuc.stderr.strip():
            yaz(f"(PowerShell uyarisi: {sonuc.stderr.strip()})")
    except Exception as e:
        yaz(f"! PowerShell calistirilamadi: {e}")
    yaz()


def main():
    yaz(f"Razer Core X V2 cihaz raporu - {datetime.datetime.now():%Y-%m-%d %H:%M}")
    yaz(f"Python {sys.version.split()[0]} / {platform.platform()}")
    yaz()
    hid_cihazlari()
    pnp_cihazlari()

    with open(RAPOR, "w", encoding="utf-8") as f:
        f.write("\n".join(satirlar))
    print(f"\nRapor kaydedildi: {RAPOR}")


if __name__ == "__main__":
    main()
