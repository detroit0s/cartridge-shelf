//! Bluetooth for Linux handhelds: controllers and headphones / speakers, through BlueZ's
//! `bluetoothctl` (its one-shot commands), so no D-Bus bindings are needed. A paired controller
//! shows up as an input device and pad.rs picks it up; audio goes through PipeWire's Bluetooth plugin.
//! `fake = true` (the console simulator on a PC) plays with a made-up list.

use serde_json::{json, Value};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::Duration;

type Res<T> = Result<T, String>;

fn ctl(args: &[&str], timeout: Option<u32>) -> Res<String> {
    let mut c = Command::new("bluetoothctl");
    if let Some(t) = timeout { c.arg("--timeout").arg(t.to_string()); }
    let out = c.args(args).stdin(Stdio::null()).output().map_err(|e| format!("bluetoothctl: {e}"))?;
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    if !out.status.success() && !text.contains("Device ") { return Err(text.trim().lines().last().unwrap_or("Bluetooth error").to_string()); }
    Ok(text)
}

/// "Device AA:BB:... Name" lines of `bluetoothctl devices [Paired|Connected]`.
fn device_list(filter: &str) -> Vec<(String, String)> {
    let args: Vec<&str> = if filter.is_empty() { vec!["devices"] } else { vec!["devices", filter] };
    ctl(&args, None).unwrap_or_default().lines().filter_map(|l| {
        let l = l.trim();
        let rest = l.strip_prefix("Device ")?;
        let (mac, name) = rest.split_once(' ')?;
        Some((mac.to_string(), name.trim().to_string()))
    }).collect()
}

fn info(mac: &str) -> Value {
    let t = ctl(&["info", mac], None).unwrap_or_default();
    let has = |k: &str| t.lines().any(|l| l.trim().starts_with(k) && l.contains("yes"));
    let icon = t.lines().find_map(|l| l.trim().strip_prefix("Icon: ")).unwrap_or("").to_string();
    json!({ "paired": has("Paired:"), "connected": has("Connected:"), "trusted": has("Trusted:"), "icon": icon })
}

fn kind_of(name: &str, icon: &str) -> &'static str {
    let n = name.to_lowercase();
    if icon.contains("gamepad") || icon.contains("joystick") || n.contains("controller") || n.contains("gamepad") || n.contains("joy") || n.contains("8bitdo") || n.contains("xbox") || n.contains("dualshock") || n.contains("dualsense") { "controller" }
    else if icon.contains("audio") || icon.contains("headset") || icon.contains("headphone") || n.contains("buds") || n.contains("headphone") || n.contains("speaker") || n.contains("airpods") { "audio" }
    else { "other" }
}

/// Powers the adapter on, scans for a few seconds and lists what is around: paired first.
pub fn list(fake: bool) -> Res<Value> {
    if fake { return Ok(fake_list()); }
    if ctl(&["show"], None).map(|t| t.contains("Controller")).unwrap_or(false) == false {
        return Ok(json!({ "available": false, "message": "No Bluetooth found: the adapter may be off, or its driver is missing." }));
    }
    let _ = ctl(&["power", "on"], None);
    let _ = ctl(&["agent", "NoInputNoOutput"], None);
    let _ = ctl(&["scan", "on"], Some(6));   // scans for 6 s, then the command returns
    std::thread::sleep(Duration::from_millis(300));
    let paired: Vec<(String, String)> = device_list("Paired");
    let all = device_list("");
    let mut devs: Vec<Value> = vec![];
    for (mac, name) in paired.iter().chain(all.iter().filter(|(m, _)| !paired.iter().any(|(pm, _)| pm == m))) {
        if name.is_empty() || name.replace(['-', ':'], "").eq_ignore_ascii_case(&mac.replace(':', "")) { continue; }   // nameless junk
        let i = info(mac);
        devs.push(json!({ "mac": mac, "name": name, "kind": kind_of(name, i["icon"].as_str().unwrap_or("")), "paired": i["paired"], "connected": i["connected"] }));
    }
    Ok(json!({ "available": true, "devices": devs }))
}

/// Pairs (if needed), trusts and connects.
pub fn connect(fake: bool, mac: &str) -> Res<Value> {
    if fake { return fake_connect(mac); }
    let i = info(mac);
    if i["paired"].as_bool() != Some(true) {
        let t = ctl(&["pair", mac], Some(30))?;
        if !t.contains("Pairing successful") && !t.contains("Paired: yes") { return Err("Pairing failed. Put the device in pairing mode and try again.".into()); }
    }
    let _ = ctl(&["trust", mac], None);
    let t = ctl(&["connect", mac], Some(20))?;
    if t.contains("Connection successful") || info(mac)["connected"].as_bool() == Some(true) {
        Ok(json!({ "ok": true, "message": "Connected" }))
    } else {
        Err("Could not connect. Is the device switched on and near?".into())
    }
}

pub fn disconnect(fake: bool, mac: &str) -> Res<Value> {
    if fake { FAKE.lock().unwrap().retain(|m| m != mac); return Ok(json!({ "ok": true, "message": "Disconnected" })); }
    ctl(&["disconnect", mac], Some(10))?;
    Ok(json!({ "ok": true, "message": "Disconnected" }))
}

pub fn forget(fake: bool, mac: &str) -> Res<Value> {
    if fake { FAKE.lock().unwrap().retain(|m| m != mac); return Ok(json!({ "ok": true, "message": "Forgotten" })); }
    ctl(&["remove", mac], None)?;
    Ok(json!({ "ok": true, "message": "Forgotten" }))
}

// ---- the console simulator on a PC
static FAKE: Mutex<Vec<String>> = Mutex::new(Vec::new());
fn fake_list() -> Value {
    std::thread::sleep(Duration::from_millis(1500));
    let c = FAKE.lock().unwrap();
    let devs = [("E4:17:D8:11:22:33", "8BitDo Pro 2", "controller", true), ("A0:B1:C2:44:55:66", "Pixel Buds", "audio", false), ("00:11:22:33:44:55", "Living room TV", "other", false)];
    json!({ "available": true, "devices": devs.iter().map(|(m, n, k, p)| json!({ "mac": m, "name": n, "kind": k, "paired": *p || c.contains(&m.to_string()), "connected": c.contains(&m.to_string()) })).collect::<Vec<_>>() })
}
fn fake_connect(mac: &str) -> Res<Value> {
    std::thread::sleep(Duration::from_millis(1200));
    FAKE.lock().unwrap().push(mac.to_string());
    Ok(json!({ "ok": true, "message": "Connected" }))
}
