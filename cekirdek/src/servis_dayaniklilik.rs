//! Servisin dayaniklilik testleri: kutu komutlari reddeder, baglanti kopar, bilgisayar uyur,
//! Synapse fani degistirir. Zaman saniye saniye elle ilerletilir (sahte kutu beklemez).

use super::*;
use crate::cihaz::sahte::SahteKutu;
use std::sync::{Arc, Mutex};

const AUTO: Komut = Komut::FanModu(FanModu::Auto);
const MANUEL: Komut = Komut::FanModu(FanModu::Manuel);

struct Sim {
    s: Servis,
    kutu: SahteKutu,
    /// `None`: kutu cikarildi.
    takili: Arc<Mutex<Option<SahteKutu>>>,
    /// Acma denemelerinin zamanlari (sn).
    acmalar: Arc<Mutex<Vec<u64>>>,
    saat: Arc<Mutex<u64>>,
    t0: Instant,
    /// Siradaki saniye.
    t: u64,
    bildirimler: Vec<Bildirim>,
    yol: PathBuf,
    _dizin: tempfile::TempDir,
}

fn tamam() -> Ayarlar {
    Ayarlar { sihirbaz_tamam: true, ..Default::default() }
}

fn sim_ayarla(ayar: Ayarlar) -> Sim {
    let dizin = tempfile::tempdir().unwrap();
    let yol = dizin.path().join("ayarlar.json");
    ayar.kaydet(&yol).unwrap();
    sim_dosyadan(dizin, yol)
}

fn sim_dosyadan(dizin: tempfile::TempDir, yol: PathBuf) -> Sim {
    let kutu = SahteKutu::yeni();
    kutu.rpm_ayarla(1000);
    let takili = Arc::new(Mutex::new(Some(kutu.clone())));
    let (acmalar, saat) = (Arc::new(Mutex::new(Vec::new())), Arc::new(Mutex::new(0)));
    let (t2, a2, s2) = (takili.clone(), acmalar.clone(), saat.clone());
    let ac: Acici = Box::new(move || {
        a2.lock().unwrap().push(*s2.lock().unwrap());
        match t2.lock().unwrap().clone() {
            Some(k) => Ok(Box::new(k) as Box<dyn HidTasima>),
            None => Err(CihazHata::Bulunamadi),
        }
    });
    let s = Servis::yeni(yol.clone(), ac, Box::new(crate::gpu::GpuYok));
    Sim { s, kutu, takili, acmalar, saat, t0: Instant::now(), t: 0, bildirimler: Vec::new(), yol, _dizin: dizin }
}

fn sim() -> Sim {
    sim_ayarla(tamam())
}

impl Sim {
    fn adim(&mut self, istekler: Vec<Istek>, tur: bool) {
        *self.saat.lock().unwrap() = self.t;
        let b = self.s.adim(self.t0 + Duration::from_secs(self.t), istekler, tur);
        self.bildirimler.extend(b);
    }
    /// `sn` tur calistirir.
    fn ilerle(&mut self, sn: u64) {
        for _ in 0..sn {
            self.adim(vec![], true);
            self.t += 1;
        }
    }
    /// Istegi turlar arasinda isler.
    fn iste(&mut self, i: Istek) {
        self.adim(vec![i], false);
    }
    fn n(&self) -> usize {
        self.kutu.gonderilenler().len()
    }
    /// `n`'den sonra gonderilen yazmalar (okumalar haric).
    fn yazmalar(&self, n: usize) -> Vec<Komut> {
        self.kutu.gonderilenler()[n..].iter().copied().filter(|k| k.sinif_komut().1 & 0x80 == 0).collect()
    }
    fn say(&self, n: usize, k: Komut) -> usize {
        self.yazmalar(n).into_iter().filter(|x| *x == k).count()
    }
    fn kasa_olayi(&self, t: u8) {
        self.kutu.olay_ekle(vec![0x05, 0x47, t]);
    }
    fn bant(&self, b: Bant) -> bool {
        self.s.ozet().bantlar.contains(&b)
    }
    /// Synapse acik ve fani 1500'de tutuyor: servis birakana kadar.
    fn cakistir(&mut self) {
        self.iste(Istek::SynapseAcildi);
        self.kutu.rpm_ayarla(1500);
        for _ in 0..300 {
            self.ilerle(1);
            if self.s.birakildi {
                return;
            }
        }
        panic!("birakilmadi");
    }
}

