"""
Pencere arayuzunun uctan uca testi (Playwright). Uygulama --konsol ile calisirken:
    py -m pip install playwright && py -m playwright install chromium
    py test\\ui_test.py
Ekran goruntuleri test\\cikti klasorune kaydedilir. Uygulamanin AYARLARINI DEGISTIRIR
(yeni profil olusturur/siler, kaynak ve uyari esigini degistirir): gercek ayarlarla degil,
APPDATA'yi gecici bir klasore yonlendirerek calistir.
"""
import json
import os
import time

from playwright.sync_api import sync_playwright

AYAR = os.path.join(os.environ["APPDATA"], "CoreXV2Fan")
CIKTI = os.path.join(os.path.dirname(os.path.abspath(__file__)), "cikti")
os.makedirs(CIKTI, exist_ok=True)


def ayarlar():
    with open(os.path.join(AYAR, "ayarlar.json"), encoding="utf-8") as f:
        return json.load(f)


with open(os.path.join(AYAR, "oturum.json"), encoding="utf-8") as f:
    url = json.load(f)["url"]

with sync_playwright() as p:
    yol = os.environ.get("TARAYICI_YOLU")  # istege bagli: Chrome/Edge yolu
    b = p.chromium.launch(executable_path=yol) if yol else p.chromium.launch()
    s = b.new_page(viewport={"width": 1040, "height": 720}, accept_downloads=True)
    hatalar = []
    s.on("pageerror", lambda e: hatalar.append(str(e)))
    s.on("dialog", lambda d: d.accept("Test profili") if d.type == "prompt" else d.accept())
    s.goto(url)
    time.sleep(4)
    s.screenshot(path=os.path.join(CIKTI, "1_ana.png"))

    nokta = s.locator("#grafik circle[role=slider]").nth(2)
    k = nokta.bounding_box()
    once = ayarlar()["profiller"][ayarlar()["aktif_profil"]]["kasa_egrisi"]
    s.mouse.move(k["x"] + k["width"] / 2, k["y"] + k["height"] / 2)
    s.mouse.down()
    s.mouse.move(k["x"] + 30, k["y"] - 60, steps=8)
    s.mouse.up()
    s.click("#kaydet")
    time.sleep(2.5)
    sonra = ayarlar()["profiller"][ayarlar()["aktif_profil"]]["kasa_egrisi"]
    assert once != sonra, "surukleme kaydedilmedi"

    s.click("#profil-yeni")
    time.sleep(2.5)
    assert s.input_value("#profil") == "Test profili"
    with s.expect_download() as d:
        s.click("#profil-disa")
    yol = os.path.join(CIKTI, "disa.json")
    d.value.save_as(yol)
    s.set_input_files("#dosya", yol)
    time.sleep(2.5)
    assert s.input_value("#profil") == "Test profili (2)"
    s.click("#profil-sil")
    time.sleep(2)
    s.click("#profil")  # odak
    s.select_option("#profil", "Test profili")
    time.sleep(2)
    s.click("#profil-sil")
    time.sleep(2)

    s.click("#kaynak button[data-k=kasa]")
    time.sleep(2)
    assert ayarlar()["kaynak"] == "kasa"
    s.click("#kaynak button[data-k=max]")
    s.click("#sekme-gecmis")
    time.sleep(4.5)
    s.screenshot(path=os.path.join(CIKTI, "2_gecmis.png"))
    durum = s.evaluate("fetch('/api/durum').then(r => r.status)")
    assert durum == 403, "anahtarsiz istek reddedilmeli"
    print("Sayfa hatalari:", hatalar or "yok")
    print("TAMAM - ekran goruntuleri:", CIKTI)
    b.close()
