# -*- coding: utf-8 -*-
# Core X V2 Fan - kurulum
# Bu dosya hem Windows komut dosyasi (.bat) hem de Python betigidir: ilk satir Python'u
# "-x" ile (ilk satiri atlayarak) bu dosyanin kendisi uzerinde calistirir.
# Uygulamanin kaynak kodu asagida sikistirilmis olarak gomuludur (KAYNAK).

import base64
import json
import os
import shutil
import subprocess
import sys
import tempfile
import time
import urllib.parse
import urllib.request
import zlib

UYGULAMA = "CoreXV2Fan"
GORUNEN_AD = "Core X V2 Fan"
VERSIYON = "__VERSIYON__"
PAKETLER = ["pyinstaller>=6.11", "hidapi", "pystray", "pillow"]
KURULUM_DIZIN = os.path.join(os.environ.get("LOCALAPPDATA", ""), "Programs", UYGULAMA)
EXE = os.path.join(KURULUM_DIZIN, UYGULAMA + ".exe")
AYAR_DIZIN = os.path.join(os.environ.get("APPDATA", ""), UYGULAMA)
OTURUM_DOSYA = os.path.join(AYAR_DIZIN, "oturum.json")
KALDIR_ANAHTAR = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\CoreXV2Fan"
PENCERESIZ = 0x08000000  # CREATE_NO_WINDOW

KAYNAK = "__KAYNAK__"


def baslik(metin):
    print()
    print("=" * 60)
    print("  " + metin)
    print("=" * 60)


def adim(n, toplam, metin):
    print(f"\n[{n}/{toplam}] {metin}")


def calistir(komut, **kw):
    sonuc = subprocess.run(komut, capture_output=True, text=True, encoding="utf-8", errors="replace", **kw)
    if sonuc.returncode != 0:
        print(sonuc.stdout[-3000:])
        print(sonuc.stderr[-3000:])
        raise RuntimeError(f"Komut basarisiz oldu: {' '.join(map(str, komut[:3]))} ...")
    return sonuc


def kaynak_kodu():
    return zlib.decompress(base64.b85decode(KAYNAK)).decode("utf-8")


# ------------------------------------------------------------------ calisan kopyayi durdur

def surec_adi(pid):
    s = subprocess.run(["tasklist", "/FI", f"PID eq {pid}", "/FO", "CSV", "/NH"], capture_output=True, text=True,
                       errors="replace")
    satir = s.stdout.strip().splitlines()
    return satir[0].split('","')[0].strip('"').lower() if satir and satir[0].startswith('"') else ""


def calisani_durdur():
    pid = None
    try:
        with open(OTURUM_DOSYA, encoding="utf-8") as f:
            oturum = json.load(f)
        pid = int(oturum.get("pid", 0))
        u = urllib.parse.urlparse(oturum["url"])
        token = urllib.parse.parse_qs(u.query)["t"][0]
        istek = urllib.request.Request(f"{u.scheme}://{u.netloc}/api/cikis", data=b"{}", method="POST",
                                       headers={"X-Token": token, "Content-Type": "application/json"})
        urllib.request.urlopen(istek, timeout=3).read()
        print("    Calisan uygulama kapatiliyor (fan guvenli hiza aliniyor)...")
        for _ in range(24):
            time.sleep(0.5)
            if not surec_adi(pid):
                break
    except Exception:
        pass
    # eski surumler (python ile calisan) ya da yanit vermeyen kopya
    if pid and surec_adi(pid) in ("python.exe", "pythonw.exe", "py.exe", "pyw.exe", "corexv2fan.exe"):
        subprocess.run(["taskkill", "/PID", str(pid), "/F"], capture_output=True)
        time.sleep(1)
    subprocess.run(["taskkill", "/IM", UYGULAMA + ".exe", "/F"], capture_output=True)
    time.sleep(0.5)


# ------------------------------------------------------------------ kisayol ve kayit

