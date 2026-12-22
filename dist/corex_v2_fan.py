"""
Core X V2 Fan - Razer Core X V2 icin fan kontrol uygulamasi

Kasa sicakligi : Core X V2'nin kendisinden (arayuz 1, "05 47 <C>" paketi)
GPU sicakligi  : LibreHardwareMonitor web sunucusundan (http://localhost:8085/data.json)
Fan            : Core X V2 arayuz 0, sinif 0x0D komut 0x01 (hedef RPM)

Kurulum (bir kez):
    py -m pip install hidapi pystray pillow

Calistirma:
    CoreXV2Fan.exe                -> tepsi simgesi + pencere
    CoreXV2Fan.exe --tepsi        -> sadece tepsi (Windows acilisinda boyle baslar)
    CoreXV2Fan.exe --kaldir       -> uygulamayi kaldirir
    py corex_v2_fan.py --konsol   -> (kaynak koddan) durumu ekrana yazar, test icin

Pencere, Microsoft Edge'in uygulama modunda acilir (Windows 11'de hazir gelir).
Ayarlar: %APPDATA%\\CoreXV2Fan\\ayarlar.json

ONEMLI: Razer Synapse kapali olmali, yoksa fan ayarini ezer.
"""

import argparse
import copy
import json
import logging
import logging.handlers
import os
import re
import secrets
import subprocess
import sys
import threading
import time
import urllib.request
import webbrowser
from collections import deque
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qs, urlparse

VERSIYON = "1.1"
VID = 0x1532
PID = 0x0F51  # Razer Core X V2

UYGULAMA = "CoreXV2Fan"
AYAR_DIZIN = os.path.join(os.environ.get("APPDATA", os.path.expanduser("~")), UYGULAMA)
AYAR_DOSYA = os.path.join(AYAR_DIZIN, "ayarlar.json")
LOG_DOSYA = os.path.join(AYAR_DIZIN, "gunluk.txt")
OTURUM_DOSYA = os.path.join(AYAR_DIZIN, "oturum.json")
EDGE_PROFIL = os.path.join(AYAR_DIZIN, "pencere")
KURULUM_DIZIN = os.path.join(os.environ.get("LOCALAPPDATA", os.path.expanduser("~")), "Programs", UYGULAMA)
KALDIR_ANAHTAR = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\CoreXV2Fan"
DONMUS = getattr(sys, "frozen", False)

YERLESIK = {
    "Sessiz": {
        "kasa_egrisi": [[42, 500], [45, 700], [48, 1000], [51, 1400], [53, 1800]],
        "gpu_egrisi": [[60, 450], [70, 650], [78, 1000], [85, 1400], [92, 1800]],
    },
    "Dengeli": {
        "kasa_egrisi": [[40, 600], [43, 800], [46, 1100], [49, 1450], [52, 1800]],
        "gpu_egrisi": [[55, 550], [65, 750], [72, 1100], [80, 1500], [88, 1800]],
    },
    "Performans": {
        "kasa_egrisi": [[38, 800], [41, 1000], [44, 1300], [47, 1600], [50, 1800]],
        "gpu_egrisi": [[50, 700], [60, 1000], [68, 1300], [75, 1600], [82, 1800]],
    },
}

VARSAYILAN = {
    "kaynak": "max",
    "aktif_profil": "Dengeli",
    "profiller": copy.deepcopy(YERLESIK),
    "gpu_sensor_adi": "Hot Spot",
    "lhm_adresi": "http://localhost:8085/data.json",
    "min_rpm": 400,
    "max_rpm": 1800,
    "yavaslama_gecikmesi_sn": 20,
    "guncelleme_sn": 2,
    "yedek_rpm": 1000,
    "cikis_rpm": 1000,
    "uyarilar": {"acik": True, "kasa_esik": 50, "gpu_esik": 95, "fan_durdu": True, "baglanti": True},
}

KAYNAK_ADLARI = {"gpu": "GPU", "kasa": "Kasa", "max": "İkisinden yüksek olan"}
UYARI_ARALIGI_SN = 300

log = logging.getLogger(UYGULAMA)


# --------------------------------------------------------------------------- ayarlar

def egri_dogrula(egri):
    if not isinstance(egri, list) or not 2 <= len(egri) <= 10:
        raise ValueError("Bir eğri 2-10 noktadan oluşmalı")
    noktalar = []
    for n in egri:
        if not isinstance(n, (list, tuple)) or len(n) != 2:
            raise ValueError("Eğri noktası [sıcaklık, rpm] olmalı")
        t, r = float(n[0]), int(round(float(n[1])))
        if not 0 <= t <= 110 or not 0 <= r <= 3000:
            raise ValueError("Eğri noktası izin verilen aralığın dışında")
        noktalar.append([round(t, 1), r])
    noktalar.sort()
    for a, b in zip(noktalar, noktalar[1:]):
        if a[0] == b[0]:
            raise ValueError("Aynı sıcaklıkta iki nokta olamaz")
    return noktalar


def profil_dogrula(p):
    if not isinstance(p, dict):
        raise ValueError("Profil geçersiz")
    return {"kasa_egrisi": egri_dogrula(p.get("kasa_egrisi")), "gpu_egrisi": egri_dogrula(p.get("gpu_egrisi"))}


def ad_dogrula(ad):
    ad = str(ad or "").strip()
    if not 1 <= len(ad) <= 32 or any(ord(c) < 32 for c in ad):
        raise ValueError("Profil adı 1-32 karakter olmalı")
    return ad


def dogrula(a):
    if a["kaynak"] not in KAYNAK_ADLARI:
        a["kaynak"] = "max"
    a["min_rpm"] = max(0, int(a["min_rpm"]))
    a["max_rpm"] = min(3000, int(a["max_rpm"]))
    if a["min_rpm"] >= a["max_rpm"]:
        raise ValueError("min_rpm, max_rpm'den kucuk olmali")
    profiller = {}
    for ad, p in (a.get("profiller") or {}).items():
        try:
            profiller[ad_dogrula(ad)] = profil_dogrula(p)
        except ValueError as e:
            log.warning("Profil atlandi (%s): %s", ad, e)
    for ad, p in YERLESIK.items():
        profiller.setdefault(ad, copy.deepcopy(p))
    a["profiller"] = profiller
    if a.get("aktif_profil") not in profiller:
        a["aktif_profil"] = "Dengeli"
    u = copy.deepcopy(VARSAYILAN["uyarilar"])
    u.update(a.get("uyarilar") or {})
    u["acik"], u["fan_durdu"], u["baglanti"] = bool(u["acik"]), bool(u["fan_durdu"]), bool(u["baglanti"])
    u["kasa_esik"] = min(80, max(30, int(u["kasa_esik"])))
    u["gpu_esik"] = min(110, max(50, int(u["gpu_esik"])))
    a["uyarilar"] = u
    a["yavaslama_gecikmesi_sn"] = max(0, float(a["yavaslama_gecikmesi_sn"]))
    a["guncelleme_sn"] = min(10.0, max(0.5, float(a["guncelleme_sn"])))
    return a


def ayarlari_yukle():
    os.makedirs(AYAR_DIZIN, exist_ok=True)
    if not os.path.exists(AYAR_DOSYA):
        a = dogrula(copy.deepcopy(VARSAYILAN))
        ayarlari_kaydet(a)
        return a
    with open(AYAR_DOSYA, "r", encoding="utf-8") as f:
        kullanici = json.load(f)
    a = copy.deepcopy(VARSAYILAN)
    # eski surum (tek egri) -> profillere tasi
    if "profiller" not in kullanici and "kasa_egrisi" in kullanici:
        eski = {"kasa_egrisi": kullanici.pop("kasa_egrisi"), "gpu_egrisi": kullanici.pop("gpu_egrisi", None)}
        try:
            eski = profil_dogrula(eski)
            if eski != profil_dogrula(YERLESIK["Dengeli"]):
                a["profiller"]["Önceki ayarım"] = eski
                kullanici["aktif_profil"] = "Önceki ayarım"
        except ValueError:
            pass
    eski_surum = "profiller" not in kullanici
    if eski_surum:
        # ilk surumun varsayilanlari -> yeni varsayilanlar
        if kullanici.get("min_rpm") == 300:
            kullanici["min_rpm"] = VARSAYILAN["min_rpm"]
        if kullanici.get("yavaslama_gecikmesi_sn") == 15:
            kullanici["yavaslama_gecikmesi_sn"] = VARSAYILAN["yavaslama_gecikmesi_sn"]
    kullanici.pop("kasa_egrisi", None)
    kullanici.pop("gpu_egrisi", None)
    kullanici.pop("_aciklama", None)
    if not eski_surum:
        a["profiller"] = {}
    a.update(kullanici)
    a = dogrula(a)
    if eski_surum:
        ayarlari_kaydet(a)
    return a


def ayarlari_kaydet(a):
    os.makedirs(AYAR_DIZIN, exist_ok=True)
    gecici = AYAR_DOSYA + ".tmp"
    with open(gecici, "w", encoding="utf-8") as f:
        json.dump(a, f, indent=2, ensure_ascii=False)
    os.replace(gecici, AYAR_DOSYA)


def egriden(egri, sicaklik):
    if sicaklik <= egri[0][0]:
        return egri[0][1]
    for (t1, r1), (t2, r2) in zip(egri, egri[1:]):
        if sicaklik <= t2:
            return r1 + (r2 - r1) * (sicaklik - t1) / (t2 - t1)
    return egri[-1][1]


# --------------------------------------------------------------------------- Core X V2

