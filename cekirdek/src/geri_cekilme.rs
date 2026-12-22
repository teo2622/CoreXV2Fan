//! Basarisiz bir isin giderek seyreklesen araliklarla yeniden denenmesi.
//! Zaman her zaman cagirandan gelir.

use std::time::{Duration, Instant};

pub struct GeriCekilme {
    /// Bekleme sureleri (sn); son deger tekrarlanir.
    tablo: &'static [u64],
    adim: usize,
    basi: Option<Instant>,
    sonraki: Option<Instant>,
}

impl GeriCekilme {
    pub fn yeni(tablo: &'static [u64]) -> Self {
        GeriCekilme { tablo, adim: 0, basi: None, sonraki: None }
    }

    /// Siradaki denemenin zamani geldi mi? Hata yoksa her zaman.
    pub fn hazir(&self, simdi: Instant) -> bool {
        self.sonraki.is_none_or(|t| simdi >= t)
    }

    /// Hatayi sayar ve sonraki denemeyi planlar.
    pub fn basarisiz(&mut self, simdi: Instant) {
        let sn = self.tablo.get(self.adim).or(self.tablo.last()).copied().unwrap_or(0);
        self.adim += 1;
        self.basi.get_or_insert(simdi);
        self.sonraki = Some(simdi + Duration::from_secs(sn));
    }

    pub fn sifirla(&mut self) {
        *self = Self::yeni(self.tablo);
    }

    /// `sifirla`dan beri hata var mi?
    pub fn suruyor(&self) -> bool {
        self.adim > 0
    }

    /// Art arda hata sayisi.
    pub fn sayi(&self) -> usize {
        self.adim
    }

    /// Ilk hatadan beri gecen sure (hata yoksa sifir).
    pub fn gecen(&self, simdi: Instant) -> Duration {
        self.basi.map_or(Duration::ZERO, |b| simdi.saturating_duration_since(b))
    }
}

#[cfg(test)]
mod testler {
    use super::*;

    #[test]
    fn araliklar_tabloya_gore_son_deger_tekrarlanir() {
        let t0 = Instant::now();
        let sn = |s: u64| t0 + Duration::from_secs(s);
        let mut g = GeriCekilme::yeni(&[1, 2, 5]);
        assert!(g.hazir(t0) && !g.suruyor() && g.gecen(t0).is_zero());
        let mut denemeler = Vec::new();
        for s in 0..25 {
            if g.hazir(sn(s)) {
                denemeler.push(s);
                g.basarisiz(sn(s));
            }
        }
        assert_eq!(denemeler, [0, 1, 3, 8, 13, 18, 23]);
        assert_eq!((g.sayi(), g.gecen(sn(25))), (7, Duration::from_secs(25)));
        g.sifirla();
        assert!(g.hazir(sn(25)) && !g.suruyor());
        g.basarisiz(sn(30));
        assert!(!g.hazir(sn(30)) && g.hazir(sn(31)), "sifirlaninca bastan");
    }
}
