; Core X V2 Fan - NSIS kurulum kancalari (tauri.conf.json > bundle.windows.nsis.installerHooks)
;
; Tauri'nin sablonuna gore yazildi: tauri-bundler 2.11.1 (tauri-cli 2.13.1),
; src/bundle/windows/nsis/installer.nsi. Tauri guncellenince asagidaki varsayimlari
; sablonda yeniden kontrol et.
;
; Ne yapar:
;  1. Varsayilan kurulum yeri: %LOCALAPPDATA%\Programs\CoreXV2Fan (sablonunki
;     %LOCALAPPDATA%\CoreXV2Fan). /D= ile verilen ya da onceki kurulumun yeri degismez.
;  2. Sablonun "once eskisini kaldir" sayfasini atlar; yeni surum her zaman ustune kurulur.
;     Sayfa 1.1'in "CoreXV2Fan.exe --kaldir" komutunu, 2.x'te de Run kaydini silen
;     uninstall.exe'yi calistirirdi.
;  3. Kurulu olan 1.1 ise: kapatir, exe'sini CoreXV2Fan_v1.exe.bak yapar. Kurulum bundan
;     sonra basarisiz olursa .bak yerine konur (.onInstFailed).
;  4. 1.1'in kisayollarini ve (varsa) Run kaydini 2.0'a cevirir.
;  5. Gercek kaldirmada .bak dosyasini ve uygulamanin tema renkli simgelerini de siler.
;  6. Windows'a exe'nin degistigini bildirir; yoksa masaustu ve gorev cubugu onceki surumun
;     simgesini onbellekten gostermeye devam eder.
;
; Yapmadigi: %APPDATA%\CoreXV2Fan (ayarlar, gunluk) hicbir yerde silinmez. Run kaydini
; gercek kaldirmada sablon kendisi siler ("Section Uninstall", $UpdateMode <> 1).
;
; Bu dosya sablonun basinda, "Var" ve "!define" satirlarindan once okunur. Bu yuzden
; sablonun degiskenleri ($CmdLineInstallDir gibi) sadece makrolarin icinde kullanilabilir;
; makrolar sonradan acilir.

; 1.1'in sabit kurulum yeri (src/arka_uc.py, KURULUM_DIZIN) ve 2.x'in varsayilani
; (sadece deneme betikleri baska bir klasor verir)
!ifndef COREX_DIZIN
  !define COREX_DIZIN "$LOCALAPPDATA\Programs\CoreXV2Fan"
!endif
!define COREX_EXE "${COREX_DIZIN}\CoreXV2Fan.exe"
!define COREX_YEDEK "CoreXV2Fan_v1.exe.bak"
!define COREX_YEDEK_YOL "${COREX_DIZIN}\${COREX_YEDEK}"
!define COREX_ESKI_KISAYOL "Core X V2 Fan.lnk"
!define COREX_KAYIT "Software\Microsoft\Windows\CurrentVersion\Uninstall\CoreXV2Fan"
!define COREX_RUN "Software\Microsoft\Windows\CurrentVersion\Run"

; .onGUIInit'in sonunda cagrilir: .onInit'ten sonra, ilk sayfadan once
!define MUI_CUSTOMFUNCTION_GUIINIT CoreXPencereAcilirken

Var CoreXEskiKayit ; kaldirma kaydi 1.1'in ise 1
Var CoreXKayitKb   ; 1.1'in kayittaki boyutu (KB)
Var CoreXExeTur    ; COREX_EXE: 0 yok, 1 surumu 2 ya da ustu, 2 surum bilgisi yok ya da eski
Var CoreXGercek11  ; COREX_EXE'nin saglam bir 1.1 oldugu kesinse 1
Var CoreXYedekHata ; 1.1 yedeklenemediyse 1
Var CoreXGeriAl    ; kurulum basarisiz olursa .bak yerine konacaksa 1
Var CoreXGeriSonuc ; 1 geri konuldu, 2 konulamadi, 0 yapilacak bir sey yoktu
Var CoreXYol
Var CoreXBoyut
Var CoreXBoyut2
Var CoreXSurumUst
Var CoreXSurumAlt
Var CoreXPid
Var CoreXDosya
Var CoreXMetin
Var CoreXKonum
Var CoreXParca
Var CoreXBulundu