class CoreXV2:
    def __init__(self):
        self.ctrl = None  # arayuz 0: komutlar (feature report)
        self.olay = None  # arayuz 1: kasa sicakligi olaylari
        self.tid = 0

    @property
    def bagli(self):
        return self.ctrl is not None

    def baglan(self):
        import hid

        cihazlar = hid.enumerate(VID, PID)
        a0 = [d for d in cihazlar if d.get("interface_number") == 0]
        a1 = [d for d in cihazlar if d.get("interface_number") == 1]
        if not a0:
            raise OSError("Core X V2 bulunamadi")
        ctrl = hid.device()
        ctrl.open_path(a0[0]["path"])
        olay = None
        if a1:
            olay = hid.device()
            olay.open_path(a1[0]["path"])
        self.ctrl, self.olay = ctrl, olay

    def kapat(self):
        for h in (self.ctrl, self.olay):
            try:
                if h:
                    h.close()
            except Exception:
                pass
        self.ctrl = self.olay = None

    def _rapor(self, sinif, komut, argumanlar):
        r = bytearray(90)
        r[1] = self.tid
        self.tid = (self.tid + 1) % 0x1F
        r[5] = 6
        r[6] = sinif
        r[7] = komut
        r[8:8 + len(argumanlar)] = bytes(argumanlar)
        crc = 0
        for b in r[2:88]:
            crc ^= b
        r[88] = crc
        return bytes(r)

    def _komut(self, sinif, komut, argumanlar):
        self.ctrl.send_feature_report(b"\x00" + self._rapor(sinif, komut, argumanlar))
        cevap = b"\x00" * 90
        for _ in range(25):
            time.sleep(0.02)
            cevap = bytes(self.ctrl.get_feature_report(0, 91))
            if len(cevap) == 91:
                cevap = cevap[1:]
            if len(cevap) >= 90 and cevap[0] != 0x01:
                break
        return cevap

    def fan_ayarla(self, rpm):
        c = self._komut(0x0D, 0x01, [0x00, 0x06, rpm >> 8, rpm & 0xFF])
        return c[0] == 0x02

    def fan_oku(self):
        c = self._komut(0x0D, 0x81, [0x00, 0x06])
        if c[0] == 0x02 and c[6] == 0x0D and c[7] == 0x81:
            return (c[10] << 8) | c[11]
        return None

    def olay_bekle(self, sure_sn):
        son = None
        bitis = time.time() + sure_sn
        if self.olay is None:
            time.sleep(sure_sn)
            return None
        while True:
            kalan = bitis - time.time()
            if kalan <= 0:
                return son
            veri = self.olay.read(64, max(1, int(kalan * 1000)))
            if veri and len(veri) >= 3 and veri[0] == 0x05 and veri[1] == 0x47:
                son = veri[2]


# --------------------------------------------------------------------------- GPU (LibreHardwareMonitor)

_SAYI = re.compile(r"-?\d+(?:[.,]\d+)?")


def _sayi(metin):
    m = _SAYI.search(metin)
    return float(m.group().replace(",", ".")) if m else None


def gpu_oku(adres, sensor_adi):
    with urllib.request.urlopen(adres, timeout=1.5) as r:
        kok = json.load(r)

    sicakliklar, gucler = [], []

    def gez(dugum, gpu_icinde):
        metin = str(dugum.get("Text", ""))
        sid = str(dugum.get("SensorId", ""))
        gpu = gpu_icinde or any(k in metin for k in ("Radeon", "GeForce", "Arc ")) or "/gpu" in sid
        deger = str(dugum.get("Value", ""))
        if gpu and not dugum.get("Children"):
            if "°C" in deger and _sayi(deger) is not None:
                sicakliklar.append((metin, _sayi(deger)))
            elif deger.strip().endswith(" W") and _sayi(deger) is not None:
                gucler.append((metin, _sayi(deger)))
        for c in dugum.get("Children", []) or []:
            gez(c, gpu)

    gez(kok, False)
    sonuc = {"sicaklik": None, "sensor": None, "guc": None}
    for hedef in (sensor_adi, "Hot Spot", "Hotspot", "Core"):
        bulunan = [x for x in sicakliklar if hedef.lower() in x[0].lower()]
        if bulunan:
            sonuc["sensor"], sonuc["sicaklik"] = bulunan[0]
            break
    else:
        if sicakliklar:
            sonuc["sensor"], sonuc["sicaklik"] = sicakliklar[0]
    for hedef in ("Package", "Total", "Power", "Core"):
        bulunan = [x for x in gucler if hedef.lower() in x[0].lower()]
        if bulunan:
            sonuc["guc"] = bulunan[0][1]
            break
    return sonuc


# --------------------------------------------------------------------------- kontrol

