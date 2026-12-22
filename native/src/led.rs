//! The RGB light ring around the left stick (Anbernic RG40XX V and its RG35XX H / RG40XX H
//! family). The ring hangs off the board's small controller chip; the ROCKNIX kernel we boot
//! exposes it as a sysfs class (`/sys/class/led_anbernic/led_anbernic/`) with a brightness
//! scale, colours in hex and an effect number per side. The exact file names differ between
//! driver versions, so every write here goes to whichever of the known names exist and the
//! status reports what was found: the first boot on the real console tells which ones apply.
//!
//! Setting: { "mode": "off" | "solid" | "breathe" | "rainbow", "color": "#rrggbb", "brightness": 0-100 },
//! kept in config.json under "led" and applied again at every start.

use serde_json::{json, Value};
use std::path::PathBuf;

pub const DEFAULT: &str = r##"{"mode":"solid","color":"#20b4ff","brightness":60}"##;

fn driver_dir() -> Option<PathBuf> {
    for d in ["/sys/class/led_anbernic/led_anbernic", "/sys/class/led_anbernic", "/sys/class/leds/led_anbernic"] {
        let p = PathBuf::from(d);
        if p.is_dir() { return Some(p); }
    }
    // a plain multicolour LED (any Linux handheld with a kernel rgb LED)
    std::fs::read_dir("/sys/class/leds").ok()?.flatten().map(|e| e.path()).find(|p| p.join("multi_intensity").exists())
}

fn write_first(dir: &PathBuf, names: &[&str], value: &str) -> Option<String> {
    for n in names {
        let p = dir.join(n);
        if p.exists() && std::fs::write(&p, value).is_ok() { return Some(n.to_string()); }
    }
    None
}

/// Applies a setting to the hardware. Returns the names of the files written (for diagnosis).
pub fn apply(setting: &Value) -> Result<Value, String> {
    let dir = driver_dir().ok_or("no stick light driver")?;
    let mode = setting["mode"].as_str().unwrap_or("solid");
    let bright = setting["brightness"].as_i64().unwrap_or(60).clamp(0, 100);
    let hex = setting["color"].as_str().unwrap_or("#20b4ff").trim_start_matches('#').to_uppercase();
    let scale = if mode == "off" { 0 } else { bright * 255 / 100 };
    let mut wrote = vec![];
    if dir.join("multi_intensity").exists() {
        // the kernel's plain RGB LED: red green blue 0-255, scaled by brightness
        let c = u32::from_str_radix(&hex, 16).unwrap_or(0x20B4FF);
        let (r, g, b) = ((c >> 16) & 255, (c >> 8) & 255, c & 255);
        let s = |x: u32| x as i64 * scale / 255;
        let _ = std::fs::write(dir.join("multi_intensity"), format!("{} {} {}", s(r), s(g), s(b)));
        let _ = std::fs::write(dir.join("brightness"), if mode == "off" { "0".into() } else { std::fs::read_to_string(dir.join("max_brightness")).unwrap_or("255".into()) });
        let _ = write_first(&dir, &["trigger"], if mode == "breathe" { "heartbeat" } else { "none" });
        return Ok(json!({ "driver": dir, "wrote": ["multi_intensity", "brightness"] }));
    }
    // the Anbernic driver: brightness scale, colour per side (lr = both sticks), effect number
    // (1 linear, 2 breathe, 3 sniff, 4 static, 5-7 blink, 8 rainbow, 9 twinkle, 10 fire, 11 glitter)
    for (names, value) in [
        (&["max_scale_lr", "max_scale"][..], scale.to_string()),
        (&["effect_rgb_hex_lr", "effect_rgb_hex_l"][..], hex.clone()),
        (&["effect_rgb_hex_r"][..], hex.clone()),
        (&["effect_duration_lr", "effect_duration"][..], if mode == "breathe" { "3000".into() } else { "1000".into() }),
        (&["effect_cycles_lr", "effect_cycles"][..], "-1".into()),
        (&["effect_enable_lr", "effect_enable"][..], match mode { "off" => "0", "breathe" => "2", "rainbow" => "8", _ => "4" }.into()),
    ] {
        if let Some(n) = write_first(&dir, names, &value) { wrote.push(n); }
    }
    if wrote.is_empty() { return Err(format!("stick light driver at {} has none of the known files", dir.display())); }
    Ok(json!({ "driver": dir, "wrote": wrote }))
}

/// Whether the hardware has a stick light at all.
pub fn available() -> bool { driver_dir().is_some() }
