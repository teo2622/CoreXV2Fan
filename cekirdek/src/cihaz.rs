//! Cihaz katmani: komut gonder, cevabi tid/sinif/komut ile esle, mesgulde yeniden dene.
//!
//! Disaridan sadece `Komut` gonderilebilir; ham bayt gonderme yolu yoktur.

use crate::cerceve::{
    Cevap, Durum, KONTROL_MODU, Komut, RAPOR_BOYUT, cevap_coz, kasa_cevabi_coz, kasa_olayi_coz, rapor_olustur,
};
use std::time::Duration;

/// Gercek kutu icin bekleme; birim testlerinde sahte kutu beklemez (saatler hizla denenir).
pub(crate) fn uyu(d: Duration) {
    if !cfg!(test) {
        std::thread::sleep(d);
    }
}

/// Gonderdikten sonra cevap okumadan once beklenen sure.
const GONDER_SONRASI: Duration = Duration::from_millis(10);
/// Yabanci cevapta yeniden okumalar arasindaki sure.
const YENIDEN_OKU_ARASI: Duration = Duration::from_millis(20);
/// Cevap eslesmezse ayni komut en fazla bu kadar kez daha gonderilir (yeni tid ile).
const ESLESMEDI_TEKRAR: usize = 2;
/// Bir gonderime ait en fazla okuma sayisi (mesgul bekleme dahil).
const OKUMA_EN_COK: usize = 25;
/// Yutulan en fazla yabanci cevap.
const YABANCI_EN_COK: usize = 3;
/// Islem kimligi 0x00-0x1E arasinda doner.
const TID_SON: u8 = 0x1e;

/// Cihaz tasima katmani (gercek hidapi ya da sahte).
pub trait HidTasima: Send {
    fn ozellik_gonder(&mut self, r: &[u8; RAPOR_BOYUT]) -> std::io::Result<()>;
    fn ozellik_al(&mut self) -> std::io::Result<Vec<u8>>;
    fn olay_oku(&mut self, ms: i32) -> std::io::Result<Option<Vec<u8>>>;
}

#[derive(thiserror::Error, Debug)]
pub enum CihazHata {
    /// Cihazin ham durum bayti (0x01 mesgul-bitti, 0x03 basarisiz, ...).
    #[error("cihaz durum hatasi 0x{0:02x}")]
    Durum(u8),
    #[error("cevap eslesmedi")]
    Eslesmedi,
    #[error("tasima hatasi: {0}")]
    Tasima(#[from] std::io::Error),
    #[error("cihaz bulunamadi")]
    Bulunamadi,
}

impl CihazHata {
    /// Kutu komutu acikca kabul etmedi (0x03 basarisiz, 0x04 zaman asimi, 0x05 desteklenmiyor).
    pub fn reddedildi(&self) -> bool {
        matches!(self, CihazHata::Durum(3..=5))
    }

    /// Kutuya ulasilamiyor (cikarildi ya da tutamac bayat). Kutunun bir komutu reddetmesi
    /// (durum bayti) kopma degildir: okumalar calismaya devam edebilir.
    pub fn koptu(&self) -> bool {
        matches!(self, CihazHata::Tasima(_) | CihazHata::Bulunamadi)
    }
}

fn durum_bayti(d: &Durum) -> u8 {
    match d {
        Durum::Istek => 0x00,
        Durum::Mesgul => 0x01,
        Durum::Basarili => 0x02,
        Durum::Basarisiz => 0x03,
        Durum::ZamanAsimi => 0x04,
        Durum::Desteklenmiyor => 0x05,
        Durum::Bilinmeyen(x) => *x,
    }
}

/// Eslesmeyen cevaptan sonraki bekleme, 50-150 ms: `tohum` degistikce degisir, boylece ayni
/// anda konusan baska bir program (Synapse) ile adim adim gidilmez.
fn tekrar_arasi(tohum: u32) -> Duration {
    Duration::from_millis(50 + u64::from(tohum % 101))
}

fn tohum() -> u32 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.subsec_micros())
}

