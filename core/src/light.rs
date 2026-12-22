//! Logo light settings and the commands for them.
//!
//! Only effect, LED on and brightness commands are produced; there is no LED off command.

use crate::frame::{Effect, Command};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct LightSettings {
    #[serde(rename = "acik")]
    pub on: bool,
    /// 0-100
    #[serde(rename = "parlaklik")]
    pub brightness: u8,
    #[serde(rename = "efekt")]
    pub effect: Effect,
    #[serde(rename = "ekran_kapaninca_sondur")]
    pub off_with_display: bool,
}

impl Default for LightSettings {
    fn default() -> Self {
        Self {
            on: true,
            brightness: 60,
            effect: Effect::Static,
            off_with_display: true,
        }
    }
}

pub fn light_commands(a: &LightSettings, display_off: bool) -> Vec<Command> {
    let turn_off = !a.on || (display_off && a.off_with_display);
    let byte = if turn_off {
        0
    } else {
        let p = a.brightness.min(100) as u16;
        ((p * 255 + 50) / 100) as u8
    };
    vec![Command::LightEffect(a.effect), Command::LedOn, Command::LightBrightness(byte)]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn last(a: &LightSettings, display_off: bool) -> Command {
        *light_commands(a, display_off).last().unwrap()
    }

    #[test]
    fn brightness_50_is_0x80() {
        let a = LightSettings { brightness: 50, ..Default::default() };
        assert_eq!(last(&a, false), Command::LightBrightness(0x80));
        let a = LightSettings { brightness: 100, ..Default::default() };
        assert_eq!(last(&a, false), Command::LightBrightness(0xFF));
        let a = LightSettings { brightness: 0, ..Default::default() };
        assert_eq!(last(&a, false), Command::LightBrightness(0x00));
    }

    #[test]
    fn brightness_above_100_counts_as_100() {
        let a = LightSettings { brightness: 250, ..Default::default() };
        assert_eq!(last(&a, false), Command::LightBrightness(0xFF));
    }

    #[test]
    fn order_effect_led_on_brightness() {
        let a = LightSettings { effect: Effect::Breathing, ..Default::default() };
        let k = light_commands(&a, false);
        assert_eq!(k.len(), 3);
        assert_eq!(k[0], Command::LightEffect(Effect::Breathing));
        assert_eq!(k[1], Command::LedOn);
    }

    #[test]
    fn display_off_turns_light_off() {
        let a = LightSettings::default();
        assert_eq!(last(&a, true), Command::LightBrightness(0));
        let b = LightSettings { off_with_display: false, ..Default::default() };
        assert_eq!(last(&b, true), Command::LightBrightness(0x99));
    }

    #[test]
    fn light_off_sends_0_and_keeps_brightness() {
        let a = LightSettings { on: false, brightness: 70, ..Default::default() };
        assert_eq!(last(&a, false), Command::LightBrightness(0));
        assert_eq!(a.brightness, 70);
    }

    #[test]
    fn brightness_0_has_no_led_off_command() {
        let a = LightSettings { brightness: 0, on: false, ..Default::default() };
        let k = light_commands(&a, true);
        let led: Vec<_> = k.iter().filter(|c| c.class_command() == (0x03, 0x00)).collect();
        assert_eq!(led.len(), 1);
        assert_eq!(led[0].arguments(), vec![0x00, 0x04, 0x01]);
        for c in &k {
            assert!(matches!(
                c,
                Command::LedOn | Command::LightEffect(_) | Command::LightBrightness(_)
            ));
        }
    }

    #[test]
    fn defaults() {
        let a = LightSettings::default();
        assert!(a.on && a.off_with_display);
        assert_eq!(a.brightness, 60);
        assert_eq!(a.effect, Effect::Static);
    }
}