class Kontrolcu:
    def __init__(self):
        self.kilit = threading.RLock()
        self.ayar = ayarlari_yukle()
        self.ayar_zamani = os.path.getmtime(AYAR_DOSYA)
        self.cihaz = CoreXV2()
        self.dur = threading.Event()
        self.kasa_c = None
        self.gpu_c = None
        self.gpu_guc = None
        self.gpu_sensor = None
        self.hedef = None
        self.uygulanan = None
        self.olculen = None
        self.son_gonderim = 0.0
        self.dusme_basi = None
        self._zorla = False
        self.durum = "Başlatılıyor"
        self.seviye = "uyari"
        self.degisti = None
        self.bildirim = None
        self.cikis_istegi = None
        self.gecmis = deque(maxlen=600)
        self.son_uyari = None
        self._uyari_zaman = {}
        self._fan_durdu_basi = None
        self._baglanti_vardi = False
        self._gpu_hata_log = 0.0

    # ---- ayar yardimcilari
    def _kaydet(self):
        ayarlari_kaydet(self.ayar)
        self.ayar_zamani = os.path.getmtime(AYAR_DOSYA)

    def _ayar_kontrol(self):
        try:
            z = os.path.getmtime(AYAR_DOSYA)
            if z != self.ayar_zamani:
                self.ayar_zamani = z
                with self.kilit:
                    self.ayar = ayarlari_yukle()
                    self._zorla = True
                log.info("Ayarlar dosyadan yeniden yuklendi")
        except Exception as e:
            log.warning("Ayar dosyasi okunamadi, eski ayarlar kullaniliyor: %s", e)

    @property
    def egriler(self):
        return self.ayar["profiller"][self.ayar["aktif_profil"]]

    # ---- arayuzun kullandigi islemler
    def kaynak_degistir(self, kaynak):
        if kaynak not in KAYNAK_ADLARI:
            raise ValueError("Geçersiz kaynak")
        with self.kilit:
            self.ayar["kaynak"] = kaynak
            self._kaydet()
            self._zorla = True
        log.info("Kaynak: %s", kaynak)

    def profil_sec(self, ad):
        with self.kilit:
            if ad not in self.ayar["profiller"]:
                raise ValueError("Böyle bir profil yok")
            self.ayar["aktif_profil"] = ad
            self._kaydet()
            self._zorla = True
        log.info("Profil: %s", ad)

    def profil_kaydet(self, ad, kasa, gpu):
        p = profil_dogrula({"kasa_egrisi": kasa, "gpu_egrisi": gpu})
        with self.kilit:
            if ad not in self.ayar["profiller"]:
                raise ValueError("Böyle bir profil yok")
            self.ayar["profiller"][ad] = p
            self._kaydet()
            self._zorla = True
        log.info("Profil kaydedildi: %s", ad)

    def profil_yeni(self, ad, kasa, gpu):
        ad = ad_dogrula(ad)
        p = profil_dogrula({"kasa_egrisi": kasa, "gpu_egrisi": gpu})
        with self.kilit:
            if ad in self.ayar["profiller"]:
                raise ValueError("Bu adda bir profil zaten var")
            self.ayar["profiller"][ad] = p
            self.ayar["aktif_profil"] = ad
            self._kaydet()
            self._zorla = True
        log.info("Yeni profil: %s", ad)
        return ad

    def profil_sil(self, ad):
        with self.kilit:
            if ad in YERLESIK:
                raise ValueError("Hazır profiller silinemez")
            if ad not in self.ayar["profiller"]:
                raise ValueError("Böyle bir profil yok")
            del self.ayar["profiller"][ad]
            if self.ayar["aktif_profil"] == ad:
                self.ayar["aktif_profil"] = "Dengeli"
            self._kaydet()
            self._zorla = True
        log.info("Profil silindi: %s", ad)

    def profil_sifirla(self, ad):
        with self.kilit:
            if ad not in YERLESIK:
                raise ValueError("Sadece hazır profiller sıfırlanabilir")
            self.ayar["profiller"][ad] = copy.deepcopy(YERLESIK[ad])
            self._kaydet()
            self._zorla = True

    def profil_disa(self, ad):
        with self.kilit:
            if ad not in self.ayar["profiller"]:
                raise ValueError("Böyle bir profil yok")
            p = copy.deepcopy(self.ayar["profiller"][ad])
        return {"tip": "CoreXV2Fan-profil", "surum": 1, "ad": ad, **p}

    def profil_ice(self, veri):
        if not isinstance(veri, dict) or veri.get("tip") != "CoreXV2Fan-profil":
            raise ValueError("Bu dosya bir Core X V2 Fan profili değil")
        p = profil_dogrula(veri)
        ad = ad_dogrula(veri.get("ad") or "İçe aktarılan")
        with self.kilit:
            asil, n = ad, 2
            while ad in self.ayar["profiller"]:
                ad = f"{asil[:28]} ({n})"
                n += 1
            self.ayar["profiller"][ad] = p
            self.ayar["aktif_profil"] = ad
            self._kaydet()
            self._zorla = True
        log.info("Profil ice aktarildi: %s", ad)
        return ad

    def ayarlar_guncelle(self, d):
        if "baslangic" in d:
            baslangic_ayarla(bool(d["baslangic"]))
        if "uyarilar" in d:
            with self.kilit:
                yeni = copy.deepcopy(self.ayar)
                yeni["uyarilar"].update(d["uyarilar"] or {})
                self.ayar = dogrula(yeni)
                self._kaydet()

    def cikis_iste(self):
        log.info("Cikis istendi (kurulum/kaldirma)")
        self.dur.set()
        if self.cikis_istegi:
            threading.Timer(0.3, self.cikis_istegi).start()

    def durum_json(self):
        with self.kilit:
            a = self.ayar
            return {
                "bagli": self.cihaz.bagli,
                "durum": self.durum,
                "seviye": self.seviye,
                "kasa": self.kasa_c,
                "gpu": None if self.gpu_c is None else round(self.gpu_c, 1),
                "gpu_guc": None if self.gpu_guc is None else round(self.gpu_guc),
                "gpu_sensor": self.gpu_sensor,
                "fan": self.olculen,
                "hedef": self.uygulanan,
                "kaynak": a["kaynak"],
                "aktif_profil": a["aktif_profil"],
                "profiller": list(a["profiller"].keys()),
                "yerlesik": list(YERLESIK.keys()),
                "egriler": {"kasa": self.egriler["kasa_egrisi"], "gpu": self.egriler["gpu_egrisi"]},
                "min_rpm": a["min_rpm"],
                "max_rpm": a["max_rpm"],
                "uyarilar": a["uyarilar"],
                "son_uyari": self.son_uyari,
                "baslangic": baslangicta_mi(),
                "versiyon": VERSIYON,
            }

    def gecmis_json(self):
        simdi = time.time()
        return [{"t": round(t - simdi, 1), "kasa": k, "gpu": g, "fan": f, "hedef": h} for t, k, g, f, h in list(self.gecmis)]

    # ---- hesap
    def _hesapla(self):
        a = self.ayar
        e = self.egriler
        k = egriden(e["kasa_egrisi"], self.kasa_c) if self.kasa_c is not None else None
        g = egriden(e["gpu_egrisi"], self.gpu_c) if self.gpu_c is not None else None
        istenen = {"kasa": [k], "gpu": [g], "max": [k, g]}[a["kaynak"]]
        degerler = [x for x in istenen if x is not None]
        not_ = ""
        if not degerler:
            degerler = [x for x in (k, g) if x is not None]
            not_ = "Seçili kaynak yok, diğeri kullanılıyor"
        if not degerler:
            return a["yedek_rpm"], "Sıcaklık yok, yedek hız"
        rpm = max(degerler)
        rpm = int(round(min(a["max_rpm"], max(a["min_rpm"], rpm)) / 10.0) * 10)
        return rpm, not_

    def _karar(self, hedef):
        simdi = time.time()
        if self._zorla:
            self._zorla = False
            self.dusme_basi = None
            return hedef
        if self.uygulanan is None or hedef > self.uygulanan:
            self.dusme_basi = None
            return hedef
        if hedef == self.uygulanan:
            self.dusme_basi = None
            return None
        if self.dusme_basi is None:
            self.dusme_basi = simdi
        if simdi - self.dusme_basi >= self.ayar["yavaslama_gecikmesi_sn"]:
            self.dusme_basi = None
            return hedef
        return None

    def _durum(self, metin, seviye):
        if (metin, seviye) != (self.durum, self.seviye):
            self.durum, self.seviye = metin, seviye
            if self.degisti:
                try:
                    self.degisti()
                except Exception:
                    pass

    def _uyar(self, anahtar, baslik, mesaj):
        u = self.ayar["uyarilar"]
        if not u["acik"]:
            return
        simdi = time.time()
        if simdi - self._uyari_zaman.get(anahtar, 0) < UYARI_ARALIGI_SN:
            return
        self._uyari_zaman[anahtar] = simdi
        self.son_uyari = {"zaman": simdi, "baslik": baslik, "mesaj": mesaj}
        log.warning("UYARI: %s - %s", baslik, mesaj)
        if self.bildirim:
            try:
                self.bildirim(baslik, mesaj)
            except Exception:
                pass

    def _uyarilari_kontrol(self):
        u = self.ayar["uyarilar"]
        if self.kasa_c is not None and self.kasa_c >= u["kasa_esik"]:
            self._uyar("kasa", "Kasa sıcaklığı yüksek", f"Core X V2 kasası {self.kasa_c} °C (eşik {u['kasa_esik']} °C)")
        if self.gpu_c is not None and self.gpu_c >= u["gpu_esik"]:
            self._uyar("gpu", "GPU sıcaklığı yüksek", f"GPU {self.gpu_c:.0f} °C (eşik {u['gpu_esik']} °C)")
        if u["fan_durdu"] and self.uygulanan and self.uygulanan >= 400 and self.olculen is not None and self.olculen < 150:
            if self._fan_durdu_basi is None:
                self._fan_durdu_basi = time.time()
            elif time.time() - self._fan_durdu_basi >= 15:
                self._uyar("fan", "Fan dönmüyor", f"Hedef {self.uygulanan} rpm ama fan {self.olculen} rpm ölçüyor")
        else:
            self._fan_durdu_basi = None

    # ---- ana dongu
    def calistir(self):
        log.info("Basladi")
        while not self.dur.is_set():
            if not self.cihaz.bagli:
                try:
                    self.cihaz.baglan()
                    self.kasa_c = None
                    self.uygulanan = None
                    self._baglanti_vardi = True
                    log.info("Core X V2'ye baglanildi")
                except Exception as e:
                    self._durum("Core X V2 bulunamadı", "hata")
                    self.olculen = None
                    try:
                        g = gpu_oku(self.ayar["lhm_adresi"], self.ayar["gpu_sensor_adi"])
                        self.gpu_c, self.gpu_sensor, self.gpu_guc = g["sicaklik"], g["sensor"], g["guc"]
                    except Exception:
                        self.gpu_c = self.gpu_guc = self.gpu_sensor = None
                    if self._baglanti_vardi and self.ayar["uyarilar"]["baglanti"]:
                        self._uyar("baglanti", "Core X V2 bağlantısı koptu", "Kutu bulunamadı, yeniden bağlanmaya çalışılıyor")
                    self.dur.wait(5)
                    continue
            try:
                self._tur()
            except Exception as e:
                log.warning("Cihaz hatasi, yeniden baglanilacak: %s", e)
                self.cihaz.kapat()
                self.olculen = None
                self._durum("Bağlantı koptu", "hata")
                if self.ayar["uyarilar"]["baglanti"]:
                    self._uyar("baglanti", "Core X V2 bağlantısı koptu", "Yeniden bağlanmaya çalışılıyor")
                self.dur.wait(2)
        self._cikis()

    def _tur(self):
        self._ayar_kontrol()
        a = self.ayar

        yeni = self.cihaz.olay_bekle(a["guncelleme_sn"])
        if yeni is not None:
            self.kasa_c = yeni

        try:
            g = gpu_oku(a["lhm_adresi"], a["gpu_sensor_adi"])
            self.gpu_c, self.gpu_sensor, self.gpu_guc = g["sicaklik"], g["sensor"], g["guc"]
        except Exception as e:
            self.gpu_c = self.gpu_guc = self.gpu_sensor = None
            if time.time() - self._gpu_hata_log > 300:
                log.info("GPU sicakligi okunamadi (LibreHardwareMonitor acik mi?): %s", e)
                self._gpu_hata_log = time.time()

        with self.kilit:
            hedef, not_ = self._hesapla()
        self.hedef = hedef
        uygula = self._karar(hedef)
        simdi = time.time()
        if uygula is not None or simdi - self.son_gonderim > 30:
            rpm = uygula if uygula is not None else self.uygulanan
            if self.cihaz.fan_ayarla(rpm):
                eski = self.uygulanan
                self.uygulanan = rpm
                self.son_gonderim = simdi
                if rpm != eski:
                    log.info("Fan %s -> %s rpm (%s)", eski, rpm, self.ozet())
            else:
                log.warning("Fan komutu basarisiz (%s rpm)", rpm)

        self.olculen = self.cihaz.fan_oku()
        self.gecmis.append((time.time(), self.kasa_c, None if self.gpu_c is None else round(self.gpu_c, 1),
                            self.olculen, self.uygulanan))
        self._uyarilari_kontrol()

        if not_:
            self._durum(not_, "uyari")
        elif self.gpu_c is None and a["kaynak"] != "kasa":
            self._durum("GPU sıcaklığı yok (LibreHardwareMonitor?)", "uyari")
        elif self.kasa_c is None and a["kaynak"] != "gpu":
            self._durum("Kasa sıcaklığı bekleniyor", "uyari")
        else:
            self._durum("Çalışıyor", "tamam")

    def _cikis(self):
        try:
            if self.cihaz.bagli:
                self.cihaz.fan_ayarla(int(self.ayar["cikis_rpm"]))
                log.info("Cikis: fan %s rpm'e alindi", self.ayar["cikis_rpm"])
        except Exception as e:
            log.warning("Cikista fan ayarlanamadi: %s", e)
        self.cihaz.kapat()
        log.info("Durdu")

    def ozet(self):
        k = f"{self.kasa_c} C" if self.kasa_c is not None else "?"
        g = f"{self.gpu_c:.0f} C" if self.gpu_c is not None else "?"
        f = f"{self.olculen}" if self.olculen is not None else "?"
        h = f"{self.uygulanan}" if self.uygulanan is not None else "?"
        return f"Kasa {k} | GPU {g} | Fan {f} rpm (hedef {h})"


# --------------------------------------------------------------------------- yerel arayuz sunucusu