pub struct Cihaz {
    tasima: Box<dyn HidTasima>,
    sonraki_tid: u8,
    carpisma: bool,
    /// Son okunan cihaz modu; okunamadiysa `None` (gunluk icin).
    son_mod: Option<u8>,
}

impl Cihaz {
    pub fn yeni(t: Box<dyn HidTasima>) -> Self {
        Cihaz { tasima: t, sonraki_tid: 0, carpisma: false, son_mod: None }
    }

    fn tid_al(&mut self) -> u8 {
        let t = self.sonraki_tid;
        self.sonraki_tid = if t >= TID_SON { 0 } else { t + 1 };
        t
    }

    /// Son sorudan beri bir cevap eslesmedi mi (baska bir program ayni anda konusuyor)?
    pub fn carpisma_al(&mut self) -> bool {
        std::mem::take(&mut self.carpisma)
    }

    /// Komutu gonderir, cevabi okur. Cevap eslesmezse ayni komut yeni tid ile en fazla
    /// `ESLESMEDI_TEKRAR` kez daha gonderilir; diger hatalar hemen doner.
    pub fn gonder(&mut self, k: Komut) -> Result<Cevap, CihazHata> {
        for _ in 0..ESLESMEDI_TEKRAR {
            match self.gonder_tek(k) {
                Err(CihazHata::Eslesmedi) => uyu(tekrar_arasi(tohum())),
                sonuc => return sonuc,
            }
        }
        self.gonder_tek(k)
    }

    /// Komutu bir kez gonderir (tek tid), cevabi okur. Yeniden gonderim yoktur.
    ///
    /// Ilk okuma 10 ms sonra, sonrakiler 20 ms arayla yapilir; ayni gonderime ait
    /// toplam en fazla 25 okuma. Her okumada: cevap tid/sinif/komut ile
    /// eslesmiyorsa yabanci sayilir (en fazla 3 yabanci cevap yutulur, dorduncude
    /// `Eslesmedi`); eslesen cevap mesgulse (0x01) bir sonraki okumaya gecilir;
    /// 25 okuma sonunda hala mesgulse `Durum(1)`. Hatayi cagiran gunluge yazar.
    pub fn gonder_tek(&mut self, k: Komut) -> Result<Cevap, CihazHata> {
        let (sinif, komut) = k.sinif_komut();
        let tid = self.tid_al();
        self.tasima.ozellik_gonder(&rapor_olustur(&k, tid))?;
        uyu(GONDER_SONRASI);
        let mut yabanci = 0;
        for okuma in 0..OKUMA_EN_COK {
            if okuma > 0 {
                uyu(YENIDEN_OKU_ARASI);
            }
            let ham = self.tasima.ozellik_al()?;
            let cevap = match cevap_coz(&ham) {
                Some(c) if (c.tid, c.sinif, c.komut) == (tid, sinif, komut) => c,
                _ => {
                    yabanci += 1;
                    if yabanci > YABANCI_EN_COK {
                        log::trace!("cevap eslesmedi sinif=0x{sinif:02x} komut=0x{komut:02x}");
                        self.carpisma = true;
                        return Err(CihazHata::Eslesmedi);
                    }
                    continue;
                }
            };
            match cevap.durum {
                Durum::Basarili => return Ok(cevap),
                Durum::Mesgul => continue,
                ref d => {
                    let b = durum_bayti(d);
                    log::trace!("komut basarisiz sinif=0x{sinif:02x} komut=0x{komut:02x} durum=0x{b:02x}");
                    return Err(CihazHata::Durum(b));
                }
            }
        }
        log::trace!("komut basarisiz sinif=0x{sinif:02x} komut=0x{komut:02x} durum=0x01");
        Err(CihazHata::Durum(0x01))
    }

    /// Fan devrini okur (0x0D/0x81).
    pub fn fan_oku(&mut self) -> Result<u16, CihazHata> {
        let c = self.gonder(Komut::FanHizOku)?;
        match c.arg.get(2..4) {
            Some(&[h, l]) => Ok(u16::from_be_bytes([h, l])),
            _ => Err(CihazHata::Eslesmedi),
        }
    }