// --- F1: cakisma ve ret

#[test]
fn synapse_yokken_yazma_hatasi_birakmaz_ve_kendini_toparlar() {
    let mut d = sim();
    d.ilerle(100);
    assert_eq!(d.kutu.fan_modu(), Some(FanModu::Manuel));
    d.kutu.yazma_reddi(true);
    d.ilerle(60);
    assert!(!d.s.birakildi);
    d.kutu.yazma_reddi(false);
    let n = d.n();
    d.ilerle(12);
    assert!(d.say(n, MANUEL) >= 1 && d.say(n, Komut::fan_hiz(1000)) >= 1, "{:?}", d.yazmalar(n));
    assert_eq!(d.s.ozet().synapse, SynapseDurumu::Kapali);
    assert_eq!(d.say(0, AUTO), 0);
    assert_eq!(d.bildirimler, vec![]);
}

#[test]
fn hedefe_ulasamayan_fan_saatlerce_hedefini_alir() {
    let mut a = tamam();
    a.bildirimler.kasa_esik = None;
    let mut d = sim_ayarla(a);
    d.kutu.rpm_ayarla(1650);
    d.kasa_olayi(60);
    let saat = 3 * 3600;
    d.ilerle(saat);
    assert!(!d.s.birakildi);
    assert_eq!(d.say(0, AUTO), 0);
    assert_eq!(d.kutu.hedef_rpm(), Some(1800));
    let hiz = d.say(0, Komut::fan_hiz(1800)) as u64;
    assert!(hiz >= saat / 31, "30 sn'de bir hedef: {hiz}");
    let manuel = d.say(0, MANUEL) as u64;
    assert!((saat / 120..=saat / 30).contains(&manuel), "sinirli aralikla Manuel: {manuel}");
    // son saatte de suruyor
    let n = d.n();
    d.ilerle(120);
    assert!(d.say(n, Komut::fan_hiz(1800)) >= 3 && d.say(n, MANUEL) >= 1);
    assert_eq!(d.bildirimler, vec![]);
}

#[test]
fn ret_sirasinda_devir_gorunur_bant_10_sn_sonra() {
    let mut d = sim();
    d.kutu.rpm_ayarla(1440);
    d.kutu.yazma_reddi(true);
    d.ilerle(10);
    let o = d.s.ozet();
    assert!(o.bagli, "okumalar calisirken kutu bagli sayilir");
    assert_eq!(o.fan_rpm, Some(1440));
    assert!(!d.bant(Bant::KutuReddediyor));
    d.ilerle(1);
    for _ in 0..200 {
        d.ilerle(1);
        let o = d.s.ozet();
        assert!(o.bagli && o.fan_rpm == Some(1440), "t={}", d.t);
        assert!(d.bant(Bant::KutuReddediyor) && !d.bant(Bant::KutuYok) && !d.bant(Bant::SynapseYonetiyor));
        assert_eq!(o.hedef_rpm, None, "uygulanmayan hedef gosterilmez");
    }
    assert_eq!(d.bildirimler, vec![], "ret bildirim uretmez");
    d.kutu.yazma_reddi(false);
    d.ilerle(11);
    assert!(!d.bant(Bant::KutuReddediyor));
    assert_eq!(d.s.ozet().hedef_rpm, Some(1000));
}

