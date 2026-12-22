//! Core X V2 komut cercevesi ve beyaz liste.
//!
//! Cihaza giden her cerceve `Komut` uzerinden kurulur. `Komut` disinda bir
//! sinif/komut cifti uretmenin acik yolu yoktur; fan devri `Rpm` uzerinden
//! 300-2800 araligina kirpilir, boylece fan durmaya ayarlanamaz.

/// Fan devri alt siniri (rpm). Fan hicbir zaman bunun altina ayarlanmaz.
pub const RPM_EN_AZ: u16 = 300;
/// Fan devri ust siniri (rpm).
pub const RPM_EN_COK: u16 = 2800;

/// Rapor boyutu: 90 bayt + basta rapor kimligi.
pub const RAPOR_BOYUT: usize = 91;
const CERCEVE_BOYUT: usize = 90;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum FanModu {
    Auto = 0,
    Manuel = 1,
}

#[derive(Clone, Copy, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
pub enum Efekt {
    Sabit = 0,
    Nefes = 1,
}

/// Kirpilmis fan devri. Alan ozel: sadece `Komut::fan_hiz` ile kurulur.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Rpm(u16);

impl Rpm {
    pub fn deger(&self) -> u16 {
        self.0
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Komut {
    FanHizAyarla(Rpm),
    FanModu(FanModu),
    FanHizOku,
    LedAc,
    IsikEfekt(Efekt),
    IsikParlaklik(u8),
    /// Cihaz modunu okur (cevap arg[0]; uykudan sonra 0x00 goruldu).
    CihazModuOku,
    /// Kutuyu kontrol moduna alir. Parametresi yoktur: sadece `03 00` kurulabilir.
    KontrolModu,
    /// Fan modunu okur (sadece `cihaz_dene`).
    FanModuOku,
    /// Kasa sicakligini okur (cevap `01 TT`).
    KasaOku,
}

/// Synapse'in kullandigi cihaz modu; bu modda yazmalar kabul edilir.
pub const KONTROL_MODU: u8 = 0x03;

impl Komut {
    /// Fan devri komutu; devir 300-2800'e kirpilir.
    pub fn fan_hiz(rpm: u16) -> Komut {
        Komut::FanHizAyarla(Rpm(rpm.clamp(RPM_EN_AZ, RPM_EN_COK)))
    }

    /// (komut sinifi, komut kimligi)
    pub fn sinif_komut(&self) -> (u8, u8) {
        match self {
            Komut::FanHizAyarla(_) => (0x0d, 0x01),
            Komut::FanModu(_) => (0x0d, 0x02),
            Komut::FanHizOku => (0x0d, 0x81),
            Komut::LedAc => (0x03, 0x00),
            Komut::IsikEfekt(_) => (0x03, 0x02),
            Komut::IsikParlaklik(_) => (0x03, 0x03),
            Komut::CihazModuOku => (0x00, 0x84),
            Komut::KontrolModu => (0x00, 0x04),
            Komut::FanModuOku => (0x0d, 0x82),
            Komut::KasaOku => (0x0d, 0x85),
        }
    }

    pub fn argumanlar(&self) -> Vec<u8> {
        match self {
            Komut::FanHizAyarla(r) => {
                let b = r.0.to_be_bytes();
                vec![0x00, 0x06, b[0], b[1]]
            }
            Komut::FanModu(m) => vec![0x00, 0x06, *m as u8],
            Komut::FanHizOku => vec![0x00, 0x06],
            Komut::LedAc => vec![0x00, 0x04, 0x01],
            Komut::IsikEfekt(e) => vec![0x00, 0x04, *e as u8],
            Komut::IsikParlaklik(p) => vec![0x00, 0x04, *p],
            Komut::CihazModuOku => vec![0x00, 0x00],
            Komut::KontrolModu => vec![KONTROL_MODU, 0x00],
            Komut::FanModuOku => vec![0x00, 0x06, 0x00, 0x00],
            Komut::KasaOku => vec![0x00; 80],
        }
    }

    /// Synapse kayitlarindaki veri boyutlari.
    fn boyut(&self) -> u8 {
        match self {
            Komut::FanHizAyarla(_) | Komut::FanModu(_) | Komut::FanHizOku => 0x06,
            Komut::LedAc | Komut::IsikEfekt(_) | Komut::IsikParlaklik(_) => 0x03,
            Komut::CihazModuOku | Komut::KontrolModu => 0x02,
            Komut::FanModuOku => 0x04,
            Komut::KasaOku => 0x50,
        }
    }
}

/// 91 baytlik rapor: bayt 0 = rapor kimligi (0), sonra 90 bayt cerceve.
/// CRC = cerceve baytlari 2..87'nin XOR'u (cerceve[88]).
pub fn rapor_olustur(k: &Komut, tid: u8) -> [u8; RAPOR_BOYUT] {
    let mut r = [0u8; RAPOR_BOYUT];
    let (sinif, komut) = k.sinif_komut();
    let arg = k.argumanlar();
    r[2] = tid;
    r[6] = k.boyut();
    r[7] = sinif;
    r[8] = komut;
    r[9..9 + arg.len()].copy_from_slice(&arg);
    r[89] = r[3..89].iter().fold(0, |a, b| a ^ b);
    r
}

#[derive(Clone, PartialEq, Debug)]
pub enum Durum {
    Istek,
    Mesgul,
    Basarili,
    Basarisiz,
    ZamanAsimi,
    Desteklenmiyor,
    Bilinmeyen(u8),
}

#[derive(Clone, PartialEq, Debug)]
pub struct Cevap {
    pub durum: Durum,
    pub tid: u8,
    pub sinif: u8,
    pub komut: u8,
    pub arg: Vec<u8>,
}

/// Cihaz cevabini cozer. 91 baytlik ise ilk bayt (rapor kimligi) atilir;
/// 90 bayttan kisaysa `None`.
pub fn cevap_coz(b: &[u8]) -> Option<Cevap> {
    let b = if b.len() >= RAPOR_BOYUT { &b[1..] } else { b };
    if b.len() < CERCEVE_BOYUT {
        return None;
    }
    let durum = match b[0] {
        0x00 => Durum::Istek,
        0x01 => Durum::Mesgul,
        0x02 => Durum::Basarili,
        0x03 => Durum::Basarisiz,
        0x04 => Durum::ZamanAsimi,
        0x05 => Durum::Desteklenmiyor,
        x => Durum::Bilinmeyen(x),
    };
    let boyut = (b[5] as usize).min(CERCEVE_BOYUT - 8);
    Some(Cevap {
        durum,
        tid: b[1],
        sinif: b[6],
        komut: b[7],
        arg: b[8..8 + boyut].to_vec(),
    })
}

/// `Komut::KasaOku` cevabi: sadece `01 TT`, TT 1-100 kabul edilir.
pub fn kasa_cevabi_coz(arg: &[u8]) -> Option<u8> {
    match arg {
        [0x01, t @ 1..=100] => Some(*t),
        _ => None,
    }
}

/// Kasa sicakligi olayi: `05 47 TT` -> `Some(TT)`.
pub fn kasa_olayi_coz(b: &[u8]) -> Option<u8> {
    match b {
        [0x05, 0x47, t, ..] => Some(*t),
        _ => None,
    }
}

#[cfg(test)]
mod testler {
    use super::*;

    #[test]
    fn fan_1300_baytlari() {
        let r = rapor_olustur(&Komut::fan_hiz(1300), 0x0a);
        assert_eq!(&r[1..12], &[0x00, 0x0a, 0, 0, 0, 0x06, 0x0d, 0x01, 0x00, 0x06, 0x05]);
        assert_eq!(r[12], 0x14);
        assert_eq!(r[89], 0x1d);
        assert_eq!(r[90], 0);
    }
    #[test]
    fn mod_manuel_crc() {
        assert_eq!(rapor_olustur(&Komut::FanModu(FanModu::Manuel), 0)[89], 0x0e);
    }
    #[test]
    fn parlaklik_50_crc() {
        let r = rapor_olustur(&Komut::IsikParlaklik(0x80), 0);
        assert_eq!(&r[6..12], &[0x03, 0x03, 0x03, 0x00, 0x04, 0x80]);
        assert_eq!(r[89], 0x87);
    }
    #[test]
    fn fan_hiz_kirpilir() {
        assert_eq!(Komut::fan_hiz(0).argumanlar(), vec![0, 6, 0x01, 0x2c]); // 300
        assert_eq!(Komut::fan_hiz(9000).argumanlar(), vec![0, 6, 0x0a, 0xf0]); // 2800
    }
    #[test]
    fn fan_oku_cevabi() {
        let mut b = [0u8; 90];
        b[0] = 0x02;
        b[1] = 0x0c;
        b[5] = 4;
        b[6] = 0x0d;
        b[7] = 0x81;
        b[8..12].copy_from_slice(&[0, 6, 0x04, 0x4c]);
        let c = cevap_coz(&b).unwrap();
        assert!(matches!(c.durum, Durum::Basarili));
        assert_eq!((c.tid, c.sinif, c.komut), (0x0c, 0x0d, 0x81));
        assert_eq!(&c.arg[2..4], &[0x04, 0x4c]);
    }
    #[test]
    fn kasa_olayi() {
        assert_eq!(kasa_olayi_coz(&[0x05, 0x47, 0x28, 0, 0]), Some(40));
        assert_eq!(kasa_olayi_coz(&[0x05, 0x48, 0x28]), None);
    }
    #[test]
    fn led_ac_sadece_01() {
        assert_eq!(Komut::LedAc.argumanlar(), vec![0x00, 0x04, 0x01]);
    }

    /// `yakalamalar/6_synapse_acilis.pcapng` icindeki dort cerceve, bayt bayt (CRC kayittaki).
    #[test]
    fn synapse_acilis_cerceveleri() {
        let cerceve = |bas: &[u8], crc: u8| {
            let mut c = [0u8; 90];
            c[..bas.len()].copy_from_slice(bas);
            c[88] = crc;
            c
        };
        for (k, tid, beklenen) in [
            (Komut::CihazModuOku, 0x01, cerceve(&[0, 0x01, 0, 0, 0, 0x02, 0x00, 0x84, 0x00, 0x00], 0x86)),
            (Komut::KontrolModu, 0x02, cerceve(&[0, 0x02, 0, 0, 0, 0x02, 0x00, 0x04, 0x03, 0x00], 0x05)),
            (Komut::FanModuOku, 0x0a, cerceve(&[0, 0x0a, 0, 0, 0, 0x04, 0x0d, 0x82, 0x00, 0x06], 0x8d)),
            (Komut::KasaOku, 0x0d, cerceve(&[0, 0x0d, 0, 0, 0, 0x50, 0x0d, 0x85], 0xd8)),
        ] {
            let r = rapor_olustur(&k, tid);
            assert_eq!(r[0], 0);
            assert_eq!(&r[1..], &beklenen[..], "{k:?}");
        }
    }

    #[test]
    fn kasa_cevabi_sadece_01_ve_1_100() {
        assert_eq!(kasa_cevabi_coz(&[0x01, 0x29]), Some(41));
        assert_eq!(kasa_cevabi_coz(&[0x01, 100]), Some(100));
        for kotu in [&[0x01, 0][..], &[0x01, 101], &[0x00, 0x29], &[0x01], &[], &[0x01, 0x29, 0x00]] {
            assert_eq!(kasa_cevabi_coz(kotu), None, "{kotu:?}");
        }
    }
}
