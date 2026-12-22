r"""
Sahte 'hid' modulu: gercek Core X V2 olmadan uygulamayi test etmek icin.
Kullanim (proje kokunden, PowerShell):
    $env:PYTHONPATH="test\sahte_hid"; py dist\corex_v2_fan.py --konsol
Davranis: kasa sicakligi olaylari zaman cizelgesiyle gelir (40/41 gidip gelme, 48, 52, sonra 41);
fan hedefe ~3 sn'de yaklasir; SAHTE_KOPMA="bas,bit" (sn) ile baglanti kopmasi taklit edilir.
Gonderilen fan komutlari SAHTE_HID_LOG dosyasina (varsayilan: gecici klasor) yazilir.
"""
import builtins
import os
import tempfile
import time

_T0 = time.time()
OLAYLAR = [(1, 41), (3, 40), (4, 41), (5, 40), (6, 41), (9, 48), (15, 52), (22, 41)]
_k = os.environ.get("SAHTE_KOPMA", "")
KOPMA = tuple(float(x) for x in _k.split(",")) if _k else (1e9, 1e9)
LOG = os.environ.get("SAHTE_HID_LOG", os.path.join(tempfile.gettempdir(), "sahte_hid_komutlar.log"))
_d = {"hedef": 1000, "olc": 1000.0, "son": time.time(), "gonderilen": set(), "cevap": bytes(90)}
_say = builtins.enumerate


def _t():
    return time.time() - _T0


def _kopuk():
    return KOPMA[0] <= _t() < KOPMA[1]


def enumerate(vid=0, pid=0):
    if _kopuk():
        return []
    return [{"interface_number": 0, "path": b"0"}, {"interface_number": 1, "path": b"1"}]


class device:
    def open_path(self, yol):
        self.yol = yol

    def close(self):
        pass

    def set_nonblocking(self, v):
        pass

    def send_feature_report(self, veri):
        if _kopuk():
            raise OSError("kopuk")
        r = bytes(veri[1:])
        assert len(r) == 90
        crc = 0
        for b in r[2:88]:
            crc ^= b
        assert crc == r[88], "CRC hatali"
        c = bytearray(r)
        c[0] = 0x02
        if r[7] == 0x01:
            _d["hedef"] = (r[10] << 8) | r[11]
            with open(LOG, "a") as f:
                f.write(f"{_t():6.1f} SET {_d['hedef']}\n")
        elif r[7] == 0x81:
            simdi = time.time()
            _d["olc"] += (_d["hedef"] - _d["olc"]) * min(1, (simdi - _d["son"]) / 3)
            _d["son"] = simdi
            v = int(_d["olc"])
            c[5], c[10], c[11] = 4, v >> 8, v & 0xFF
        _d["cevap"] = bytes(c)

    def get_feature_report(self, rid, n):
        return list(b"\x00" + _d["cevap"])

    def read(self, n, zaman_asimi=0):
        if _kopuk():
            raise OSError("kopuk")
        bitis = time.time() + zaman_asimi / 1000
        while time.time() < bitis:
            for i, (t, v) in _say(OLAYLAR):
                if t <= _t() and i not in _d["gonderilen"]:
                    _d["gonderilen"].add(i)
                    return [0x05, 0x47, v, 0, 0, 0, 0, 0]
            time.sleep(0.05)
        return []