#[test]
fn ret_1_2_5_10_sn_araliklarla_sonsuza_dek_denenir() {
    let mut d = sim();
    d.kutu.yazma_reddi(true);
    let mut zamanlar = Vec::new();
    for t in 0..60 {
        let n = d.n();
        d.ilerle(1);
        if d.say(n, MANUEL) > 0 {
            zamanlar.push(t);
        }
    }
    assert_eq!(zamanlar, vec![0, 1, 3, 8, 18, 28, 38, 48, 58]);
    d.ilerle(3600);
    let n = d.n();
    d.ilerle(60);
    assert_eq!(d.say(n, MANUEL), 6, "bir saat sonra da 10 sn'de bir");
}

#[test]
fn synapse_acikken_de_yazma_hatasi_cakisma_sayilmaz() {
    let mut d = sim();
    d.iste(Istek::SynapseAcildi);
    d.ilerle(30);
    d.kutu.yazma_reddi(true);
    d.kutu.rpm_ayarla(1500); // kutu kendi basina yonetiyor
    d.ilerle(600);
    assert!(!d.s.birakildi);
    assert_eq!(d.s.ozet().synapse, SynapseDurumu::AcikKarismiyor);
    // duzelince fan yeni hedefe inerken de cakisma sayilmaz
    d.kutu.yazma_reddi(false);
    d.ilerle(30);
    assert!(!d.s.birakildi);
    d.kutu.rpm_ayarla(1000);
    d.ilerle(200);
    assert!(!d.s.birakildi);
}

#[test]
fn synapse_kapaliyken_biriken_sapma_synapse_acilinca_birakmaz() {
    let mut d = sim();
    d.kutu.rpm_ayarla(1500);
    d.ilerle(400);
    d.iste(Istek::SynapseAcildi);
    d.ilerle(31);
    assert!(!d.s.birakildi, "once bir kez geri alinir");
    d.ilerle(120);
    assert!(d.s.birakildi, "Synapse acikken suren sapma cakismadir");
}

#[test]
fn birakirken_auto_borcu_odenene_kadar_denenir() {
    let mut d = sim();
    d.kutu.reddet(Some(|k| *k == AUTO));
    d.cakistir();
    let n = d.n();
    assert_ne!(d.kutu.fan_modu(), Some(FanModu::Auto));
    d.ilerle(100);
    assert!(d.say(n, AUTO) >= 5);
    assert!(d.yazmalar(n).iter().all(|k| *k == AUTO), "{:?}", d.yazmalar(n));
    d.kutu.reddet(None);
    d.ilerle(11);
    assert_eq!(d.kutu.fan_modu(), Some(FanModu::Auto));
    let n = d.n();
    d.ilerle(600);
    assert_eq!(d.yazmalar(n), vec![], "borc odendi: baska yazma yok");
}

#[test]
fn auto_borcu_yeniden_baglaninca_odenir() {
    let mut d = sim();
    d.kutu.reddet(Some(|k| *k == AUTO));
    d.cakistir();
    // kutu cikarilip takildi
    d.kutu.kopar();
    *d.takili.lock().unwrap() = None;
    d.ilerle(5);
    let yeni = SahteKutu::yeni();
    yeni.rpm_ayarla(1500);
    d.kutu = yeni.clone();
    *d.takili.lock().unwrap() = Some(yeni);
    d.ilerle(30);
    assert_eq!(d.yazmalar(0), vec![AUTO]);
    d.ilerle(300);
    assert_eq!(d.yazmalar(0), vec![AUTO]);
    assert!(d.s.birakildi, "Synapse calisirken yonetim kendiliginden geri alinmaz");
}

// --- F2: cevap carpismasi

#[test]
fn eslesmeyen_cevap_turda_toparlanir_ve_fazi_kaydirir() {
    let mut d = sim();
    d.ilerle(5);
    assert!(!d.s.faz_al());
    d.kutu.eslesmeyen_kez(1);
    d.ilerle(1);
    assert_eq!(d.s.ozet().fan_rpm, Some(1000));
    assert!(d.s.faz_al());
    assert!(!d.s.faz_al());
}

// --- F3: fani birakma

