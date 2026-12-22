//! Arayuz dil dosyalari (ui/dil/tr.json, ui/dil/en.json): ayni anahtarlar, bos deger yok,
//! arayuzde kullanilan her anahtar sozlukte var.

use serde_json::{Map, Value};
use std::collections::BTreeSet;
use std::path::PathBuf;

fn ui(ad: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("ui").join(ad)
}

fn oku(ad: &str) -> String {
    let yol = ui(ad);
    std::fs::read_to_string(&yol).unwrap_or_else(|e| panic!("{} okunamadi: {e}", yol.display()))
}

fn sozluk(kod: &str) -> Map<String, Value> {
    match serde_json::from_str::<Value>(&oku(&format!("dil/{kod}.json"))) {
        Ok(Value::Object(m)) => m,
        Ok(_) => panic!("dil/{kod}.json bir nesne degil"),
        Err(e) => panic!("dil/{kod}.json gecersiz JSON: {e}"),
    }
}

fn anahtar_mi(k: &str) -> bool {
    !k.is_empty() && !k.ends_with('.') && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.')
}

/// HTML'de `onek` ile baslayip `"` ile biten anahtarlar (ornegin `data-dil="sekme.fan"`).
fn html_anahtarlari(html: &str, onek: &str) -> BTreeSet<String> {
    html.split(onek).skip(1).filter_map(|x| x.split_once('"')).map(|(k, _)| k.to_string()).collect()
}

/// Betikteki `"bolum.anahtar"` metinleri (kosullu secimler ve tablolar dahil); bolum sozlukte
/// bilinen bir bolum olmali. `t("olcum." + seviye)` gibi birlestirilenler atlanir.
fn betik_anahtarlari(js: &str, bolumler: &BTreeSet<&str>) -> BTreeSet<String> {
    js.split('"')
        .filter(|k| anahtar_mi(k) && k.split_once('.').is_some_and(|(b, _)| bolumler.contains(b)))
        .map(str::to_string)
        .collect()
}

#[test]
fn tr_ve_en_anahtarlari_ayni() {
    let tr = sozluk("tr");
    let en = sozluk("en");
    let tr_k: BTreeSet<&String> = tr.keys().collect();
    let en_k: BTreeSet<&String> = en.keys().collect();
    let sadece_tr: Vec<_> = tr_k.difference(&en_k).collect();
    let sadece_en: Vec<_> = en_k.difference(&tr_k).collect();
    assert!(sadece_tr.is_empty() && sadece_en.is_empty(), "sadece tr: {sadece_tr:?}, sadece en: {sadece_en:?}");
    for (kod, s) in [("tr", &tr), ("en", &en)] {
        for (k, v) in s.iter() {
            let dolu = v.as_str().is_some_and(|x| !x.trim().is_empty());
            assert!(dolu, "dil/{kod}.json: '{k}' bos ya da metin degil");
        }
    }
    assert!(tr.len() > 50, "sozluk beklenenden kucuk: {}", tr.len());
}

#[test]
fn arayuzdeki_anahtarlar_sozlukte_var() {
    let tr = sozluk("tr");
    let html = oku("index.html");
    let mut kullanilan = BTreeSet::new();
    for onek in ["data-dil=\"", "data-dil-aria=\"", "data-dil-html=\"", "data-dil-title=\""] {
        kullanilan.extend(html_anahtarlari(&html, onek));
    }
    assert!(kullanilan.len() > 30, "index.html'de data-dil anahtari az: {}", kullanilan.len());
    let bolumler: BTreeSet<&str> = tr.keys().filter_map(|k| k.split_once('.')).map(|(b, _)| b).collect();
    for js in ["uygulama.js", "ayarlar.js", "egri_duzenleyici.js"] {
        let bulunan = betik_anahtarlari(&oku(js), &bolumler);
        assert!(!bulunan.is_empty(), "{js}: anahtar bulunamadi");
        kullanilan.extend(bulunan);
    }
    let eksik: Vec<_> = kullanilan.iter().filter(|k| !tr.contains_key(k.as_str())).collect();
    assert!(eksik.is_empty(), "dil/tr.json'da olmayan anahtarlar: {eksik:?}");
}
