//! Texts the shell shows to the user (tray, notifications, warning box): Turkish and English.

use corexv2fan_core::gpu::GpuReading;
use corexv2fan_core::profile::{GpuSensor, Profile};
use corexv2fan_core::service::{Notification, StatusSummary};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    Tr,
    En,
}

impl Lang {
    /// Language from the settings; if none is chosen, the Windows UI language (English unless Turkish).
    pub fn from_settings(lang: Option<&str>) -> Lang {
        match lang {
            Some(d) => Lang::from_code(d),
            None => Lang::system(),
        }
    }

    fn from_code(d: &str) -> Lang {
        if d.to_ascii_lowercase().starts_with("en") { Lang::En } else { Lang::Tr }
    }

    pub fn system() -> Lang {
        // SAFETY: no parameters, always returns a valid language ID.
        let ident = unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() };
        // The primary language ID is the low 10 bits; LANG_TURKISH = 0x1F.
        if ident & 0x3ff == 0x1f { Lang::Tr } else { Lang::En }
    }
}

pub const APP_NAME: &str = "Core X V2 Fan";

pub struct MenuTexts {
    pub open: &'static str,
    pub profile: &'static str,
    pub light: &'static str,
    pub exit: &'static str,
}

pub fn menu(d: Lang) -> MenuTexts {
    match d {
        Lang::Tr => MenuTexts { open: "Aç", profile: "Profil", light: "Işık aç/kapa", exit: "Çıkış" },
        Lang::En => MenuTexts { open: "Open", profile: "Profile", light: "Light on/off", exit: "Exit" },
    }
}

/// Displayed name of a profile: presets are translated in the English UI (same as
/// `profile.name_*` in `ui/lang/en.json`), user profiles are shown as they are. "Önceki ayarım"
/// was named by 1.1, not by the user, so it is translated too.
pub fn profile_name(p: &Profile, d: Lang) -> &str {
    match (d, p.preset, p.name.as_str()) {
        (Lang::En, true, "Sessiz") => "Quiet",
        (Lang::En, true, "Dengeli") => "Balanced",
        (Lang::En, true, "Performans") => "Performance",
        (Lang::En, false, "Önceki ayarım") => "My previous settings",
        (_, _, name) => name,
    }
}

pub fn old_version(d: Lang) -> &'static str {
    match d {
        Lang::Tr => "Eski sürüm (1.1) çalışıyor. Onu tepsiden kapatıp tekrar deneyin.",
        Lang::En => "The old version (1.1) is running. Close it from the tray and try again.",
    }
}

/// Temperature text: "40 °C" or "104 °F"; "–" without a value.
pub fn temperature(c: Option<f32>, fahrenheit: bool) -> String {
    match c {
        Some(c) if fahrenheit => format!("{} °F", (c * 9.0 / 5.0 + 32.0).round() as i32),
        Some(c) => format!("{} °C", c.round() as i32),
        None => "–".into(),
    }
}

/// The sensor used by the profile's GPU curve; the closest one if it is missing.
pub fn gpu_temperature(g: &GpuReading, s: GpuSensor) -> Option<f32> {
    match s {
        GpuSensor::Core => g.core_c.or(g.hotspot_c),
        GpuSensor::HotSpot => g.hotspot_c.or(g.core_c),
        GpuSensor::Memory => g.memory_c.or(g.hotspot_c).or(g.core_c),
    }
}

/// Tray tooltip: "Case 40 °C · GPU 51 °C · 700 rpm" ("–" without a value).
pub fn tooltip(o: &StatusSummary, sensor: GpuSensor, fahrenheit: bool, d: Lang) -> String {
    let case = temperature(o.case_c, fahrenheit);
    let gpu = temperature(o.gpu.as_ref().and_then(|g| gpu_temperature(g, sensor)), fahrenheit);
    let rpm = o.fan_rpm.map(|r| r.to_string()).unwrap_or_else(|| "–".into());
    let case_label = match d {
        Lang::Tr => "Kasa",
        Lang::En => "Case",
    };
    format!("{case_label} {case} · GPU {gpu} · {rpm} rpm")
}