#[test]
fn cikis_tutamac_yokken_kutuyu_acip_birakir() {
    let mut d = sim();
    d.ilerle(5);
    d.s.cihaz = None; // baglanti az once dustu, yeniden acma bekleniyor
    d.iste(Istek::Cikis);
    assert_eq!(d.kutu.fan_modu(), Some(FanModu::Auto));
    assert!(d.s.bitti && d.s.cihaz.is_none());
}

#[test]
fn birakma_uc_kez_denenir() {
    for (ret, sonuc) in [(2, Some(FanModu::Auto)), (100, Some(FanModu::Manuel))] {
        let mut d = sim();
        d.ilerle(5);
        let n = d.n();
        // mod komutlari dahil her sey reddedilir
        d.kutu.durum_zorla_kez(0x04, if ret == 2 { 4 } else { ret });
        d.iste(Istek::Cikis);
        assert_eq!(d.kutu.fan_modu(), sonuc, "ret={ret}: {:?}", d.yazmalar(n));
        assert!(d.say(n, AUTO) <= 6, "{:?}", d.yazmalar(n));
        assert!(d.s.bitti);
    }
}

#[test]
fn birakma_basarisizsa_false_doner() {
    let mut d = sim();
    d.ilerle(5);
    d.kutu.yazma_reddi(true);
    assert!(!d.s.kutuyu_birak(Birakma::Auto, "deneme"));
    d.kutu.yazma_reddi(false);
    assert!(d.s.kutuyu_birak(Birakma::Auto, "deneme"));
}

#[test]
fn sabit_devir_birakmasi_da_yeniden_denenir_ve_auto_yedegi_var() {
    let ayar = || Ayarlar { cikis: CikisDavranisi::Sabit { rpm: 1200 }, ..tamam() };
    let mut d = sim_ayarla(ayar());
    d.ilerle(5);
    d.s.cihaz = None;
    d.kutu.durum_zorla_kez(0x04, 1);
    d.iste(Istek::Cikis);
    assert_eq!((d.kutu.fan_modu(), d.kutu.hedef_rpm()), (Some(FanModu::Manuel), Some(1200)));
    // devir hic kabul edilmezse kutu Auto'ya birakilir: fan eski devirde kilitli kalmasin
    let mut d = sim_ayarla(ayar());
    d.ilerle(5);
    d.kutu.reddet(Some(|k| matches!(k, Komut::FanHizAyarla(_))));
    d.iste(Istek::Cikis);
    assert_eq!(d.kutu.fan_modu(), Some(FanModu::Auto));
}

#[test]
fn birakilmisken_cikis_ve_uyku_bir_sey_gondermez() {
    for i in [Istek::Cikis, Istek::GucAskiya] {
        let mut d = sim();
        d.cakistir();
        assert_eq!(d.kutu.fan_modu(), Some(FanModu::Auto));
        let n = d.n();
        d.iste(i);
        assert_eq!(d.yazmalar(n), vec![]);
    }
}

#[test]
fn uykuya_gecerken_tutamac_yoksa_da_auto() {
    let mut d = sim();
    d.ilerle(5);
    d.s.cihaz = None;
    d.iste(Istek::GucAskiya);
    assert_eq!(d.kutu.fan_modu(), Some(FanModu::Auto));
    assert!(!d.s.ozet().bagli);
    assert_eq!(d.s.ozet().askiya_sira, 1);
}

#[test]
fn panikten_sonra_tutamac_yoksa_da_auto() {
    let mut d = sim();
    d.ilerle(5);
    d.s.cihaz = None;
    d.s.panik_sonrasi();
    assert_eq!(d.kutu.fan_modu(), Some(FanModu::Auto));
}

// --- F4: uyanis

