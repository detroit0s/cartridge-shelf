//! The handheld's hardware (Linux consoles such as the Anbernic RG40XX V): battery, screen
//! brightness, volume, the volume keys and switching the screen off when idle.
//!
//! Everything goes through the kernel's usual files (`/sys/class/power_supply`, `/sys/class/backlight`)
//! and the sound server (`wpctl`, with `amixer` as the fallback), so it works on any Linux handheld.
//! Changes are pushed to the page through the pad long-poll (pad.rs adds the `hw` field), so the shelf
//! sees a volume press the moment it happens; the native game player reads nothing here.
//!
//! Volume keys: volume alone. With MENU held: brightness instead.

use crate::pad;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[derive(Clone, Default)]
pub struct Hw {
    pub available: bool,
    pub percent: i32,
    pub charging: bool,
    pub brightness: i32,   // percent
    pub volume: i32,       // percent
    pub note: String,      // the last change made with the keys, e.g. "Volume 60%"
    pub note_seq: u64,
}

static HW: Mutex<Hw> = Mutex::new(Hw { available: false, percent: -1, charging: false, brightness: -1, volume: -1, note: String::new(), note_seq: 0 });
pub static SCREEN_OFF: AtomicBool = AtomicBool::new(false);
static SAVED_BRIGHTNESS: AtomicU64 = AtomicU64::new(0);
const IDLE_OFF: Duration = Duration::from_secs(150);

fn now_secs() -> u64 { SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) }

pub fn snapshot() -> Hw { HW.lock().unwrap().clone() }

pub fn status_json(fake: bool) -> Value {
    if fake {
        return json!({ "available": true, "battery": { "percent": 72, "charging": false }, "brightness": 80, "volume": 60, "fake": true });
    }
    let h = snapshot();
    json!({
        "available": h.available,
        "hdmi": hdmi_connected(),
        "battery": if h.percent >= 0 { json!({ "percent": h.percent, "charging": h.charging }) } else { Value::Null },
        "brightness": if h.brightness >= 0 { json!(h.brightness) } else { Value::Null },
        "volume": if h.volume >= 0 { json!(h.volume) } else { Value::Null },
    })
}

/// What pad.rs appends to the long-poll JSON.
fn publish() {
    let h = snapshot();
    let extra = format!(r#","hw":{{"percent":{},"charging":{},"brightness":{},"volume":{},"note":{},"noteSeq":{}}}"#,
        h.percent, h.charging, h.brightness, h.volume, serde_json::to_string(&h.note).unwrap_or_default(), h.note_seq);
    *pad::EXTRA.lock().unwrap() = extra;
    pad::bump();
}

// ---------------------------------------------------------------- battery
/// Is a TV or monitor plugged into the mini-HDMI port? (the kernel's DRM connector status)
pub fn hdmi_connected() -> bool {
    std::fs::read_dir("/sys/class/drm").ok().into_iter().flatten().flatten()
        .filter(|e| e.file_name().to_string_lossy().contains("HDMI"))
        .any(|e| std::fs::read_to_string(e.path().join("status")).map(|s| s.trim() == "connected").unwrap_or(false))
}

fn battery_dir() -> Option<std::path::PathBuf> {
    for e in std::fs::read_dir("/sys/class/power_supply").ok()?.flatten() {
        if std::fs::read_to_string(e.path().join("type")).map(|t| t.trim() == "Battery").unwrap_or(false) { return Some(e.path()); }
    }
    None
}
fn read_battery() -> Option<(i32, bool)> {
    let d = battery_dir()?;
    let cap = std::fs::read_to_string(d.join("capacity")).ok()?.trim().parse::<i32>().ok()?;
    let st = std::fs::read_to_string(d.join("status")).unwrap_or_default();
    Some((cap.clamp(0, 100), matches!(st.trim(), "Charging" | "Full")))
}

