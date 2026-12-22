# Core X V2 USB protokolü

Bu notlar, Synapse'in USB trafiği kaydedilerek ve gerçek bir kutuda denenerek
çıkarıldı. Resmi bir belge değildir. "Kayıt" sözcüğü `yakalamalar/`
klasöründeki dosyaları anlatır.

> **Dikkat:** Kutuya sadece burada yazılı komutları gönder. Bilinmeyen sınıf ve
> komutları deneyerek tarama; kutuya zarar verebilir. Fanı durdurma. Yeni bir
> komut arıyorsan önce Synapse'in trafiğini kaydet.

## Arayüzler

USB HID, VID `0x1532`, PID `0x0F51`:

- **MI_00** (usage page 0x0001, usage 0x0006): komutlar, feature report.
  Windows'ta klavye gibi görünür, hidapi ile açılabilir.
- **MI_01** (usage page 0x0001, usage 0x0000): kutunun kendiliğinden gönderdiği
  olaylar (interrupt IN, uç nokta 0x82).

## Çerçeve

90 baytlık feature report, report ID 0 (SET_REPORT `21 09 00 03 00 00 5a 00`).
Cevap GET_REPORT ile okunur.

| Bayt | Anlamı |
|---|---|
| 0 | durum: 0x00 istek, 0x01 meşgul, 0x02 başarılı, 0x03 başarısız, 0x04 zaman aşımı, 0x05 desteklenmiyor |
| 1 | işlem kimliği (Synapse 0x00–0x1E arasında döndürür) |
| 2–3 | kalan paket |
| 4 | protokol |
| 5 | veri boyutu |
| 6 | sınıf |
| 7 | komut |
| 8–87 | argümanlar |
| 88 | CRC: 2–87 arasındaki baytların XOR'u |
| 89 | 0 |

## Komutlar

| İş | Sınıf/komut | Boyut | Argümanlar | Cevap |
|---|---|---|---|---|
| Cihaz modunu oku | 0x00/0x84 | 2 | – | `<mod>` |
| Kontrol moduna al | 0x00/0x04 | 2 | `03 00` | |
| Fan devrini ayarla | 0x0D/0x01 | 6 | `00 06 <rpm yüksek> <rpm düşük>` | |
| Fan devrini oku | 0x0D/0x81 | 6 | `00 06` | 3. ve 4. bayt rpm |
| Fan modunu ayarla | 0x0D/0x02 | 6 | `00 06 <mod>`, 00 = Auto, 01 = Manuel | |
| Fan modunu oku | 0x0D/0x82 | 4 | `00 06 00 00` | `00 06 <mod>` |
| Kasa sıcaklığını oku | 0x0D/0x85 | 80 | hepsi 00 | `01 <°C>` |
| Logo parlaklığı | 0x03/0x03 | 3 | `00 04 <00–FF>` | |
| Logo efekti | 0x03/0x02 | 3 | `00 04 <efekt>`, 00 = sabit, 01 = nefes | |
| Logoyu aç | 0x03/0x00 | 3 | `00 04 01` | |

### Cihaz modu

Kutu mod 0x00'dayken bütün yazmaları 0x03 (başarısız) ile reddeder; okumalar
çalışır. Synapse her açılışta, fan ve ışıktan önce `03 00` gönderir. **Uyku modu
0x00'a döndürür**, bu yüzden uyanınca komutun yeniden gönderilmesi gerekir.

### Fan

- Verilen değer hedef devirdir; hızı kutunun kendi yazılımı ayarlar.
  1000 rpm alt sınırı sadece Synapse'tedir.
- Auto'da kutu, hedefi sıcaklığa göre kendisi değiştirir. Auto'dayken de
  0x0D/0x01 uygulanır. Manuel'de kutu hedefi değiştirmez.
- Fan hedefe yavaş gider: yaklaşık 4 sn bekler, sonra saniyede 15–20 rpm değişir.
- 0x0D/0x81 geçiş sırasında 60 rpm adımlı değerler, hedefe yaklaşınca tam hedefi
  verir. Bunun gerçek ölçüm olup olmadığı kesin değil.

### Kasa sıcaklığı olayı

Sıcaklık değişince kutu MI_01'den `05 47 <°C>` gönderir (`05 47 28` = 40 °C).

### Logo ışığı

Argümanların ilk iki baytı `00 04`tür (04 = logo). Synapse her efekt değişiminde
"efekt" ve "aç" komutlarını iki kez gönderir. Renk komutu görülmedi. Ekran
kapanınca söndürmeyi kutu değil, yazılım yapar.

## Kayıtlar

`yakalamalar/` klasöründeki USBPcap kayıtlarında sadece Core X V2'nin paketleri
var; aynı anda bağlı diğer aygıtların paketleri ve bilgisayar bilgileri çıkarıldı.

| Dosya | İçerik |
|---|---|
| `1_fan_hizi_degisimi.pcapng` | Synapse'te fan devrini değiştirme |
| `2_synapse_bosta.pcapng` | Synapse boşta |
| `3_kasa_sicakligi_41_40.pcapng` | kasa sıcaklığı olayı, 41 → 40 °C |
| `4_isik_wireshark.pcapng` | logo parlaklığı ve efekti |
| `5_synapse_auto.pcapng` | fan modu, Auto ve Manuel |
| `6_synapse_acilis.pcapng` | uykudan sonra Synapse'in açılışı, cihaz modu |

Çözmek için: `py araclar\pcap_coz.py yakalamalar\5_synapse_auto.pcapng`.
Wireshark'ta istekleri `usb.bmRequestType == 0x21` ile süz.

Yeni bir kayıt paylaşmadan önce diğer aygıtların paketlerini çıkar: fare, klavye
ve Bluetooth trafiği kişisel veri içerebilir.
