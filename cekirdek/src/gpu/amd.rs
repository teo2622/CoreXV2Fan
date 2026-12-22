//! AMD GPU okuma: surucuyle gelen ADL C API'si (`atiadlxx.dll`), PMLog sensorleri.
//!
//! Sensor indeksleri ve yapilar GPUOpen ADL SDK'dan (display-library):
//! `include/adl_defines.h` `ADLSensorType`, `include/adl_structures.h`
//! `AdapterInfo`, `ADLSingleSensorData`, `ADLPMLogDataOutput`. LibreHardwareMonitor
//! (`Interop/AtiAdlxx.cs`, `Hardware/Gpu/AmdGpu.cs`) ayni yolu kullanir.

use super::{Aday, GpuOlcum, HataGunlugu, Kaynak};
use libloading::Library;
use std::ffi::{c_char, c_int, c_void};

const ADL_OK: c_int = 0;
const ADL_MAX_PATH: usize = 256;
const ADL_PMLOG_MAX_SENSORS: usize = 256;
const AMD_VENDOR: i32 = 0x1002;
const ADL_ASIC_DISCRETE: c_int = 1 << 0;

// ADLSensorType (adl_defines.h).
const PMLOG_CLK_GFXCLK: usize = 1; // MHz
const PMLOG_TEMPERATURE_EDGE: usize = 8; // C
const PMLOG_TEMPERATURE_MEM: usize = 9; // C
const PMLOG_INFO_ACTIVITY_GFX: usize = 19; // %
const PMLOG_GFX_VOLTAGE: usize = 21; // mV
const PMLOG_ASIC_POWER: usize = 23; // W
const PMLOG_TEMPERATURE_HOTSPOT: usize = 27; // C
const PMLOG_BOARD_POWER: usize = 73; // W

#[repr(C)]
#[allow(dead_code, reason = "ADL C yerlesimi; her alan okunmaz")]
struct AdapterInfo {
    i_size: c_int,
    i_adapter_index: c_int,
    str_udid: [c_char; ADL_MAX_PATH],
    i_bus_number: c_int,
    i_device_number: c_int,
    i_function_number: c_int,
    i_vendor_id: c_int,
    str_adapter_name: [c_char; ADL_MAX_PATH],
    str_display_name: [c_char; ADL_MAX_PATH],
    i_present: c_int,
    // Sadece Windows'ta (adl_structures.h `#if defined (_WIN32) || defined (_WIN64)`).
    i_exist: c_int,
    str_driver_path: [c_char; ADL_MAX_PATH],
    str_driver_path_ext: [c_char; ADL_MAX_PATH],
    str_pnp_string: [c_char; ADL_MAX_PATH],
    i_os_display_index: c_int,
}
const _: () = assert!(size_of::<AdapterInfo>() == 9 * 4 + 6 * ADL_MAX_PATH);

#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
struct TekSensor {
    supported: c_int,
    value: c_int,
}

#[repr(C)]
#[allow(dead_code, reason = "ADL C yerlesimi; `size` okunmaz")]
struct PmLogCikti {
    size: c_int,
    sensors: [TekSensor; ADL_PMLOG_MAX_SENSORS],
}
const _: () = assert!(size_of::<PmLogCikti>() == 4 + 8 * ADL_PMLOG_MAX_SENSORS);

type Baglam = *mut c_void;
// adl_sdk.h: `typedef void* (__stdcall *ADL_MAIN_MALLOC_CALLBACK)(int);` x64'te "system" = C.
type MallocGeri = unsafe extern "system" fn(c_int) -> *mut c_void;
type FnOlustur = unsafe extern "system" fn(MallocGeri, c_int, *mut Baglam) -> c_int;
type FnYokEt = unsafe extern "system" fn(Baglam) -> c_int;
type FnAdet = unsafe extern "system" fn(Baglam, *mut c_int) -> c_int;
type FnBilgi = unsafe extern "system" fn(Baglam, *mut AdapterInfo, c_int) -> c_int;
type FnPmLog = unsafe extern "system" fn(Baglam, c_int, *mut PmLogCikti) -> c_int;
// ADL2_Adapter_ASICFamilyType_Get(context, iAdapterIndex, int *lpAsicTypes, int *lpValids)
type FnAsicTuru = unsafe extern "system" fn(Baglam, c_int, *mut c_int, *mut c_int) -> c_int;