    /// Cihaz modunu okur (0x00/0x84): 0x03 = kontrol modu.
    pub fn cihaz_modu_oku(&mut self) -> Result<u8, CihazHata> {
        self.gonder(Komut::CihazModuOku)?.arg.first().copied().ok_or(CihazHata::Eslesmedi)
    }

    /// Kutu kontrol modunda degilse (ya da mod okunamiyorsa) kontrol moduna alir: baska modda
    /// kutu butun yazmalari 0x03 ile reddeder. Mod degistirildiyse `true`.
    pub fn kontrol_modunu_sagla(&mut self) -> Result<bool, CihazHata> {
        let okunan = self.cihaz_modu_oku();
        self.son_mod = okunan.as_ref().ok().copied();
        match okunan {
            Ok(KONTROL_MODU) => return Ok(false),
            Ok(m) => log::trace!("cihaz modu 0x{m:02x}; kontrol moduna aliniyor"),
            Err(e) if e.koptu() => return Err(e),
            Err(e) => log::trace!("cihaz modu okunamadi ({e}); kontrol moduna aliniyor"),
        }
        self.gonder(Komut::KontrolModu)?;
        Ok(true)
    }

    pub fn son_mod(&self) -> Option<u8> {
        self.son_mod
    }

    /// Fan modunu okur (0x0D/0x82): 0x00 = Auto, 0x01 = Manuel.
    pub fn fan_modu_oku(&mut self) -> Result<u8, CihazHata> {
        self.gonder(Komut::FanModuOku)?.arg.get(2).copied().ok_or(CihazHata::Eslesmedi)
    }

    /// Kasa sicakligini okur (0x0D/0x85); cevap beklenen bicimde degilse `None`.
    pub fn kasa_oku(&mut self) -> Result<Option<u8>, CihazHata> {
        Ok(kasa_cevabi_coz(&self.gonder(Komut::KasaOku)?.arg))
    }

    /// Kasa sicakligi olayini bekler (`05 47 TT`); yoksa ya da baska olaysa `None`.
    pub fn kasa_olayi_bekle(&mut self, ms: i32) -> Result<Option<u8>, CihazHata> {
        Ok(self.tasima.olay_oku(ms)?.and_then(|b| kasa_olayi_coz(&b)))
    }
}

/// Sahte kutu: gercek kutu gibi cevap verir. Testler ve `sahte` ozelligi icin.
/// `SahteKutu` klonlanabilir; klonlar ayni durumu paylasir. Bir klonu `Cihaz`a
/// kutulayip digerini test icin elde tutun.
#[cfg(any(test, feature = "sahte"))]
pub mod sahte {
    use super::HidTasima;
    use crate::cerceve::{Cevap, Efekt, FanModu, KONTROL_MODU, Komut, RAPOR_BOYUT};
    use std::collections::VecDeque;
    use std::sync::{Arc, Mutex, MutexGuard};

    #[derive(Default)]
    struct Ic {
        gonderilenler: Vec<Komut>,
        tidler: Vec<u8>,
        mod_: Option<FanModu>,
        hedef: Option<u16>,
        rpm: u16,
        bekleyen: VecDeque<Vec<u8>>,
        yabanci: VecDeque<Vec<u8>>,
        zorla: Option<(u8, u32)>,
        mesgul_okuma: u32,
        koptu: bool,
        olaylar: VecDeque<Vec<u8>>,
        cihaz_modu: u8,
        ret: Option<fn(&Komut) -> bool>,
        eslesmeyen: u32,
        kasa: Option<u8>,
    }

    #[derive(Clone, Default)]
    pub struct SahteKutu(Arc<Mutex<Ic>>);

    fn io_hata() -> std::io::Error {
        std::io::Error::new(std::io::ErrorKind::BrokenPipe, "sahte kutu koptu")
    }

    fn cevap_bayt(durum: u8, tid: u8, sinif: u8, komut: u8, arg: &[u8]) -> Vec<u8> {
        let mut r = vec![0u8; RAPOR_BOYUT];
        r[1] = durum;
        r[2] = tid;
        r[6] = arg.len() as u8;
        r[7] = sinif;
        r[8] = komut;
        r[9..9 + arg.len()].copy_from_slice(arg);
        r
    }