/// Notification body.
pub fn notification(b: &Notification, fahrenheit: bool, d: Lang) -> String {
    let degrees = |c: u8| temperature(Some(f32::from(c)), fahrenheit);
    match (d, b) {
        (Lang::Tr, Notification::CaseThreshold(c)) => format!("Kasa sıcaklığı yüksek: {}", degrees(*c)),
        (Lang::Tr, Notification::GpuThreshold(c)) => format!("GPU sıcaklığı yüksek: {}", degrees(*c)),
        (Lang::Tr, Notification::FanStopped) => "Fan dönmüyor. Fanın kablosunu kontrol edin.".into(),
        (Lang::Tr, Notification::ConnectionLost) => "Kutu bağlantısı koptu. Yeniden bağlanılıyor…".into(),
        (Lang::Tr, Notification::SynapseControls) => "Synapse fanı yönetiyor — uygulama fana dokunmuyor.".into(),
        (Lang::En, Notification::CaseThreshold(c)) => format!("Case temperature high: {}", degrees(*c)),
        (Lang::En, Notification::GpuThreshold(c)) => format!("GPU temperature high: {}", degrees(*c)),
        (Lang::En, Notification::FanStopped) => "The fan is not spinning. Check its cable.".into(),
        (Lang::En, Notification::ConnectionLost) => "Lost connection to the enclosure. Reconnecting…".into(),
        (Lang::En, Notification::SynapseControls) => "Synapse is controlling the fan — the app leaves it alone.".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use corexv2fan_core::service::SynapseState;

    fn summary() -> StatusSummary {
        StatusSummary {
            connected: true,
            waiting: false,
            suspend_seq: 0,
            synapse: SynapseState::Off,
            case_c: Some(40.0),
            gpu: Some(GpuReading {
                name: "RX".into(),
                core_c: Some(45.4),
                hotspot_c: Some(51.0),
                ..Default::default()
            }),
            gpu_names: vec!["RX".into()],
            fan_rpm: Some(700),
            target_rpm: Some(700),
            active_profile: "Dengeli".into(),
            banners: vec![],
        }
    }

    #[test]
    fn tooltip_with_values() {
        assert_eq!(tooltip(&summary(), GpuSensor::HotSpot, false, Lang::Tr), "Kasa 40 °C · GPU 51 °C · 700 rpm");
        assert_eq!(tooltip(&summary(), GpuSensor::Core, false, Lang::Tr), "Kasa 40 °C · GPU 45 °C · 700 rpm");
        assert_eq!(tooltip(&summary(), GpuSensor::HotSpot, false, Lang::En), "Case 40 °C · GPU 51 °C · 700 rpm");
        assert_eq!(tooltip(&summary(), GpuSensor::HotSpot, true, Lang::Tr), "Kasa 104 °F · GPU 124 °F · 700 rpm");
    }

    #[test]
    fn tooltip_without_values() {
        let o = StatusSummary { connected: false, case_c: None, gpu: None, fan_rpm: None, target_rpm: None, ..summary() };
        assert_eq!(tooltip(&o, GpuSensor::HotSpot, false, Lang::Tr), "Kasa – · GPU – · – rpm");
    }

    #[test]
    fn tooltip_falls_back_to_other_sensor() {
        let mut o = summary();
        o.gpu.as_mut().unwrap().hotspot_c = None;
        assert_eq!(tooltip(&o, GpuSensor::HotSpot, false, Lang::Tr), "Kasa 40 °C · GPU 45 °C · 700 rpm");
        assert_eq!(tooltip(&o, GpuSensor::Memory, false, Lang::Tr), "Kasa 40 °C · GPU 45 °C · 700 rpm");
    }

    #[test]
    fn temperature_rounds() {
        assert_eq!(temperature(Some(40.5), false), "41 °C");
        assert_eq!(temperature(Some(39.4), false), "39 °C");
    }

    #[test]
    fn notification_texts() {
        assert_eq!(notification(&Notification::CaseThreshold(52), false, Lang::Tr), "Kasa sıcaklığı yüksek: 52 °C");
        assert_eq!(notification(&Notification::GpuThreshold(95), false, Lang::En), "GPU temperature high: 95 °C");
        assert!(notification(&Notification::SynapseControls, false, Lang::Tr).starts_with("Synapse fanı yönetiyor"));
    }

    #[test]
    fn lang_code() {
        assert_eq!(Lang::from_settings(Some("en")), Lang::En);
        assert_eq!(Lang::from_settings(Some("en-US")), Lang::En);
        assert_eq!(Lang::from_settings(Some("tr")), Lang::Tr);
    }

    #[test]
    fn preset_names_match_ui() {
        let en: serde_json::Value = serde_json::from_str(include_str!("../../ui/lang/en.json")).unwrap();
        let p = corexv2fan_core::profile::preset_profiles(&corexv2fan_core::profile::FanType::Noctua);
        assert_eq!(p.len(), 3);
        for p in &p {
            assert_eq!(profile_name(p, Lang::Tr), p.name);
            assert_eq!(profile_name(p, Lang::En), en[format!("profile.name_{}", p.name.to_lowercase())]);
        }
        let mut own = p[0].clone();
        own.preset = false;
        assert_eq!(profile_name(&own, Lang::En), "Sessiz", "a name given by the user is not translated");
        // the name 1.1 gave itself (when migrating 1.0 settings): not the user's name
        own.name = "Önceki ayarım".into();
        assert_eq!(profile_name(&own, Lang::Tr), "Önceki ayarım");
        assert_eq!(profile_name(&own, Lang::En), en["profile.name_previous"]);
    }

    #[test]
    fn menu_texts() {
        let m = menu(Lang::Tr);
        assert_eq!([m.open, m.profile, m.light, m.exit], ["Aç", "Profil", "Işık aç/kapa", "Çıkış"]);
    }
}