unsafe extern "C" {
    // C calisma zamaninin malloc'u (ADL SDK ornekleri de malloc kullanir).
    fn malloc(boyut: usize) -> *mut c_void;
}

/// ADL'nin bellek ayirma geri cagrisi. Bu geri cagriyla ayrilan bellegin sahibi cagiran
/// taraftir (ADL birakmaz); kullandigimiz islevlerin hicbiri onu cagirmaz (olculdu: 0 cagri).
unsafe extern "system" fn adl_malloc(boyut: c_int) -> *mut c_void {
    if boyut <= 0 {
        return std::ptr::null_mut();
    }
    // SAFETY: malloc her pozitif boyutla cagrilabilir. Donen bellegi birakmak cagiranin isidir;
    // bu modul geri cagriyi kullanan bir ADL islevi cagirmadigi icin birakilacak bellek olusmaz.
    unsafe { malloc(boyut as usize) }
}

/// C dizisindeki NUL ile biten metni okur (NUL yoksa tum dizi).
fn c_metin(d: &[c_char]) -> String {
    let baytlar: Vec<u8> = d.iter().take_while(|&&c| c != 0).map(|&c| c as u8).collect();
    String::from_utf8_lossy(&baytlar).trim().to_string()
}

/// ADL'nin `iVendorID` alani Windows'ta yanlis gelebiliyor (LibreHardwareMonitor notu);
/// UDID'deki `PCI_VEN_xxxx` varsa o kullanilir.
fn satici(udid: &str, vendor: i32) -> i32 {
    udid.find("PCI_VEN_")
        .and_then(|i| udid.get(i + 8..i + 12))
        .and_then(|h| i32::from_str_radix(h, 16).ok())
        .unwrap_or(vendor)
}

#[derive(Debug, Clone, PartialEq)]
struct AdaptorKaydi {
    indeks: c_int,
    ad: String,
    udid: String,
    veriyolu: c_int,
    aygit: c_int,
    satici: i32,
}

#[derive(Debug, Clone, PartialEq)]
struct FizikselGpu {
    ad: String,
    indeksler: Vec<c_int>,
}

/// Ayni fiziksel GPU'ya ait adaptor indekslerini (veriyolu, aygit) ile gruplar; AMD olmayanlari atar.
fn fizikseller(kayitlar: &[AdaptorKaydi]) -> Vec<FizikselGpu> {
    let mut anahtarlar: Vec<(c_int, c_int)> = Vec::new();
    let mut gpular: Vec<FizikselGpu> = Vec::new();
    for k in kayitlar.iter().filter(|k| k.satici == AMD_VENDOR && !k.udid.is_empty()) {
        let anahtar = (k.veriyolu, k.aygit);
        match anahtarlar.iter().position(|a| *a == anahtar) {
            Some(i) => gpular[i].indeksler.push(k.indeks),
            None => {
                anahtarlar.push(anahtar);
                gpular.push(FizikselGpu { ad: k.ad.clone(), indeksler: vec![k.indeks] });
            }
        }
    }
    gpular
}

fn sensor(s: &[TekSensor], i: usize) -> Option<f32> {
    s.get(i).filter(|s| s.supported != 0).map(|s| s.value as f32)
}

/// PMLog sensorlerini olcume cevirir; desteklenmeyen sensor `None`. `ad` bos; cagiran doldurur.
/// Guc: once kart toplami (BOARD_POWER); RX 9070 XT ASIC_POWER'i desteklemiyor
/// (LibreHardwareMonitor da RDNA3 ve sonrasi icin BOARD_POWER kullanir).
fn olcum_cevir(s: &[TekSensor]) -> GpuOlcum {
    GpuOlcum {
        ad: String::new(),
        cekirdek_c: sensor(s, PMLOG_TEMPERATURE_EDGE),
        hotspot_c: sensor(s, PMLOG_TEMPERATURE_HOTSPOT),
        bellek_c: sensor(s, PMLOG_TEMPERATURE_MEM),
        guc_w: sensor(s, PMLOG_BOARD_POWER).or_else(|| sensor(s, PMLOG_ASIC_POWER)),
        voltaj_v: sensor(s, PMLOG_GFX_VOLTAGE).map(|mv| mv / 1000.0),
        saat_mhz: sensor(s, PMLOG_CLK_GFXCLK),
        yuk_yuzde: sensor(s, PMLOG_INFO_ACTIVITY_GFX),
    }
}

