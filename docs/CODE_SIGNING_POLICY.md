# Code signing policy

[English](#english) · [Türkçe](#türkçe)

## English

**Status:** The released files are **not signed yet**. We plan to apply to the
SignPath Foundation, which signs open source projects for free. If the project is
accepted, this page will say so and carry the following notice:
"Free code signing provided by [SignPath.io](https://signpath.io), certificate by
[SignPath Foundation](https://signpath.org)".

### Team roles

- Committer and reviewer: [teo2622](https://github.com/teo2622)
- Approver: [teo2622](https://github.com/teo2622)

Changes proposed by anyone else are reviewed before they are merged. Every signing
request will be approved by hand.

### What will be signed

- Only the files of this project: the app (`CoreXV2Fan.exe`) and its installer.
- Only files built from the source code in this repository by the
  [build workflow](../.github/workflows/build.yml) on GitHub.

Until then you can compare a file with the SHA-256 value on its Releases page.

### Privacy policy

This program will not transfer any information to other networked systems unless
specifically requested by the user or the person installing or operating it.

The app's window is drawn by Microsoft Edge WebView2, which is part of Windows 11.
If it is missing, the installer downloads it from Microsoft; see the
[Microsoft privacy statement](https://privacy.microsoft.com/privacystatement).

### Changes to your system

The app is installed for the current user only. Starting with Windows can be turned
on or off in the app. How to uninstall it is described in the
[README](../README.md#uninstalling).

---

## Türkçe

**Durum:** Yayınlanan dosyalar **henüz imzalı değil**. Açık kaynak projeleri ücretsiz
imzalayan SignPath Foundation'a başvurmayı planlıyoruz. Proje kabul edilirse bu sayfa
güncellenecek ve şu bilgi eklenecek: "Free code signing provided by
[SignPath.io](https://signpath.io), certificate by
[SignPath Foundation](https://signpath.org)" (ücretsiz imza SignPath.io'dan, sertifika
SignPath Foundation'dan).

### Görevler

- Kodu yazan ve inceleyen: [teo2622](https://github.com/teo2622)
- İmzayı onaylayan: [teo2622](https://github.com/teo2622)

Başkalarının önerdiği değişiklikler eklenmeden önce incelenir. Her imza isteği elle
onaylanacak.

### Neler imzalanacak?

- Sadece bu projenin dosyaları: uygulama (`CoreXV2Fan.exe`) ve kurulum dosyası.
- Sadece bu depodaki kaynak koddan, GitHub'daki
  [derleme akışıyla](../.github/workflows/build.yml) üretilen dosyalar.

O zamana kadar indirdiğiniz dosyayı Releases sayfasındaki SHA-256 değeriyle
karşılaştırabilirsiniz.

### Gizlilik

Bu program, kullanan ya da kuran kişi özellikle istemedikçe başka sistemlere hiçbir
bilgi göndermez.

Uygulama penceresi, Windows 11'in parçası olan Microsoft Edge WebView2 ile çizilir.
Bilgisayarda yoksa kurulum programı onu Microsoft'tan indirir; bkz.
[Microsoft gizlilik bildirimi](https://privacy.microsoft.com/privacystatement).

### Sistemde yapılan değişiklikler

Uygulama sadece geçerli kullanıcı için kurulur. Windows ile başlama, uygulamanın
içinden açılıp kapatılabilir. Nasıl kaldırılacağı [README](../README.md#kaldırma)
dosyasında.
