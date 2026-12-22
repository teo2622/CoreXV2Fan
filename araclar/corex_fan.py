"""
Razer Core X V2 - fan hizi test araci

Synapse'ten yakalanan komut:
    sinif 0x0D, komut 0x01, arguman: 00 06 <RPM yuksek bayt> <RPM dusuk bayt>
    (okuma icin ayni sinif, komut 0x81)

Kullanim (Synapse'i once sistem tepsisinden tamamen kapat):
    py corex_fan.py oku            -> fanin su anki durumunu okur (hicbir sey degistirmez)
    py corex_fan.py ayarla 800     -> fani 800 rpm'e ayarlar, sonra 10 sn boyunca okur
    py corex_fan.py ayarla 1000    -> Synapse'in en dusuk degerine geri doner

Guvenlik: 300-1800 rpm disindaki degerler reddedilir.
Synapse'i yeniden actiginda kendi ayarini tekrar uygular.
"""

import sys
import time

VID = 0x1532
PID = 0x0F51  # Razer Core X V2
MIN_RPM = 300
MAX_RPM = 1800

DURUM = {
    0x00: "yeni",
    0x01: "mesgul",
    0x02: "BASARILI",
    0x03: "BASARISIZ",
    0x04: "zaman asimi",
    0x05: "DESTEKLENMIYOR",
}


def rapor_olustur(sinif, komut, argumanlar, tid=0x00):
    """Razer'in 90 baytlik feature report'unu olusturur."""
    r = bytearray(90)
    r[0] = 0x00          # durum (istekte hep 0)
    r[1] = tid           # islem kimligi
    r[2] = 0x00          # kalan paket (2 bayt)
    r[3] = 0x00
    r[4] = 0x00          # protokol
    r[5] = 6             # veri boyutu (Synapse hep 6 gonderiyor)
    r[6] = sinif
    r[7] = komut
    for i, b in enumerate(argumanlar):
        r[8 + i] = b
    crc = 0
    for b in r[2:88]:
        crc ^= b
    r[88] = crc
    r[89] = 0x00
    return bytes(r)


def cihazi_ac():
    import hid

    adaylar = [d for d in hid.enumerate(VID, PID) if d.get("interface_number") == 0]
    if not adaylar:
        sys.exit("Core X V2 (arayuz 0) bulunamadi. Kutu bagli ve acik mi?")
    h = hid.device()
    h.open_path(adaylar[0]["path"])
    return h


def gonder_ve_oku(h, rapor):
    h.send_feature_report(b"\x00" + rapor)  # basta rapor kimligi 0
    for _ in range(20):
        time.sleep(0.05)
        cevap = bytes(h.get_feature_report(0, 91))
        if len(cevap) == 91:
            cevap = cevap[1:]  # rapor kimligini at
        durum = cevap[0]
        if durum != 0x01:  # mesgul degilse cevap hazir
            return cevap
    return cevap


def cevabi_yaz(cevap):
    durum = cevap[0]
    print(f"  Durum   : 0x{durum:02x} ({DURUM.get(durum, '?')})")
    print(f"  Komut   : sinif 0x{cevap[6]:02x}, id 0x{cevap[7]:02x}")
    print(f"  Arguman : {cevap[8:16].hex(' ')}")
    rpm = (cevap[10] << 8) | cevap[11]
    print(f"  Bayt 2-3 sayi olarak: {rpm}")


def oku(h):
    return gonder_ve_oku(h, rapor_olustur(0x0D, 0x81, [0x00, 0x06]))


def ayarla(h, rpm):
    return gonder_ve_oku(h, rapor_olustur(0x0D, 0x01, [0x00, 0x06, rpm >> 8, rpm & 0xFF]))


def main():
    if len(sys.argv) < 2 or sys.argv[1] not in ("oku", "ayarla"):
        print(__doc__)
        return

    h = cihazi_ac()
    try:
        if sys.argv[1] == "oku":
            print("Okuma cevabi:")
            cevabi_yaz(oku(h))
            return

        if len(sys.argv) < 3 or not sys.argv[2].isdigit():
            sys.exit("Ornek: py corex_fan.py ayarla 800")
        rpm = int(sys.argv[2])
        if not MIN_RPM <= rpm <= MAX_RPM:
            sys.exit(f"Guvenlik icin {MIN_RPM}-{MAX_RPM} rpm arasi bir deger gir.")

        print(f"{rpm} rpm gonderiliyor...")
        cevabi_yaz(ayarla(h, rpm))

        print("\n10 saniye boyunca okuma yapiliyor:")
        for i in range(10):
            time.sleep(1)
            c = oku(h)
            print(f"  {i + 1:2d} sn: arguman {c[8:16].hex(' ')}  -> {(c[10] << 8) | c[11]}")
    finally:
        h.close()


if __name__ == "__main__":
    main()
