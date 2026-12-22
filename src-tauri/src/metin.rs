//! Kabugun kullaniciya gosterdigi metinler (tepsi, bildirimler, uyari kutusu): Turkce ve Ingilizce.

use cekirdek::gpu::GpuOlcum;
use cekirdek::profil::{GpuSensor, Profil};
use cekirdek::servis::{Bildirim, DurumOzeti};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dil {
    Tr,
    En,
}

impl Dil {
    /// Ayarlardaki dil; secilmemisse Windows arayuz dili (Turkce degilse Ingilizce).
    pub fn ayardan(dil: Option<&str>) -> Dil {
        match dil {
            Some(d) => Dil::koddan(d),
            None => Dil::sistem(),
        }
    }

    fn koddan(d: &str) -> Dil {
        if d.to_ascii_lowercase().starts_with("en") { Dil::En } else { Dil::Tr }
    }

    pub fn sistem() -> Dil {
        // SAFETY: parametresiz, her zaman gecerli bir dil kimligi doner.
        let kimlik = unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() };
        // Birincil dil kimligi alt 10 bit; LANG_TURKISH = 0x1F.
        if kimlik & 0x3ff == 0x1f { Dil::Tr } else { Dil::En }
    }
}

pub const UYGULAMA_ADI: &str = "Core X V2 Fan";

pub struct MenuMetinleri {
    pub ac: &'static str,
    pub profil: &'static str,
    pub isik: &'static str,
    pub cikis: &'static str,
}

pub fn menu(d: Dil) -> MenuMetinleri {
    match d {
        Dil::Tr => MenuMetinleri { ac: "Aç", profil: "Profil", isik: "Işık aç/kapa", cikis: "Çıkış" },
        Dil::En => MenuMetinleri { ac: "Open", profil: "Profile", isik: "Light on/off", cikis: "Exit" },
    }
}

/// Profilin gorunen adi: hazir profiller Ingilizce arayuzde cevrilir (`ui/dil/en.json`
/// `profil.ad_*` ile ayni), kullanicinin profilleri oldugu gibi. "Önceki ayarım" adini
/// kullanici degil 1.1 vermisti, o da cevrilir.
pub fn profil_adi(p: &Profil, d: Dil) -> &str {
    match (d, p.hazir, p.ad.as_str()) {
        (Dil::En, true, "Sessiz") => "Quiet",
        (Dil::En, true, "Dengeli") => "Balanced",
        (Dil::En, true, "Performans") => "Performance",
        (Dil::En, false, "Önceki ayarım") => "My previous settings",
        (_, _, ad) => ad,
    }
}

pub fn eski_surum(d: Dil) -> &'static str {
    match d {
        Dil::Tr => "Eski sürüm (1.1) çalışıyor. Onu tepsiden kapatıp tekrar dene.",
        Dil::En => "The old version (1.1) is running. Close it from the tray and try again.",
    }
}

/// Sicaklik metni: "40 °C" ya da "104 °F"; deger yoksa "–".
pub fn sicaklik(c: Option<f32>, birim_f: bool) -> String {
    match c {
        Some(c) if birim_f => format!("{} °F", (c * 9.0 / 5.0 + 32.0).round() as i32),
        Some(c) => format!("{} °C", c.round() as i32),
        None => "–".into(),
    }
}

/// Profilin GPU eğrisinin kullandigi sensor; yoksa en yakin olani.
pub fn gpu_sicakligi(g: &GpuOlcum, s: GpuSensor) -> Option<f32> {
    match s {
        GpuSensor::Cekirdek => g.cekirdek_c.or(g.hotspot_c),
        GpuSensor::HotSpot => g.hotspot_c.or(g.cekirdek_c),
        GpuSensor::Bellek => g.bellek_c.or(g.hotspot_c).or(g.cekirdek_c),
    }
}

/// Tepsi ipucu: "Kasa 40 °C · GPU 51 °C · 700 rpm" (deger yoksa "–").
pub fn ipucu(o: &DurumOzeti, sensor: GpuSensor, birim_f: bool, d: Dil) -> String {
    let kasa = sicaklik(o.kasa_c, birim_f);
    let gpu = sicaklik(o.gpu.as_ref().and_then(|g| gpu_sicakligi(g, sensor)), birim_f);
    let rpm = o.fan_rpm.map(|r| r.to_string()).unwrap_or_else(|| "–".into());
    let kasa_adi = match d {
        Dil::Tr => "Kasa",
        Dil::En => "Case",
    };
    format!("{kasa_adi} {kasa} · GPU {gpu} · {rpm} rpm")
}

/// Bildirim govdesi.
pub fn bildirim(b: &Bildirim, birim_f: bool, d: Dil) -> String {
    let derece = |c: u8| sicaklik(Some(f32::from(c)), birim_f);
    match (d, b) {
        (Dil::Tr, Bildirim::KasaEsik(c)) => format!("Kasa sıcaklığı yüksek: {}", derece(*c)),
        (Dil::Tr, Bildirim::GpuEsik(c)) => format!("GPU sıcaklığı yüksek: {}", derece(*c)),
        (Dil::Tr, Bildirim::FanDurdu) => "Fan dönmüyor. Fanın kablosunu kontrol et.".into(),
        (Dil::Tr, Bildirim::BaglantiKoptu) => "Kutu bağlantısı koptu. Yeniden bağlanılıyor…".into(),
        (Dil::Tr, Bildirim::SynapseYonetiyor) => "Synapse fanı yönetiyor — uygulama fana dokunmuyor.".into(),
        (Dil::En, Bildirim::KasaEsik(c)) => format!("Case temperature high: {}", derece(*c)),
        (Dil::En, Bildirim::GpuEsik(c)) => format!("GPU temperature high: {}", derece(*c)),
        (Dil::En, Bildirim::FanDurdu) => "The fan is not spinning. Check its cable.".into(),
        (Dil::En, Bildirim::BaglantiKoptu) => "Lost connection to the enclosure. Reconnecting…".into(),
        (Dil::En, Bildirim::SynapseYonetiyor) => "Synapse is controlling the fan — the app leaves it alone.".into(),
    }
}