#[test]
fn uyanistan_sonra_5_sn_beklenir() {
    let mut d = sim();
    d.ilerle(5);
    d.iste(Istek::GucAskiya);
    d.ilerle(5);
    assert!(d.s.ozet().bekliyor && !d.bant(Bant::KutuYok));
    let (n, a) = (d.n(), d.acmalar.lock().unwrap().len());
    d.iste(Istek::GucDevam);
    d.ilerle(5);
    assert_eq!((d.n(), d.acmalar.lock().unwrap().len()), (n, a), "5 sn dolmadan kutu acilmaz");
    let o = d.s.ozet();
    assert!(!o.bagli && o.bekliyor && !o.bantlar.contains(&Bant::KutuYok));
    d.ilerle(1);
    assert_eq!(d.yazmalar(n)[..2], [MANUEL, Komut::fan_hiz(1000)]);
    let o = d.s.ozet();
    assert!(o.bagli && !o.bekliyor);
}

#[test]
fn kisa_uyanis_kutuyu_autoda_birakir() {
    let mut d = sim();
    d.ilerle(5);
    d.iste(Istek::GucAskiya);
    let n = d.n();
    for _ in 0..5 {
        d.ilerle(2);
        d.iste(Istek::GucDevam);
        d.ilerle(3);
        d.iste(Istek::GucAskiya);
        d.ilerle(20);
    }
    assert_eq!(d.kutu.gonderilenler()[n..], []);
    assert_eq!(d.kutu.fan_modu(), Some(FanModu::Auto));
}

#[test]
fn askidayken_donan_surec_kendiliginden_baglanmaz() {
    // Modern Standby: surec saatlerce durdurulur, arada bir saniye calisir
    let mut d = sim();
    d.ilerle(5);
    d.iste(Istek::GucAskiya);
    let n = d.n();
    for _ in 0..20 {
        d.t += 600;
        d.ilerle(2);
    }
    assert_eq!(d.kutu.gonderilenler()[n..], []);
    // uyanis beklerken donarsa sure bastan baslar
    d.iste(Istek::GucDevam);
    d.ilerle(1);
    d.t += 600;
    d.ilerle(2);
    assert_eq!(d.kutu.gonderilenler()[n..], []);
    d.ilerle(5);
    assert!(d.s.ozet().bagli);
}

#[test]
fn donmadan_sonra_ilk_is_istek_olsa_da_kutu_acilmaz() {
    // Donma bitince ekran mesaji turdan ve guc mesajindan once islenebilir
    for uyanis in [false, true] {
        let mut d = sim();
        d.ilerle(5);
        d.iste(Istek::GucAskiya);
        if uyanis {
            d.iste(Istek::GucDevam);
        }
        let n = d.n();
        d.t += 116;
        d.iste(Istek::EkranKapali(false));
        assert_eq!(d.kutu.gonderilenler()[n..], [], "uyanis={uyanis}");
        d.iste(Istek::GucDevam);
        d.ilerle(4);
        assert_eq!(d.kutu.gonderilenler()[n..], [], "uyanis={uyanis}");
        d.ilerle(3);
        assert!(d.s.ozet().bagli);
    }
}

#[test]
fn ret_surerken_okumalar_baglantiyi_saglam_gostermez() {
    let mut d = sim();
    d.kutu.yazma_reddi(true);
    d.ilerle(30);
    assert!(d.s.ozet().bagli);
    assert!(!d.s.saglam);
    d.kutu.yazma_reddi(false);
    d.ilerle(15);
    assert!(d.s.saglam);
}

#[test]
fn gunluk_konu_basina_seyrek_uyanista_yeniden() {
    let mut d = sim();
    let t = |sn| d.t0 + Duration::from_secs(sn);
    let (t0, t1, t2) = (t(0), t(10), t(20));
    assert!(d.s.seyrek(Konu::Ret, t0));
    assert!(!d.s.seyrek(Konu::Ret, t1));
    assert!(d.s.seyrek(Konu::KontrolHatasi, t1));
    d.s.istek(Istek::GucDevam, t1);
    assert!(d.s.seyrek(Konu::Ret, t2), "her uyanis gunlukte gorunsun");
}

// --- F5: isik ve kasa sicakligi