// ---------------------------------------------------------------- brightness
fn backlight_dir() -> Option<std::path::PathBuf> {
    std::fs::read_dir("/sys/class/backlight").ok()?.flatten().next().map(|e| e.path())
}
fn read_brightness() -> Option<i32> {
    let d = backlight_dir()?;
    let max = std::fs::read_to_string(d.join("max_brightness")).ok()?.trim().parse::<f64>().ok()?;
    let cur = std::fs::read_to_string(d.join("brightness")).ok()?.trim().parse::<f64>().ok()?;
    Some((cur / max * 100.0).round() as i32)
}
fn write_brightness(percent: i32) -> Result<(), String> {
    let d = backlight_dir().ok_or("no backlight")?;
    let max = std::fs::read_to_string(d.join("max_brightness")).map_err(|e| e.to_string())?.trim().parse::<f64>().map_err(|e| e.to_string())?;
    let v = if percent <= 0 { 0.0 } else { (percent as f64 / 100.0 * max).round().max(1.0) };
    std::fs::write(d.join("brightness"), format!("{}", v as i64)).map_err(|e| format!("brightness: {e}"))
}
/// Sets the screen brightness (5-100 %) and remembers it.
pub fn set_brightness(percent: i32) -> Result<i32, String> {
    let p = percent.clamp(5, 100);
    write_brightness(p)?;
    HW.lock().unwrap().brightness = p;
    publish();
    Ok(p)
}

// ---------------------------------------------------------------- volume
fn run(cmd: &str, args: &[&str]) -> Option<String> {
    let out = std::process::Command::new(cmd).args(args).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).to_string())
}
fn read_volume() -> Option<i32> {
    if let Some(s) = run("wpctl", &["get-volume", "@DEFAULT_AUDIO_SINK@"]) {
        // "Volume: 0.60" or "Volume: 0.60 [MUTED]"
        let v = s.split_whitespace().nth(1)?.parse::<f64>().ok()?;
        return Some(if s.contains("MUTED") { 0 } else { (v * 100.0).round() as i32 });
    }
    let s = run("amixer", &["-M", "sget", "Master"])?;
    let i = s.find('[')? + 1;
    s[i..].split('%').next()?.parse().ok()
}
pub fn set_volume(percent: i32) -> Result<i32, String> {
    let p = percent.clamp(0, 100);
    let ok = run("wpctl", &["set-volume", "@DEFAULT_AUDIO_SINK@", &format!("{:.2}", p as f64 / 100.0)]).is_some()
        || run("amixer", &["-M", "sset", "Master", &format!("{p}%")]).is_some();
    if !ok { return Err("The sound server is not running.".into()); }
    if p > 0 { let _ = run("wpctl", &["set-mute", "@DEFAULT_AUDIO_SINK@", "0"]); }
    HW.lock().unwrap().volume = p;
    publish();
    Ok(p)
}

fn note(text: String) {
    // the shelf and the player watch this file and draw the volume / brightness bar from it
    let _ = std::fs::write("/tmp/cartridge-osd", &text);
    let mut h = HW.lock().unwrap();
    h.note = text;
    h.note_seq += 1;
}

// ---------------------------------------------------------------- the volume keys
/// Keyboards and the console's own volume rocker: devices with KEY_VOLUMEUP (115) that are not gamepads.
fn has_volume_keys(ev: &str) -> bool {
    let Ok(caps) = std::fs::read_to_string(format!("/sys/class/input/{ev}/device/capabilities/key")) else { return false };
    let words: Vec<u64> = caps.split_whitespace().rev().map(|w| u64::from_str_radix(w, 16).unwrap_or(0)).collect();
    let has = |bit: usize| words.get(bit / 64).map(|w| (w >> (bit % 64)) & 1 == 1).unwrap_or(false);
    has(115) && !has(304)
}