    impl SahteKutu {
        /// Kontrol modunda (0x03) baslar; bkz. `cihaz_modu_ayarla`.
        pub fn yeni() -> Self {
            let k = Self::default();
            k.cihaz_modu_ayarla(KONTROL_MODU);
            k
        }
        /// Kontrol modu disinda kutu butun yazmalari 0x03 ile reddeder, okumalar calisir.
        pub fn cihaz_modu_ayarla(&self, m: u8) {
            self.ic().cihaz_modu = m;
        }
        pub fn cihaz_modu(&self) -> u8 {
            self.ic().cihaz_modu
        }
        /// Bilgisayar uyudu: cihaz modu 0'a duser (gercek kutuda goruldu).
        pub fn uyut(&self) {
            self.cihaz_modu_ayarla(0x00);
        }
        /// Kosula uyan yazmalar cihaz modundan bagimsiz 0x03 alir (`None`: ret yok).
        pub fn reddet(&self, kosul: Option<fn(&Komut) -> bool>) {
            self.ic().ret = kosul;
        }
        /// Butun yazmalar (kontrol modu dahil) 0x03 alir; okumalar calisir.
        pub fn yazma_reddi(&self, evet: bool) {
            self.reddet(if evet { Some(|_| true) } else { None });
        }
        /// Sonraki `n` komutun cevabi baska bir tid tasir (komut yine uygulanir).
        pub fn eslesmeyen_kez(&self, n: u32) {
            self.ic().eslesmeyen = n;
        }
        /// 0x0D/0x85 okumasinin degeri; `None`: gecersiz cevap (`00 00`).
        pub fn kasa_ayarla(&self, t: Option<u8>) {
            self.ic().kasa = t;
        }
        fn ic(&self) -> MutexGuard<'_, Ic> {
            self.0.lock().unwrap()
        }
        pub fn gonderilenler(&self) -> Vec<Komut> {
            self.ic().gonderilenler.clone()
        }
        pub fn tidler(&self) -> Vec<u8> {
            self.ic().tidler.clone()
        }
        pub fn fan_modu(&self) -> Option<FanModu> {
            self.ic().mod_
        }
        pub fn hedef_rpm(&self) -> Option<u16> {
            self.ic().hedef
        }
        /// 0x81 okumasinda donecek devir.
        pub fn rpm_ayarla(&self, rpm: u16) {
            self.ic().rpm = rpm;
        }
        /// Siradaki okumada gelecek yabanci cevap (tid/sinif/komut tutmayabilir).
        pub fn yabanci_cevap_ekle(&self, c: Cevap) {
            let d = super::durum_bayti(&c.durum);
            self.ic().yabanci.push_back(cevap_bayt(d, c.tid, c.sinif, c.komut, &c.arg));
        }
        /// Sonraki tum cevaplar bu durumu tasir. 0x01 (mesgul) icin okumalar
        /// sonsuza dek mesgul doner.
        pub fn durum_zorla(&self, d: u8) {
            self.durum_zorla_kez(d, u32::MAX);
        }
        /// 0x01: sonraki `n` OKUMA mesgul doner (ayni islem, yeniden gonderim
        /// gerekmez; gercek kutu gibi). Diger durumlar: sonraki `n` komutun
        /// cevabi bu durumu tasir.
        pub fn durum_zorla_kez(&self, d: u8, n: u32) {
            let mut ic = self.ic();
            if d == 0x01 {
                ic.mesgul_okuma = n;
            } else {
                ic.zorla = Some((d, n));
            }
        }
        /// Bundan sonra her tasima cagrisi io hatasi verir.
        pub fn kopar(&self) {
            self.ic().koptu = true;
        }
        pub fn olay_ekle(&self, b: Vec<u8>) {
            self.ic().olaylar.push_back(b);
        }
    }

    impl HidTasima for SahteKutu {
        fn ozellik_gonder(&mut self, r: &[u8; RAPOR_BOYUT]) -> std::io::Result<()> {
            let mut ic = self.ic();
            if ic.koptu {
                return Err(io_hata());
            }
            let (tid, boyut, sinif, komut) = (r[2], r[6] as usize, r[7], r[8]);
            let arg = &r[9..9 + boyut];
            let k = match (sinif, komut) {
                (0x0d, 0x01) => Komut::fan_hiz(u16::from_be_bytes([arg[2], arg[3]])),
                (0x0d, 0x02) => Komut::FanModu(if arg[2] == 0 { FanModu::Auto } else { FanModu::Manuel }),
                (0x0d, 0x81) => Komut::FanHizOku,
                (0x03, 0x00) => Komut::LedAc,
                (0x03, 0x02) => Komut::IsikEfekt(if arg[2] == 0 { Efekt::Sabit } else { Efekt::Nefes }),
                (0x03, 0x03) => Komut::IsikParlaklik(arg[2]),
                (0x00, 0x84) => Komut::CihazModuOku,
                (0x00, 0x04) => {
                    assert_eq!(arg, [KONTROL_MODU, 0x00], "sahte kutu: baska cihaz modu istendi");
                    Komut::KontrolModu
                }
                (0x0d, 0x82) => Komut::FanModuOku,
                (0x0d, 0x85) => Komut::KasaOku,
                _ => panic!("sahte kutu: beyaz liste disi komut {sinif:#04x}/{komut:#04x}"),
            };
            ic.gonderilenler.push(k);
            ic.tidler.push(tid);
            let mut durum = 0x02;
            let yazma = komut & 0x80 == 0;
            let mod_reddi = ic.cihaz_modu != KONTROL_MODU && k != Komut::KontrolModu;
            if yazma && (mod_reddi || ic.ret.is_some_and(|f| f(&k))) {
                durum = 0x03;
            }
            if let Some((d, n)) = ic.zorla {
                durum = d;
                ic.zorla = if n <= 1 { None } else { Some((d, n.saturating_sub(1))) };
            }
            let cevap_arg: Vec<u8> = match k {
                Komut::FanHizOku => {
                    let b = ic.rpm.to_be_bytes();
                    vec![0x00, 0x06, b[0], b[1]]
                }
                Komut::CihazModuOku => vec![ic.cihaz_modu],
                Komut::FanModuOku => vec![0x00, 0x06, ic.mod_.map_or(0, |m| m as u8)],
                Komut::KasaOku => ic.kasa.map_or(vec![0x00, 0x00], |t| vec![0x01, t]),
                _ => arg.to_vec(),
            };
            if durum == 0x02 {
                match k {
                    Komut::FanModu(m) => ic.mod_ = Some(m),
                    Komut::FanHizAyarla(h) => ic.hedef = Some(h.deger()),
                    Komut::KontrolModu => ic.cihaz_modu = KONTROL_MODU,
                    _ => {}
                }
            }
            let mut cevap_tid = tid;
            if ic.eslesmeyen > 0 {
                ic.eslesmeyen -= 1;
                cevap_tid ^= 0x40;
            }
            ic.bekleyen.push_back(cevap_bayt(durum, cevap_tid, sinif, komut, &cevap_arg));
            Ok(())
        }

        fn ozellik_al(&mut self) -> std::io::Result<Vec<u8>> {
            let mut ic = self.ic();
            if ic.koptu {
                return Err(io_hata());
            }
            if let Some(y) = ic.yabanci.pop_front() {
                return Ok(y);
            }
            if ic.mesgul_okuma > 0 && !ic.bekleyen.is_empty() {
                if ic.mesgul_okuma != u32::MAX {
                    ic.mesgul_okuma -= 1;
                }
                let mut m = ic.bekleyen[0].clone();
                m[1] = 0x01;
                return Ok(m);
            }
            Ok(ic.bekleyen.pop_front().unwrap_or_else(|| vec![0u8; RAPOR_BOYUT]))
        }

        fn olay_oku(&mut self, _ms: i32) -> std::io::Result<Option<Vec<u8>>> {
            let mut ic = self.ic();
            if ic.koptu {
                return Err(io_hata());
            }
            Ok(ic.olaylar.pop_front())
        }
    }
}