#[test]
fn isik_reddi_baglantiyi_dusurmez_fan_yonetimi_surer() {
    let mut d = sim();
    d.kutu.reddet(Some(|k| k.sinif_komut().0 == 0x03));
    d.kasa_olayi(46);
    d.ilerle(300);
    assert_eq!(*d.acmalar.lock().unwrap(), vec![0]);
    let o = d.s.ozet();
    assert!(o.bagli && o.kasa_c == Some(46.0) && !d.bant(Bant::KutuReddediyor));
    assert_eq!(d.kutu.hedef_rpm(), Some(1100));
    let efekt = Komut::IsikEfekt(crate::cerceve::Efekt::Sabit);
    let k = d.say(0, efekt);
    assert!((5..=20).contains(&k), "isik kendi araligiyla denenir: {k}");
    d.kutu.reddet(None);
    d.ilerle(61);
    assert_eq!(d.yazmalar(0).iter().filter(|k| matches!(k, Komut::IsikParlaklik(_))).count(), 1);
}

#[test]
fn kasa_sicakligi_kisa_kopmada_korunur_uykuda_silinir() {
    let mut d = sim();
    d.kasa_olayi(46);
    d.ilerle(3);
    let kopar = |d: &mut Sim, sn: u64| {
        d.kutu.kopar();
        *d.takili.lock().unwrap() = None;
        d.ilerle(sn);
        assert_eq!(d.s.ozet().kasa_c, None, "bagli degilken gosterilmez");
        let yeni = SahteKutu::yeni();
        yeni.rpm_ayarla(1000);
        d.kutu = yeni.clone();
        *d.takili.lock().unwrap() = Some(yeni);
        d.ilerle(11);
        assert!(d.s.ozet().bagli);
    };
    kopar(&mut d, 60);
    assert_eq!(d.s.ozet().kasa_c, Some(46.0));
    assert_eq!(d.kutu.hedef_rpm(), Some(1100));
    kopar(&mut d, 290);
    assert_eq!(d.s.ozet().kasa_c, None, "5 dakikadan eski deger kullanilmaz");
    d.kasa_olayi(46);
    d.ilerle(1);
    d.iste(Istek::GucAskiya);
    d.iste(Istek::GucDevam);
    d.ilerle(7);
    assert!(d.s.ozet().bagli);
    assert_eq!(d.s.ozet().kasa_c, None, "uykudan sonra eski deger yok");
}

// --- F6: ilk acilis

#[test]
fn sihirbaz_bitmeden_1000_rpm_altina_inilmez() {
    let cikis = CikisDavranisi::Sabit { rpm: 500 };
    let mut d = sim_ayarla(Ayarlar { cikis, ..Default::default() });
    d.kasa_olayi(30); // Noctua Dengeli: 600
    d.ilerle(60);
    assert_eq!(d.kutu.hedef_rpm(), Some(1000));
    d.iste(Istek::AyarlarDegisti(Ayarlar { cikis, ..tamam() }));
    d.ilerle(1);
    assert_eq!(d.kutu.hedef_rpm(), Some(600), "Noctua secildikten sonra");
    d.iste(Istek::AyarlarDegisti(Ayarlar { cikis, ..Default::default() }));
    d.iste(Istek::Cikis);
    assert_eq!(d.kutu.hedef_rpm(), Some(1000), "cikis devri de");
}

#[test]
fn tasinan_1_1_ayarlari_sihirbazdan_once_de_gecerli() {
    let dizin = tempfile::tempdir().unwrap();
    let yol = dizin.path().join("ayarlar.json");
    std::fs::write(&yol, include_str!("../tests/fixtures/ayarlar_v11.json")).unwrap();
    for _ in 0..2 {
        // ikinci tur: tasinmis dosya yeniden okunur
        let d2 = tempfile::tempdir().unwrap();
        let y2 = d2.path().join("ayarlar.json");
        std::fs::copy(&yol, &y2).unwrap();
        let mut d = sim_dosyadan(d2, y2);
        d.kasa_olayi(30); // "Gece" profili: 400
        d.ilerle(5);
        assert_eq!(d.kutu.hedef_rpm(), Some(400));
        std::fs::copy(&d.yol, &yol).unwrap();
    }
}