class ArayuzSunucusu:
    """Pencere icin sadece 127.0.0.1'de dinleyen, gizli anahtarla korunan kucuk bir sunucu."""

    def __init__(self, k):
        self.k = k
        self.token = secrets.token_urlsafe(24)
        self.son_istek = 0.0
        self.httpd = ThreadingHTTPServer(("127.0.0.1", 0), self._isleyici())
        self.port = self.httpd.server_address[1]

    @property
    def url(self):
        return f"http://127.0.0.1:{self.port}/?t={self.token}"

    def baslat(self):
        threading.Thread(target=self.httpd.serve_forever, daemon=True).start()
        with open(OTURUM_DOSYA, "w", encoding="utf-8") as f:
            json.dump({"url": self.url, "pid": os.getpid()}, f)
        log.info("Arayuz sunucusu port %s", self.port)

    def durdur(self):
        try:
            self.httpd.shutdown()
        except Exception:
            pass
        try:
            os.remove(OTURUM_DOSYA)
        except OSError:
            pass

    def pencere_acik_mi(self):
        return time.time() - self.son_istek < 5

    def _isleyici(self):
        s = self
        k = self.k

        islemler = {
            "/api/kaynak": lambda v: k.kaynak_degistir(v.get("kaynak")),
            "/api/profil/sec": lambda v: k.profil_sec(v.get("ad")),
            "/api/profil/kaydet": lambda v: k.profil_kaydet(v.get("ad"), v.get("kasa"), v.get("gpu")),
            "/api/profil/yeni": lambda v: {"ad": k.profil_yeni(v.get("ad"), v.get("kasa"), v.get("gpu"))},
            "/api/profil/sil": lambda v: k.profil_sil(v.get("ad")),
            "/api/profil/sifirla": lambda v: k.profil_sifirla(v.get("ad")),
            "/api/profil/ice": lambda v: {"ad": k.profil_ice(v.get("veri"))},
            "/api/ayarlar": lambda v: k.ayarlar_guncelle(v),
            "/api/cikis": lambda v: k.cikis_iste(),
        }

        class Isleyici(BaseHTTPRequestHandler):
            def log_message(self, *a):
                pass

            def _host_dogru(self):
                return self.headers.get("Host") in (f"127.0.0.1:{s.port}", f"localhost:{s.port}")

            def _yetkili(self):
                return secrets.compare_digest(self.headers.get("X-Token", ""), s.token)

            def _gonder(self, kod, govde, tur):
                self.send_response(kod)
                self.send_header("Content-Type", tur)
                self.send_header("Content-Length", str(len(govde)))
                self.send_header("Cache-Control", "no-store")
                self.send_header("X-Content-Type-Options", "nosniff")
                self.end_headers()
                self.wfile.write(govde)

            def _json(self, kod, veri):
                self._gonder(kod, json.dumps(veri, ensure_ascii=False).encode("utf-8"), "application/json; charset=utf-8")

            def do_GET(self):
                if not self._host_dogru():
                    return self._json(403, {"hata": "izin yok"})
                yol = urlparse(self.path)
                if yol.path == "/":
                    self.send_response(200)
                    govde = ARAYUZ_HTML.encode("utf-8")
                    self.send_header("Content-Type", "text/html; charset=utf-8")
                    self.send_header("Content-Length", str(len(govde)))
                    self.send_header("Cache-Control", "no-store")
                    self.send_header("Content-Security-Policy",
                                     "default-src 'self'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; "
                                     "img-src 'self' data: blob:; connect-src 'self'; frame-ancestors 'none'")
                    self.end_headers()
                    self.wfile.write(govde)
                    return
                if not self._yetkili():
                    return self._json(403, {"hata": "izin yok"})
                s.son_istek = time.time()
                try:
                    if yol.path == "/api/durum":
                        return self._json(200, k.durum_json())
                    if yol.path == "/api/gecmis":
                        return self._json(200, k.gecmis_json())
                    if yol.path == "/api/profil/disa":
                        ad = parse_qs(yol.query).get("ad", [""])[0]
                        return self._json(200, k.profil_disa(ad))
                except ValueError as e:
                    return self._json(400, {"hata": str(e)})
                self._json(404, {"hata": "bulunamadi"})

            def do_POST(self):
                if not self._host_dogru() or not self._yetkili():
                    return self._json(403, {"hata": "izin yok"})
                s.son_istek = time.time()
                islem = islemler.get(urlparse(self.path).path)
                if islem is None:
                    return self._json(404, {"hata": "bulunamadi"})
                try:
                    uzunluk = int(self.headers.get("Content-Length", "0"))
                    if uzunluk > 65536:
                        raise ValueError("İstek çok büyük")
                    veri = json.loads(self.rfile.read(uzunluk) or b"{}")
                    if not isinstance(veri, dict):
                        raise ValueError("Geçersiz istek")
                    sonuc = islem(veri) or {}
                    self._json(200, {"tamam": True, **sonuc})
                except (ValueError, TypeError, KeyError) as e:
                    self._json(400, {"hata": str(e)})
                except Exception as e:
                    log.exception("API hatasi")
                    self._json(500, {"hata": str(e)})

        return Isleyici


def pencereyi_ac(url):
    """Edge'in (yoksa Chrome'un) uygulama modunda adres cubugu olmayan bir pencere acar."""
    adaylar = []
    for kok in (os.environ.get("ProgramFiles(x86)"), os.environ.get("ProgramFiles"), os.environ.get("LOCALAPPDATA")):
        if kok:
            adaylar.append(os.path.join(kok, "Microsoft", "Edge", "Application", "msedge.exe"))
            adaylar.append(os.path.join(kok, "Google", "Chrome", "Application", "chrome.exe"))
    for yol in adaylar:
        if os.path.exists(yol):
            subprocess.Popen([yol, f"--app={url}", f"--user-data-dir={EDGE_PROFIL}", "--window-size=1040,720",
                              "--no-first-run", "--no-default-browser-check"])
            return
    webbrowser.open(url)


# --------------------------------------------------------------------------- Windows yardimcilari

_mutex = None


def tek_kopya():
    global _mutex
    if os.name != "nt":
        return True
    import ctypes

    _mutex = ctypes.windll.kernel32.CreateMutexW(None, False, "Local\\CoreXV2Fan_TekKopya")
    return ctypes.windll.kernel32.GetLastError() != 183  # ERROR_ALREADY_EXISTS


RUN_ANAHTAR = r"Software\Microsoft\Windows\CurrentVersion\Run"


def _baslangic_komutu():
    if DONMUS:
        return f'"{sys.executable}" --tepsi'
    pyw = os.path.join(os.path.dirname(sys.executable), "pythonw.exe")
    if not os.path.exists(pyw):
        pyw = sys.executable
    return f'"{pyw}" "{os.path.abspath(__file__)}" --tepsi'


def baslangicta_mi():
    if os.name != "nt":
        return False
    import winreg

    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, RUN_ANAHTAR) as k:
            winreg.QueryValueEx(k, UYGULAMA)
            return True
    except OSError:
        return False


def baslangic_ayarla(acik):
    if os.name != "nt":
        return
    import winreg

    with winreg.OpenKey(winreg.HKEY_CURRENT_USER, RUN_ANAHTAR, 0, winreg.KEY_SET_VALUE) as k:
        if acik:
            winreg.SetValueEx(k, UYGULAMA, 0, winreg.REG_SZ, _baslangic_komutu())
        else:
            try:
                winreg.DeleteValue(k, UYGULAMA)
            except OSError:
                pass


# --------------------------------------------------------------------------- kaldirma

def _mesaj(metin, soru=False):
    import ctypes

    bayrak = (0x04 | 0x20) if soru else 0x40  # MB_YESNO|MB_ICONQUESTION ya da MB_ICONINFORMATION
    return ctypes.windll.user32.MessageBoxW(None, metin, "Core X V2 Fan", bayrak | 0x10000) == 6  # IDYES


def _surec_bekle(pid, sure_sn):
    import ctypes

    h = ctypes.windll.kernel32.OpenProcess(0x00100000, False, pid)  # SYNCHRONIZE
    if not h:
        return True
    try:
        return ctypes.windll.kernel32.WaitForSingleObject(h, int(sure_sn * 1000)) == 0
    finally:
        ctypes.windll.kernel32.CloseHandle(h)


def calisani_durdur():
    """Calisan kopyayi once nazikce (fan guvenli hiza alinarak), olmazsa zorla kapatir."""
    try:
        with open(OTURUM_DOSYA, encoding="utf-8") as f:
            oturum = json.load(f)
    except Exception:
        return
    pid = int(oturum.get("pid", 0))
    if not pid or pid == os.getpid():
        return
    try:
        u = urlparse(oturum["url"])
        token = parse_qs(u.query)["t"][0]
        istek = urllib.request.Request(f"{u.scheme}://{u.netloc}/api/cikis", data=b"{}", method="POST",
                                       headers={"X-Token": token, "Content-Type": "application/json"})
        urllib.request.urlopen(istek, timeout=3).read()
        if _surec_bekle(pid, 12):
            return
    except Exception:
        pass
    subprocess.run(["taskkill", "/PID", str(pid), "/F"], capture_output=True, creationflags=0x08000000)


def kisayol_yollari():
    baslat = os.path.join(os.environ.get("APPDATA", ""), "Microsoft", "Windows", "Start Menu", "Programs", "Core X V2 Fan.lnk")
    try:
        import ctypes
        from ctypes import wintypes

        tampon = ctypes.create_unicode_buffer(wintypes.MAX_PATH)
        ctypes.windll.shell32.SHGetFolderPathW(None, 0x0010, None, 0, tampon)  # CSIDL_DESKTOPDIRECTORY
        masaustu = os.path.join(tampon.value, "Core X V2 Fan.lnk")
    except Exception:
        masaustu = os.path.join(os.path.expanduser("~"), "Desktop", "Core X V2 Fan.lnk")
    return [masaustu, baslat]


