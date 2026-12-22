//! Donanim deneme araci. Sadece `Komut` uzerinden konusur.
//! Kullanim: oku | kontrol | mod auto|manuel | hiz <300-1800> | isik <0-100> sabit|nefes | dinle <sn> | gpu
//! `gpu` sadece ekran kartini okur; kutuyu acmaz.

use cekirdek::cerceve::{Efekt, FanModu, Komut};
use cekirdek::cihaz::{Cihaz, CihazHata};
use cekirdek::gpu::gpu_bul;
use cekirdek::hid_gercek::kutuyu_ac;
use std::time::{Duration, Instant};

const KULLANIM: &str = "Kullanım:\n  cihaz_dene oku\n  cihaz_dene kontrol\n  cihaz_dene mod auto|manuel\n  cihaz_dene hiz <300-1800>\n  cihaz_dene isik <0-100> sabit|nefes\n  cihaz_dene dinle <saniye>\n  cihaz_dene gpu";

enum Is {
    Oku,
    /// Kutuyu kontrol moduna al (0x00/0x04 `03 00`).
    Kontrol,
    Mod(FanModu),
    Hiz(u16),
    Isik(u8, Efekt),
    Dinle(u64),
}

fn ayristir(a: &[String]) -> Result<Is, String> {
    let s: Vec<&str> = a.iter().map(String::as_str).collect();
    match s.as_slice() {
        ["oku"] => Ok(Is::Oku),
        ["kontrol"] => Ok(Is::Kontrol),
        ["mod", "auto"] => Ok(Is::Mod(FanModu::Auto)),
        ["mod", "manuel"] => Ok(Is::Mod(FanModu::Manuel)),
        ["mod", _] => Err("mod yalnızca 'auto' ya da 'manuel' olabilir.".into()),
        ["hiz", v] => {
            let r: u16 = v.parse().map_err(|_| "hiz bir sayı olmalı.".to_string())?;
            if (300..=1800).contains(&r) {
                Ok(Is::Hiz(r))
            } else {
                Err("hiz 300–1800 rpm aralığında olmalı.".into())
            }
        }
        ["isik", p, e] => {
            let p: u8 = p.parse().map_err(|_| "ışık yüzdesi 0–100 arası olmalı.".to_string())?;
            if p > 100 {
                return Err("ışık yüzdesi 0–100 arası olmalı.".into());
            }
            let e = match *e {
                "sabit" => Efekt::Sabit,
                "nefes" => Efekt::Nefes,
                _ => return Err("efekt 'sabit' ya da 'nefes' olmalı.".into()),
            };
            Ok(Is::Isik(p, e))
        }
        ["dinle", n] => Ok(Is::Dinle(n.parse().map_err(|_| "süre saniye cinsinden bir sayı olmalı.".to_string())?)),
        _ => Err(KULLANIM.into()),
    }
}

fn calistir(is: Is) -> Result<(), CihazHata> {
    let mut c = Cihaz::yeni(kutuyu_ac()?);
    match is {
        Is::Oku => {
            let rpm = c.fan_oku()?;
            println!("durum=0x02 rpm={rpm}");
            // Biri desteklenmese de digerleri yazilir.
            match c.cihaz_modu_oku() {
                Ok(m) => println!("cihaz_modu=0x{m:02x}"),
                Err(e) => println!("cihaz_modu okunamadı: {e}"),
            }
            match c.fan_modu_oku() {
                Ok(m) => println!("fan_modu=0x{m:02x}"),
                Err(e) => println!("fan_modu okunamadı: {e}"),
            }
            match c.kasa_oku() {
                Ok(Some(t)) => println!("kasa={t}"),
                Ok(None) => println!("kasa: geçersiz cevap"),
                Err(e) => println!("kasa okunamadı: {e}"),
            }
        }
        Is::Kontrol => {
            c.gonder(Komut::KontrolModu)?;
            println!("durum=0x02");
        }
        Is::Mod(m) => {
            c.gonder(Komut::FanModu(m))?;
            println!("durum=0x02");
        }
        Is::Hiz(r) => {
            c.gonder(Komut::fan_hiz(r))?;
            println!("durum=0x02");
        }
        Is::Isik(p, e) => {
            c.gonder(Komut::LedAc)?;
            c.gonder(Komut::IsikEfekt(e))?;
            c.gonder(Komut::IsikParlaklik(((p as u16 * 255 + 50) / 100) as u8))?;
            println!("durum=0x02");
        }
        Is::Dinle(sn) => {
            let bitis = Instant::now() + Duration::from_secs(sn);
            while let Some(kalan) = bitis.checked_duration_since(Instant::now()) {
                let ms = kalan.as_millis().min(500) as i32;
                if let Some(t) = c.kasa_olayi_bekle(ms.max(1))? {
                    println!("kasa={t}");
                }
            }
        }
    }
    Ok(())
}

/// Secili GPU'yu bir kez okur ve tek satir yazar. Kutuya dokunmaz.
fn gpu_yaz() -> i32 {
    let mut g = gpu_bul();
    if g.adlar().is_empty() {
        eprintln!("GPU bulunamadı.");
        return 1;
    }
    match g.oku() {
        Some(o) => {
            println!("{}", o.ozet_satiri());
            0
        }
        None => {
            eprintln!("GPU okunamadı.");
            1
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args == ["gpu"] {
        std::process::exit(gpu_yaz());
    }
    let is = match ayristir(&args) {
        Ok(i) => i,
        Err(m) => {
            eprintln!("{m}");
            std::process::exit(2);
        }
    };
    if let Err(e) = calistir(is) {
        eprintln!("hata: {e}");
        std::process::exit(1);
    }
}