/// Yuklu ADL kutuphanesi ve acik bir ADL2 baglami.
struct Adl {
    baglam: Baglam,
    yok_et: FnYokEt,
    adet: FnAdet,
    bilgi: FnBilgi,
    pmlog: FnPmLog,
    asic_turu: Option<FnAsicTuru>,
    // Islev isaretcileri bu kutuphaneye ait. `Drop::drop` (baglami yok etme) alanlar
    // birakilmadan once calisir, yani o sirada kutuphane hala yuklu.
    _kutuphane: Library,
}

impl Adl {
    fn ac() -> Result<Adl, String> {
        // Sadece System32'den yukle (calisma klasorundeki sahte DLL'i almasin).
        // SAFETY: atiadlxx.dll'in DllMain'i yan etkisizdir (AMD surucusunun parcasi).
        let kutuphane: Library = unsafe {
            libloading::os::windows::Library::load_with_flags(
                "atiadlxx.dll",
                libloading::os::windows::LOAD_LIBRARY_SEARCH_SYSTEM32,
            )
        }
        .map_err(|e| format!("atiadlxx.dll yuklenemedi: {e}"))?
        .into();
        // SAFETY: tur imzalari adl_sdk.h / LibreHardwareMonitor bildirimleriyle ayni; isaretciler
        // `_kutuphane` ile birlikte yasar.
        let (olustur, yok_et, adet, bilgi, pmlog, asic_turu) = unsafe {
            (
                *kutuphane.get::<FnOlustur>(b"ADL2_Main_Control_Create\0").map_err(|e| e.to_string())?,
                *kutuphane.get::<FnYokEt>(b"ADL2_Main_Control_Destroy\0").map_err(|e| e.to_string())?,
                *kutuphane.get::<FnAdet>(b"ADL2_Adapter_NumberOfAdapters_Get\0").map_err(|e| e.to_string())?,
                *kutuphane.get::<FnBilgi>(b"ADL2_Adapter_AdapterInfo_Get\0").map_err(|e| e.to_string())?,
                *kutuphane.get::<FnPmLog>(b"ADL2_New_QueryPMLogData_Get\0").map_err(|e| e.to_string())?,
                kutuphane.get::<FnAsicTuru>(b"ADL2_Adapter_ASICFamilyType_Get\0").ok().map(|s| *s),
            )
        };
        let mut baglam: Baglam = std::ptr::null_mut();
        // SAFETY: geri cagri C malloc'u; 1 = sadece bagli adaptorler; `baglam` yazilabilir.
        let durum = unsafe { olustur(adl_malloc, 1, &mut baglam) };
        if durum != ADL_OK || baglam.is_null() {
            return Err(format!("ADL2_Main_Control_Create basarisiz: {durum}"));
        }
        Ok(Adl { baglam, yok_et, adet, bilgi, pmlog, asic_turu, _kutuphane: kutuphane })
    }

    /// Adaptor harici (discrete) GPU mu; bilinmiyorsa false.
    fn harici_mi(&self, indeks: c_int) -> bool {
        let Some(f) = self.asic_turu else { return false };
        let (mut turler, mut gecerli): (c_int, c_int) = (0, 0);
        // SAFETY: baglam acik; iki cikti isaretcisi yazilabilir c_int.
        let durum = unsafe { f(self.baglam, indeks, &mut turler, &mut gecerli) };
        durum == ADL_OK && turler & gecerli & ADL_ASIC_DISCRETE != 0
    }

