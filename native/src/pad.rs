//! The handheld's own controls (Linux consoles such as the Anbernic RG40XX V).
//!
//! The web view on those consoles may not expose the built-in buttons through the browser's
//! Gamepad API, so the backend reads them itself from Linux (evdev, /dev/input/event*) and the page
//! asks for them at `/padstate/<token>?since=<n>` (app/console-pad.js turns that into a standard
//! gamepad). The request returns at once if something changed since `n`, otherwise after up to a
//! second, so a button press reaches the page within a millisecond or two.
//! Buttons use the browser's "standard" gamepad layout: 0 bottom, 1 right, 2 left, 3 top,
//! 4/5 shoulders, 6/7 triggers, 8 select, 9 start, 10/11 stick clicks, 12-15 D-pad, 16 home.

use std::sync::{Condvar, Mutex};
use std::time::Duration;

pub struct Pad { pub seq: u64, pub present: bool, pub buttons: [bool; 17], pub axes: [f32; 4] }
pub static PAD: Mutex<Pad> = Mutex::new(Pad { seq: 0, present: false, buttons: [false; 17], axes: [0.0; 4] });
pub static PAD_CHANGED: Condvar = Condvar::new();
/// Extra JSON fields appended to the long-poll answer (hw.rs: battery, brightness, volume).
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub static EXTRA: Mutex<String> = Mutex::new(String::new());
/// When the user last pressed anything (seconds since the epoch), for the idle screen-off.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub static LAST_INPUT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Wakes the long-poll so the page gets the new EXTRA fields.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn bump() {
    PAD.lock().unwrap().seq += 1;
    PAD_CHANGED.notify_all();
}
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn touched() {
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    LAST_INPUT.store(t, std::sync::atomic::Ordering::Relaxed);
}

/// Waits (up to a second) until the state differs from `since`, then returns it as JSON.
pub fn wait_json(since: u64) -> String {
    let mut p = PAD.lock().unwrap();
    if p.seq == since {
        p = PAD_CHANGED.wait_timeout_while(p, Duration::from_secs(1), |p| p.seq == since).unwrap().0;
    }
    let b: Vec<u8> = p.buttons.iter().map(|&x| x as u8).collect();
    format!(r#"{{"seq":{},"present":{},"buttons":{:?},"axes":[{:.3},{:.3},{:.3},{:.3}]{}}}"#,
        p.seq, p.present, b, p.axes[0], p.axes[1], p.axes[2], p.axes[3], EXTRA.lock().unwrap())
}

#[cfg(target_os = "linux")]
pub fn start() {
    std::thread::spawn(|| {
        let mut open: std::collections::HashSet<String> = Default::default();
        loop {
            if let Ok(rd) = std::fs::read_dir("/dev/input") {
                for e in rd.flatten() {
                    let name = e.file_name().to_string_lossy().to_string();
                    if !name.starts_with("event") || open.contains(&name) || !is_gamepad(&name) { continue; }
                    open.insert(name.clone());
                    std::thread::spawn(move || read_device(&name));
                }
            }
            std::thread::sleep(Duration::from_secs(2));
        }
    });
}
#[cfg(not(target_os = "linux"))]
pub fn start() {}

/// A gamepad has BTN_SOUTH (304) or BTN_DPAD_UP (544) in its key capabilities.
#[cfg(target_os = "linux")]
fn is_gamepad(ev: &str) -> bool {
    let Ok(caps) = std::fs::read_to_string(format!("/sys/class/input/{ev}/device/capabilities/key")) else { return false };
    // space-separated 64-bit hex words, most significant first
    let words: Vec<u64> = caps.split_whitespace().rev().map(|w| u64::from_str_radix(w, 16).unwrap_or(0)).collect();
    let has = |bit: usize| words.get(bit / 64).map(|w| (w >> (bit % 64)) & 1 == 1).unwrap_or(false);
    has(304) || has(544)
}

#[cfg(target_os = "linux")]
fn read_device(ev: &str) {
    use std::io::Read;
    let Ok(mut f) = std::fs::File::open(format!("/dev/input/{ev}")) else { return };
    { let mut p = PAD.lock().unwrap(); p.present = true; p.seq += 1; }
    PAD_CHANGED.notify_all();
    let mut range = [512f32; 6];       // the largest |value| seen per axis (ranges differ per driver)
    let mut buf = [0u8; 24];           // struct input_event on 64-bit: timeval (16), type, code, value
    while f.read_exact(&mut buf).is_ok() {
        let ty = u16::from_ne_bytes([buf[16], buf[17]]);
        let code = u16::from_ne_bytes([buf[18], buf[19]]);
        let value = i32::from_ne_bytes([buf[20], buf[21], buf[22], buf[23]]);
        let mut p = PAD.lock().unwrap();
        let before = (p.buttons, p.axes);
        match ty {
            1 => {   // EV_KEY
                let idx = match code {
                    304 => Some(0), 305 => Some(1), 308 => Some(2), 307 => Some(3),   // south east west north
                    310 => Some(4), 311 => Some(5), 312 => Some(6), 313 => Some(7),
                    314 => Some(8), 315 => Some(9), 317 => Some(10), 318 => Some(11),
                    544 => Some(12), 545 => Some(13), 546 => Some(14), 547 => Some(15), 316 => Some(16),
                    _ => None,
                };
                if let Some(i) = idx { p.buttons[i] = value != 0; }
            }
            3 => {   // EV_ABS
                match code {
                    16 => { p.buttons[14] = value < 0; p.buttons[15] = value > 0; }   // hat X
                    17 => { p.buttons[12] = value < 0; p.buttons[13] = value > 0; }   // hat Y
                    0 | 1 | 3 | 4 => {
                        let a = code as usize;
                        range[a] = range[a].max((value as f32).abs());
                        let slot = match code { 0 => 0, 1 => 1, 3 => 2, _ => 3 };
                        let v = value as f32 / range[a];
                        p.axes[slot] = if v.abs() < 0.12 { 0.0 } else { v.clamp(-1.0, 1.0) };
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        if (p.buttons, p.axes) != before { p.seq += 1; drop(p); touched(); PAD_CHANGED.notify_all(); }
    }
}
