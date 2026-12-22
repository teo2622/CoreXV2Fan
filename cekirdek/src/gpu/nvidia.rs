//! NVIDIA GPU okuma (NVML, `nvml-wrapper`; nvml.dll calisma aninda System32'den yuklenir).
//! NVML hot spot, bellek sicakligi ve voltaj vermez: bunlar `None`.

use super::{Aday, GpuOlcum, HataGunlugu, Kaynak};
use nvml_wrapper::Nvml;
use nvml_wrapper::enum_wrappers::device::{Clock, TemperatureSensor};
use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetSystemDirectoryW(tampon: *mut u16, boyut: u32) -> u32;
}

/// `<System32>\nvml.dll` tam yolu (calisma klasorundeki sahte DLL'i almasin).
fn nvml_yolu() -> Option<PathBuf> {
    let mut tampon = [0u16; 260];
    // SAFETY: tampon yazilabilir ve boyutu karakter cinsinden dogru bildiriliyor.
    let n = unsafe { GetSystemDirectoryW(tampon.as_mut_ptr(), tampon.len() as u32) } as usize;
    if n == 0 || n >= tampon.len() {
        return None;
    }
    Some(PathBuf::from(OsString::from_wide(&tampon[..n])).join("nvml.dll"))
}

/// NVIDIA GPU kaynagi; NVML aygit indeksleri son taramaya gore.
pub(crate) struct NvidiaKaynak {
    /// Yeniden taramada acilamadiysa `None`; sonraki tarama yine dener.
    nvml: Option<Nvml>,
    indeksler: Vec<u32>,
    /// NVML yeni acildi; ilk tarama onu yeniden baslatmaz.
    taze: bool,
    hatalar: HataGunlugu,
}

fn nvml_ac() -> Result<Nvml, String> {
    let yol = nvml_yolu().ok_or("System32 klasoru bulunamadi")?;
    // NVIDIA surucusu olmayan bilgisayarda DLL yuklemesi hic denenmez.
    if !yol.exists() {
        return Err("nvml.dll yok".into());
    }
    Nvml::builder().lib_path(yol.as_os_str()).init().map_err(|e| format!("NVML acilamadi: {e}"))
}

impl NvidiaKaynak {
    /// NVML'yi acar. NVIDIA GPU olmasa da basarilidir; NVML yoksa hata.
    pub(crate) fn yeni() -> Result<Self, String> {
        Ok(NvidiaKaynak { nvml: Some(nvml_ac()?), indeksler: Vec::new(), taze: true, hatalar: HataGunlugu::default() })
    }

    fn listele(&mut self, hatalar: &mut Vec<String>) -> Result<Vec<Aday>, String> {
        self.indeksler.clear();
        if !std::mem::take(&mut self.taze) {
            // NVML takilip cikarilan karti ancak yeniden baslatilinca gorur. Baslatma sayaclidir:
            // once eskisi kapatilir, yoksa yeni acilis bir sey degistirmez.
            self.nvml = None;
            self.nvml = Some(nvml_ac()?);
        }
        let Some(nvml) = &self.nvml else { return Ok(Vec::new()) };
        let sayi = nvml.device_count().map_err(|e| format!("NVML aygit sayisi okunamadi: {e}"))?;
        let mut adaylar = Vec::new();
        for i in 0..sayi {
            match nvml.device_by_index(i) {
                Ok(d) => {
                    self.indeksler.push(i);
                    // NVML'nin gordugu her NVIDIA kart harici sayilir.
                    adaylar.push(Aday { ad: d.name().unwrap_or_else(|_| format!("NVIDIA GPU {i}")), harici: true });
                }
                Err(e) => hatalar.push(format!("NVML aygit {i} acilamadi: {e}")),
            }
        }
        Ok(adaylar)
    }
}

impl Kaynak for NvidiaKaynak {
    fn tara(&mut self) -> Vec<Aday> {
        let mut hatalar = Vec::new();
        let adaylar = self.listele(&mut hatalar).unwrap_or_else(|e| {
            hatalar.push(e);
            Vec::new()
        });
        self.hatalar.tarama(hatalar);
        adaylar
    }

    fn oku(&mut self, sira: usize) -> Option<GpuOlcum> {
        let d = self.nvml.as_ref()?.device_by_index(*self.indeksler.get(sira)?).ok()?;
        let o = GpuOlcum {
            ad: String::new(),
            cekirdek_c: d.temperature(TemperatureSensor::Gpu).ok().map(|t| t as f32),
            hotspot_c: None,
            bellek_c: None,
            guc_w: d.power_usage().ok().map(|mw| mw as f32 / 1000.0),
            voltaj_v: None,
            saat_mhz: d.clock_info(Clock::Graphics).ok().map(|m| m as f32),
            yuk_yuzde: d.utilization_rates().ok().map(|u| u.gpu as f32),
        };
        // Hicbir sensor okunamadiysa olcum yok sayilir (uyariyi BirlesikOkuyucu bir kez yazar).
        let hepsi_yok = o.cekirdek_c.is_none() && o.guc_w.is_none() && o.saat_mhz.is_none() && o.yuk_yuzde.is_none();
        (!hepsi_yok).then_some(o)
    }
}