def kisayol_olustur(hedef_yol_ifadesi, exe, aciklama):
    exe = exe.replace("'", "''")
    ps = (
        f"$yol = {hedef_yol_ifadesi}; "
        "$k = (New-Object -ComObject WScript.Shell).CreateShortcut($yol); "
        f"$k.TargetPath = '{exe}'; $k.WorkingDirectory = '{os.path.dirname(exe)}'; "
        f"$k.IconLocation = '{exe},0'; $k.Description = '{aciklama}'; $k.Save()"
    )
    calistir(["powershell", "-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", ps], creationflags=PENCERESIZ)


def kayit_ekle(boyut_kb):
    import winreg

    with winreg.CreateKey(winreg.HKEY_CURRENT_USER, KALDIR_ANAHTAR) as k:
        for ad, deger in (
            ("DisplayName", GORUNEN_AD),
            ("DisplayVersion", VERSIYON),
            ("Publisher", "Kendi yapimin"),
            ("DisplayIcon", f'"{EXE}",0'),
            ("InstallLocation", KURULUM_DIZIN),
            ("UninstallString", f'"{EXE}" --kaldir'),
        ):
            winreg.SetValueEx(k, ad, 0, winreg.REG_SZ, deger)
        winreg.SetValueEx(k, "EstimatedSize", 0, winreg.REG_DWORD, int(boyut_kb))
        winreg.SetValueEx(k, "NoModify", 0, winreg.REG_DWORD, 1)
        winreg.SetValueEx(k, "NoRepair", 0, winreg.REG_DWORD, 1)


# ------------------------------------------------------------------ simge

SIMGE_BETIGI = r"""
import sys
from PIL import Image, ImageDraw
boyut = 256
img = Image.new("RGBA", (boyut, boyut), (0, 0, 0, 0))
d = ImageDraw.Draw(img)
d.rounded_rectangle((8, 8, 248, 248), radius=56, fill=(14, 16, 17, 255))
yesil = (126, 227, 90, 255)
d.ellipse((40, 40, 216, 216), outline=yesil, width=18)
for a in range(3):
    d.pieslice((72, 72, 184, 184), start=a * 120 - 20, end=a * 120 + 40, fill=yesil)
d.ellipse((110, 110, 146, 146), fill=(14, 16, 17, 255))
img.save(sys.argv[1], sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)])
"""


# ------------------------------------------------------------------ kurulum