    fn adaptorler(&self) -> Result<Vec<AdaptorKaydi>, String> {
        let mut adet: c_int = 0;
        // SAFETY: baglam acik; `adet` yazilabilir bir c_int.
        let durum = unsafe { (self.adet)(self.baglam, &mut adet) };
        if durum != ADL_OK {
            return Err(format!("ADL2_Adapter_NumberOfAdapters_Get basarisiz: {durum}"));
        }
        let Ok(n) = usize::try_from(adet) else { return Ok(Vec::new()) };
        if n == 0 {
            return Ok(Vec::new());
        }
        let mut bilgiler: Vec<AdapterInfo> = (0..n)
            .map(|_| {
                // SAFETY: AdapterInfo sadece tamsayi ve c_char dizilerinden olusur; sifir gecerli bir degerdir.
                let mut b: AdapterInfo = unsafe { std::mem::zeroed() };
                b.i_size = size_of::<AdapterInfo>() as c_int;
                b
            })
            .collect();
        let bayt = (n * size_of::<AdapterInfo>()) as c_int;
        // SAFETY: tampon `n` adet AdapterInfo tutar ve boyutu `bayt` olarak bildirilir.
        let durum = unsafe { (self.bilgi)(self.baglam, bilgiler.as_mut_ptr(), bayt) };
        if durum != ADL_OK {
            return Err(format!("ADL2_Adapter_AdapterInfo_Get basarisiz: {durum}"));
        }
        Ok(bilgiler
            .iter()
            .map(|b| {
                let udid = c_metin(&b.str_udid);
                AdaptorKaydi {
                    indeks: b.i_adapter_index,
                    ad: c_metin(&b.str_adapter_name),
                    satici: satici(&udid, b.i_vendor_id),
                    udid,
                    veriyolu: b.i_bus_number,
                    aygit: b.i_device_number,
                }
            })
            .collect())
    }

    /// PMLog verisini `cikti`ya yazar; basariliysa true.
    fn pmlog_oku(&self, indeks: c_int, cikti: &mut PmLogCikti) -> bool {
        // SAFETY: baglam acik; `cikti` ADLPMLogDataOutput ile ayni yerlesimde ve yazilabilir.
        unsafe { (self.pmlog)(self.baglam, indeks, cikti) == ADL_OK }
    }
}

impl Drop for Adl {
    fn drop(&mut self) {
        // SAFETY: baglam `ac`ta olusturuldu, bir kez yok edilir; kutuphane hala yuklu.
        unsafe {
            (self.yok_et)(self.baglam);
        }
    }
}

fn bos_cikti() -> PmLogCikti {
    // LibreHardwareMonitor gibi `size` 0 birakilir.
    PmLogCikti { size: 0, sensors: [TekSensor::default(); ADL_PMLOG_MAX_SENSORS] }
}

/// AMD GPU kaynagi: ADL baglami ve son taramadaki fiziksel GPU basina okunan adaptor indeksi.
pub(crate) struct AmdKaynak {
    adl: Adl,
    indeksler: Vec<c_int>,
    /// Baglam yeni acildi; ilk tarama onu yeniden olusturmaz.
    taze: bool,
    hatalar: HataGunlugu,
}

// SAFETY: ADL2 baglami bir is parcacigina bagli degildir (varsayilan ADL_THREADING_UNLOCKED);
// AmdKaynak `Sync` degildir ve baglami sadece `&mut self` ya da tek sahiplikle kullanir,
// yani ayni anda iki is parcacigi cagri yapamaz.
unsafe impl Send for AmdKaynak {}

impl AmdKaynak {
    /// atiadlxx.dll'i yukler ve bir ADL2 baglami acar. AMD GPU olmasa da basarilidir
    /// (eGPU sonradan gelebilir); DLL ya da baglam yoksa hata.
    pub(crate) fn yeni() -> Result<Self, String> {
        Ok(AmdKaynak { adl: Adl::ac()?, indeksler: Vec::new(), taze: true, hatalar: HataGunlugu::default() })
    }

    fn listele(&mut self, hatalar: &mut Vec<String>) -> Result<Vec<Aday>, String> {
        let kayitlar = self.adl.adaptorler()?;
        let mut cikti = bos_cikti();
        let mut adaylar = Vec::new();
        self.indeksler.clear();
        for f in fizikseller(&kayitlar) {
            // Harici bayragi GPU basina bir kez sorulur.
            let harici = self.adl.harici_mi(f.indeksler[0]);
            let indeks = f.indeksler.iter().copied().find(|&i| self.adl.pmlog_oku(i, &mut cikti));
            if indeks.is_none() {
                hatalar.push(format!("ADL PMLog okunamadi: {}", f.ad));
            }
            self.indeksler.push(indeks.unwrap_or(f.indeksler[0]));
            adaylar.push(Aday { ad: f.ad, harici });
        }
        Ok(adaylar)
    }
}