def kaldir():
    if not _mesaj("Core X V2 Fan bilgisayardan kaldırılsın mı?", soru=True):
        return
    ayarlar_da = _mesaj("Ayarlar ve profiller de silinsin mi?\n\n'Hayır' dersen tekrar kurduğunda kaldığın yerden devam eder.", soru=True)
    calisani_durdur()
    try:
        cihaz = CoreXV2()
        cihaz.baglan()
        cihaz.fan_ayarla(1000)
        cihaz.kapat()
    except Exception:
        pass
    try:
        baslangic_ayarla(False)
    except OSError:
        pass
    for yol in kisayol_yollari():
        try:
            os.remove(yol)
        except OSError:
            pass
    try:
        import winreg

        winreg.DeleteKey(winreg.HKEY_CURRENT_USER, KALDIR_ANAHTAR)
    except OSError:
        pass
    for h in list(log.handlers):
        h.close()
        log.removeHandler(h)
    if ayarlar_da:
        import shutil

        shutil.rmtree(AYAR_DIZIN, ignore_errors=True)
    if DONMUS and os.path.normcase(os.path.dirname(sys.executable)) == os.path.normcase(KURULUM_DIZIN):
        # exe calisirken kendini silemez: kapandiktan sonra klasoru sil
        subprocess.Popen(f'cmd /c ping 127.0.0.1 -n 4 >nul & rmdir /s /q "{KURULUM_DIZIN}"', creationflags=0x08000000)
    _mesaj("Core X V2 Fan kaldırıldı. Fan güvenli hıza (1000 rpm) alındı.\nRazer Synapse'i yeniden kullanabilirsin.")


# --------------------------------------------------------------------------- calistirma bicimleri

def konsol(k, sunucu):
    t = threading.Thread(target=k.calistir, daemon=True)
    t.start()
    print("Konsol modu - Ctrl+C ile cik")
    print(f"Pencere adresi: {sunucu.url}\n")
    try:
        while t.is_alive():
            time.sleep(k.ayar["guncelleme_sn"])
            print(f"[{time.strftime('%H:%M:%S')}] {k.ozet()} - {k.durum}")
    except KeyboardInterrupt:
        pass
    k.dur.set()
    t.join(timeout=10)
    print("Cikildi.")


def tepsi(k, sunucu, pencere_ac):
    import pystray
    from PIL import Image, ImageDraw

    renkler = {"tamam": (126, 227, 90), "uyari": (255, 180, 84), "hata": (230, 72, 72)}

    def simge(seviye):
        img = Image.new("RGBA", (64, 64), (0, 0, 0, 0))
        d = ImageDraw.Draw(img)
        r = renkler[seviye]
        d.ellipse((4, 4, 60, 60), outline=r, width=6)
        for a in range(3):
            d.pieslice((14, 14, 50, 50), start=a * 120, end=a * 120 + 60, fill=r)
        d.ellipse((27, 27, 37, 37), fill=(30, 30, 30))
        return img

    def ac(icon=None, item=None):
        if sunucu.pencere_acik_mi():
            icon_ref.notify("Pencere zaten açık, görev çubuğunda.", "Core X V2 Fan")
        else:
            pencereyi_ac(sunucu.url)

    def kaynak_sec(kod):
        return lambda icon, item: k.kaynak_degistir(kod)

    def profil_menusu():
        for ad in list(k.ayar["profiller"].keys()):
            yield pystray.MenuItem(ad, (lambda a: lambda i, it: k.profil_sec(a))(ad),
                                   checked=(lambda a: lambda it: k.ayar["aktif_profil"] == a)(ad), radio=True)

    def cik(icon, item):
        k.dur.set()
        icon.stop()

    menu = pystray.Menu(
        pystray.MenuItem("Pencereyi aç", ac, default=True),
        pystray.MenuItem(lambda item: k.ozet(), lambda i, it: None, enabled=False),
        pystray.MenuItem(lambda item: f"Durum: {k.durum}", lambda i, it: None, enabled=False),
        pystray.Menu.SEPARATOR,
        pystray.MenuItem("Profil", pystray.Menu(profil_menusu)),
        pystray.MenuItem(
            "Sıcaklık kaynağı",
            pystray.Menu(*[pystray.MenuItem(ad, kaynak_sec(kod), checked=(lambda c: lambda it: k.ayar["kaynak"] == c)(kod), radio=True)
                           for kod, ad in KAYNAK_ADLARI.items()]),
        ),
        pystray.MenuItem("Windows açılışında başlat", lambda i, it: baslangic_ayarla(not baslangicta_mi()),
                         checked=lambda item: baslangicta_mi()),
        pystray.Menu.SEPARATOR,
        pystray.MenuItem("Çıkış", cik),
    )

    icon = pystray.Icon(UYGULAMA, simge("uyari"), "Core X V2 Fan", menu)
    icon_ref = icon

    k.degisti = lambda: setattr(icon, "icon", simge(k.seviye))
    k.bildirim = lambda baslik, mesaj: icon.notify(mesaj, baslik)
    k.cikis_istegi = icon.stop

    def ipucu():
        while not k.dur.is_set():
            icon.title = ("Core X V2 Fan\n" + k.ozet())[:127]
            k.dur.wait(2)

    calisan = threading.Thread(target=k.calistir, daemon=True)
    calisan.start()
    threading.Thread(target=ipucu, daemon=True).start()
    if pencere_ac:
        threading.Timer(1.0, lambda: pencereyi_ac(sunucu.url)).start()
    icon.run()
    k.dur.set()
    calisan.join(timeout=10)


def main():
    p = argparse.ArgumentParser(description="Razer Core X V2 fan kontrolu")
    p.add_argument("--konsol", action="store_true", help="tepsi yerine konsolda calis")
    p.add_argument("--tepsi", action="store_true", help="pencereyi acmadan tepside basla")
    p.add_argument("--kaldir", action="store_true", help="uygulamayi kaldir")
    args = p.parse_args()

    if args.kaldir:
        kaldir()
        return

    os.makedirs(AYAR_DIZIN, exist_ok=True)
    h = logging.handlers.RotatingFileHandler(LOG_DOSYA, maxBytes=256_000, backupCount=1, encoding="utf-8")
    h.setFormatter(logging.Formatter("%(asctime)s %(levelname)s %(message)s"))
    log.addHandler(h)
    log.setLevel(logging.INFO)

    if not tek_kopya():
        # zaten calisiyor: onun penceresini ac
        if not args.tepsi:
            try:
                with open(OTURUM_DOSYA, encoding="utf-8") as f:
                    pencereyi_ac(json.load(f)["url"])
            except Exception:
                pass
        if args.konsol:
            print("Uygulama zaten calisiyor (tepside).")
        return

    try:
        k = Kontrolcu()
    except Exception as e:
        log.error("Ayarlar hatali: %s", e)
        if args.konsol:
            print(f"Ayar dosyasi hatali: {e}\n{AYAR_DOSYA}")
        return

    try:
        if baslangicta_mi():
            baslangic_ayarla(True)  # eski surumun kaydini guncel komutla (--tepsi) yenile
    except OSError:
        pass

    sunucu = ArayuzSunucusu(k)
    sunucu.baslat()
    try:
        if args.konsol:
            konsol(k, sunucu)
        else:
            tepsi(k, sunucu, pencere_ac=not args.tepsi)
    finally:
        sunucu.durdur()


