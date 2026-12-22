"""
Razer Core X V2 - kasa sicakligi dinleyici (SADECE OKUMA)

Kutu kasa sicakligi degistiginde, arayuz 1 uzerinden kendiliginden
su paketi gonderiyor (yakalamada goruldu):
    05 47 <sicaklik C>      ornek: 05 47 28  -> 40 C

Bu betik kutuya hicbir komut gondermez; sadece gelen paketleri dinler.
Synapse acikken de calisabilir, degerleri Synapse'tekiyle karsilastir.

Calistirma:
    py corex_sicaklik_dinle.py
Durdurmak icin: Ctrl+C
"""

import datetime
import time

VID = 0x1532
PID = 0x0F51  # Razer Core X V2


def main():
    import hid

    adaylar = [d for d in hid.enumerate(VID, PID) if d.get("interface_number") == 1]
    if not adaylar:
        raise SystemExit("Core X V2 (arayuz 1) bulunamadi. Kutu bagli ve acik mi?")

    h = hid.device()
    h.open_path(adaylar[0]["path"])
    h.set_nonblocking(False)
    print("Dinleniyor... (Ctrl+C ile durdur)")
    print("Kutuyu isitmak icin bir oyun ya da GPU testi acabilirsin.\n")

    son_mesaj = time.time()
    try:
        while True:
            veri = h.read(64, 1000)  # en fazla 1 sn bekle
            simdi = datetime.datetime.now().strftime("%H:%M:%S")
            if veri:
                ham = bytes(veri)
                if len(ham) >= 3 and ham[0] == 0x05 and ham[1] == 0x47:
                    print(f"[{simdi}] KASA SICAKLIGI: {ham[2]} C   (ham: {ham[:8].hex(' ')})")
                else:
                    print(f"[{simdi}] Diger paket: {ham[:16].hex(' ')}")
                son_mesaj = time.time()
            elif time.time() - son_mesaj > 30:
                print(f"[{simdi}] ...30 sn'dir yeni paket yok (sicaklik degismemis olabilir)")
                son_mesaj = time.time()
    except KeyboardInterrupt:
        print("\nDurduruldu.")
    finally:
        h.close()


if __name__ == "__main__":
    main()