impl Kaynak for AmdKaynak {
    fn tara(&mut self) -> Vec<Aday> {
        let mut hatalar = Vec::new();
        if !std::mem::take(&mut self.taze) {
            // Takilip cikarilan kartta adaptor indeksleri degisebilir: baglami yeniden kur.
            // Yenisi eskisi birakilmadan acilir, DLL yuklu kalir (~17 ms olculdu).
            match Adl::ac() {
                Ok(yeni) => self.adl = yeni,
                Err(e) => hatalar.push(format!("ADL yeniden acilamadi, eski baglamla taraniyor: {e}")),
            }
        }
        let adaylar = self.listele(&mut hatalar).unwrap_or_else(|e| {
            hatalar.push(format!("AMD GPU taramasi basarisiz: {e}"));
            self.indeksler.clear();
            Vec::new()
        });
        self.hatalar.tarama(hatalar);
        adaylar
    }

    fn oku(&mut self, sira: usize) -> Option<GpuOlcum> {
        let indeks = *self.indeksler.get(sira)?;
        let mut cikti = bos_cikti();
        self.adl.pmlog_oku(indeks, &mut cikti).then(|| olcum_cevir(&cikti.sensors))
    }
}

#[cfg(test)]
mod testler {
    use super::*;

    fn kayit(indeks: c_int, ad: &str, veriyolu: c_int, satici: i32) -> AdaptorKaydi {
        AdaptorKaydi { indeks, ad: ad.into(), udid: format!("PCI_VEN_{satici:04X}&DEV_7550"), veriyolu, aygit: 0, satici }
    }

    #[test]
    fn satici_udidden_okunur() {
        assert_eq!(satici("PCI_VEN_1002&DEV_7550&SUBSYS_E4901DA2&REV_C0_6&1234", 0), 0x1002);
        assert_eq!(satici("bilinmeyen", 0x10DE), 0x10DE);
    }

    #[test]
    fn ayni_gpu_indeksleri_birlesir() {
        let k = [
            kayit(0, "AMD Radeon RX 9070 XT", 3, AMD_VENDOR),
            kayit(1, "AMD Radeon RX 9070 XT", 3, AMD_VENDOR),
            kayit(2, "Intel", 0, 0x8086),
            kayit(3, "AMD Radeon RX 9070 XT", 3, AMD_VENDOR),
            kayit(4, "AMD Radeon(TM) Graphics", 9, AMD_VENDOR),
        ];
        assert_eq!(
            fizikseller(&k),
            vec![
                FizikselGpu { ad: "AMD Radeon RX 9070 XT".into(), indeksler: vec![0, 1, 3] },
                FizikselGpu { ad: "AMD Radeon(TM) Graphics".into(), indeksler: vec![4] },
            ]
        );
    }

    #[test]
    fn pmlog_olcume_cevrilir() {
        let mut s = [TekSensor::default(); ADL_PMLOG_MAX_SENSORS];
        let mut koy = |i: usize, v: c_int| s[i] = TekSensor { supported: 1, value: v };
        koy(PMLOG_TEMPERATURE_EDGE, 41);
        koy(PMLOG_TEMPERATURE_HOTSPOT, 52);
        koy(PMLOG_GFX_VOLTAGE, 850);
        koy(PMLOG_ASIC_POWER, 18);
        koy(PMLOG_CLK_GFXCLK, 120);
        koy(PMLOG_INFO_ACTIVITY_GFX, 7);
        s[PMLOG_TEMPERATURE_MEM] = TekSensor { supported: 0, value: 99 };
        let o = olcum_cevir(&s);
        assert_eq!(
            o,
            GpuOlcum {
                ad: String::new(),
                cekirdek_c: Some(41.0),
                hotspot_c: Some(52.0),
                bellek_c: None,
                guc_w: Some(18.0),
                voltaj_v: Some(0.85),
                saat_mhz: Some(120.0),
                yuk_yuzde: Some(7.0),
            }
        );
        s[PMLOG_BOARD_POWER] = TekSensor { supported: 1, value: 25 };
        assert_eq!(olcum_cevir(&s).guc_w, Some(25.0));
    }

    #[test]
    fn c_metin_nul_de_biter() {
        let mut d = [0 as c_char; 8];
        for (i, b) in b"RX 9070".iter().enumerate() {
            d[i] = *b as c_char;
        }
        assert_eq!(c_metin(&d), "RX 9070");
    }
}