def kur():
    baslik(f"{GORUNEN_AD} {VERSIYON} - kurulum")
    print("Bu islem uygulamayi CoreXV2Fan.exe olarak derleyip bilgisayarina kurar.")
    print("Internet baglantisi gerekir, ilk seferde 2-5 dakika surebilir.")
    print(f"Kurulum yeri: {KURULUM_DIZIN}")
    toplam = 6

    adim(1, toplam, "Calisan uygulama varsa kapatiliyor")
    calisani_durdur()

    gecici = tempfile.mkdtemp(prefix="corexv2fan_")
    try:
        adim(2, toplam, "Derleme ortami hazirlaniyor (sanal ortam)")
        venv = os.path.join(gecici, "venv")
        calistir([sys.executable, "-m", "venv", venv])
        vpy = os.path.join(venv, "Scripts", "python.exe")
        calistir([vpy, "-m", "pip", "install", "--upgrade", "--disable-pip-version-check", "pip"])

        adim(3, toplam, "Gerekli paketler indiriliyor: " + ", ".join(p.split(">")[0] for p in PAKETLER))
        calistir([vpy, "-m", "pip", "install", "--disable-pip-version-check", *PAKETLER])

        adim(4, toplam, "Uygulama derleniyor (CoreXV2Fan.exe)")
        kaynak = os.path.join(gecici, "CoreXV2Fan.py")
        with open(kaynak, "w", encoding="utf-8") as f:
            f.write(kaynak_kodu())
        simge = os.path.join(gecici, "simge.ico")
        betik = os.path.join(gecici, "simge_yap.py")
        with open(betik, "w", encoding="utf-8") as f:
            f.write(SIMGE_BETIGI)
        calistir([vpy, betik, simge])
        calistir([vpy, "-m", "PyInstaller", "--noconfirm", "--clean", "--onefile", "--windowed",
                  "--name", UYGULAMA, "--icon", simge, "--hidden-import", "pystray._win32",
                  "--distpath", os.path.join(gecici, "dist"), "--workpath", os.path.join(gecici, "work"),
                  "--specpath", gecici, kaynak], cwd=gecici)
        derlenen = os.path.join(gecici, "dist", UYGULAMA + ".exe")
        if not os.path.exists(derlenen):
            raise RuntimeError("Derleme tamamlandi ama exe bulunamadi")

        adim(5, toplam, "Kuruluyor")
        os.makedirs(KURULUM_DIZIN, exist_ok=True)
        for deneme in range(10):
            try:
                shutil.copy2(derlenen, EXE)
                break
            except PermissionError:
                time.sleep(1)
        else:
            raise RuntimeError("Eski CoreXV2Fan.exe kullanimda, uzerine yazilamadi. Bilgisayari yeniden baslatip tekrar dene.")
        kisayol_olustur("[Environment]::GetFolderPath('Desktop') + '\\Core X V2 Fan.lnk'", EXE, GORUNEN_AD)
        kisayol_olustur("[Environment]::GetFolderPath('Programs') + '\\Core X V2 Fan.lnk'", EXE, GORUNEN_AD)
        kayit_ekle(os.path.getsize(EXE) // 1024)
        print("    Masaustu ve Baslat menusu kisayollari eklendi.")
        print("    'Yuklu uygulamalar' listesine eklendi (oradan kaldirilabilir).")
    finally:
        shutil.rmtree(gecici, ignore_errors=True)

    adim(6, toplam, "Uygulama baslatiliyor")
    subprocess.Popen([EXE], cwd=KURULUM_DIZIN, creationflags=0x00000008)  # DETACHED_PROCESS

    baslik("Kurulum tamamlandi")
    print("Core X V2 Fan saatin yanindaki tepside calisiyor; penceresi birazdan acilir.")
    print()
    print("Hatirlatmalar:")
    print(" - Razer Synapse kapali olmali (acilista baslamasini da kapat), yoksa fan ayarini ezer.")
    print(" - GPU sicakligi icin LibreHardwareMonitor yonetici olarak acik ve")
    print("   Options > Remote Web Server > Run secili olmali.")
    print(" - Windows acilisinda baslamasi icin pencerede kutuyu isaretle.")
    print(" - Bu kurulum dosyasina artik gerek yok; guncellemek icin yenisini calistirman yeterli.")


def kaldir():
    if os.path.exists(EXE):
        subprocess.Popen([EXE, "--kaldir"], cwd=os.path.dirname(EXE))
        print("Kaldirma penceresi acildi.")
    else:
        print("Uygulama kurulu gorunmuyor.")


def main():
    if os.name != "nt":
        print("Bu kurulum sadece Windows icindir.")
        return
    if sys.version_info < (3, 10):
        print(f"Python {sys.version.split()[0]} cok eski. python.org'dan guncel Python kur.")
        return
    if "--kaldir" in sys.argv:
        return kaldir()
    if os.path.exists(EXE):
        baslik(f"{GORUNEN_AD} zaten kurulu")
        print("1) Guncelle / yeniden kur")
        print("2) Kaldir")
        print("3) Cik")
        secim = input("\nSecimin (1/2/3): ").strip()
        if secim == "2":
            return kaldir()
        if secim != "1":
            return
    else:
        input("\nKurulumu baslatmak icin Enter'a bas (vazgecmek icin pencereyi kapat)...")
    kur()


if __name__ == "__main__":
    try:
        main()
    except KeyboardInterrupt:
        print("\nIptal edildi.")
    except Exception as e:
        print(f"\nHATA: {e}")
        print("Sorun bildirirken bu pencerenin ekran goruntusunu ekleyebilirsin.")
    input("\nKapatmak icin Enter'a bas...")
