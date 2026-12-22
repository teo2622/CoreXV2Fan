"""
USBPcap ile alinmis .pcapng dosyasindaki Razer (Core X V2) trafigini cozer.
Wireshark/tshark gerektirmez.

Kullanim:
    py araclar\\pcap_coz.py yakalamalar\\3_kasa_sicakligi_41_40.pcapng
    py araclar\\pcap_coz.py dosya.pcapng --hepsi     (tekrar eden 0x0D/0x81 okumalarini da goster)

Cikti: her USB cihazi (bus.adres) icin Razer 90 baytlik feature report'lar
(SET = bilgisayardan cihaza, CEVAP = cihazdan gelen) ve interrupt paketleri.
"""

import struct
import sys
from collections import Counter


def paketler(yol):
    with open(yol, "rb") as f:
        d = f.read()
    i, arayuzler = 0, []
    while i + 8 <= len(d):
        tur, uzunluk = struct.unpack_from("<II", d, i)
        govde = d[i + 8:i + uzunluk - 4]
        if tur == 1:  # Interface Description Block
            arayuzler.append(struct.unpack_from("<H", govde, 0)[0])
        elif tur == 6:  # Enhanced Packet Block
            iid, ust, alt, yakalanan, _ = struct.unpack_from("<IIIII", govde, 0)
            if arayuzler[iid] == 249:  # LINKTYPE_USBPCAP
                yield ((ust << 32) | alt) / 1e6, govde[20:20 + yakalanan]
        i += uzunluk


def coz(yol, hepsi=False):
    t0 = None
    sayac = Counter()
    for ts, p in paketler(yol):
        t0 = ts if t0 is None else t0
        bl, _irp, _st, _fn, info, bus, adres, ep, transfer, _dl = struct.unpack_from("<HQIHBHHBBI", p, 0)
        veri = p[bl:]
        cihaz = f"{bus}.{adres}"
        yon_cihazdan = info & 1
        zaman = f"{ts - t0:7.2f}s"
        if transfer == 1 and yon_cihazdan and veri:  # interrupt IN (fare hareketleri vb. --hepsi ile)
            if veri[:2] != b"\x05\x47" and not hepsi:
                continue
            print(f"{zaman} {cihaz} INT ep=0x{ep:02x}  {veri[:16].hex(' ')}"
                  + (f"   <- kasa sicakligi {veri[2]} C" if veri[:2] == b"\x05\x47" else ""))
            continue
        if transfer != 2:
            continue
        sahne = p[27] if bl >= 28 else None
        if sahne == 0 and not yon_cihazdan and len(veri) >= 8 + 90 and veri[0] == 0x21 and veri[1] == 0x09:
            r = veri[8:98]
            etiket = "SET  "
        elif yon_cihazdan and len(veri) >= 90 and veri[-90:][6] in (0x0D, 0x0F, 0x00, 0x02, 0x03, 0x05, 0x07):
            r = veri[-90:]
            etiket = "CEVAP"
        else:
            continue
        anahtar = (cihaz, etiket, r[6], r[7])
        sayac[anahtar] += 1
        if not hepsi and (r[6], r[7]) == (0x0D, 0x81) and sayac[anahtar] > 2:
            continue
        print(f"{zaman} {cihaz} {etiket} durum=0x{r[0]:02x} tid=0x{r[1]:02x} sinif=0x{r[6]:02x} "
              f"komut=0x{r[7]:02x} boyut={r[5]} arg={r[8:8 + min(16, max(r[5], 4))].hex(' ')}" + (" ..." if r[5] > 16 else ""))
    print("\nOzet (cihaz, tur, sinif, komut): adet")
    for k, v in sorted(sayac.items()):
        print(f"  {k[0]} {k[1]} 0x{k[2]:02x}/0x{k[3]:02x}: {v}")


if __name__ == "__main__":
    if len(sys.argv) < 2:
        print(__doc__)
    else:
        coz(sys.argv[1], "--hepsi" in sys.argv)