#[cfg(test)]
mod testler {
    use super::sahte::SahteKutu;
    use super::*;
    use crate::cerceve::{Cevap, Durum, FanModu, Komut};

    fn kur() -> (Cihaz, SahteKutu) {
        let kutu = SahteKutu::yeni();
        (Cihaz::yeni(Box::new(kutu.clone())), kutu)
    }

    #[test]
    fn basarili_cevap_doner() {
        let (mut c, kutu) = kur();
        let cevap = c.gonder(Komut::FanModu(FanModu::Manuel)).unwrap();
        assert_eq!(cevap.durum, Durum::Basarili);
        assert_eq!(kutu.gonderilenler(), vec![Komut::FanModu(FanModu::Manuel)]);
    }

    #[test]
    fn yabanci_cevap_atlanir() {
        let (mut c, kutu) = kur();
        kutu.yabanci_cevap_ekle(Cevap { durum: Durum::Basarili, tid: 0x0c, sinif: 0x0d, komut: 0x81, arg: vec![0, 6, 0x04, 0x4c] });
        assert!(c.gonder(Komut::fan_hiz(1000)).is_ok());
        assert_eq!(kutu.gonderilenler().len(), 1);
    }

    #[test]
    fn dort_yabanci_cevap_eslesmedi() {
        let (mut c, kutu) = kur();
        // her gonderim 4 yabanci cevapta vazgecer; 3 gonderim
        for _ in 0..12 {
            kutu.yabanci_cevap_ekle(Cevap { durum: Durum::Basarili, tid: 0x0c, sinif: 0x0d, komut: 0x81, arg: vec![0, 6, 0x04, 0x4c] });
        }
        let h = c.gonder(Komut::fan_hiz(1000)).unwrap_err();
        assert!(matches!(h, CihazHata::Eslesmedi));
        assert!(!h.koptu() && !h.reddedildi());
    }