// --- F7: okunamayan ayar dosyasi

#[test]
fn okunamayan_ayar_dosyasi_acilinca_okunur() {
    use std::os::windows::fs::OpenOptionsExt;
    let dizin = tempfile::tempdir().unwrap();
    let yol = dizin.path().join("ayarlar.json");
    Ayarlar { aktif_profil: "Performans".into(), ..tamam() }.kaydet(&yol).unwrap();
    let once = std::fs::read(&yol).unwrap();
    let kilit = std::fs::OpenOptions::new().read(true).share_mode(0).open(&yol).unwrap();
    let mut d = sim_dosyadan(dizin, yol.clone());
    d.ilerle(12);
    assert_eq!(d.s.ozet().aktif_profil, "Dengeli");
    drop(kilit);
    d.ilerle(6);
    assert_eq!(d.s.ozet().aktif_profil, "Performans");
    // calisirken kilitliyken degisen dosya da sonradan okunur
    Ayarlar { aktif_profil: "Sessiz".into(), ..tamam() }.kaydet(&yol).unwrap();
    let kilit = std::fs::OpenOptions::new().read(true).share_mode(0).open(&yol).unwrap();
    d.ilerle(12);
    assert_eq!(d.s.ozet().aktif_profil, "Performans");
    drop(kilit);
    d.ilerle(6);
    assert_eq!(d.s.ozet().aktif_profil, "Sessiz");
    assert_ne!(std::fs::read(&yol).unwrap(), once);
}

// --- F10

#[test]
fn synapse_acildiktan_10_sn_sonra_manuel_hedef_ve_isik() {
    let mut d = sim();
    d.ilerle(3);
    d.iste(Istek::SynapseAcildi);
    let n = d.n();
    d.ilerle(10);
    assert_eq!(d.yazmalar(n), vec![]);
    d.ilerle(1);
    let y = d.yazmalar(n);
    assert_eq!(y[..2], [MANUEL, Komut::fan_hiz(1000)]);
    assert_eq!(y.len(), 5, "{y:?}");
}

// --- F11: kontrol modu ve kasa okuma

#[test]
fn mod_0_kutu_kontrol_moduna_alinip_yonetilir() {
    let mut d = sim();
    d.kutu.cihaz_modu_ayarla(0);
    d.ilerle(1);
    let k = d.kutu.gonderilenler();
    assert_eq!(k[..2], [Komut::CihazModuOku, Komut::KontrolModu]);
    assert_eq!(d.yazmalar(0)[1..3], [MANUEL, Komut::fan_hiz(1000)]);
    assert_eq!((d.kutu.fan_modu(), d.kutu.hedef_rpm()), (Some(FanModu::Manuel), Some(1000)));
    d.ilerle(60);
    assert_eq!(d.say(0, Komut::KontrolModu), 1);
    assert_eq!(*d.acmalar.lock().unwrap(), vec![0]);
}

#[test]
fn uykudan_sonra_kendi_toparlar() {
    let mut d = sim();
    d.ilerle(10);
    d.iste(Istek::GucAskiya);
    d.kutu.uyut();
    d.t += 3600;
    d.iste(Istek::GucDevam);
    let n = d.n();
    d.ilerle(7);
    assert_eq!(d.kutu.fan_modu(), Some(FanModu::Manuel));
    assert_eq!(d.say(n, Komut::KontrolModu), 1);
    assert_eq!(d.say(n, Komut::fan_hiz(1000)), 1, "ret yok: {:?}", d.yazmalar(n));
    assert!(!d.bant(Bant::KutuReddediyor));
}