; oturum.json'daki ({"url": "...", "pid": 1234}) surec numarasini $CoreXPid'e yazar;
; dosya yoksa ya da numara okunamazsa bos birakir.
Function CoreXPidOku
  StrCpy $CoreXPid ""
  ClearErrors
  FileOpen $CoreXDosya "$APPDATA\CoreXV2Fan\oturum.json" r
  IfErrors bitti
  FileRead $CoreXDosya $CoreXMetin
  FileClose $CoreXDosya

  StrCpy $CoreXKonum 0
  ara:
    StrCpy $CoreXParca $CoreXMetin 6 $CoreXKonum
    StrCmp $CoreXParca "" bitti
    StrCmp $CoreXParca '"pid":' bulundu
    IntOp $CoreXKonum $CoreXKonum + 1
    Goto ara

  bulundu:
  IntOp $CoreXKonum $CoreXKonum + 6
  rakam:
    StrCpy $CoreXParca $CoreXMetin 1 $CoreXKonum
    IntOp $CoreXKonum $CoreXKonum + 1
    StrCmp $CoreXParca " " rakam
    StrCmp $CoreXParca "" bitti
    ${StrLoc} $CoreXBulundu "0123456789" $CoreXParca ">"
    StrCmp $CoreXBulundu "" bitti
    StrCpy $CoreXPid "$CoreXPid$CoreXParca"
    Goto rakam

  bitti:
  ClearErrors
FunctionEnd

; Yigindaki yolun bayt boyutunu $CoreXBoyut'a yazar; dosya yoksa ya da okunamazsa bos.
Function CoreXBoyutOku
  Pop $CoreXYol
  StrCpy $CoreXBoyut ""
  ClearErrors
  FileOpen $CoreXDosya $CoreXYol r
  ${IfNot} ${Errors}
    FileSeek $CoreXDosya 0 END $CoreXBoyut
    FileClose $CoreXDosya
  ${EndIf}
  ClearErrors
FunctionEnd

