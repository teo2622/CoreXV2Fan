# Core X V2 Fan

[English](#english) · [Türkçe](#türkçe)

> **Status:** Version 2.0 has been tested on a real Core X V2 with an AMD Radeon
> RX 9070 XT and a Noctua NF-A12x25 G2 fan. NVIDIA cards, the enclosure's own fan and
> the portable version have not been tested yet.
>
> **Durum:** Sürüm 2.0, gerçek bir Core X V2'de AMD Radeon RX 9070 XT ve Noctua
> NF-A12x25 G2 fanla denendi. NVIDIA kartlar, kutunun kendi fanı ve taşınabilir
> sürüm henüz denenmedi.

---

## English

A small Windows app that controls the fan and the logo light of the Razer
Core X V2 external graphics enclosure. It runs in the tray and drives the fan
along a curve you draw.

<img src="docs/screenshots/main_en.png" width="760" alt="Main screen: temperatures, fan speed and the editable fan curve">

**This is not an official tool.** It is not affiliated with or supported by
Razer Inc. Razer and Synapse are trademarks of Razer Inc.

I made this app for myself with Claude Code and had no plans to publish it. But
since it was already done, I decided to share it on GitHub so that others can use
it too.

### What it does

- Sets the fan speed from the case temperature, the GPU temperature, or
  whichever of the two asks for the higher speed.
- Built-in profiles: Quiet, Balanced, Performance. You can make your own and
  import or export them as files.
- Sets the brightness and effect (static / breathing) of the logo light, and can
  turn it off when the display turns off.
- Shows GPU temperature, power, voltage, clock and load (whichever your driver
  provides).
- Built-in themes, your own colors and background pattern; Turkish and English
  interface.

The app doesn't connect to the internet and doesn't send any data.

### Screenshots

The values in the screenshots are examples.

**Built-in themes:** Classic, Frost, Amethyst, Paper

<img src="docs/screenshots/themes_en.png" width="760" alt="The main screen in the four built-in themes">

**Logo light**

<img src="docs/screenshots/light_en.png" width="760" alt="Light section: brightness, effect and turning off with the display">

### What is supported

- **Enclosure:** Razer Core X V2 only. Other Core models are not supported.
- **Windows:** Windows 11, 64-bit (x64).
- **Graphics card:** AMD and NVIDIA. NVIDIA support is written but **has not
  been tested** on a real card. On NVIDIA cards the hot spot and memory
  temperatures and the voltage are not read; the curve uses the core
  temperature. If the card can't be read, the fan follows the case temperature
  only.

### Fan limits and responsibility

| Settings > Fan > Fan type | Speed range |
|---|---|
| Noctua NF-A12x25 (default) | 400–1800 rpm |
| The box's own fan | 1000–2800 rpm |
| Custom | you enter the limits, within 300–2800 rpm |

- The app never stops the fan and never sets it below 300 rpm.
- Pick the right fan type when the app asks on first start. A lower speed means
  less cooling; check your temperatures under load. Until you answer, the fan never
  goes below 1000 rpm; if you skip the question, "The box's own fan" is chosen.
- **Replacing the fan in the enclosure is your own responsibility.** It may
  affect the enclosure's warranty. The app is provided as is, without warranty
  (see [LICENSE](LICENSE)).

### Installation

There are two ways; the files are in the **Releases** section of the project's
GitHub page:

- **Installer:** `CoreXV2Fan_2.0.1_x64-setup.exe`. It doesn't ask for
  administrator rights and installs to `%LOCALAPPDATA%\Programs\CoreXV2Fan`.
- **Portable version:** `CoreXV2Fan_2.0.1_portable.zip`. Extract the zip
  to a permanent folder and run
  `CoreXV2Fan.exe` from it; nothing is installed. The other files are the license
  texts. It still keeps its settings in `%APPDATA%\CoreXV2Fan`. If you turn on
  "Start with Windows", the current location of the exe is saved; if you move the
  folder later, turn the setting off and on again.

**SmartScreen warning:** The files are not digitally signed, so Windows may say
"Windows protected your PC". If you downloaded the file from this project's
Releases page, you can continue with **More info > Run anyway**. If you're not
sure, build it from source.

**WebView2:** The app's window is drawn by Microsoft Edge WebView2, which comes
with Windows 11. Only if it is missing, the installer downloads it from
Microsoft. That is the only possible download, and it is done by the installer,
not by the app. The portable version doesn't download WebView2.

**Updating:** First close the app with **Exit** in its tray menu, so that the fan is
handed back to the enclosure. Then run the new installer (for the portable version,
replace the files in its folder) and open the app again. You don't need to
uninstall the old version.
The app doesn't check for new versions.

**Coming from version 1.1:** Close 1.1 from its tray menu, then run the
installer. When you close it from the tray, 1.1 leaves the fan at a fixed speed
(1000 rpm by default). If it is still running, the installer force-closes it and the
fan stays at its last speed. Either way the fan does not react to temperature until
2.0 is open. **So open 2.0 right after installing.** Your settings and profiles are
carried over on first start; the old settings file is kept as `ayarlar_v1.json`.
The old exe stays in the install folder as `CoreXV2Fan_v1.exe.bak`. If the
installation fails halfway, the installer tries to put the old exe back and tells
you the result. LibreHardwareMonitor is no longer needed.

### Using it together with Razer Synapse

If you don't use Synapse at all, close it and stop it from starting with Windows.

If you use Synapse for other devices, such as a mouse or keyboard, it can stay
open. Synapse doesn't let you remove its Core X V2 module while the enclosure is
connected; this is how you stop it from controlling the fan:

1. Open **Core X V2** in Synapse.
2. Under **Fan Control**, choose **Auto (Default)**.

With this setting we saw Synapse only read the fan, not write to it. If the
fan still drifts to another speed while Synapse is running, the app first applies its
own speed once more. If the conflict continues, it stops writing to the fan and tells you in
its window. After fixing the setting in Synapse, press **Try again**, or close
Synapse.

### Good to know

- The app asks for the case temperature when it connects and then every 30 seconds;
  the enclosure also reports changes on its own. If it doesn't answer, the first
  value may take a few minutes. Until then the GPU curve is used
  if the GPU can be read; if not, the fan runs at Settings > Fan > **Speed without
  temperatures** (1000 rpm by default).
- If the enclosure stops accepting fan commands for a while (for example after
  sleep), the app says so in its window and keeps trying until they are accepted.
- When the app closes, the fan goes back to the enclosure's own control (Auto) by
  default. You can change this in Settings > Fan.
- This only happens when the app closes normally. If it crashes or is ended from
  Task Manager, the fan stays in manual mode at its last speed and doesn't speed up
  when temperatures rise. Open the app again.

### Where are the settings?

In `%APPDATA%\CoreXV2Fan`:

- `ayarlar.json`: settings and profiles
- `gunluk.txt`: the log; useful when reporting a problem

### Uninstalling

1. Close the app with **Exit** in its tray menu, so that the fan is released the
   way you chose in the settings.
2. Windows **Settings > Apps > Installed apps > CoreXV2Fan > Uninstall**.

Uninstalling removes the app, its "Start with Windows" entry and, if there is one,
the backup of 1.1 (`CoreXV2Fan_v1.exe.bak`). If you want to go back to 1.1, copy
that file somewhere else first. Your settings
stay in `%APPDATA%\CoreXV2Fan`; delete that folder yourself if you don't want
them. The "Delete the application data" box in the uninstaller only clears the
window's cache, not this folder.

For the portable version, turn off "Start with Windows", exit the app, then
delete its folder.

### Building from source

You need Windows 11 x64, [Rust](https://rustup.rs) (stable, MSVC) and the Visual
Studio Build Tools ("Desktop development with C++"). Node is not needed.

```powershell
cargo install tauri-cli --version "^2" --locked
cargo test --workspace
cargo tauri build
```

- Installer: `target\release\bundle\nsis\CoreXV2Fan_2.0.1_x64-setup.exe`
- To make the release packages (installer and portable zip) with one command:

  ```powershell
  powershell -ExecutionPolicy Bypass -File tools\package.ps1
  ```

  The script removes your PC's folder paths from the exe. A plain `cargo tauri build`
  leaves them in, including your Windows user name.

The first build downloads NSIS, which creates the installer.

The enclosure's USB commands are in [docs/PROTOCOL.md](docs/PROTOCOL.md). The keys
in the settings, profile and theme files are Turkish; they stay that way so that existing
files keep working.

### Code signing policy

The files are not signed yet. Who will sign what and how, and the privacy policy:
[Code signing policy](docs/CODE_SIGNING_POLICY.md).

### License

The app is licensed under [MIT](LICENSE). Background patterns are from Pattern
Monster (MIT), the font is Saira (SIL OFL 1.1). Full list:
[THIRD_PARTY.md](THIRD_PARTY.md); license texts:
[THIRD_PARTY_LICENSES.txt](THIRD_PARTY_LICENSES.txt).

---

## Türkçe

Razer Core X V2 harici ekran kartı kutusunun fanını ve logo ışığını yöneten
küçük bir Windows uygulaması. Tepside çalışır ve fanı, sizin çizdiğiniz eğriye
göre döndürür.

<img src="docs/screenshots/main_tr.png" width="760" alt="Ana ekran: sıcaklıklar, fan devri ve düzenlenebilir fan eğrisi">

**Bu resmi bir araç değildir.** Razer Inc. ile ilgisi yoktur ve Razer
tarafından desteklenmez. Razer ve Synapse, Razer Inc.'in markalarıdır.

Bu uygulamayı Claude Code ile kendim için yaptım, yayınlamak gibi bir düşüncem
yoktu. Ama hazır yapmışken GitHub'da paylaşayım, başkaları da kullanabilsin dedim.

### Ne yapar?

- Fan devrini kasa sıcaklığına, GPU sıcaklığına ya da hangisi daha yüksek devir
  istiyorsa ona göre ayarlar.
- Hazır profiller: Sessiz, Dengeli, Performans. Kendi profillerinizi oluşturup
  dosya olarak içe ve dışa aktarabilirsiniz.
- Logo ışığının parlaklığını ve efektini (sabit / nefes) ayarlar, isterseniz
  ekran kapanınca söndürür.
- GPU sıcaklığı, güç, voltaj, saat ve yük değerlerini gösterir (sürücünüz
  hangilerini veriyorsa).
- Hazır temalar, kendi renkleriniz ve arka plan deseniniz; Türkçe ve İngilizce arayüz.

Uygulama internete bağlanmaz ve veri göndermez.

### Görüntüler

Görüntülerdeki değerler örnektir.

**Hazır temalar:** Klasik, Buz, Ametist, Kağıt

<img src="docs/screenshots/themes_tr.png" width="760" alt="Ana ekranın dört hazır temadaki görünümü">

**Logo ışığı**

<img src="docs/screenshots/light_tr.png" width="760" alt="Işık bölümü: parlaklık, efekt ve ekran kapanınca söndürme">

### Neler destekleniyor?

- **Kutu:** sadece Razer Core X V2. Diğer Core modelleri desteklenmez.
- **Windows:** Windows 11, 64 bit (x64).
- **Ekran kartı:** AMD ve NVIDIA. NVIDIA desteği yazıldı ama gerçek bir kartla
  **denenmedi**. NVIDIA kartlarda hot spot ve bellek sıcaklığı ile voltaj
  okunmaz; eğri çekirdek sıcaklığını kullanır. Kart okunamazsa fan sadece kasa
  sıcaklığına göre döner.

### Fan sınırları ve sorumluluk

| Ayarlar > Fan > Fan tipi | Devir aralığı |
|---|---|
| Noctua NF-A12x25 (varsayılan) | 400–1800 rpm |
| Kutunun kendi fanı | 1000–2800 rpm |
| Özel | 300–2800 rpm arasında, sınırları siz girersiniz |

- Uygulama fanı hiçbir zaman durdurmaz ve 300 rpm'in altına ayarlamaz.
- İlk açılışta sorulan fan tipini doğru seçin. Düşük devir daha az soğutma
  demektir; yük altında sıcaklıkları kontrol edin. Soruyu cevaplayana kadar fan
  1000 rpm'in altına inmez; atlarsanız "Kutunun kendi fanı" seçilir.
- **Kutunun fanını değiştirmek sizin sorumluluğunuzdadır.** Kutunun garantisini
  etkileyebilir. Uygulama garanti verilmeden, olduğu gibi sunulur
  (bkz. [LICENSE](LICENSE)).

### Kurulum

İki yol var; dosyalar projenin GitHub sayfasındaki **Releases** bölümünde:

- **Kurulum dosyası:** `CoreXV2Fan_2.0.1_x64-setup.exe`. Yönetici izni istemez,
  `%LOCALAPPDATA%\Programs\CoreXV2Fan` klasörüne kurar.
- **Taşınabilir sürüm:** `CoreXV2Fan_2.0.1_portable.zip`. Zip'i kalıcı bir
  klasöre çıkarın ve içindeki `CoreXV2Fan.exe`yi çalıştırın; kurulum gerekmez. Diğer
  dosyalar lisans metinleridir. Ayarlarınızı yine `%APPDATA%\CoreXV2Fan` klasöründe
  tutar. "Windows açılınca başlat"ı açarsanız exe'nin o anki yeri kaydedilir;
  klasörü sonra taşırsanız ayarı kapatıp yeniden açın.

**SmartScreen uyarısı:** Dosyalar dijital olarak imzalı değil. Windows bu yüzden
"Windows kişisel bilgisayarınızı korudu" diyebilir. Dosyayı bu projenin Releases
sayfasından indirdiyseniz **Ek bilgi > Yine de çalıştır** ile devam edebilirsiniz.
Emin değilseniz kaynaktan kendiniz derleyin.

**WebView2:** Uygulama penceresi Microsoft Edge WebView2 ile çizilir; Windows
11'de hazır gelir. Sadece bilgisayarda yoksa kurulum programı onu Microsoft'tan
indirir. Olabilecek tek indirme budur ve onu uygulama değil, kurulum programı
yapar. Taşınabilir sürüm WebView2 indirmez.

**Güncelleme:** Önce uygulamayı tepsi menüsündeki **Çıkış** ile kapatın; böylece fan
kutuya bırakılır. Sonra yeni kurulum dosyasını çalıştırın (taşınabilir sürümde
klasördeki dosyaları yenileriyle değiştirin) ve uygulamayı yeniden açın. Eskisini
kaldırmanız gerekmez. Uygulama yeni sürüm olup olmadığını kendisi denetlemez.

**Sürüm 1.1'den geçiş:** Önce 1.1'i tepsi menüsünden kapatın, sonra kurulumu
çalıştırın. Tepsiden kapatılan 1.1 fanı sabit bir devirde bırakır (varsayılan 1000 rpm).
Açık kalırsa kurulum onu zorla kapatır ve fan son devrinde kalır. İki durumda da
fan, 2.0 açılana kadar sıcaklığa tepki vermez. **Bu yüzden kurulum biter bitmez
2.0'ı açın.** Ayarlarınız ve profilleriniz ilk açılışta
taşınır; eski ayar dosyası `ayarlar_v1.json` olarak saklanır. Eski exe, kurulum
klasöründe `CoreXV2Fan_v1.exe.bak` adıyla durur. Kurulum yarıda hata verirse eski
exe'yi yerine koymaya çalışır ve sonucu söyler. LibreHardwareMonitor artık gerekmez.

### Razer Synapse ile birlikte kullanmak

Synapse'i hiç kullanmıyorsanız kapatın ve Windows ile başlamasını engelleyin.

Synapse'i fare, klavye gibi başka cihazlar için kullanıyorsanız açık kalabilir.
Synapse, kutu bağlıyken Core X V2 bölümünü kaldırmanıza izin vermez; fanı
yönetmesini şöyle bıraktırabilirsiniz:

1. Synapse'te **Core X V2** cihazını açın.
2. **Fan Control** bölümünde **Auto (Default)** seçin.

Bu ayarda Synapse'in fana yazmadığını, sadece okuduğunu gördük. Synapse
açıkken fan yine de başka bir devre giderse uygulama önce kendi devrini bir kez
yeniden uygular. Çakışma sürerse fana yazmayı bırakır ve bunu pencerede söyler.
Synapse'i düzelttikten sonra **Tekrar dene**'ye basın ya da Synapse'i kapatın.

### Bilmeniz iyi olur

- Uygulama kasa sıcaklığını kutuya bağlanınca ve sonra 30 saniyede bir sorar; kutu
  değişiklikleri kendisi de bildirir. Kutu soruya cevap vermezse ilk değerin
  gelmesi birkaç dakika sürebilir. O sırada GPU okunabiliyorsa GPU
  eğrisi kullanılır; okunamıyorsa fan Ayarlar > Fan > **Sıcaklık yokken devir**
  değerinde döner (varsayılan 1000 rpm).
- Kutu bir süre fan komutlarını kabul etmezse (örneğin uykudan sonra) uygulama
  bunu pencerede söyler ve kabul edilene kadar denemeyi sürdürür.
- Uygulama kapanınca fan, varsayılan olarak kutunun kendi yönetimine (Auto)
  bırakılır. Bunu Ayarlar > Fan'dan değiştirebilirsiniz.
- Bu sadece uygulama normal kapandığında olur. Uygulama çökerse ya da Görev
  Yöneticisi'nden sonlandırılırsa fan elle yönetimde ve son devrinde kalır;
  sıcaklık artsa da hızlanmaz. Uygulamayı yeniden açın.

### Ayarlar nerede?

`%APPDATA%\CoreXV2Fan` klasöründe:

- `ayarlar.json`: ayarlar ve profiller
- `gunluk.txt`: günlük; sorun bildirirken işe yarar

### Kaldırma

1. Uygulamayı tepsi menüsündeki **Çıkış** ile kapatın. Böylece fan, seçtiğiniz
   kapanış ayarına göre bırakılır.
2. Windows **Ayarlar > Uygulamalar > Yüklü uygulamalar > CoreXV2Fan > Kaldır**.

Kaldırma, uygulamayı, "Windows açılınca başlat" kaydını ve varsa 1.1'in yedeğini
(`CoreXV2Fan_v1.exe.bak`) siler. 1.1'e dönmek isterseniz o dosyayı önce başka bir
yere kopyalayın. Ayarlarınız
`%APPDATA%\CoreXV2Fan` klasöründe kalır; onları da istemiyorsanız klasörü kendiniz
silin. Kaldırma penceresindeki "Uygulama verilerini sil" kutusu bu klasörü değil,
sadece pencerenin önbelleğini siler.

Taşınabilir sürümde önce "Windows açılınca başlat"ı kapatın, uygulamadan çıkın, sonra
klasörünü silin.

### Kaynaktan derleme

Gerekenler: Windows 11 x64, [Rust](https://rustup.rs) (stable, MSVC) ve
Visual Studio Build Tools ("C++ ile masaüstü geliştirme"). Node gerekmez.

```powershell
cargo install tauri-cli --version "^2" --locked
cargo test --workspace
cargo tauri build
```

- Kurulum dosyası: `target\release\bundle\nsis\CoreXV2Fan_2.0.1_x64-setup.exe`
- Yayın paketlerini (kurulum dosyası ve taşınabilir zip) tek komutla üretmek için:

  ```powershell
  powershell -ExecutionPolicy Bypass -File tools\package.ps1
  ```

  Betik, bilgisayarınızın klasör yollarını exe'den temizler. Düz `cargo tauri build`
  çıktısında bu yollar, Windows kullanıcı adınızla birlikte kalır.

İlk derleme, kurulum dosyasını üreten NSIS'i indirir.

Kutunun USB komutları [docs/PROTOCOL.md](docs/PROTOCOL.md) dosyasında (İngilizce).
Kod İngilizce; ayar, profil ve tema dosyalarındaki alan adları ise eski dosyalar
çalışmaya devam etsin diye Türkçe kaldı.

### İmza politikası (Code signing policy)

Dosyalar henüz imzalı değil. Kimin neyi, nasıl imzalayacağı ve gizlilik bilgisi:
[Code signing policy](docs/CODE_SIGNING_POLICY.md#türkçe).

### Lisans

Uygulama [MIT](LICENSE) lisanslıdır. Arka plan desenleri Pattern Monster (MIT),
yazı tipi Saira (SIL OFL 1.1). Tam liste: [THIRD_PARTY.md](THIRD_PARTY.md);
lisans metinleri: [THIRD_PARTY_LICENSES.txt](THIRD_PARTY_LICENSES.txt).