    #[test]
    fn mesgul_sonra_basarili() {
        let (mut c, kutu) = kur();
        kutu.durum_zorla_kez(0x01, 3);
        assert!(c.gonder(Komut::fan_hiz(1000)).is_ok());
        assert_eq!(kutu.gonderilenler().len(), 1);
    }

    #[test]
    fn kopuk_kutu_tasima_hatasi() {
        let (mut c, kutu) = kur();
        kutu.kopar();
        let h = c.gonder(Komut::fan_hiz(1000)).unwrap_err();
        assert!(matches!(h, CihazHata::Tasima(_)));
        assert!(h.koptu() && !h.reddedildi());
    }

    #[test]
    fn mesgul_bitmezse_durum_1() {
        let (mut c, kutu) = kur();
        kutu.durum_zorla_kez(0x01, 30);
        let h = c.gonder(Komut::fan_hiz(1000)).unwrap_err();
        assert!(matches!(h, CihazHata::Durum(1)));
        assert!(!h.koptu() && !h.reddedildi());
        assert_eq!(kutu.gonderilenler().len(), 1);
    }

    #[test]
    fn ayni_tid_farkli_komut_reddedilir() {
        let (mut c, kutu) = kur();
        // tek gonderim, tid'i 0; ayni tid, baska komut (0x0d/0x02)
        for _ in 0..4 {
            kutu.yabanci_cevap_ekle(Cevap { durum: Durum::Basarili, tid: 0, sinif: 0x0d, komut: 0x02, arg: vec![0, 6, 1] });
        }
        let h = c.gonder_tek(Komut::fan_hiz(1000)).unwrap_err();
        assert!(matches!(h, CihazHata::Eslesmedi));
    }

    #[test]
    fn durum_03_ret_sayilir() {
        let (mut c, kutu) = kur();
        kutu.durum_zorla(0x03);
        let h = c.gonder(Komut::fan_hiz(1000)).unwrap_err();
        assert!(matches!(h, CihazHata::Durum(3)));
        assert!(h.reddedildi() && !h.koptu());
    }

