//! Wi-Fi settings for Linux handhelds (Cartridge Shelf OS on the RG40XX V).
//!
//! iwd runs the Wi-Fi. We read its networks over D-Bus with `busctl --json` and connect with
//! `iwctl`, which also answers iwd's password question and lets iwd save the network the usual
//! way. The user `cartridge` may talk to iwd (rootfs/etc/dbus-1/system.d/cartridge-iwd.conf).
//! `fake = true` (the console simulator on a PC) plays with a made-up list instead.

use serde_json::{json, Value};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

type Res<T> = Result<T, String>;

fn busctl(args: &[&str]) -> Res<Value> {
    let out = Command::new("busctl").arg("--json=short").args(args).stdin(Stdio::null()).output()
        .map_err(|e| format!("busctl: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    if out.stdout.iter().all(|b| b.is_ascii_whitespace()) {
        return Ok(Value::Null);
    }
    serde_json::from_slice(&out.stdout).map_err(|e| e.to_string())
}

fn call(path: &str, iface: &str, method: &str) -> Res<Value> {
    busctl(&["call", "net.connman.iwd", path, iface, method])
}

struct Net { path: String, name: String, kind: String, connected: bool, known: bool, signal: i64 }
struct Wifi { station: String, device: String, scanning: bool, nets: Vec<Net>, known: Vec<(String, String)> }

fn prop<'a>(o: &'a Value, k: &str) -> &'a Value { &o[k]["data"] }
fn text(o: &Value, k: &str) -> String { prop(o, k).as_str().unwrap_or("").to_string() }

fn read() -> Res<Wifi> {
    let v = call("/", "org.freedesktop.DBus.ObjectManager", "GetManagedObjects")
        .map_err(|_| "The Wi-Fi service (iwd) is not running.".to_string())?;
    let objs = v["data"][0].as_object().ok_or("The Wi-Fi service (iwd) is not running.")?;
    let mut w = Wifi { station: String::new(), device: String::new(), scanning: false, nets: vec![], known: vec![] };
    for (path, ifs) in objs {
        if let Some(s) = ifs.get("net.connman.iwd.Station") {
            w.station = path.clone();
            w.scanning = prop(s, "Scanning").as_bool().unwrap_or(false);
            if let Some(d) = ifs.get("net.connman.iwd.Device") { w.device = text(d, "Name"); }
        }
        if let Some(n) = ifs.get("net.connman.iwd.Network") {
            w.nets.push(Net {
                path: path.clone(), name: text(n, "Name"), kind: text(n, "Type"),
                connected: prop(n, "Connected").as_bool().unwrap_or(false),
                known: prop(n, "KnownNetwork").is_string(), signal: -10000,
            });
        }
        if let Some(k) = ifs.get("net.connman.iwd.KnownNetwork") {
            w.known.push((path.clone(), text(k, "Name")));
        }
    }
    if w.station.is_empty() {
        return Err("No Wi-Fi found: it may be switched off, or its driver is missing.".into());
    }
    // signal strength, in 1/100 dBm, from iwd's ordered list
    if let Ok(v) = call(&w.station, "net.connman.iwd.Station", "GetOrderedNetworks") {
        for pair in v["data"][0].as_array().into_iter().flatten() {
            if let (Some(p), Some(s)) = (pair[0].as_str(), pair[1].as_i64()) {
                if let Some(n) = w.nets.iter_mut().find(|n| n.path == p) { n.signal = s; }
            }
        }
    }
    Ok(w)
}

fn bars(signal: i64) -> u8 {
    match signal { s if s >= -6000 => 4, s if s >= -6700 => 3, s if s >= -7500 => 2, _ => 1 }
}

fn ip(device: &str) -> Option<String> {
    let out = Command::new("ip").args(["-4", "-o", "addr", "show", "dev", device]).output().ok()?;
    let s = String::from_utf8_lossy(&out.stdout).to_string();
    let i = s.find("inet ")? + 5;
    Some(s[i..].split('/').next()?.to_string())
}

fn listing(w: &Wifi, ip_addr: Option<String>) -> Value {
    let mut nets: Vec<&Net> = w.nets.iter().filter(|n| !n.name.is_empty()).collect();
    nets.sort_by_key(|n| (!n.connected, -n.signal));
    let connected = nets.iter().find(|n| n.connected).map(|n| n.name.clone());
    json!({
        "available": true,
        "connected": connected,
        "ip": ip_addr,
        "networks": nets.iter().map(|n| json!({
            "name": n.name, "security": n.kind, "bars": bars(n.signal), "connected": n.connected, "known": n.known,
        })).collect::<Vec<_>>(),
    })
}