#[test]
fn calisirken_mod_dusunce_ayni_turda_onarilir() {
    // uyku bildirimi kacti: sonraki 30 sn'lik yeniden gonderim ret alir
    let mut d = sim();
    d.ilerle(5);
    d.kutu.uyut();
    d.kutu.kasa_ayarla(None);
    let n = d.n();
    d.ilerle(30);
    assert_eq!(d.kutu.cihaz_modu(), 3);
    assert_eq!(d.kutu.fan_modu(), Some(FanModu::Manuel));
    assert_eq!(d.yazmalar(n), vec![Komut::fan_hiz(1000), Komut::KontrolModu, MANUEL, Komut::fan_hiz(1000)]);
    // isik reddi de modu onarir
    d.kutu.uyut();
    let n = d.n();
    d.iste(Istek::EkranKapali(true));
    assert_eq!(d.kutu.cihaz_modu(), 3);
    let y = d.yazmalar(n);
    assert_eq!(y[1], Komut::KontrolModu);
    assert!(y.contains(&Komut::IsikParlaklik(0)));
    assert_eq!(y[y.len() - 2..], [MANUEL, Komut::fan_hiz(1000)], "ayni adimda fan da yeniden: {y:?}");
}

#[test]
fn mod_0da_birakma_calisir() {
    for i in [Istek::Cikis, Istek::GucAskiya] {
        let mut d = sim();
        d.ilerle(5);
        d.kutu.uyut();
        let n = d.n();
        d.iste(i);
        assert_eq!(d.kutu.fan_modu(), Some(FanModu::Auto));
        assert_eq!(d.yazmalar(n), vec![AUTO, Komut::KontrolModu, AUTO], "mod cikista geri alinmaz");
    }
}

#[test]
fn birakilmisken_kontrol_modu_gonderilmez() {
    let mut d = sim();
    d.cakistir();
    let n = d.n();
    d.kutu.uyut();
    d.kutu.kasa_ayarla(Some(44));
    d.ilerle(100);
    assert_eq!(d.yazmalar(n), vec![]);
    assert_eq!(d.s.ozet().kasa_c, Some(44.0), "okumalar surer");
}

#[test]
fn kasa_sicakligi_baglaninca_ve_30_sn_de_bir_okunur() {
    let mut d = sim();
    d.kutu.kasa_ayarla(Some(46));
    d.ilerle(1);
    assert_eq!(d.s.ozet().kasa_c, Some(46.0));
    assert!(!d.bant(Bant::KasaBekleniyor));
    assert_eq!(d.kutu.hedef_rpm(), Some(1100), "ilk hedef de okunan sicaklikla");
    assert!(!d.kutu.gonderilenler().contains(&Komut::fan_hiz(1000)));
    d.kutu.kasa_ayarla(Some(49));
    d.ilerle(29);
    assert_eq!(d.s.ozet().kasa_c, Some(46.0));
    d.ilerle(1);
    assert_eq!(d.s.ozet().kasa_c, Some(49.0));
    d.kasa_olayi(43);
    d.ilerle(1);
    assert_eq!(d.s.ozet().kasa_c, Some(43.0), "olay ayni degeri gunceller");
    // gecersiz ya da reddedilen okuma baglantiyi ve degeri bozmaz
    d.kutu.kasa_ayarla(None);
    d.ilerle(60);
    assert_eq!(d.s.ozet().kasa_c, Some(43.0));
    assert_eq!(*d.acmalar.lock().unwrap(), vec![0]);
}

#[test]
fn kontrol_modu_ise_yaramazsa_ret_kurali_surer() {
    let mut d = sim();
    d.kutu.cihaz_modu_ayarla(0);
    d.kutu.yazma_reddi(true); // `03 00` da reddedilir
    d.ilerle(3600);
    assert!(!d.s.birakildi && d.bant(Bant::KutuReddediyor) && d.s.ozet().bagli);
    let k = d.say(0, Komut::KontrolModu);
    assert!((300..=800).contains(&k), "sinirli aralikla: {k}");
    d.kutu.yazma_reddi(false);
    d.ilerle(11);
    assert_eq!(d.kutu.fan_modu(), Some(FanModu::Manuel));
}