#[cfg(test)]
mod testler {
    use super::*;
    use cekirdek::servis::SynapseDurumu;

    fn ozet() -> DurumOzeti {
        DurumOzeti {
            bagli: true,
            bekliyor: false,
            askiya_sira: 0,
            synapse: SynapseDurumu::Kapali,
            kasa_c: Some(40.0),
            gpu: Some(GpuOlcum {
                ad: "RX".into(),
                cekirdek_c: Some(45.4),
                hotspot_c: Some(51.0),
                ..Default::default()
            }),
            gpu_adlari: vec!["RX".into()],
            fan_rpm: Some(700),
            hedef_rpm: Some(700),
            aktif_profil: "Dengeli".into(),
            bantlar: vec![],
        }
    }

    #[test]
    fn ipucu_degerlerle() {
        assert_eq!(ipucu(&ozet(), GpuSensor::HotSpot, false, Dil::Tr), "Kasa 40 °C · GPU 51 °C · 700 rpm");
        assert_eq!(ipucu(&ozet(), GpuSensor::Cekirdek, false, Dil::Tr), "Kasa 40 °C · GPU 45 °C · 700 rpm");
        assert_eq!(ipucu(&ozet(), GpuSensor::HotSpot, false, Dil::En), "Case 40 °C · GPU 51 °C · 700 rpm");
        assert_eq!(ipucu(&ozet(), GpuSensor::HotSpot, true, Dil::Tr), "Kasa 104 °F · GPU 124 °F · 700 rpm");
    }

    #[test]
    fn ipucu_degersiz() {
        let o = DurumOzeti { bagli: false, kasa_c: None, gpu: None, fan_rpm: None, hedef_rpm: None, ..ozet() };
        assert_eq!(ipucu(&o, GpuSensor::HotSpot, false, Dil::Tr), "Kasa – · GPU – · – rpm");
    }

    #[test]
    fn ipucu_sensor_yoksa_digerine_duser() {
        let mut o = ozet();
        o.gpu.as_mut().unwrap().hotspot_c = None;
        assert_eq!(ipucu(&o, GpuSensor::HotSpot, false, Dil::Tr), "Kasa 40 °C · GPU 45 °C · 700 rpm");
        assert_eq!(ipucu(&o, GpuSensor::Bellek, false, Dil::Tr), "Kasa 40 °C · GPU 45 °C · 700 rpm");
    }

    #[test]
    fn sicaklik_yuvarlar() {
        assert_eq!(sicaklik(Some(40.5), false), "41 °C");
        assert_eq!(sicaklik(Some(39.4), false), "39 °C");
    }

    #[test]
    fn bildirim_metinleri() {
        assert_eq!(bildirim(&Bildirim::KasaEsik(52), false, Dil::Tr), "Kasa sıcaklığı yüksek: 52 °C");
        assert_eq!(bildirim(&Bildirim::GpuEsik(95), false, Dil::En), "GPU temperature high: 95 °C");
        assert!(bildirim(&Bildirim::SynapseYonetiyor, false, Dil::Tr).starts_with("Synapse fanı yönetiyor"));
    }

    #[test]
    fn dil_kodu() {
        assert_eq!(Dil::ayardan(Some("en")), Dil::En);
        assert_eq!(Dil::ayardan(Some("en-US")), Dil::En);
        assert_eq!(Dil::ayardan(Some("tr")), Dil::Tr);
    }

    #[test]
    fn hazir_profil_adlari_arayuzle_ayni() {
        let en: serde_json::Value = serde_json::from_str(include_str!("../../ui/dil/en.json")).unwrap();
        let p = cekirdek::profil::hazir_profiller(&cekirdek::profil::FanTipi::Noctua);
        assert_eq!(p.len(), 3);
        for p in &p {
            assert_eq!(profil_adi(p, Dil::Tr), p.ad);
            assert_eq!(profil_adi(p, Dil::En), en[format!("profil.ad_{}", p.ad.to_lowercase())]);
        }
        let mut kendi = p[0].clone();
        kendi.hazir = false;
        assert_eq!(profil_adi(&kendi, Dil::En), "Sessiz", "kullanicinin verdigi ad cevrilmez");
        // 1.1'in kendi verdigi ad (1.0 ayarlarindan tasirken): kullanicinin adi degil
        kendi.ad = "Önceki ayarım".into();
        assert_eq!(profil_adi(&kendi, Dil::Tr), "Önceki ayarım");
        assert_eq!(profil_adi(&kendi, Dil::En), en["profil.ad_onceki"]);
    }

    #[test]
    fn menu_metinleri() {
        let m = menu(Dil::Tr);
        assert_eq!([m.ac, m.profil, m.isik, m.cikis], ["Aç", "Profil", "Işık aç/kapa", "Çıkış"]);
    }
}