/// Scans (a few seconds) and lists the networks in range, the connected one first.
pub fn list(fake: bool) -> Res<Value> {
    if fake { return Ok(fake_list()); }
    let w = match read() {
        Ok(w) => w,
        Err(e) => return Ok(json!({ "available": false, "message": e })),
    };
    if !w.scanning { let _ = call(&w.station, "net.connman.iwd.Station", "Scan"); }
    let t = Instant::now();
    std::thread::sleep(Duration::from_millis(600));
    while t.elapsed() < Duration::from_secs(6) {
        match read() { Ok(w) if !w.scanning => break, _ => std::thread::sleep(Duration::from_millis(400)) }
    }
    let w = read()?;
    let addr = ip(&w.device);
    Ok(listing(&w, addr))
}

/// Connects to a network in range. `pass` is only needed the first time for a locked network.
pub fn connect(fake: bool, name: &str, pass: Option<&str>) -> Res<Value> {
    if fake { return fake_connect(name, pass); }
    let w = read()?;
    let net = w.nets.iter().find(|n| n.name == name).ok_or(format!("{name} is out of range."))?;
    if net.connected { return Ok(json!({ "ok": true, "message": format!("Already connected to {name}") })); }
    if net.kind == "8021x" { return Err("Work and school networks (802.1X) are not supported yet.".into()); }
    if net.kind == "psk" && !net.known && pass.is_none_or(|p| p.len() < 8) {
        return Err("Wi-Fi passwords have at least 8 characters.".into());
    }
    let mut cmd = Command::new("iwctl");
    if let Some(p) = pass.filter(|_| net.kind == "psk") { cmd.arg("--passphrase").arg(p); }
    let out = cmd.args(["station", &w.device, "connect", name]).stdin(Stdio::null()).output()
        .map_err(|e| format!("iwctl: {e}"))?;
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(10) {
        if let Ok(w) = read() {
            if w.nets.iter().any(|n| n.name == name && n.connected) {
                // the address comes a moment after the connection
                let t2 = Instant::now();
                while ip(&w.device).is_none() && t2.elapsed() < Duration::from_secs(8) { std::thread::sleep(Duration::from_millis(300)); }
                return Ok(json!({ "ok": true, "message": format!("Connected to {name}") }));
            }
        }
        if !out.status.success() && t.elapsed() > Duration::from_secs(2) { break; }
        std::thread::sleep(Duration::from_millis(400));
    }
    Err(if net.kind == "psk" { format!("Could not connect to {name}. Check the password and try again.") }
        else { format!("Could not connect to {name}.") })
}

pub fn disconnect(fake: bool) -> Res<Value> {
    if fake { *FAKE.lock().unwrap() = None; return Ok(json!({ "ok": true, "message": "Disconnected" })); }
    let w = read()?;
    call(&w.station, "net.connman.iwd.Station", "Disconnect")?;
    Ok(json!({ "ok": true, "message": "Disconnected" }))
}

/// Forgets a saved network (and its password).
pub fn forget(fake: bool, name: &str) -> Res<Value> {
    if fake {
        let mut f = FAKE.lock().unwrap();
        if f.as_deref() == Some(name) { *f = None; }
        return Ok(json!({ "ok": true, "message": format!("Forgot {name}") }));
    }
    let w = read()?;
    let (path, _) = w.known.iter().find(|(_, n)| n == name).ok_or(format!("{name} is not saved."))?;
    call(path, "net.connman.iwd.KnownNetwork", "Forget")?;
    Ok(json!({ "ok": true, "message": format!("Forgot {name}") }))
}

// ---- the console simulator on a PC: a made-up neighbourhood ("password" is every password)
static FAKE: Mutex<Option<String>> = Mutex::new(None);

fn fake_list() -> Value {
    std::thread::sleep(Duration::from_millis(900));
    let c = FAKE.lock().unwrap().clone();
    let mut nets = vec![("Home Wi-Fi", "psk", 4), ("Neighbours 5G", "psk", 3), ("Cafe Guest", "open", 2), ("Printer-Setup", "open", 1)];
    nets.sort_by_key(|n| c.as_deref() != Some(n.0));
    json!({
        "available": true, "connected": c, "ip": c.as_ref().map(|_| "192.168.1.42"),
        "networks": nets.iter().map(|(n, k, b)| json!({ "name": n, "security": k, "bars": b,
            "connected": c.as_deref() == Some(*n), "known": c.as_deref() == Some(*n) })).collect::<Vec<_>>(),
    })
}

fn fake_connect(name: &str, pass: Option<&str>) -> Res<Value> {
    std::thread::sleep(Duration::from_millis(1200));
    let open = matches!(name, "Cafe Guest" | "Printer-Setup");
    if !open && pass != Some("password") && FAKE.lock().unwrap().as_deref() != Some(name) {
        return Err(format!("Could not connect to {name}. Check the password and try again."));
    }
    *FAKE.lock().unwrap() = Some(name.to_string());
    Ok(json!({ "ok": true, "message": format!("Connected to {name}") }))
}