    #[test]
    fn tid_0x1e_den_sonra_0a_doner() {
        let (mut c, kutu) = kur();
        for _ in 0..32 {
            c.gonder(Komut::FanModu(FanModu::Manuel)).unwrap();
        }
        let t = kutu.tidler();
        assert_eq!(t[0x1e], 0x1e);
        assert_eq!(t[0x1f], 0x00);
    }

    #[test]
    fn fan_oku_rpm() {
        let (mut c, kutu) = kur();
        kutu.rpm_ayarla(1100);
        assert_eq!(c.fan_oku().unwrap(), 1100);
    }

    #[test]
    fn kasa_olayi_bekle_40() {
        let (mut c, kutu) = kur();
        kutu.olay_ekle(vec![0x05, 0x47, 0x28, 0, 0]);
        assert_eq!(c.kasa_olayi_bekle(10).unwrap(), Some(40));
        assert_eq!(c.kasa_olayi_bekle(10).unwrap(), None);
    }

    #[test]
    fn eslesmeyen_cevapta_yeni_tid_ile_iki_kez_daha_gonderilir() {
        let (mut c, kutu) = kur();
        kutu.eslesmeyen_kez(2);
        assert!(c.gonder(Komut::fan_hiz(1000)).is_ok());
        assert_eq!(kutu.gonderilenler(), vec![Komut::fan_hiz(1000); 3]);
        assert_eq!(kutu.tidler(), vec![0, 1, 2]);
        assert!(c.carpisma_al(), "tur fazi kaydirilsin");
        assert!(!c.carpisma_al());
        kutu.eslesmeyen_kez(3);
        assert!(matches!(c.gonder(Komut::fan_hiz(1000)), Err(CihazHata::Eslesmedi)));
        assert_eq!(kutu.gonderilenler().len(), 6);
    }

    #[test]
    fn reddedilen_komut_hemen_doner() {
        let (mut c, kutu) = kur();
        kutu.durum_zorla(0x03);
        let h = c.gonder(Komut::fan_hiz(1000)).unwrap_err();
        assert!(!h.koptu(), "ret kopma degildir");
        assert_eq!(kutu.gonderilenler().len(), 1);
    }

    #[test]
    fn tekrar_arasi_50_150_ms() {
        for t in [0, 1, 50, 100, 101, 999_999] {
            let ms = tekrar_arasi(t).as_millis();
            assert!((50..=150).contains(&ms), "{t}: {ms}");
        }
        assert_ne!(tekrar_arasi(3), tekrar_arasi(40));
    }

    #[test]
    fn kontrol_modu_sadece_gerekince() {
        let (mut c, kutu) = kur();
        assert!(!c.kontrol_modunu_sagla().unwrap());
        assert_eq!(kutu.gonderilenler(), vec![Komut::CihazModuOku]);
        kutu.uyut();
        assert!(matches!(c.gonder(Komut::fan_hiz(1000)), Err(CihazHata::Durum(3))));
        assert_eq!(c.fan_oku().unwrap(), 0, "okumalar mod 0'da calisir");
        assert!(c.kontrol_modunu_sagla().unwrap());
        assert_eq!(kutu.cihaz_modu(), 0x03);
        assert!(c.gonder(Komut::fan_hiz(1000)).is_ok());
    }

    #[test]
    fn mod_okunamazsa_yine_kontrol_modu_gonderilir() {
        let (mut c, kutu) = kur();
        kutu.durum_zorla_kez(0x05, 1);
        assert!(c.kontrol_modunu_sagla().unwrap());
        assert_eq!(kutu.gonderilenler(), vec![Komut::CihazModuOku, Komut::KontrolModu]);
    }

    #[test]
    fn fan_modu_ve_kasa_okuma() {
        let (mut c, kutu) = kur();
        c.gonder(Komut::FanModu(FanModu::Manuel)).unwrap();
        assert_eq!(c.fan_modu_oku().unwrap(), 1);
        assert_eq!(c.kasa_oku().unwrap(), None);
        kutu.kasa_ayarla(Some(41));
        assert_eq!(c.kasa_oku().unwrap(), Some(41));
    }
}