ARAYUZ_HTML = r'''<!doctype html>
<html lang="tr">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Core X V2 Fan</title>
<link rel="icon" href="data:,">
<style>
:root{
  --zemin:#0e1011; --panel:#161a1b; --cizgi:#23282a; --metin:#e8ecea; --soluk:#9aa3a0; --soluk2:#7d8784;
  --yesil:#7ee35a; --yesil-koyu:#2c4a33; --turuncu:#ffb454; --mavi:#59b7ff; --kirmizi:#ff6b6b;
  --baslik:"Bahnschrift","DIN Alternate","Segoe UI",system-ui,sans-serif;
}
*{box-sizing:border-box}
[hidden]{display:none !important}
html,body{margin:0;height:100%;background:var(--zemin);color:var(--metin);font-family:"Segoe UI Variable Text","Segoe UI",system-ui,sans-serif;font-size:14px}
button,select,input{font-family:inherit;font-size:13px;color:inherit}
button{cursor:pointer}
button:disabled{cursor:default;opacity:.45}
:focus-visible{outline:2px solid var(--yesil);outline-offset:2px}
.uygulama{display:flex;flex-direction:column;height:100%;min-height:600px}
header{display:flex;align-items:center;justify-content:space-between;gap:12px;padding:12px 20px;border-bottom:1px solid var(--cizgi);flex-wrap:wrap}
.marka{display:flex;align-items:center;gap:10px}
h1{margin:0;font-family:var(--baslik);font-size:22px;letter-spacing:1px;text-transform:uppercase;font-weight:600}
h2{margin:0;font-family:var(--baslik);font-size:17px;letter-spacing:1px;text-transform:uppercase;font-weight:600}
.sag{display:flex;align-items:center;gap:10px}
.rozet{display:flex;align-items:center;gap:8px;padding:6px 12px;border-radius:999px;font-size:13px;border:1px solid var(--yesil-koyu);background:#16231a;color:#9be680}
.rozet .nokta{width:8px;height:8px;border-radius:50%;background:currentColor}
.rozet.uyari{background:#2a2213;border-color:#5a4520;color:var(--turuncu)}
.rozet.hata{background:#2a1515;border-color:#5a2525;color:var(--kirmizi)}
select{background:var(--panel);border:1px solid var(--cizgi);border-radius:8px;height:36px;padding:0 10px;min-width:150px}
.ikon-dugme{width:36px;height:36px;border-radius:8px;border:1px solid var(--cizgi);background:var(--panel);display:grid;place-items:center;color:var(--soluk)}
.ikon-dugme:hover{color:var(--metin)}
.serit{display:none;align-items:center;gap:12px;margin:12px 20px 0;padding:10px 14px;border-radius:10px;background:#2a1a12;border:1px solid #6a3b1d;color:#ffd2a8}
.serit.goster{display:flex}
.serit b{color:#fff}
.serit button{margin-left:auto;background:none;border:0;color:inherit;font-size:18px;line-height:1;width:32px;height:32px}
main{flex:1;display:flex;gap:16px;padding:16px 20px;min-height:0}
.sol{width:240px;display:flex;flex-direction:column;gap:12px;flex-shrink:0}
.kart{background:var(--panel);border:1px solid var(--cizgi);border-radius:10px;padding:14px 16px}
.kart.vurgu{border-color:var(--yesil-koyu)}
.etiket{font-size:12px;color:var(--soluk);text-transform:uppercase;letter-spacing:1px}
.deger{font-family:var(--baslik);font-size:36px;font-weight:600;line-height:1.15;font-variant-numeric:tabular-nums}
.deger.yesil{color:var(--yesil)}
.alt{font-size:12px;color:var(--soluk);margin-top:2px}
.cubuk{height:6px;background:var(--cizgi);border-radius:3px;margin-top:8px;overflow:hidden}
.cubuk div{height:6px;border-radius:3px;background:var(--yesil);width:0;transition:width .4s}
.sag-panel{flex:1;display:flex;flex-direction:column;gap:10px;min-width:0}
.ust-satir{display:flex;align-items:center;justify-content:space-between;gap:10px;flex-wrap:wrap}
.segment{display:inline-flex;background:var(--zemin);border:1px solid var(--cizgi);border-radius:8px;padding:3px;gap:2px}
.segment button{border:0;border-radius:6px;padding:0 14px;height:32px;font-weight:600;background:transparent;color:#c9d0cd}
.segment button[aria-pressed="true"]{background:var(--yesil);color:var(--zemin)}
.sekmeler{display:flex;gap:4px}
.sekmeler button{background:none;border:0;border-bottom:2px solid transparent;padding:6px 4px;margin-right:12px;font-family:var(--baslik);font-size:16px;letter-spacing:1px;text-transform:uppercase;color:var(--soluk);font-weight:600}
.sekmeler button[aria-selected="true"]{color:var(--metin);border-color:var(--yesil)}
.grafik{flex:1;min-height:240px;position:relative}
.grafik svg{position:absolute;inset:0;width:100%;height:100%;display:block;touch-action:none}
#grafik line,#grafik text,#grafik polyline,#grafik path{pointer-events:none}
.ipucu{font-size:12px;color:var(--soluk)}
.dugme{height:36px;padding:0 14px;border-radius:8px;border:1px solid var(--cizgi);background:var(--panel);font-weight:600}
.dugme:hover:not(:disabled){border-color:#3a4245}
.dugme.ana{background:var(--yesil);border-color:var(--yesil);color:var(--zemin)}
.efsane{display:flex;gap:16px;font-size:12px;color:var(--soluk)}
.efsane span{display:flex;align-items:center;gap:6px}
.efsane i{width:14px;height:3px;border-radius:2px;display:inline-block}
.balon{position:absolute;pointer-events:none;background:#000c;border:1px solid var(--cizgi);border-radius:6px;padding:4px 8px;font-size:12px;white-space:nowrap;display:none}
footer{display:flex;align-items:center;justify-content:space-between;gap:12px;padding:12px 20px;border-top:1px solid var(--cizgi);flex-wrap:wrap}
.grup{display:flex;align-items:center;gap:8px;flex-wrap:wrap}
.grup>span{font-size:13px;color:var(--soluk)}
label.kutu{display:flex;align-items:center;gap:8px;font-size:13px;color:#c9d0cd}
input[type=checkbox]{accent-color:var(--yesil);width:16px;height:16px}
dialog{background:var(--panel);color:var(--metin);border:1px solid var(--cizgi);border-radius:12px;padding:20px 22px;width:380px}
dialog::backdrop{background:#0009}
dialog h2{margin-bottom:14px}
.alan{display:flex;align-items:center;justify-content:space-between;gap:12px;margin:10px 0}
.alan input[type=number]{width:80px;height:34px;background:var(--zemin);border:1px solid var(--cizgi);border-radius:6px;padding:0 8px}
.dialog-alt{display:flex;justify-content:flex-end;gap:8px;margin-top:18px}
.gizli{position:absolute;width:1px;height:1px;overflow:hidden;clip:rect(0 0 0 0)}
@media (max-width:760px){main{flex-direction:column}.sol{width:auto;flex-direction:row;flex-wrap:wrap}.sol .kart{flex:1 1 180px}}
</style>
</head>
<body>
<div class="uygulama">
  <header>
    <div class="marka">
      <svg width="28" height="28" viewBox="0 0 24 24" fill="none" stroke="#7ee35a" stroke-width="2" aria-hidden="true"><circle cx="12" cy="12" r="10"/><path d="M12 12c0-4 2-6 5-6M12 12c3 2 4 5 2 8M12 12c-4 1-7 0-8-3"/></svg>
      <h1>Core X V2 Fan</h1>
    </div>
    <div class="sag">
      <label class="gizli" for="profil">Profil</label>
      <select id="profil" title="Profil"></select>
      <div class="rozet uyari" id="rozet" role="status"><span class="nokta"></span><span id="rozet-metin">Bağlanıyor…</span></div>
      <button class="ikon-dugme" id="ayarlar-ac" aria-label="Uyarı ayarları" title="Uyarı ayarları">
        <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><path d="M18 8a6 6 0 0 0-12 0c0 7-3 9-3 9h18s-3-2-3-9"/><path d="M13.7 21a2 2 0 0 1-3.4 0"/></svg>
      </button>
    </div>
  </header>

  <div class="serit" id="serit" role="alert"><span><b id="serit-baslik"></b> · <span id="serit-mesaj"></span></span><button id="serit-kapat" aria-label="Uyarıyı kapat">×</button></div>

  <main>
    <div class="sol">
      <div class="kart">
        <div class="etiket">Kasa</div>
        <div class="deger" id="kasa">–</div>
        <div class="cubuk"><div id="kasa-cubuk"></div></div>
      </div>
      <div class="kart">
        <div class="etiket" id="gpu-etiket">GPU Hot Spot</div>
        <div class="deger" id="gpu">–</div>
        <div class="alt" id="gpu-alt">LibreHardwareMonitor bekleniyor</div>
      </div>
      <div class="kart vurgu">
        <div class="etiket">Fan</div>
        <div class="deger yesil" id="fan">–</div>
        <div class="alt" id="fan-alt">Hedef –</div>
      </div>
    </div>

    <section class="kart sag-panel" aria-label="Grafikler">
      <div class="ust-satir">
        <div class="sekmeler" role="tablist">
          <button role="tab" id="sekme-egri" aria-selected="true">Fan eğrisi</button>
          <button role="tab" id="sekme-gecmis" aria-selected="false">Geçmiş</button>
        </div>
        <div class="grup" id="egri-araclari">
          <div class="segment" id="egri-turu">
            <button data-tur="kasa" aria-pressed="true">Kasa</button>
            <button data-tur="gpu" aria-pressed="false">GPU</button>
          </div>
          <button class="dugme" id="geri-al" disabled>Geri al</button>
          <button class="dugme ana" id="kaydet" disabled>Kaydet</button>
        </div>
        <div class="efsane" id="efsane" hidden>
          <span><i style="background:var(--yesil)"></i>Kasa °C</span>
          <span><i style="background:var(--turuncu)"></i>GPU °C</span>
          <span><i style="background:var(--mavi)"></i>Fan rpm</span>
        </div>
      </div>
      <div class="grafik" id="grafik-kutu">
        <svg id="grafik" viewBox="0 0 640 340" role="img" aria-label="Fan eğrisi grafiği"></svg>
        <div class="balon" id="balon"></div>
      </div>
      <div class="ipucu" id="ipucu">Noktaları sürükle · boş yere çift tıkla: nokta ekle · noktaya sağ tıkla: sil</div>
    </section>
  </main>

  <footer>
    <div class="grup">
      <span>Sıcaklık kaynağı</span>
      <div class="segment" id="kaynak">
        <button data-k="gpu" aria-pressed="false">GPU</button>
        <button data-k="kasa" aria-pressed="false">Kasa</button>
        <button data-k="max" aria-pressed="false">İkisinden yüksek</button>
      </div>
    </div>
    <div class="grup">
      <button class="dugme" id="profil-yeni">Yeni profil</button>
      <button class="dugme" id="profil-sil">Sil</button>
      <button class="dugme" id="profil-disa">Dışa aktar</button>
      <button class="dugme" id="profil-ice">İçe aktar</button>
      <input type="file" id="dosya" accept=".json,application/json" hidden>
    </div>
    <label class="kutu"><input type="checkbox" id="baslangic">Windows açılışında başlat</label>
  </footer>
</div>

<dialog id="ayarlar">
  <form method="dialog" id="ayar-form">
    <h2>Uyarılar</h2>
    <label class="alan kutu"><span>Uyarılar açık</span><input type="checkbox" id="u-acik"></label>
    <label class="alan"><span>Kasa sıcaklığı eşiği (°C)</span><input type="number" id="u-kasa" min="30" max="80"></label>
    <label class="alan"><span>GPU sıcaklığı eşiği (°C)</span><input type="number" id="u-gpu" min="50" max="110"></label>
    <label class="alan kutu"><span>Fan dönmüyorsa uyar</span><input type="checkbox" id="u-fan"></label>
    <label class="alan kutu"><span>Bağlantı koparsa uyar</span><input type="checkbox" id="u-baglanti"></label>
    <div class="dialog-alt">
      <button class="dugme" value="iptal" formnovalidate>Vazgeç</button>
      <button class="dugme ana" value="kaydet" id="ayar-kaydet">Kaydet</button>
    </div>
  </form>
</dialog>

<script>
"use strict";
const TOKEN = new URLSearchParams(location.search).get("t") || "";
const $ = id => document.getElementById(id);
const NS = "http://www.w3.org/2000/svg";
const ARALIK = { kasa: { min: 30, max: 65, adim: 5 }, gpu: { min: 40, max: 100, adim: 10 } };
let W = 640, H = 340;
const L = 48, R = 48, T = 14, B = 30;
function boyut() { const r = $("grafik-kutu").getBoundingClientRect(); W = Math.max(300, Math.round(r.width)); H = Math.max(200, Math.round(r.height)); $("grafik").setAttribute("viewBox", `0 0 ${W} ${H}`); }

const EGRI_IPUCU = "Noktaları sürükle · boş yere çift tıkla: nokta ekle · noktaya sağ tıkla: sil";
let D = null, tur = "kasa", gorunum = "egri", duzen = null, kirli = false, surukle = null, sonUyariZaman = 0;

async function api(yol, veri) {
  const r = await fetch(yol, {
    method: veri === undefined ? "GET" : "POST",
    headers: { "X-Token": TOKEN, "Content-Type": "application/json" },
    body: veri === undefined ? undefined : JSON.stringify(veri)
  });
  const j = await r.json().catch(() => ({}));
  if (!r.ok) throw new Error(j.hata || ("Hata " + r.status));
  return j;
}
function hataGoster(e) { alert(e.message || String(e)); }
const kopya = o => JSON.parse(JSON.stringify(o));
function el(ad, nit, ust) { const e = document.createElementNS(NS, ad); for (const k in nit) e.setAttribute(k, nit[k]); if (ust) ust.appendChild(e); return e; }

function interp(pts, t) {
  if (t <= pts[0][0]) return pts[0][1];
  for (let i = 1; i < pts.length; i++) if (t <= pts[i][0]) return pts[i-1][1] + (pts[i][1]-pts[i-1][1]) * (t-pts[i-1][0]) / (pts[i][0]-pts[i-1][0]);
  return pts[pts.length-1][1];
}

// ------------------------------------------------------------------ durum
async function yenile() {
  try { D = await api("/api/durum"); } catch (e) { rozet("hata", "Uygulama yanıt vermiyor"); return; }
  if (!kirli) duzen = kopya(D.egriler);
  ciz();
}

function rozet(seviye, metin) { $("rozet").className = "rozet " + (seviye === "tamam" ? "" : seviye); $("rozet-metin").textContent = metin; }


function ciz() {
  if (!D) return;
  rozet(D.seviye, D.durum);
  $("kasa").textContent = D.kasa == null ? "–" : D.kasa + " °C";
  $("kasa-cubuk").style.width = D.kasa == null ? "0" : Math.min(100, Math.max(0, (D.kasa - 25) / 35 * 100)) + "%";
  $("kasa-cubuk").style.background = D.kasa != null && D.kasa >= D.uyarilar.kasa_esik ? "var(--kirmizi)" : "var(--yesil)";
  $("gpu").textContent = D.gpu == null ? "–" : Math.round(D.gpu) + " °C";
  $("gpu-etiket").textContent = D.gpu_sensor || "GPU Hot Spot";
  $("gpu-alt").textContent = D.gpu == null ? "LibreHardwareMonitor bekleniyor" : (D.gpu_guc != null ? "RX 9070 XT · " + D.gpu_guc + " W" : "RX 9070 XT");
  $("fan").textContent = D.fan == null ? "–" : D.fan + " rpm";
  $("fan-alt").textContent = "Hedef " + (D.hedef == null ? "–" : D.hedef + " rpm") + " · NF-A12x25 G2";

  for (const b of $("kaynak").children) b.setAttribute("aria-pressed", String(b.dataset.k === D.kaynak));
  $("baslangic").checked = D.baslangic;

  const s = $("profil");
  if (s.dataset.liste !== JSON.stringify(D.profiller)) {
    s.textContent = "";
    for (const ad of D.profiller) { const o = document.createElement("option"); o.value = ad; o.textContent = ad; s.appendChild(o); }
    s.dataset.liste = JSON.stringify(D.profiller);
  }
  s.value = D.aktif_profil;
  const yerlesik = D.yerlesik.includes(D.aktif_profil);
  $("profil-sil").textContent = yerlesik ? "Sıfırla" : "Sil";

  if (D.son_uyari && D.son_uyari.zaman > sonUyariZaman && Date.now() / 1000 - D.son_uyari.zaman < 600) {
    $("serit-baslik").textContent = D.son_uyari.baslik;
    $("serit-mesaj").textContent = D.son_uyari.mesaj;
    $("serit").classList.add("goster");
  }
  $("geri-al").disabled = !kirli; $("kaydet").disabled = !kirli;
  if (gorunum === "egri") egriCiz();
}

// ------------------------------------------------------------------ eğri grafiği
const sx = t => L + (t - ARALIK[tur].min) / (ARALIK[tur].max - ARALIK[tur].min) * (W - L - R);
const sy = r => T + (1 - r / 1800) * (H - T - B);

function eksenler(svg, xEtiket, sagEksen) {
  const a = ARALIK[tur];
  for (const r of [0, 600, 1200, 1800]) {
    el("line", { x1: L, x2: W - R, y1: sy(r), y2: sy(r), stroke: "#23282a" }, svg);
    if (!sagEksen) { const t = el("text", { x: L - 8, y: sy(r) + 4, fill: "#7d8784", "font-size": 11, "text-anchor": "end" }, svg); t.textContent = r; }
  }
  if (xEtiket) for (let t = a.min; t <= a.max; t += a.adim) {
    el("line", { x1: sx(t), x2: sx(t), y1: T, y2: H - B, stroke: "#1d2224" }, svg);
    const e = el("text", { x: sx(t), y: H - 10, fill: "#7d8784", "font-size": 11, "text-anchor": "middle" }, svg); e.textContent = t + "°";
  }
}

function egriCiz() {
  boyut();
  const svg = $("grafik"); svg.textContent = ""; svg.setAttribute("aria-label", (tur === "kasa" ? "Kasa" : "GPU") + " sıcaklığına göre fan eğrisi");
  if (!duzen || !D) return;
  eksenler(svg, true);
  const a = ARALIK[tur], pts = duzen[tur];
  // izin verilen aralık bandı
  el("rect", { x: L, width: W - L - R, y: sy(D.max_rpm), height: sy(D.min_rpm) - sy(D.max_rpm), fill: "#7ee35a", "fill-opacity": 0.035 }, svg);
  const tum = [[a.min, pts[0][1]], ...pts, [a.max, pts[pts.length - 1][1]]];
  el("polyline", { points: tum.map(p => sx(Math.min(a.max, Math.max(a.min, p[0]))) + "," + sy(p[1])).join(" "), fill: "none", stroke: "#7ee35a", "stroke-width": 2.5 }, svg);
  const simdi = tur === "kasa" ? D.kasa : D.gpu;
  if (simdi != null) {
    const t = Math.min(a.max, Math.max(a.min, simdi)), r = interp(pts, simdi);
    el("path", { d: `M${sx(t)} ${H - B} V${sy(r)} H${L}`, stroke: "#9aa3a0", "stroke-dasharray": "4 4", fill: "none" }, svg);
    el("circle", { cx: sx(t), cy: sy(r), r: 4, fill: "#e8ecea" }, svg);
  }
  $("ipucu").textContent = (simdi != null ? `Şu an ${Math.round(simdi)} °C → ${Math.round(interp(pts, simdi) / 10) * 10} rpm · ` : "") + EGRI_IPUCU;
  // arka plan: çift tıkla nokta ekle
  const zemin = el("rect", { x: L, y: T, width: W - L - R, height: H - T - B, fill: "transparent" }, svg);
  svg.insertBefore(zemin, svg.firstChild);
  zemin.addEventListener("dblclick", ev => {
    if (pts.length >= 10) return;
    const [t, r] = svgNokta(ev); const tt = Math.round(t);
    if (pts.some(p => p[0] === tt)) return;
    pts.push([tt, sinirla(r)]); pts.sort((x, y) => x[0] - y[0]); kirliYap(); egriCiz();
  });
  pts.forEach((p, i) => {
    const c = el("circle", { cx: sx(p[0]), cy: sy(p[1]), r: 8, fill: "#7ee35a", stroke: "#0e1011", "stroke-width": 2, tabindex: 0, role: "slider",
      "aria-label": `Nokta ${i + 1}: ${p[0]} derece, ${p[1]} rpm`, style: "cursor:grab" }, svg);
    c.addEventListener("pointerdown", ev => { if (ev.button !== 0) return; ev.preventDefault(); surukle = i; balon(p); });
    c.addEventListener("contextmenu", ev => { ev.preventDefault(); if (pts.length > 2) { pts.splice(i, 1); kirliYap(); egriCiz(); } });
    c.addEventListener("keydown", ev => {
      const adim = { ArrowUp: [0, 50], ArrowDown: [0, -50], ArrowRight: [1, 0], ArrowLeft: [-1, 0] }[ev.key];
      if (!adim) return; ev.preventDefault();
      const solT = i > 0 ? pts[i - 1][0] + 1 : a.min, sagT = i < pts.length - 1 ? pts[i + 1][0] - 1 : a.max;
      p[0] = Math.min(sagT, Math.max(solT, p[0] + adim[0])); p[1] = sinirla(p[1] + adim[1]);
      kirliYap(); egriCiz(); const yeni = $("grafik").querySelectorAll("circle[role=slider]")[i]; if (yeni) yeni.focus();
    });
  });
}
window.addEventListener("pointermove", ev => {
  if (surukle === null || gorunum !== "egri" || !duzen) return;
  const a = ARALIK[tur], pts = duzen[tur], i = surukle, p = pts[i];
  const [t, r] = svgNokta(ev);
  const solT = i > 0 ? pts[i - 1][0] + 1 : a.min, sagT = i < pts.length - 1 ? pts[i + 1][0] - 1 : a.max;
  p[0] = Math.round(Math.min(sagT, Math.max(solT, t)));
  p[1] = sinirla(r);
  kirliYap(); egriCiz(); balon(p);
});
const birak = () => { if (surukle === null) return; surukle = null; $("balon").style.display = "none"; };
window.addEventListener("pointerup", birak); window.addEventListener("pointercancel", birak); window.addEventListener("blur", birak);
function sinirla(r) { return Math.round(Math.min(D.max_rpm, Math.max(D.min_rpm, r)) / 10) * 10; }
function svgNokta(ev) {
  const svg = $("grafik"), pt = svg.createSVGPoint(); pt.x = ev.clientX; pt.y = ev.clientY;
  const p = pt.matrixTransform(svg.getScreenCTM().inverse());
  const a = ARALIK[tur];
  return [a.min + (p.x - L) / (W - L - R) * (a.max - a.min), (1 - (p.y - T) / (H - T - B)) * 1800];
}
function balon(p) {
  const b = $("balon");
  b.textContent = `${p[0]} °C → ${p[1]} rpm`; b.style.display = "block";
  b.style.left = (sx(p[0]) + 12) + "px"; b.style.top = (sy(p[1]) - 34) + "px";
}
function kirliYap() { kirli = true; $("geri-al").disabled = false; $("kaydet").disabled = false; }

// ------------------------------------------------------------------ geçmiş grafiği
async function gecmisCiz() {
  let veri; try { veri = await api("/api/gecmis"); } catch (e) { return; }
  if (gorunum !== "gecmis") return;
  boyut();
  const svg = $("grafik"); svg.textContent = ""; svg.setAttribute("aria-label", "Son 10 dakikanın sıcaklık ve fan geçmişi");
  const PENCERE = 600, tx = t => L + (t + PENCERE) / PENCERE * (W - L - R);
  const tyC = c => T + (1 - (c - 20) / 80) * (H - T - B);           // 20–100 °C
  const tyR = r => T + (1 - r / 1800) * (H - T - B);                // 0–1800 rpm
  for (let i = 0; i <= 4; i++) {
    const y = T + i / 4 * (H - T - B);
    el("line", { x1: L, x2: W - R, y1: y, y2: y, stroke: "#23282a" }, svg);
    const c = el("text", { x: L - 8, y: y + 4, fill: "#7d8784", "font-size": 11, "text-anchor": "end" }, svg); c.textContent = (100 - i * 20) + "°";
    const r = el("text", { x: W - R + 8, y: y + 4, fill: "#7d8784", "font-size": 11 }, svg); r.textContent = 1800 - i * 450;
  }
  for (let d = 10; d >= 0; d -= 2) {
    const e = el("text", { x: tx(-d * 60), y: H - 10, fill: "#7d8784", "font-size": 11, "text-anchor": "middle" }, svg);
    e.textContent = d === 0 ? "şimdi" : "-" + d + " dk";
  }
  const cizgi = (alan, y, renk) => {
    const parcalar = []; let p = [];
    for (const v of veri) { if (v.t < -PENCERE) continue; if (v[alan] == null) { if (p.length) parcalar.push(p); p = []; } else p.push(tx(v.t) + "," + y(v[alan])); }
    if (p.length) parcalar.push(p);
    for (const pp of parcalar) el("polyline", { points: pp.join(" "), fill: "none", stroke: renk, "stroke-width": 2 }, svg);
  };
  cizgi("fan", tyR, "#59b7ff"); cizgi("gpu", tyC, "#ffb454"); cizgi("kasa", tyC, "#7ee35a");
  if (!veri.length) { const e = el("text", { x: W / 2, y: H / 2, fill: "#9aa3a0", "font-size": 13, "text-anchor": "middle" }, svg); e.textContent = "Veri toplanıyor…"; }
}

function gorunumSec(g) {
  gorunum = g;
  $("sekme-egri").setAttribute("aria-selected", String(g === "egri"));
  $("sekme-gecmis").setAttribute("aria-selected", String(g === "gecmis"));
  $("egri-araclari").hidden = g !== "egri"; $("efsane").hidden = g !== "gecmis";
  $("ipucu").textContent = g === "egri" ? EGRI_IPUCU : "Son 10 dakika · sol eksen °C, sağ eksen rpm";
  g === "egri" ? egriCiz() : gecmisCiz();
}

// ------------------------------------------------------------------ olaylar
$("sekme-egri").onclick = () => gorunumSec("egri");
$("sekme-gecmis").onclick = () => gorunumSec("gecmis");
for (const b of $("egri-turu").children) b.onclick = () => {
  tur = b.dataset.tur;
  for (const x of $("egri-turu").children) x.setAttribute("aria-pressed", String(x === b));
  egriCiz();
};
for (const b of $("kaynak").children) b.onclick = () => api("/api/kaynak", { kaynak: b.dataset.k }).then(yenile, hataGoster);

$("geri-al").onclick = () => { kirli = false; duzen = kopya(D.egriler); ciz(); };
$("kaydet").onclick = () => api("/api/profil/kaydet", { ad: D.aktif_profil, kasa: duzen.kasa, gpu: duzen.gpu })
  .then(() => { kirli = false; return yenile(); }, hataGoster);

function degisiklikVarsaSor() { return !kirli || confirm("Kaydedilmemiş eğri değişiklikleri kaybolacak. Devam edilsin mi?"); }
$("profil").onchange = e => {
  if (!degisiklikVarsaSor()) { e.target.value = D.aktif_profil; return; }
  kirli = false; api("/api/profil/sec", { ad: e.target.value }).then(yenile, hataGoster);
};
$("profil-yeni").onclick = () => {
  const ad = prompt("Yeni profilin adı (şu anki eğriler kopyalanır):", D.aktif_profil + " kopya");
  if (!ad) return;
  api("/api/profil/yeni", { ad, kasa: duzen.kasa, gpu: duzen.gpu }).then(() => { kirli = false; return yenile(); }, hataGoster);
};
$("profil-sil").onclick = () => {
  const ad = D.aktif_profil, yerlesik = D.yerlesik.includes(ad);
  if (yerlesik) {
    if (!confirm(`"${ad}" profili ilk haline döndürülsün mü?`)) return;
    api("/api/profil/sifirla", { ad }).then(() => { kirli = false; return yenile(); }, hataGoster);
  } else {
    if (!confirm(`"${ad}" profili silinsin mi? Bu geri alınamaz.`)) return;
    api("/api/profil/sil", { ad }).then(() => { kirli = false; return yenile(); }, hataGoster);
  }
};
$("profil-disa").onclick = async () => {
  try {
    const veri = await api("/api/profil/disa?ad=" + encodeURIComponent(D.aktif_profil));
    const blob = new Blob([JSON.stringify(veri, null, 2)], { type: "application/json" });
    const a = document.createElement("a"); a.href = URL.createObjectURL(blob);
    a.download = D.aktif_profil.replace(/[^\p{L}\p{N} _.-]/gu, "_") + ".corexfan.json";
    document.body.appendChild(a); a.click(); a.remove(); setTimeout(() => URL.revokeObjectURL(a.href), 2000);
  } catch (e) { hataGoster(e); }
};
$("profil-ice").onclick = () => { if (degisiklikVarsaSor()) $("dosya").click(); };
$("dosya").onchange = async e => {
  const f = e.target.files[0]; e.target.value = ""; if (!f) return;
  try {
    if (f.size > 60000) throw new Error("Dosya çok büyük");
    const veri = JSON.parse(await f.text());
    const s = await api("/api/profil/ice", { veri }); kirli = false; await yenile();
    alert(`"${s.ad}" profili içe aktarıldı ve etkinleştirildi.`);
  } catch (err) { hataGoster(err instanceof SyntaxError ? new Error("Dosya okunamadı (geçerli JSON değil)") : err); }
};
$("baslangic").onchange = e => api("/api/ayarlar", { baslangic: e.target.checked }).then(yenile, hataGoster);

$("serit-kapat").onclick = () => { if (D && D.son_uyari) sonUyariZaman = D.son_uyari.zaman; $("serit").classList.remove("goster"); };

$("ayarlar-ac").onclick = () => {
  const u = D.uyarilar;
  $("u-acik").checked = u.acik; $("u-kasa").value = u.kasa_esik; $("u-gpu").value = u.gpu_esik;
  $("u-fan").checked = u.fan_durdu; $("u-baglanti").checked = u.baglanti;
  $("ayarlar").showModal();
};
$("ayarlar").addEventListener("close", () => {
  if ($("ayarlar").returnValue !== "kaydet") return;
  api("/api/ayarlar", { uyarilar: {
    acik: $("u-acik").checked, kasa_esik: +$("u-kasa").value, gpu_esik: +$("u-gpu").value,
    fan_durdu: $("u-fan").checked, baglanti: $("u-baglanti").checked } }).then(yenile, hataGoster);
});
window.addEventListener("beforeunload", e => { if (kirli) { e.preventDefault(); e.returnValue = ""; } });
new ResizeObserver(() => { if (gorunum === "egri") egriCiz(); }).observe($("grafik-kutu"));

yenile();
setInterval(() => { if (surukle === null) yenile(); }, 2000);
setInterval(() => { if (gorunum === "gecmis") gecmisCiz(); }, 4000);
</script>
</body>
</html>
'''

if __name__ == "__main__":
    main()
