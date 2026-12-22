//! UI language files (ui/lang/tr.json, ui/lang/en.json): same keys, no empty values,
//! every key used in the UI exists in the dictionary.

use serde_json::{Map, Value};
use std::collections::BTreeSet;
use std::path::PathBuf;

fn ui(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("ui").join(name)
}

fn read(name: &str) -> String {
    let path = ui(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("could not read {}: {e}", path.display()))
}

fn dictionary(code: &str) -> Map<String, Value> {
    match serde_json::from_str::<Value>(&read(&format!("lang/{code}.json"))) {
        Ok(Value::Object(m)) => m,
        Ok(_) => panic!("lang/{code}.json is not an object"),
        Err(e) => panic!("lang/{code}.json is invalid JSON: {e}"),
    }
}

fn is_key(k: &str) -> bool {
    !k.is_empty() && !k.ends_with('.') && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.')
}

/// Keys in the HTML that start with `prefix` and end with `"` (e.g. `data-i18n="tab.fan"`).
fn html_keys(html: &str, prefix: &str) -> BTreeSet<String> {
    html.split(prefix).skip(1).filter_map(|x| x.split_once('"')).map(|(k, _)| k.to_string()).collect()
}

/// `"section.key"` texts in the script (including conditional choices and tables); the section must be
/// a known section of the dictionary. Joined ones such as `t("reading." + level)` are skipped.
fn script_keys(js: &str, sections: &BTreeSet<&str>) -> BTreeSet<String> {
    js.split('"')
        .filter(|k| is_key(k) && k.split_once('.').is_some_and(|(b, _)| sections.contains(b)))
        .map(str::to_string)
        .collect()
}

#[test]
fn tr_and_en_have_same_keys() {
    let tr = dictionary("tr");
    let en = dictionary("en");
    let tr_keys: BTreeSet<&String> = tr.keys().collect();
    let en_keys: BTreeSet<&String> = en.keys().collect();
    let only_tr: Vec<_> = tr_keys.difference(&en_keys).collect();
    let only_en: Vec<_> = en_keys.difference(&tr_keys).collect();
    assert!(only_tr.is_empty() && only_en.is_empty(), "only tr: {only_tr:?}, only en: {only_en:?}");
    for (code, s) in [("tr", &tr), ("en", &en)] {
        for (k, v) in s.iter() {
            let full = v.as_str().is_some_and(|x| !x.trim().is_empty());
            assert!(full, "lang/{code}.json: '{k}' is empty or not text");
        }
    }
    assert!(tr.len() > 50, "the dictionary is smaller than expected: {}", tr.len());
}

#[test]
fn keys_used_in_ui_exist_in_dictionary() {
    let tr = dictionary("tr");
    let html = read("index.html");
    let mut used = BTreeSet::new();
    for prefix in ["data-i18n=\"", "data-i18n-aria=\"", "data-i18n-html=\"", "data-i18n-title=\""] {
        used.extend(html_keys(&html, prefix));
    }
    assert!(used.len() > 30, "few data-i18n keys in index.html: {}", used.len());
    let sections: BTreeSet<&str> = tr.keys().filter_map(|k| k.split_once('.')).map(|(b, _)| b).collect();
    for js in ["app.js", "settings.js", "curve_editor.js"] {
        let found = script_keys(&read(js), &sections);
        assert!(!found.is_empty(), "{js}: no key found");
        used.extend(found);
    }
    let missing: Vec<_> = used.iter().filter(|k| !tr.contains_key(k.as_str())).collect();
    assert!(missing.is_empty(), "keys missing from lang/tr.json: {missing:?}");
}

/// The UI stores the theme under Turkish field names; a renamed field would lose the user's saved
/// colors when a theme is exported or imported.
#[test]
fn stored_theme_fields_keep_their_names() {
    let settings = read("settings.js");
    let fields = settings.split_once("const THEME_FIELDS = ").unwrap().1.split_once(';').unwrap().0;
    let fields: Vec<String> = serde_json::from_str(fields).unwrap();
    assert_eq!(fields, ["hazir", "renkler", "desen", "desen_resmi", "desen_renk", "opak", "olcek", "aci"]);

    let themes = read("themes.js");
    let colors = themes.split_once("export const COLOR_FIELDS = {").unwrap().1.split_once('}').unwrap().0;
    let colors: Vec<&str> = colors.split(',').filter_map(|x| x.split_once(':')).map(|(k, _)| k.trim()).collect();
    assert_eq!(colors, ["zemin", "yuzey", "yazi", "soluk", "vurgu", "cizgi"]);
}