fn read_keys(ev: &str) {
    use std::io::Read;
    let Ok(mut f) = std::fs::File::open(format!("/dev/input/{ev}")) else { return };
    let mut buf = [0u8; 24];
    while f.read_exact(&mut buf).is_ok() {
        let ty = u16::from_ne_bytes([buf[16], buf[17]]);
        let code = u16::from_ne_bytes([buf[18], buf[19]]);
        let value = i32::from_ne_bytes([buf[20], buf[21], buf[22], buf[23]]);
        if ty != 1 || value == 0 { continue; }   // key press or repeat only
        pad::LAST_INPUT.store(now_secs(), Ordering::Relaxed);
        if wake_screen() { continue; }           // the first press after a dark screen only wakes it
        let step = match code { 115 => 10, 114 => -10, _ => continue };
        let menu_held = pad::PAD.lock().unwrap().buttons[16];
        if menu_held {
            let cur = snapshot().brightness.max(5);
            if let Ok(p) = set_brightness(cur + step) { note(format!("Brightness {p}%")); publish(); }
        } else {
            let cur = snapshot().volume.max(0);
            if let Ok(p) = set_volume(cur + step) { note(format!("Volume {p}%")); publish(); }
        }
    }
}

// ---------------------------------------------------------------- idle screen
fn wake_screen() -> bool {
    if !SCREEN_OFF.swap(false, Ordering::SeqCst) { return false; }
    let p = SAVED_BRIGHTNESS.load(Ordering::SeqCst) as i32;
    let _ = write_brightness(if p > 0 { p } else { 60 });
    true
}
fn sleep_screen() {
    let cur = snapshot().brightness;
    if cur <= 0 { return; }
    SAVED_BRIGHTNESS.store(cur as u64, Ordering::SeqCst);
    if write_brightness(0).is_ok() { SCREEN_OFF.store(true, Ordering::SeqCst); }
}

/// `game_running` keeps the screen on while the native player has it.
pub fn start(game_running: fn() -> bool) {
    pad::LAST_INPUT.store(now_secs(), Ordering::Relaxed);
    std::thread::spawn(move || {
        let mut open: std::collections::HashSet<String> = Default::default();
        let mut last_poll = Instant::now() - Duration::from_secs(60);
        loop {
            // new input devices (the volume keys)
            if let Ok(rd) = std::fs::read_dir("/dev/input") {
                for e in rd.flatten() {
                    let name = e.file_name().to_string_lossy().to_string();
                    if !name.starts_with("event") || open.contains(&name) || !has_volume_keys(&name) { continue; }
                    open.insert(name.clone());
                    std::thread::spawn(move || read_keys(&name));
                }
            }
            // battery, and the first readings of brightness and volume
            if last_poll.elapsed() >= Duration::from_secs(20) {
                last_poll = Instant::now();
                let bat = read_battery();
                let mut h = HW.lock().unwrap();
                let before = (h.percent, h.charging, h.brightness, h.volume, h.available);
                if let Some((p, c)) = bat { h.percent = p; h.charging = c; }
                if h.brightness < 0 && !SCREEN_OFF.load(Ordering::SeqCst) { if let Some(b) = read_brightness() { h.brightness = b; } }
                if h.volume < 0 { if let Some(v) = read_volume() { h.volume = v; } }
                h.available = bat.is_some() || h.brightness >= 0;
                let changed = (h.percent, h.charging, h.brightness, h.volume, h.available) != before;
                drop(h);
                if changed { publish(); }
            }
            // screen off after a while without input (not during a game); any input turns it back on
            let idle = now_secs().saturating_sub(pad::LAST_INPUT.load(Ordering::Relaxed));
            if SCREEN_OFF.load(Ordering::SeqCst) {
                if idle < 2 { wake_screen(); }
            } else if idle >= IDLE_OFF.as_secs() && !game_running() {
                sleep_screen();
            }
            std::thread::sleep(Duration::from_secs(1));
        }
    });
}