; Kaldirma kaydi 1.1'in mi ("CoreXV2Fan.exe" --kaldir) ve 1.1 hangi boyutu yazmis?
; (src/kurulum_govde.py, kayit_ekle: EstimatedSize = exe boyutu // 1024)
Function CoreXKayitOku
  StrCpy $CoreXEskiKayit 0
  StrCpy $CoreXKayitKb ""
  ReadRegStr $CoreXMetin HKCU "${COREX_KAYIT}" "UninstallString"
  StrCpy $CoreXParca $CoreXMetin "" -8
  ${If} $CoreXParca == "--kaldir"
    StrCpy $CoreXEskiKayit 1
    ReadRegDWORD $CoreXKayitKb HKCU "${COREX_KAYIT}" "EstimatedSize"
  ${EndIf}
  ClearErrors
FunctionEnd

; COREX_EXE nedir? 1.1'in (PyInstaller) surum bilgisi yok, 2.x'inki 2.0.0.0 ve sonrasi.
; Yarim kalmis bir kopyanin da surum bilgisi okunamaz; onu 1.1'den ayirmak icin boyut,
; 1.1'in kendi kaydettigi boyutla karsilastirilir.
Function CoreXExeBak
  StrCpy $CoreXExeTur 0
  StrCpy $CoreXGercek11 0
  ${If} ${FileExists} "${COREX_EXE}"
    StrCpy $CoreXExeTur 2
    ClearErrors
    GetDLLVersion "${COREX_EXE}" $CoreXSurumUst $CoreXSurumAlt
    ${IfNot} ${Errors}
      IntOp $CoreXSurumUst $CoreXSurumUst >> 16
      ${If} $CoreXSurumUst >= 2
        StrCpy $CoreXExeTur 1
      ${EndIf}
    ${EndIf}
    ClearErrors

    ${If} $CoreXExeTur = 2
    ${AndIf} $CoreXEskiKayit = 1
      Push "${COREX_EXE}"
      Call CoreXBoyutOku
      ${If} $CoreXBoyut != ""
        IntOp $CoreXBoyut $CoreXBoyut / 1024
        ${If} $CoreXBoyut == $CoreXKayitKb
          StrCpy $CoreXGercek11 1
        ${EndIf}
      ${EndIf}
    ${EndIf}
  ${EndIf}
FunctionEnd

; Yeni exe kopyalanmadan once 1.1'i .bak yapar. Var olan .bak ancak eldeki exe'nin saglam
; bir 1.1 oldugu kesinse degistirilir; onceki bir deneme yarida kaldiysa saglam olan odur.
Function CoreXYedekle
  StrCpy $CoreXYedekHata 0
  StrCpy $CoreXGeriAl 0

  ${If} $CoreXExeTur = 2
    ${If} $CoreXGercek11 = 1
      Delete "${COREX_YEDEK_YOL}"
    ${EndIf}

    ${If} ${FileExists} "${COREX_YEDEK_YOL}"
      ${If} $CoreXGercek11 = 1
        StrCpy $CoreXYedekHata 1 ; eski .bak silinemedi
      ${ElseIf} $CoreXEskiKayit = 1
        StrCpy $CoreXGeriAl 1 ; exe yarim, .bak saglam
      ${EndIf}
      ClearErrors
      Return
    ${EndIf}

    ClearErrors
    Rename "${COREX_EXE}" "${COREX_YEDEK_YOL}"
    ${If} ${Errors}
      ; Adi degistirilemiyorsa kopyasi alinir ve boyutuna bakilir
      Push "${COREX_EXE}"
      Call CoreXBoyutOku
      StrCpy $CoreXBoyut2 $CoreXBoyut
      CopyFiles /SILENT "${COREX_EXE}" "${COREX_YEDEK_YOL}"
      Push "${COREX_YEDEK_YOL}"
      Call CoreXBoyutOku
      ${If} $CoreXBoyut == ""
      ${OrIf} $CoreXBoyut != $CoreXBoyut2
        Delete "${COREX_YEDEK_YOL}"
        StrCpy $CoreXYedekHata 1
        ClearErrors
        Return
      ${EndIf}
    ${EndIf}
    StrCpy $CoreXGeriAl 1
  ${ElseIf} $CoreXExeTur = 0
  ${AndIf} $CoreXEskiKayit = 1
  ${AndIf} ${FileExists} "${COREX_YEDEK_YOL}"
    StrCpy $CoreXGeriAl 1 ; onceki deneme yarida kalmis
  ${EndIf}
  ClearErrors
FunctionEnd

; Kurulum basarisiz: .bak'i yerine koyar. Kayit defteri, kisayollar ve Run kaydi bu noktada
; hala 1.1'indir; sablon onlari exe kopyalandiktan sonra yazar.
Function CoreXGeriYukle
  StrCpy $CoreXGeriSonuc 0
  ${If} $CoreXGeriAl <> 1
    Return
  ${EndIf}
  StrCpy $CoreXGeriAl 0

  Push "${COREX_YEDEK_YOL}"
  Call CoreXBoyutOku
  StrCpy $CoreXBoyut2 $CoreXBoyut
  ${If} $CoreXBoyut2 == ""
    StrCpy $CoreXGeriSonuc 2
    Return
  ${EndIf}

  ; Yedek kopyalanarak alindiysa 1.1 hala yerinde olabilir
  Push "${COREX_EXE}"
  Call CoreXBoyutOku
  ${If} $CoreXBoyut != $CoreXBoyut2
    Delete "${COREX_EXE}"
    ClearErrors
    Rename "${COREX_YEDEK_YOL}" "${COREX_EXE}"
    ${If} ${Errors}
      CopyFiles /SILENT "${COREX_YEDEK_YOL}" "${COREX_EXE}"
    ${EndIf}
    Push "${COREX_EXE}"
    Call CoreXBoyutOku
  ${EndIf}

  ${If} $CoreXBoyut == $CoreXBoyut2
    StrCpy $CoreXGeriSonuc 1
  ${Else}
    StrCpy $CoreXGeriSonuc 2
  ${EndIf}
  ClearErrors
FunctionEnd

; Dil tablolari bu dosyadan sonra yuklendigi icin LangString kullanilmiyor (1055 = Turkce)
!macro CoreXMesaj tr en
  ${If} $LANGUAGE = 1055
    MessageBox MB_OK|MB_ICONEXCLAMATION "${tr}" /SD IDOK
  ${Else}
    MessageBox MB_OK|MB_ICONEXCLAMATION "${en}" /SD IDOK
  ${EndIf}
!macroend

; NSIS bunu kurulum hata verdikten sonra pencere kapatilirken, sessiz kurulumda hemen cagirir.
; Kopyalama sirasinda Iptal dugmesi kapalidir, bu yuzden .onUserAbort'ta is yok. WebView2
; bolumu "Section Install"dan once calisir: orada hata olursa henuz hicbir sey degismemistir.
Function .onInstFailed
  Call CoreXGeriYukle
  ${If} $CoreXGeriSonuc = 1
    !insertmacro CoreXMesaj \
      "Kurulum tamamlanamadı. Eski sürüm (1.1) geri konuldu.$\n$\nFanın yönetilmesi için Core X V2 Fan'ı Başlat menüsünden yeniden aç." \
      "The installation did not finish. The old version (1.1) was put back.$\n$\nOpen Core X V2 Fan from the Start menu so that the fan is controlled again."
  ${ElseIf} $CoreXGeriSonuc = 2
    !insertmacro CoreXMesaj \
      "Kurulum tamamlanamadı ve eski sürüm (1.1) geri konulamadı.$\n$\nKurulumu yeniden çalıştır ya da şu dosyanın adını CoreXV2Fan.exe yap:$\n${COREX_YEDEK_YOL}" \
      "The installation did not finish and the old version (1.1) could not be put back.$\n$\nRun the installer again, or rename this file to CoreXV2Fan.exe:$\n${COREX_YEDEK_YOL}"
  ${EndIf}
FunctionEnd

; Sablon bu makroyu sayfa tanimlarinin arasinda, islevlerin disinda acar; degiskenleri o
; noktada tanimli oldugu icin .onGUIInit islevi burada tanimlaniyor.
!macro NSIS_HOOK_PREFINISHPAGE
  Function CoreXPencereAcilirken
    ; Onceki kurulum ve /D= yoksa varsayilan yer (dizin sayfasi bunu gosterir)
    ${If} $CmdLineInstallDir == ""
    ${AndIf} $PreviousInstallDir == ""
      StrCpy $INSTDIR "${COREX_DIZIN}"
    ${EndIf}

    ; "Onceki surum" sayfasi (pages\reinstall.nsh, PageReinstall) kaldirma kaydini SHCTX'ten
    ; okur ve bulamazsa kendini atlar. Kayit HKCU'da; baglam HKLM'ye cevrilince sayfa atlanir
    ; ve kayit defterine dokunulmamis olur (kurulumdan vazgecilirse 1.1 oldugu gibi kalir).
    ; NSIS_HOOK_PREINSTALL baglami geri cevirir.
    SetShellVarContext all
  FunctionEnd
!macroend

!macro NSIS_HOOK_PREINSTALL
  SetShellVarContext current

  ; Dosya yazilamazsa "Yoksay" secenegi olmasin: exe'siz bir kurulum basarili sayilirdi.
  ; "Yeniden Dene / Iptal" kalir; iptal .onInstFailed'a gider.
  AllowSkipFiles off

  ; Sessiz kurulumda (/S) .onGUIInit calismaz: varsayilan yer burada ayarlanir. Sablonun az
  ; once olusturdugu bos klasor silinir (RMDir dolu klasoru silmez).
  ${If} ${Silent}
  ${AndIf} $CmdLineInstallDir == ""
  ${AndIf} $PreviousInstallDir == ""
    StrCpy $INSTDIR "${COREX_DIZIN}"
    SetOutPath $INSTDIR
    RMDir "$LOCALAPPDATA\CoreXV2Fan"
  ${EndIf}

  Call CoreXKayitOku
  Call CoreXExeBak

  ${If} $CoreXExeTur = 2
    ; Calisan 1.1'i kapat. Iki suzgec birlikte uygulanir: numara artik baska bir programa
    ; aitse (eski oturum.json) hicbir sey kapanmaz. Tek dosyalik exe'nin ana sureci,
    ; cocugu bitince gecici klasorunu silip kendisi kapanir; onun icin kisa bir bekleme.
    Call CoreXPidOku
    ${If} $CoreXPid != ""
      ExecShellWait "open" "$SYSDIR\taskkill.exe" '/F /FI "PID eq $CoreXPid" /FI "IMAGENAME eq CoreXV2Fan.exe"' SW_HIDE
      Sleep 1500
    ${EndIf}
    ; Hala acik kalan varsa sablonun kendi denetimi: sorar, kapatir ya da kurulumu durdurur.
    ; Yeniden adlandirmadan once yapilmali; sonra calisan kopya bu yolla bulunamaz.
    !insertmacro CheckIfAppIsRunning "${COREX_EXE}" "${PRODUCTNAME}"
  ${EndIf}

  Call CoreXYedekle
  ${If} $CoreXYedekHata = 1
    !insertmacro CoreXMesaj \
      "Eski sürüm (1.1) yedeklenemediği için kurulum durduruldu. 1.1 olduğu gibi duruyor.$\n$\nFanın yönetilmesi için 1.1'i yeniden aç. Sonra bilgisayarı yeniden başlatıp kurulumu tekrar dene." \
      "The installation was stopped because the old version (1.1) could not be backed up. Version 1.1 is unchanged.$\n$\nOpen 1.1 again so that the fan is controlled. Then restart the computer and try the installation again."
    Abort
  ${EndIf}
  ; Calisan 2.x'i bu kancadan hemen sonra sablon denetler (CheckIfAppIsRunning).
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ; Yeni exe yerinde: artik geri alma yok
  StrCpy $CoreXGeriAl 0
  AllowSkipFiles on

  ; Asagidakiler 1.1'in izlerine bakar; onceki deneme yarida kaldiysa da calissin diye
  ; kosulsuzdur. "Windows ile baslat" bu klasordeki exe'yi gosteriyorsa yenisini gostersin.
  ReadRegStr $CoreXMetin HKCU "${COREX_RUN}" "${PRODUCTNAME}"
  ${StrLoc} $CoreXBulundu $CoreXMetin "${COREX_EXE}" ">"
  ${If} $CoreXBulundu != ""
    WriteRegStr HKCU "${COREX_RUN}" "${PRODUCTNAME}" '"$INSTDIR\${MAINBINARYNAME}.exe" --tepsi'
  ${EndIf}

  ; 1.1'in kisayollarinin adi farkli: yenisinin yaninda ikinci bir kisayol kalmasin
  !insertmacro IsShortcutTarget "$SMPROGRAMS\${COREX_ESKI_KISAYOL}" "${COREX_EXE}"
  Pop $CoreXBulundu
  ${If} $CoreXBulundu = 1
    Delete "$SMPROGRAMS\${COREX_ESKI_KISAYOL}"
  ${EndIf}
  !insertmacro IsShortcutTarget "$DESKTOP\${COREX_ESKI_KISAYOL}" "${COREX_EXE}"
  Pop $CoreXBulundu
  ${If} $CoreXBulundu = 1
    Delete "$DESKTOP\${COREX_ESKI_KISAYOL}"
    Call CreateOrUpdateDesktopShortcut
  ${EndIf}

  ; SHCNE_UPDATEITEM (SHCNF_PATHW | SHCNF_FLUSH), sonra SHCNE_ASSOCCHANGED (SHCNF_FLUSH)
  System::Call 'shell32::SHChangeNotify(i 0x2000, i 0x1005, w "$INSTDIR\${MAINBINARYNAME}.exe", p 0)'
  System::Call 'shell32::SHChangeNotify(i 0x2000, i 0x1005, w "$SMPROGRAMS\${PRODUCTNAME}.lnk", p 0)'
  System::Call 'shell32::SHChangeNotify(i 0x2000, i 0x1005, w "$DESKTOP\${PRODUCTNAME}.lnk", p 0)'
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0x1000, p 0, p 0)'
  ClearErrors
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ; Sadece gercek kaldirmada. RMDir yalnizca bos klasoru siler.
  ${If} $UpdateMode <> 1
    Delete "$INSTDIR\${COREX_YEDEK}"
    Delete "$INSTDIR\simge_*.ico"
    RMDir "$INSTDIR"
    Delete "${COREX_YEDEK_YOL}"
    RMDir "${COREX_DIZIN}"
  ${EndIf}
!macroend
