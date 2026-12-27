// Cartridge Shelf - native app.
// A native window (tao) with an embedded WebView2 (wry) that shows the UI in app/.
// A tiny local HTTP server (127.0.0.1 only, random port, per-run token) serves the UI,
// cover art and ROMs, and answers the /api/* calls from the UI.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use regex::Regex;
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
#[cfg(windows)]
use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy},
    window::{Fullscreen, Icon, WindowBuilder},
};
#[cfg(windows)]
use wry::{WebContext, WebViewBuilder};

/// The Raspberry Pi console build: no window of its own (Chromium shows the UI full screen),
/// no PC games, no file dialogs; ROMs come from ~/roms and USB sticks.
/// `--console-sim` runs the same console mode on a PC, in its own folder (console-sim/).
mod tags;
mod pad;
mod wifi;
mod bt;
mod upload;
mod screen;
mod ports;
mod led;
mod cheatdb;
mod sync;
mod ota;
mod manual;
#[cfg(target_os = "linux")]
mod hw;

static SIM_ROOT: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
fn console() -> bool { cfg!(not(windows)) || SIM_ROOT.get().is_some() }
fn sim() -> Option<&'static PathBuf> { SIM_ROOT.get() }
/// Where the console keeps games of its own: ~/roms (simulator: console-sim/roms).
fn console_roms() -> Option<PathBuf> {
    if let Some(r) = sim() { return Some(r.join("roms")); }
    // Android handheld: the "ROMs" folder in the phone's or handheld's own storage
    if cfg!(target_os = "android") { return Some(PathBuf::from("/storage/emulated/0/ROMs")); }
    std::env::var_os("HOME").map(|h| PathBuf::from(h).join("roms"))
}
/// Simulator: every folder in console-sim/usb-sticks is a USB stick; the menu plugs them in and out.
fn sim_sticks() -> Vec<PathBuf> {
    let Some(r) = sim() else { return vec![] };
    let mut v: Vec<PathBuf> = fs::read_dir(r.join("usb-sticks")).map(|rd| rd.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect()).unwrap_or_default();
    v.sort();
    v
}
fn sim_plugged(cfg: &Value) -> Vec<String> {
    cfg["simPlugged"].as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default()
}

// headless builds have no window to send events to
#[cfg(not(windows))]
#[derive(Clone)]
struct EventLoopProxy<T>(std::marker::PhantomData<T>);
#[cfg(not(windows))]
impl<T> EventLoopProxy<T> {
    fn send_event(&self, _e: T) -> Result<(), ()> { Ok(()) }
}

/// Ask the user for a folder. On the console there is nobody to ask: use the first USB stick.
fn pick_folder(title: &str) -> Option<PathBuf> {
    if console() { let _ = title; return usb_drives().into_iter().next(); }
    #[cfg(windows)]
    { rfd::FileDialog::new().set_title(title).pick_folder() }
    #[cfg(not(windows))]
    { None }
}
/// Ask the user for a file (desktop only).
fn pick_file(title: &str, filters: &[(&str, &[&str])]) -> Option<PathBuf> {
    #[cfg(windows)]
    {
        if console() { return None; }
        let mut d = rfd::FileDialog::new().set_title(title);
        for (name, ext) in filters { d = d.add_filter(*name, ext); }
        d.pick_file()
    }
    #[cfg(not(windows))]
    { let _ = (title, filters); None }
}
/// Mounted USB drives (console). The console's udev rule mounts sticks at /media/usb-<name>;
/// a desktop-style automounter would use /media/<user>/<label>, so those are picked up too.
fn usb_drives() -> Vec<PathBuf> {
    let mut out = vec![];
    if !console() {
        return out;
    }
    if let Some(r) = sim() {
        let plugged = read_json(&r.join("data").join("config.json")).map(|c| sim_plugged(&c)).unwrap_or_default();
        out = sim_sticks().into_iter().filter(|p| p.file_name().map(|n| plugged.contains(&n.to_string_lossy().to_string())).unwrap_or(false)).collect();
        out.retain(|p| fs::read_dir(p).map(|mut r| r.next().is_some()).unwrap_or(false));
        return out;
    }
    if cfg!(target_os = "android") {
        // SD cards and USB sticks show up as /storage/<id> (the built-in storage is /storage/emulated)
        if let Ok(rd) = fs::read_dir("/storage") {
            out = rd.flatten().map(|e| e.path()).filter(|p| p.is_dir() && !matches!(p.file_name().and_then(|n| n.to_str()), Some("emulated" | "self"))).collect();
        }
        out.retain(|p| fs::read_dir(p).map(|mut r| r.next().is_some()).unwrap_or(false));
        out.sort();
        return out;
    }
    let Ok(rd) = fs::read_dir("/media") else { return out };
    for e in rd.flatten() {
        let p = e.path();
        if !p.is_dir() { continue; }
        if e.file_name().to_string_lossy().starts_with("usb") {
            out.push(p);
        } else if let Ok(inner) = fs::read_dir(&p) {
            out.extend(inner.flatten().map(|x| x.path()).filter(|x| x.is_dir()));
        }
    }
    // an unplugged stick can leave its empty mount folder behind
    out.retain(|p| fs::read_dir(p).map(|mut r| r.next().is_some()).unwrap_or(false));
    out.sort();
    out
}

#[derive(Debug, Clone)]
enum UserEvent {
    Quit,
    ToggleFullscreen,
}

#[derive(Clone)]
struct Paths {
    app: PathBuf,
    models: PathBuf,
    data: PathBuf,
    covers: PathBuf,
    lib: PathBuf,
    cfg: PathBuf,
}

struct State {
    paths: Paths,
    lib: Value,
    first_run: bool,
    sgdb_cache: HashMap<String, Vec<String>>,
}

type Res<T> = Result<T, String>;

// ====================================================================== small helpers
fn now_iso() -> String {
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs() as i64;
    let (days, rem) = (secs.div_euclid(86400), secs.rem_euclid(86400));
    // civil-from-days (Howard Hinnant)
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z", y, m, d, rem / 3600, rem % 3600 / 60, rem % 60)
}

fn ticks() -> u128 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()
}

fn new_id() -> String {
    uuid::Uuid::new_v4().simple().to_string()[..10].to_string()
}

fn pct(s: &str) -> String {
    let mut o = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            o.push(b as char);
        } else {
            o.push_str(&format!("%{:02X}", b));
        }
    }
    o
}

fn read_json(p: &Path) -> Option<Value> {
    let t = fs::read_to_string(p).ok()?;
    serde_json::from_str(t.trim_start_matches('\u{feff}')).ok()
}

/// Written next to the file and renamed over it: a full disk or a power cut never leaves a half-written library.
fn write_json(p: &Path, v: &Value) {
    if let Ok(s) = serde_json::to_string_pretty(v) {
        let tmp = p.with_extension("json.tmp");
        if fs::write(&tmp, s).is_ok() && fs::rename(&tmp, p).is_ok() { return; }
        let _ = fs::remove_file(&tmp);
    }
}

fn s(v: &Value, k: &str) -> String {
    match v.get(k) {
        Some(Value::String(x)) => x.clone(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

fn log(paths: &Paths, msg: &str) {
    use std::io::Write;
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(paths.data.join("app.log")) {
        let _ = writeln!(f, "{}  {}", now_iso(), msg);
    }
}

// ====================================================================== config + library
fn config(paths: &Paths) -> Value {
    let mut c = read_json(&paths.cfg).unwrap_or_else(|| json!({}));
    if !c.is_object() {
        c = json!({});
    }
    let o = c.as_object_mut().unwrap();
    o.entry("steamGridDbApiKey").or_insert(json!(""));
    o.entry("fullscreen").or_insert(json!(true));
    if !o.get("romFolders").map(|v| v.is_array()).unwrap_or(false) {
        o.insert("romFolders".into(), json!([]));
    }
    if !o.get("emulators").map(|v| v.is_object()).unwrap_or(false) {
        o.insert("emulators".into(), json!({}));
    }
    c
}

fn sgdb_key(paths: &Paths) -> Option<String> {
    let k = s(&config(paths), "steamGridDbApiKey");
    let k = if k.trim().is_empty() { std::env::var("STEAMGRIDDB_API_KEY").unwrap_or_default() } else { k };
    let k = if k.trim().is_empty() { fs::read_to_string(paths.data.join("sgdb-key.txt")).unwrap_or_default() } else { k };
    let k = k.trim().to_string();
    if k.is_empty() { None } else { Some(k) }
}

fn load_library(paths: &Paths) -> (Value, bool) {
    let first = !paths.lib.exists();
    let mut lib = read_json(&paths.lib).unwrap_or_else(|| {
        // a file that does not parse (a power cut mid-write) is kept next to the new one, never overwritten
        if !first { let bad = paths.lib.with_extension("json.bad"); let _ = fs::rename(&paths.lib, &bad); log(paths, "library.json did not parse: kept as library.json.bad, starting empty"); }
        json!({})
    });
    if !lib.is_object() {
        lib = json!({});
    }
    let o = lib.as_object_mut().unwrap();
    if !o.get("settings").map(|v| v.is_object()).unwrap_or(false) {
        o.insert("settings".into(), json!({"sort": "az", "sound": true}));
    }
    for k in ["games", "hiddenSteam", "hiddenRoms"] {
        if !o.get(k).map(|v| v.is_array()).unwrap_or(false) {
            o.insert(k.into(), json!([]));
        }
    }
    (lib, first)
}

fn games(lib: &mut Value) -> &mut Vec<Value> {
    lib["games"].as_array_mut().unwrap()
}

fn find_game<'a>(lib: &'a mut Value, id: &str) -> Res<&'a mut Value> {
    games(lib).iter_mut().find(|g| s(g, "id") == id).ok_or_else(|| "Game not found".to_string())
}

fn new_game(name: &str, kind: &str) -> Value {
    json!({
        "id": new_id(), "name": name, "type": kind, "appId": null, "path": null,
        "cover": null, "hero": null, "icon": null, "color": null, "sgdbId": null, "sgdbIndex": 0,
        "added": now_iso(), "lastPlayed": null, "plays": 0
    })
}

// ====================================================================== art files
fn http_get(url: &str, auth: Option<&str>) -> Res<Vec<u8>> {
    let mut req = ureq::get(url).timeout(Duration::from_secs(25)).set("User-Agent", "CartridgeShelf/1.0");
    if let Some(a) = auth {
        req = req.set("Authorization", &format!("Bearer {}", a));
    }
    let resp = req.call().map_err(|e| e.to_string())?;
    let mut buf = Vec::new();
    resp.into_reader().take(64 * 1024 * 1024).read_to_end(&mut buf).map_err(|e| e.to_string())?;
    Ok(buf)
}

enum Src<'a> {
    File(&'a Path),
    Url(&'a str),
}

fn set_art(paths: &Paths, g: &mut Value, kind: &str, src: Src) -> Res<()> {
    let from = match &src {
        Src::File(p) => p.to_string_lossy().to_string(),
        Src::Url(u) => u.split('?').next().unwrap_or("").to_string(),
    };
    let mut ext = Path::new(&from).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if !["jpg", "jpeg", "png", "webp", "gif"].contains(&ext.as_str()) {
        ext = "jpg".into();
    }
    let bytes = match src {
        Src::File(p) => fs::read(p).map_err(|e| e.to_string())?,
        Src::Url(u) => http_get(u, None)?,
    };
    if bytes.len() < 100 {
        return Err("image too small".into());
    }
    // the console shows small pictures: keep them small on disk (the desktop app keeps the originals)
    let (bytes, ext) = match if console() { shrink_art(&bytes) } else { None } { Some((b, e)) => (b, e.to_string()), None => (bytes, ext) };
    let name = format!("{}-{}-{}.{}", s(g, "id"), kind, ticks(), ext);
    fs::write(paths.covers.join(&name), bytes).map_err(|e| e.to_string())?;
    let old = s(g, kind);
    if !old.is_empty() {
        let _ = fs::remove_file(paths.covers.join(old));
    }
    g[kind] = json!(name);
    Ok(())
}

// =================================================================== art size
// The console shows covers at 256 px and backgrounds at 512 px, so anything bigger on disk is waste:
// SteamGridDB backgrounds come as 1920-px PNGs of up to 25 MB, and 4 000 of them filled the 8 GB storage
// partition (saves, settings and the music history could no longer be written). On the console every image
// is shrunk to fit 640 px when it arrives, and the ones already on disk are compacted in the background.
const ART_MAX_PX: u32 = 640;
const ART_MAX_BYTES: usize = 300 * 1024;

/// Shrinks an image to fit ART_MAX_PX and re-encodes it: JPEG, or PNG when it has transparency.
/// None when it is already small, cannot be decoded, or would not get smaller (then it stays as it is).
fn shrink_art(bytes: &[u8]) -> Option<(Vec<u8>, &'static str)> {
    let im = image::load_from_memory(bytes).ok()?;
    let (w, h) = (im.width(), im.height());
    if w <= ART_MAX_PX && h <= ART_MAX_PX && bytes.len() <= ART_MAX_BYTES { return None; }
    let im = if w > ART_MAX_PX || h > ART_MAX_PX { im.resize(ART_MAX_PX, ART_MAX_PX, image::imageops::FilterType::Triangle) } else { im };
    let mut out = std::io::Cursor::new(Vec::new());
    let alpha = im.color().has_alpha() && im.to_rgba8().pixels().any(|p| p[3] < 250);
    let ext = if alpha {
        im.to_rgba8().write_to(&mut out, image::ImageFormat::Png).ok()?;
        "png"
    } else {
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 85).encode_image(&im.to_rgb8()).ok()?;
        "jpg"
    };
    let out = out.into_inner();
    if out.len() >= bytes.len() { return None; }
    Some((out, ext))
}

/// Console start: shrinks the big art files already on disk (largest first, so space comes back quickly)
/// and removes files in the covers folder that no game refers to any more. Runs beside the shelf, slowly.
fn compact_art(state: Arc<Mutex<State>>) {
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(20));   // let the shelf come up first
        // a picture whose file is gone (a crash, a full disk) is fetched again: the field is cleared
        {
            let mut st = state.lock().unwrap();
            let covers = st.paths.covers.clone();
            let mut lost = 0;
            for g in games(&mut st.lib) {
                for kind in ["cover", "hero"] {
                    let f = s(g, kind);
                    if !f.is_empty() && !f.starts_with("shots/") && !covers.join(&f).exists() { g[kind] = Value::Null; g["artTried"] = json!(false); lost += 1; }
                }
            }
            if lost > 0 { write_json(&st.paths.lib, &st.lib); log(&st.paths, &format!("art: {} pictures were missing, fetching them again", lost)); ART_KICK.store(true, Ordering::SeqCst); }
        }
        let (paths, mut big) = {
            let st = state.lock().unwrap();
            let mut big = Vec::new();
            for g in st.lib["games"].as_array().into_iter().flatten() {
                for kind in ["cover", "hero"] {
                    let f = s(g, kind);
                    if f.is_empty() { continue; }
                    if let Ok(m) = fs::metadata(st.paths.covers.join(&f)) {
                        if m.len() as usize > ART_MAX_BYTES { big.push((m.len(), s(g, "id"), kind, f)); }
                    }
                }
            }
            (st.paths.clone(), big)
        };
        big.sort_by(|a, b| b.0.cmp(&a.0));
        let (mut n, mut freed, mut pending) = (0usize, 0u64, 0usize);
        let mut old_files: Vec<String> = vec![];   // removed once the library naming the new files is written
        for (size, id, kind, file) in big {
            let Ok(bytes) = fs::read(paths.covers.join(&file)) else { continue };
            let Some((out, ext)) = shrink_art(&bytes) else { continue };
            let name = format!("{}-{}-{}.{}", id, kind, ticks(), ext);
            if fs::write(paths.covers.join(&name), &out).is_err() { continue; }
            let mut st = state.lock().unwrap();
            // the game may have changed its picture meanwhile: then the new file is the orphan
            match games(&mut st.lib).iter_mut().find(|x| s(x, "id") == id && s(x, kind) == file) {
                Some(g) => {
                    g[kind] = json!(name);
                    old_files.push(file.clone());
                    n += 1;
                    freed += size - out.len() as u64;
                    pending += 1;
                    if pending >= 25 { write_json(&st.paths.lib, &st.lib); pending = 0; for f in old_files.drain(..) { let _ = fs::remove_file(paths.covers.join(f)); } }
                }
                None => { let _ = fs::remove_file(paths.covers.join(&name)); }
            }
            drop(st);
            std::thread::sleep(Duration::from_millis(150));
        }
        if pending > 0 { let st = state.lock().unwrap(); write_json(&st.paths.lib, &st.lib); }
        for f in old_files.drain(..) { let _ = fs::remove_file(paths.covers.join(f)); }
        if n > 0 { let st = state.lock().unwrap(); log(&st.paths, &format!("art: compacted {} pictures, freed {} MB", n, freed / 1_048_576)); }
        // orphans: files nothing refers to (older than an hour, so nothing being written right now is touched);
        // never over an empty library (a lost or unparsed one would sweep every picture away)
        let used: std::collections::HashSet<String> = {
            let st = state.lock().unwrap();
            if st.lib["games"].as_array().map_or(true, |g| g.is_empty()) { return; }
            st.lib["games"].as_array().into_iter().flatten().flat_map(|g| ["cover", "hero", "icon"].into_iter().map(move |k| s(g, k))).filter(|f| !f.is_empty()).collect()
        };
        let (mut gone, mut bytes) = (0usize, 0u64);
        for e in fs::read_dir(&paths.covers).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if used.contains(&name) { continue; }
            let Ok(m) = e.metadata() else { continue };
            if !m.is_file() || m.modified().ok().and_then(|t| t.elapsed().ok()).map_or(true, |age| age.as_secs() < 3600) { continue; }
            if fs::remove_file(e.path()).is_ok() { gone += 1; bytes += m.len(); }
        }
        if gone > 0 { let st = state.lock().unwrap(); log(&st.paths, &format!("art: removed {} unused files, {} MB", gone, bytes / 1_048_576)); }
    });
}

// ====================================================================== Steam
#[cfg(not(windows))]
fn steam_path() -> Option<PathBuf> { None }
#[cfg(windows)]
fn steam_path() -> Option<PathBuf> {
    use winreg::{enums::HKEY_CURRENT_USER, RegKey};
    let k = RegKey::predef(HKEY_CURRENT_USER).open_subkey("Software\\Valve\\Steam").ok()?;
    let p: String = k.get_value("SteamPath").ok()?;
    Some(PathBuf::from(p.replace('/', "\\")))
}

fn steam_games() -> Vec<(String, String)> {
    let Some(steam) = steam_path() else { return vec![] };
    let mut libs = vec![steam.clone()];
    let path_re = Regex::new(r#""path"\s+"([^"]+)""#).unwrap();
    if let Ok(t) = fs::read_to_string(steam.join("steamapps").join("libraryfolders.vdf")) {
        for c in path_re.captures_iter(&t) {
            let p = PathBuf::from(c[1].replace("\\\\", "\\"));
            if !libs.iter().any(|l| l.to_string_lossy().eq_ignore_ascii_case(&p.to_string_lossy())) {
                libs.push(p);
            }
        }
    }
    let id_re = Regex::new(r#""appid"\s+"(\d+)""#).unwrap();
    let name_re = Regex::new(r#""name"\s+"([^"]+)""#).unwrap();
    let skip = Regex::new(r"^(Proton |Steam Linux Runtime|Steamworks Common|SteamVR)|Redistributable|Dedicated Server|Soundtrack|^Wallpaper Engine$").unwrap();
    let mut out = vec![];
    for lib in libs {
        let Ok(rd) = fs::read_dir(lib.join("steamapps")) else { continue };
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if !n.starts_with("appmanifest_") || !n.ends_with(".acf") {
                continue;
            }
            let Ok(t) = fs::read_to_string(e.path()) else { continue };
            let (Some(id), Some(name)) = (id_re.captures(&t), name_re.captures(&t)) else { continue };
            let (id, name) = (id[1].to_string(), name[1].to_string());
            if id == "228980" || skip.is_match(&name) {
                continue;
            }
            out.push((id, name));
        }
    }
    out
}

fn find_file(dir: &Path, name: &str, depth: u32) -> Option<PathBuf> {
    let rd = fs::read_dir(dir).ok()?;
    let mut subdirs = vec![];
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            subdirs.push(p);
        } else if e.file_name().to_string_lossy().eq_ignore_ascii_case(name) {
            return Some(p);
        }
    }
    if depth > 0 {
        for d in subdirs {
            if let Some(f) = find_file(&d, name, depth - 1) {
                return Some(f);
            }
        }
    }
    None
}

fn steam_art(app_id: &str, names: &[&str]) -> Option<PathBuf> {
    let cache = steam_path()?.join("appcache").join("librarycache");
    for n in names {
        if let Some(f) = find_file(&cache.join(app_id), n, 2) {
            return Some(f);
        }
        let old = cache.join(format!("{}_{}", app_id, n));
        if old.exists() {
            return Some(old);
        }
    }
    None
}

// Steam keeps play time per game in userdata/<user>/config/localconfig.vdf
fn steam_play_stats(app_id: &str) -> (Option<i64>, Option<i64>) {
    let Some(steam) = steam_path() else { return (None, None) };
    let Ok(users) = fs::read_dir(steam.join("userdata")) else { return (None, None) };
    let key = format!("\"{}\"", app_id);
    let num = |block: &str, name: &str| -> Option<i64> {
        let re = Regex::new(&format!(r#""{}"\s+"(\d+)""#, name)).ok()?;
        re.captures(block)?.get(1)?.as_str().parse().ok()
    };
    let (mut minutes, mut last) = (None::<i64>, None::<i64>);
    for u in users.flatten() {
        let Ok(t) = fs::read_to_string(u.path().join("config").join("localconfig.vdf")) else { continue };
        let mut from = 0;
        while let Some(i) = t[from..].find(&key) {
            let at = from + i + key.len();
            from = at;
            let rest = t[at..].trim_start();
            if !rest.starts_with('{') {
                continue;
            }
            // read the block up to its matching closing brace
            let start = t.len() - rest.len();
            let mut depth = 0;
            let mut end = start;
            for (j, ch) in t[start..].char_indices() {
                if ch == '{' { depth += 1; }
                if ch == '}' { depth -= 1; if depth == 0 { end = start + j; break; } }
            }
            let block = &t[start..end];
            if let Some(m) = num(block, "Playtime") { minutes = Some(minutes.unwrap_or(0).max(m)); }
            if let Some(l) = num(block, "LastPlayed") { last = Some(last.unwrap_or(0).max(l)); }
        }
    }
    (minutes, last)
}

// ====================================================================== SteamGridDB
fn sgdb(key: &str, path: &str) -> Res<Value> {
    let b = http_get(&format!("https://www.steamgriddb.com/api/v2{}", path), Some(key))?;
    serde_json::from_slice(&b).map_err(|e| e.to_string())
}

fn sgdb_game_id(key: &str, g: &mut Value) -> Option<i64> {
    if let Some(id) = g.get("sgdbId").and_then(|v| v.as_i64()) {
        return Some(id);
    }
    if s(g, "type") == "steam" {
        if let Ok(r) = sgdb(key, &format!("/games/steam/{}", s(g, "appId"))) {
            if let Some(id) = r["data"]["id"].as_i64() {
                g["sgdbId"] = json!(id);
                return Some(id);
            }
        }
    }
    let r = sgdb(key, &format!("/search/autocomplete/{}", pct(&s(g, "name")))).ok()?;
    let id = r["data"].as_array()?.first()?["id"].as_i64()?;
    g["sgdbId"] = json!(id);
    Some(id)
}

fn sgdb_urls(key: &str, cache: &mut HashMap<String, Vec<String>>, g: &mut Value, kind: &str) -> Vec<String> {
    let ck = format!("{}|{}", s(g, "id"), kind);
    if let Some(v) = cache.get(&ck) {
        return v.clone();
    }
    let Some(gid) = sgdb_game_id(key, g) else { return vec![] };
    let q = if kind == "grids" { "?dimensions=600x900,342x482,660x930&types=static" } else { "?types=static" };
    let urls: Vec<String> = sgdb(key, &format!("/{}/game/{}{}", kind, gid, q))
        .ok()
        .and_then(|r| r["data"].as_array().map(|a| a.iter().filter_map(|x| x["url"].as_str().map(String::from)).collect()))
        .unwrap_or_default();
    cache.insert(ck, urls.clone());
    urls
}

// every image SteamGridDB has for a game, with thumbnails, for the gallery picker
fn sgdb_items(key: &str, g: &mut Value, kind: &str) -> Res<Vec<Value>> {
    let gid = sgdb_game_id(key, g).ok_or_else(|| format!("SteamGridDB doesn't know '{}'. Try renaming it.", s(g, "name")))?;
    let mut out = vec![];
    for page in 0..4 {
        let q = if kind == "grids" { format!("?dimensions=600x900,342x482,660x930&page={}", page) } else { format!("?page={}", page) };
        let r = sgdb(key, &format!("/{}/game/{}{}", kind, gid, q))?;
        let Some(arr) = r["data"].as_array() else { break };
        if arr.is_empty() {
            break;
        }
        for x in arr {
            if let (Some(url), Some(thumb)) = (x["url"].as_str(), x["thumb"].as_str()) {
                out.push(json!({"url": url, "thumb": thumb, "w": x["width"], "h": x["height"], "author": x["author"]["name"], "animated": url.ends_with(".webm") || x["mime"].as_str() == Some("image/webp") && x["style"].as_str() == Some("animated")}));
            }
        }
        if arr.len() < 50 {
            break;
        }
    }
    Ok(out)
}

fn set_sgdb_art(paths: &Paths, cache: &mut HashMap<String, Vec<String>>, g: &mut Value, kind: &str, field: &str, index: i64) -> Res<usize> {
    let key = sgdb_key(paths).ok_or("Set your SteamGridDB API key first.")?;
    let urls = sgdb_urls(&key, cache, g, kind);
    if urls.is_empty() {
        return Ok(0);
    }
    let i = (index.unsigned_abs() as usize) % urls.len();
    set_art(paths, g, field, Src::Url(&urls[i]))?;
    Ok(urls.len())
}

fn complete_art(paths: &Paths, cache: &mut HashMap<String, Vec<String>>, g: &mut Value) {
    let has_key = sgdb_key(paths).is_some();
    if has_key && s(g, "cover").is_empty() {
        let _ = set_sgdb_art(paths, cache, g, "grids", "cover", 0);
    }
    if s(g, "type") == "steam" {
        let id = s(g, "appId");
        if s(g, "cover").is_empty() {
            if let Some(p) = steam_art(&id, &["library_600x900_2x.jpg", "library_600x900.jpg", "library_capsule.jpg"]) {
                let _ = set_art(paths, g, "cover", Src::File(&p));
            }
        }
        if s(g, "hero").is_empty() {
            if let Some(p) = steam_art(&id, &["library_hero.jpg", "header.jpg", "library_header.jpg"]) {
                let _ = set_art(paths, g, "hero", Src::File(&p));
            }
        }
    }
    if has_key && s(g, "hero").is_empty() {
        let _ = set_sgdb_art(paths, cache, g, "heroes", "hero", 0);
    }
}

fn import_steam(st: &mut State) -> Value {
    let found = steam_games();
    let State { lib, paths, sgdb_cache, .. } = st;
    let hidden: Vec<String> = lib["hiddenSteam"].as_array().unwrap().iter().map(|v| v.as_str().unwrap_or("").to_string()).collect();
    let mut added = 0;
    for (id, name) in &found {
        if hidden.contains(id) {
            continue;
        }
        if let Some(g) = games(lib).iter_mut().find(|g| s(g, "type") == "steam" && s(g, "appId") == *id) {
            if s(g, "cover").is_empty() || s(g, "hero").is_empty() {
                complete_art(paths, sgdb_cache, g);
            }
            continue;
        }
        let mut g = new_game(name, "steam");
        g["appId"] = json!(id);
        complete_art(paths, sgdb_cache, &mut g);
        games(lib).push(g);
        added += 1;
    }
    let ids: Vec<&String> = found.iter().map(|(i, _)| i).collect();
    let before = games(lib).len();
    games(lib).retain(|g| !(s(g, "type") == "steam" && !ids.contains(&&s(g, "appId"))));
    let removed = before - games(lib).len();
    write_json(&paths.lib, lib);
    json!({"added": added, "removed": removed, "found": found.len()})
}

// ====================================================================== ROMs
struct RomSys {
    key: &'static str,
    ext: &'static [&'static str],
    folders: &'static [&'static str],
    thumbs: &'static str,
}

const ROM_SYSTEMS: &[RomSys] = &[
    RomSys { key: "nes", ext: &["nes", "fds", "unf", "unif"], folders: &["nes", "famicom", "nintendo entertainment system"], thumbs: "Nintendo - Nintendo Entertainment System" },
    RomSys { key: "snes", ext: &["sfc", "smc", "fig", "swc"], folders: &["snes", "sfc", "super nintendo", "super famicom", "super nintendo entertainment system"], thumbs: "Nintendo - Super Nintendo Entertainment System" },
    RomSys { key: "gb", ext: &["gb"], folders: &["gb", "game boy", "gameboy"], thumbs: "Nintendo - Game Boy" },
    RomSys { key: "gbc", ext: &["gbc"], folders: &["gbc", "game boy color", "gameboy color"], thumbs: "Nintendo - Game Boy Color" },
    RomSys { key: "gba", ext: &["gba"], folders: &["gba", "game boy advance", "gameboy advance"], thumbs: "Nintendo - Game Boy Advance" },
    RomSys { key: "md", ext: &["md", "gen", "smd", "68k"], folders: &["md", "genesis", "megadrive", "mega drive", "sega genesis", "sega mega drive"], thumbs: "Sega - Mega Drive - Genesis" },
    RomSys { key: "n64", ext: &["n64", "z64", "v64"], folders: &["n64", "nintendo 64"], thumbs: "Nintendo - Nintendo 64" },
    RomSys { key: "nds", ext: &["nds"], folders: &["nds", "ds", "nintendo ds"], thumbs: "Nintendo - Nintendo DS" },
    // played by libretro cores in the native player (see rg40xxv/player/src/libretro.rs)
    RomSys { key: "sms", ext: &["sms"], folders: &["sms", "master system", "mastersystem", "sega master system"], thumbs: "Sega - Master System - Mark III" },
    RomSys { key: "gg", ext: &["gg"], folders: &["gg", "game gear", "gamegear", "sega game gear"], thumbs: "Sega - Game Gear" },
    RomSys { key: "segacd", ext: &[], folders: &["segacd", "sega cd", "megacd", "mega cd", "mega-cd"], thumbs: "Sega - Mega-CD - Sega CD" },
    RomSys { key: "32x", ext: &["32x"], folders: &["32x", "sega 32x"], thumbs: "Sega - 32X" },
    RomSys { key: "pce", ext: &["pce", "sgx"], folders: &["pce", "pcengine", "pc engine", "tg16", "turbografx", "turbografx-16", "turbografx16"], thumbs: "NEC - PC Engine - TurboGrafx 16" },
    RomSys { key: "pcecd", ext: &[], folders: &["pcecd", "pce-cd", "pc engine cd", "tgcd", "turbografx-cd", "turbografx cd"], thumbs: "NEC - PC Engine CD - TurboGrafx-CD" },
    RomSys { key: "neogeo", ext: &[], folders: &["neogeo", "neo geo", "neo-geo"], thumbs: "SNK - Neo Geo" },
    RomSys { key: "arcade", ext: &[], folders: &["arcade", "fbneo", "fba", "mame", "mame2003", "mame2003-plus"], thumbs: "FBNeo - Arcade Games" },
    RomSys { key: "ngp", ext: &["ngp", "ngc"], folders: &["ngp", "ngpc", "neo geo pocket", "neo geo pocket color"], thumbs: "SNK - Neo Geo Pocket Color" },
    RomSys { key: "ws", ext: &["ws", "wsc"], folders: &["ws", "wsc", "wonderswan", "wonderswan color"], thumbs: "Bandai - WonderSwan Color" },
    RomSys { key: "vb", ext: &["vb", "vboy"], folders: &["vb", "virtualboy", "virtual boy"], thumbs: "Nintendo - Virtual Boy" },
    RomSys { key: "a26", ext: &["a26"], folders: &["a26", "atari2600", "atari 2600", "2600"], thumbs: "Atari - 2600" },
    RomSys { key: "a78", ext: &["a78"], folders: &["a78", "atari7800", "atari 7800", "7800"], thumbs: "Atari - 7800" },
    RomSys { key: "lynx", ext: &["lnx"], folders: &["lynx", "atari lynx", "atarilynx"], thumbs: "Atari - Lynx" },
    RomSys { key: "dc", ext: &["gdi", "cdi"], folders: &["dc", "dreamcast", "sega dreamcast"], thumbs: "Sega - Dreamcast" },
    RomSys { key: "3ds", ext: &["3ds", "cia", "cci", "cxi"], folders: &["3ds", "nintendo 3ds"], thumbs: "Nintendo - Nintendo 3DS" },
    RomSys { key: "gc", ext: &["gcm", "gcz"], folders: &["gc", "gcn", "gamecube", "nintendo gamecube"], thumbs: "Nintendo - GameCube" },
    RomSys { key: "wii", ext: &["wbfs", "wad"], folders: &["wii", "nintendo wii"], thumbs: "Nintendo - Wii" },
    RomSys { key: "wiiu", ext: &["wux", "wud", "wua", "rpx"], folders: &["wiiu", "wii u", "nintendo wii u"], thumbs: "Nintendo - Wii U" },
    RomSys { key: "psx", ext: &["cue", "pbp", "m3u", "ccd"], folders: &["psx", "ps1", "playstation", "sony playstation"], thumbs: "Sony - PlayStation" },
    RomSys { key: "psp", ext: &["cso"], folders: &["psp", "playstation portable", "sony psp"], thumbs: "Sony - PlayStation Portable" },
    RomSys { key: "ps2", ext: &[], folders: &["ps2", "playstation 2", "sony playstation 2"], thumbs: "Sony - PlayStation 2" },
    // home computers and the classic consoles, through libretro cores (filed by folder where extensions clash)
    RomSys { key: "msx", ext: &["mx1", "mx2", "cas"], folders: &["msx", "msx2", "microsoft msx"], thumbs: "Microsoft - MSX" },
    RomSys { key: "amiga", ext: &["adf", "hdf", "lha", "ipf", "uae"], folders: &["amiga", "commodore amiga"], thumbs: "Commodore - Amiga" },
    RomSys { key: "c64", ext: &["d64", "t64", "prg", "crt", "g64", "x64"], folders: &["c64", "commodore 64", "commodore64"], thumbs: "Commodore - 64" },
    RomSys { key: "zx", ext: &["tzx", "z80", "sna", "szx", "trd", "scl"], folders: &["zxspectrum", "zx spectrum", "spectrum", "sinclair"], thumbs: "Sinclair - ZX Spectrum" },
    RomSys { key: "dos", ext: &[], folders: &["dos", "dosbox", "ms-dos", "pc"], thumbs: "DOS" },
    RomSys { key: "saturn", ext: &[], folders: &["saturn", "sega saturn"], thumbs: "Sega - Saturn" },
    RomSys { key: "coleco", ext: &["col"], folders: &["coleco", "colecovision"], thumbs: "Coleco - ColecoVision" },
    RomSys { key: "intv", ext: &["int"], folders: &["intv", "intellivision", "mattel intellivision"], thumbs: "Mattel - Intellivision" },
    RomSys { key: "vectrex", ext: &["vec"], folders: &["vectrex", "gce vectrex"], thumbs: "GCE - Vectrex" },
    RomSys { key: "pokemini", ext: &["min"], folders: &["pokemini", "pokemon mini", "pokémon mini"], thumbs: "Nintendo - Pokemon Mini" },
    RomSys { key: "gw", ext: &["mgw"], folders: &["gw", "game & watch", "game and watch", "gameandwatch"], thumbs: "Handheld Electronic Game" },
    RomSys { key: "o2", ext: &[], folders: &["o2", "odyssey2", "odyssey 2", "videopac"], thumbs: "Magnavox - Odyssey2" },
    RomSys { key: "a5200", ext: &["a52"], folders: &["a5200", "atari5200", "atari 5200", "5200"], thumbs: "Atari - 5200" },
    RomSys { key: "a800", ext: &["xex", "atr", "atx"], folders: &["a800", "atari800", "atari 800", "atari 8-bit", "atari8bit"], thumbs: "Atari - 8-bit" },
    RomSys { key: "channelf", ext: &[], folders: &["channelf", "channel f", "fairchild"], thumbs: "Fairchild - Channel F" },
    RomSys { key: "supervision", ext: &["sv"], folders: &["supervision", "watara supervision"], thumbs: "Watara - Supervision" },
    // PC game ports (PortMaster-style): a launch script in a "ports" folder, run on the console itself
    RomSys { key: "ports", ext: &[], folders: &["ports"], thumbs: "" },
];

// systems that are played in an external emulator (too big / heavy for the built-in one)
const EXTERNAL: &[&str] = &["3ds", "gc", "wii", "wiiu", "psx", "psp", "ps2"];
/// Systems the native player (cartridge-play, Linux handhelds) runs with our own cores.
const NATIVE: &[&str] = &["gb", "gbc", "nes", "gba", "nds", "sms", "gg", "pce", "ngp", "ws", "vb", "a26", "a78", "lynx", "md", "snes", "psx", "ports"];
/// Systems a libretro core plays in the native player, with the core files that do (the first
/// found in the cores folder wins). Same table as rg40xxv/player/src/libretro.rs.
const LIBRETRO: &[(&str, &[&str])] = &[
    ("snes", &["snes9x2010", "snes9x"]),
    ("md", &["genesis_plus_gx", "picodrive"]), ("sms", &["genesis_plus_gx"]), ("gg", &["genesis_plus_gx"]), ("segacd", &["genesis_plus_gx"]), ("32x", &["picodrive"]),
    ("pce", &["mednafen_pce_fast"]), ("pcecd", &["mednafen_pce_fast"]),
    ("neogeo", &["fbneo"]), ("arcade", &["fbneo", "mame2003_plus"]),
    ("psx", &["pcsx_rearmed"]),
    ("ngp", &["mednafen_ngp"]), ("ws", &["mednafen_wswan"]), ("vb", &["mednafen_vb"]), ("lynx", &["handy"]),
    ("a26", &["stella2014", "stella"]), ("a78", &["prosystem"]),
    ("n64", &["mupen64plus_next"]), ("psp", &["ppsspp"]), ("dc", &["flycast"]),
    ("msx", &["bluemsx", "fmsx"]), ("amiga", &["puae"]), ("c64", &["vice_x64"]), ("zx", &["fuse"]), ("dos", &["dosbox_pure"]), ("saturn", &["yabause"]),
    ("coleco", &["gearcoleco", "bluemsx"]), ("intv", &["freeintv"]), ("vectrex", &["vecx"]), ("pokemini", &["pokemini"]), ("gw", &["gw"]), ("o2", &["o2em"]),
    ("a5200", &["a5200", "atari800"]), ("a800", &["atari800"]), ("channelf", &["freechaf"]), ("supervision", &["potator"]),
];
/// BIOS files some systems need, in a `bios` folder on the games card (any one of each group).
const BIOS: &[(&str, &[&[&str]])] = &[
    ("psx", &[&["scph1001.bin", "scph5501.bin", "scph5500.bin", "scph5502.bin", "scph7001.bin", "psxonpsp660.bin"]]),
    ("segacd", &[&["bios_CD_U.bin", "bios_CD_E.bin", "bios_CD_J.bin"]]),
    ("pcecd", &[&["syscard3.pce"]]),
    ("neogeo", &[&["neogeo.zip"]]),
    ("dc", &[&["dc_boot.bin"]]),
    ("msx", &[&["MSX.ROM", "MSX2.ROM"]]),
    ("amiga", &[&["kick34005.A500", "kick40068.A1200", "kick40063.A600"]]),
    ("saturn", &[&["saturn_bios.bin", "sega_101.bin", "mpr-17933.bin"]]),
    ("coleco", &[&["colecovision.rom", "coleco.rom"]]),
    ("intv", &[&["exec.bin"], &["grom.bin"]]),
    ("o2", &[&["o2rom.bin"]]),
    ("a5200", &[&["5200.rom"]]),
    ("a800", &[&["ATARIXL.ROM", "ATARIOSB.ROM"], &["ATARIBAS.ROM"]]),
    ("channelf", &[&["sl31253.bin"], &["sl31254.bin"]]),
];
/// The libretro cores: /opt/cartridge-shelf/cores on the console (CARTRIDGE_CORES to override),
/// rg40xxv/cores-bin in a checkout (the simulator).
fn cores_dir() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("CARTRIDGE_CORES").map(PathBuf::from).filter(|p| p.is_dir()) { return Some(p); }
    if let Some(r) = sim() { return r.parent().map(|p| p.join("rg40xxv").join("cores-bin")).filter(|p| p.is_dir()); }
    Some(PathBuf::from("/opt/cartridge-shelf/cores")).filter(|p| p.is_dir())
}
/// The core file that plays a system, if it is there.
fn libretro_core(sys: &str) -> Option<PathBuf> {
    let dir = cores_dir()?;
    let names = LIBRETRO.iter().find(|(s, _)| *s == sys)?.1;
    for n in names { for e in ["so", "dll"] { let p = dir.join(format!("{n}_libretro.{e}")); if p.exists() { return Some(p); } } }
    None
}
/// Everything the native player can play here: our cores, then the libretro cores present.
fn native_systems() -> Vec<String> {
    let mut v: Vec<String> = NATIVE.iter().map(|s| s.to_string()).collect();
    if cores_dir().is_some() { v.extend(LIBRETRO.iter().filter(|(s, _)| libretro_core(s).is_some()).map(|(s, _)| s.to_string())); }
    v
}
/// The `bios` folder: on a games card, else in the console's own games folder.
fn bios_dir() -> PathBuf {
    for d in usb_drives() { let b = d.join("bios"); if b.is_dir() { return b; } }
    let home = console_roms().unwrap_or_else(|| PathBuf::from(".")).join("bios");
    let _ = fs::create_dir_all(&home);
    home
}
/// A readable message when a system's BIOS file is not there.
fn bios_missing(sys: &str) -> Option<String> {
    let groups = BIOS.iter().find(|(s, _)| *s == sys)?.1;
    let dir = bios_dir();
    let missing: Vec<&&[&str]> = groups.iter().filter(|g| !g.iter().any(|f| dir.join(f).exists())).collect();
    if missing.is_empty() { return None; }
    let want: Vec<String> = missing.iter().map(|g| if g.len() == 1 { g[0].to_string() } else { format!("{} (or {})", g[0], g[1..].join(", ")) }).collect();
    Some(format!("This game needs a BIOS file in the bios folder of the games card: {}", want.join("; ")))
}

/// The native game player, when this is a handheld image that has one (set in cartridge-shelf.service).
fn native_player() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("CARTRIDGE_PLAYER").map(PathBuf::from).filter(|p| p.exists()) { return Some(p); }
    // the simulator on a PC: the player built in this checkout, in a window
    sim().and_then(|r| r.parent().map(|p| p.join("rg40xxv").join("player").join("target").join("release").join(if cfg!(windows) { "cartridge-play.exe" } else { "cartridge-play" }))).filter(|p| p.exists())
}

// which emulator program runs each external system (names to look for in Start-menu / desktop shortcuts)
const EMU_NAMES: &[(&str, &[&str])] = &[
    ("wiiu", &["cemu"]),
    ("gc", &["dolphin"]),
    ("wii", &["dolphin"]),
    ("3ds", &["azahar", "citra", "lime3ds", "mandarine"]),
    ("psx", &["duckstation"]),
    ("psp", &["ppsspp"]),
    ("ps2", &["pcsx2"]),
];

#[cfg(not(windows))]
fn detect_emulators(_cfg: &mut Value) -> bool { false }
// look through Start-menu and desktop shortcuts for installed emulators (fills in config.emulators)
#[cfg(windows)]
fn detect_emulators(cfg: &mut Value) -> bool {
    let missing: Vec<&str> = EMU_NAMES.iter().map(|(s, _)| *s)
        .filter(|s| !cfg["emulators"][*s].as_str().map(|p| Path::new(p).exists()).unwrap_or(false))
        .collect();
    if missing.is_empty() {
        return false;
    }
    use std::os::windows::process::CommandExt;
    let script = r#"$sh=New-Object -ComObject WScript.Shell;foreach($d in "$env:APPDATA\Microsoft\Windows\Start Menu\Programs","$env:ProgramData\Microsoft\Windows\Start Menu\Programs","$env:USERPROFILE\Desktop","$env:PUBLIC\Desktop"){Get-ChildItem $d -Recurse -Filter *.lnk -ErrorAction SilentlyContinue|ForEach-Object{$t=$sh.CreateShortcut($_.FullName).TargetPath;if($t -like '*.exe'){"$($_.BaseName)|$t"}}}"#;
    let out = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .creation_flags(0x08000000)
        .output();
    let Ok(out) = out else { return false };
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    let mut changed = false;
    for sys in missing {
        let names = EMU_NAMES.iter().find(|(s, _)| *s == sys).map(|(_, n)| *n).unwrap_or(&[]);
        let hit = text.lines().find_map(|l| {
            let (name, target) = l.split_once('|')?;
            let nl = name.to_lowercase();
            let tl = target.to_lowercase();
            if names.iter().any(|n| nl.contains(n) || tl.contains(n)) && !nl.contains("uninstall") && Path::new(target).exists() { Some(target.trim().to_string()) } else { None }
        });
        if let Some(p) = hit {
            cfg["emulators"][sys] = json!(p);
            changed = true;
        }
    }
    changed
}

// ---------------------------------------------------------------------- embedded emulators
// Heavy systems run in a native emulator, but its window is taken over and placed *inside*
// the launcher window (no borders, no taskbar entry), so it plays like the built-in ones.
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
static OUR_HWND: AtomicIsize = AtomicIsize::new(0);
static EMU_HWND: AtomicIsize = AtomicIsize::new(0);
static EMU_RUNNING: AtomicBool = AtomicBool::new(false);
static EMU_STOP: AtomicBool = AtomicBool::new(false);   // the launcher asked the emulator to close
static EMU_CHILD: Mutex<Option<std::process::Child>> = Mutex::new(None);

#[cfg(windows)]
mod win {
    use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT};
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    pub fn h(v: isize) -> HWND { v as HWND }

    // all visible top-level windows that belong to a process
    pub fn windows_of(pid: u32) -> Vec<(isize, i64)> {
        struct Ctx { pid: u32, out: Vec<(isize, i64)> }
        unsafe extern "system" fn cb(hwnd: HWND, lp: LPARAM) -> i32 {
            let ctx = unsafe { &mut *(lp as *mut Ctx) };
            let mut p = 0u32;
            unsafe { GetWindowThreadProcessId(hwnd, &mut p) };
            if p == ctx.pid && unsafe { IsWindowVisible(hwnd) } != 0 {
                let mut r: RECT = unsafe { std::mem::zeroed() };
                unsafe { GetWindowRect(hwnd, &mut r) };
                let area = ((r.right - r.left) as i64) * ((r.bottom - r.top) as i64);
                ctx.out.push((hwnd as isize, area));
            }
            1
        }
        let mut ctx = Ctx { pid, out: vec![] };
        unsafe { EnumWindows(Some(cb), &mut ctx as *mut Ctx as LPARAM) };
        ctx.out
    }

    pub fn client_size(hwnd: isize) -> (i32, i32) {
        let mut r: RECT = unsafe { std::mem::zeroed() };
        unsafe { GetClientRect(h(hwnd), &mut r) };
        (r.right - r.left, r.bottom - r.top)
    }

    // turn a top-level window into a borderless child that fills the launcher
    pub fn embed(child: isize, parent: isize) {
        unsafe {
            let style = GetWindowLongPtrW(h(child), GWL_STYLE) as u32;
            let style = (style & !(WS_POPUP | WS_CAPTION | WS_THICKFRAME | WS_MINIMIZEBOX | WS_MAXIMIZEBOX | WS_SYSMENU)) | WS_CHILD | WS_VISIBLE;
            SetWindowLongPtrW(h(child), GWL_STYLE, style as isize);
            let ex = GetWindowLongPtrW(h(child), GWL_EXSTYLE) as u32;
            SetWindowLongPtrW(h(child), GWL_EXSTYLE, (ex & !(WS_EX_APPWINDOW | WS_EX_WINDOWEDGE | WS_EX_CLIENTEDGE)) as isize);
            SetParent(h(child), h(parent));
        }
        fit(child, parent);
        unsafe {
            SetForegroundWindow(h(parent));
            windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus(h(child));
        }
    }

    pub fn fit(child: isize, parent: isize) {
        let (w, hgt) = client_size(parent);
        unsafe {
            SetWindowPos(h(child), HWND_TOP, 0, 0, w, hgt, SWP_SHOWWINDOW | SWP_FRAMECHANGED);
        }
    }

    pub fn hide(w: isize) { unsafe { ShowWindow(h(w), SW_HIDE); } }
    pub fn front(w: isize) { unsafe { ShowWindow(h(w), SW_SHOW); SetForegroundWindow(h(w)); } }
    pub fn close(w: isize) { unsafe { PostMessageW(h(w), WM_CLOSE, 0, 0); } }

    pub fn key_down(vk: i32) -> bool {
        unsafe { (windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(vk) as u16 & 0x8000) != 0 }
    }

    // SELECT/BACK + START held on any XInput controller
    pub fn pad_exit_combo() -> bool {
        use windows_sys::Win32::UI::Input::XboxController::*;
        for i in 0..4 {
            let mut st: XINPUT_STATE = unsafe { std::mem::zeroed() };
            if unsafe { XInputGetState(i, &mut st) } == 0 {
                let b = st.Gamepad.wButtons;
                if b & XINPUT_GAMEPAD_BACK != 0 && b & XINPUT_GAMEPAD_START != 0 {
                    return true;
                }
            }
        }
        false
    }
}

/// Hosts announcing a game on the local network right now (the player's UDP hello on 47903).
fn lan_discover(wait: Duration) -> Vec<(String, String, String, String)> {
    let mut out: Vec<(String, String, String, String)> = vec![];
    let Ok(u) = std::net::UdpSocket::bind(("0.0.0.0", 47903)) else { return out };
    let _ = u.set_read_timeout(Some(Duration::from_millis(300)));
    let t = std::time::Instant::now();
    let mut buf = [0u8; 512];
    while t.elapsed() < wait {
        if let Ok((n, from)) = u.recv_from(&mut buf) {
            let s = String::from_utf8_lossy(&buf[..n]).to_string();
            let f: Vec<&str> = s.split('\t').collect();
            if f.len() >= 5 && f[0] == "CSHELF-HOST" {
                let addr = format!("{}:{}", from.ip(), f[4]);
                if !out.iter().any(|o| o.3 == addr) { out.push((f[1].into(), f[2].into(), f[3].into(), addr)); }
            }
        }
    }
    out
}

/// Joins a game another console hosts: the player with --join; the game comes over the link.
#[cfg(not(windows))]
fn launch_join(player: &Path, addr: &str, own: Option<(&str, &Path, &Path)>) -> Res<()> {
    if EMU_RUNNING.load(Ordering::SeqCst) { return Err("A game is already running.".into()); }
    let mut cmd = std::process::Command::new(player);
    cmd.arg("--join").arg(addr);
    if let Some((sys, rom, save)) = own { cmd.arg("--link").arg("--system").arg(sys).arg("--rom").arg(rom).arg("--save").arg(save); }
    let run = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/run/user/1000"));
    if std::env::var_os("WAYLAND_DISPLAY").is_none() {
        if let Some(sock) = fs::read_dir(&run).ok().and_then(|d| d.flatten().map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| n.starts_with("wayland-") && !n.ends_with(".lock")).min()) {
            cmd.env("WAYLAND_DISPLAY", sock).env("SDL_VIDEODRIVER", "wayland");
        }
    }
    cmd.env("XDG_RUNTIME_DIR", &run);
    let child = cmd.spawn().map_err(|e| format!("Could not start the player: {}", e))?;
    let pid = child.id();
    *EMU_CHILD.lock().unwrap() = Some(child);
    EMU_RUNNING.store(true, Ordering::SeqCst);
    EMU_STOP.store(false, Ordering::SeqCst);
    std::thread::spawn(move || {
        let mut asked = false;
        loop {
            std::thread::sleep(Duration::from_millis(200));
            let mut c = EMU_CHILD.lock().unwrap();
            let done = match c.as_mut() { Some(ch) => !matches!(ch.try_wait(), Ok(None)), None => true };
            if done { *c = None; EMU_RUNNING.store(false, Ordering::SeqCst); return; }
            if EMU_STOP.load(Ordering::SeqCst) && !asked { let _ = std::process::Command::new("kill").arg("-TERM").arg(pid.to_string()).status(); asked = true; }
        }
    });
    Ok(())
}
/// The simulator on Windows: the player joins in a window.
#[cfg(windows)]
fn launch_join(player: &Path, addr: &str, own: Option<(&str, &Path, &Path)>) -> Res<()> {
    if EMU_RUNNING.load(Ordering::SeqCst) { return Err("A game is already running.".into()); }
    let mut cmd = std::process::Command::new(player);
    cmd.arg("--join").arg(addr).arg("--window");
    if let Some((sys, rom, save)) = own { cmd.arg("--link").arg("--system").arg(sys).arg("--rom").arg(rom).arg("--save").arg(save); }
    if let Some(d) = player.parent() { cmd.current_dir(d); }
    let child = cmd.spawn().map_err(|e| format!("Could not start the player: {}", e))?;
    *EMU_CHILD.lock().unwrap() = Some(child);
    EMU_RUNNING.store(true, Ordering::SeqCst);
    EMU_STOP.store(false, Ordering::SeqCst);
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_millis(200));
        let mut c = EMU_CHILD.lock().unwrap();
        let done = match c.as_mut() { Some(ch) => !matches!(ch.try_wait(), Ok(None)), None => true };
        if done { *c = None; EMU_RUNNING.store(false, Ordering::SeqCst); return; }
        if EMU_STOP.load(Ordering::SeqCst) { if let Some(ch) = c.as_mut() { let _ = ch.kill(); } }
    });
    Ok(())
}

// ---- media: music, videos, pictures and books in folders of those names on the games cards
const MEDIA_KINDS: &[(&str, &[&str], &[&str])] = &[
    ("music", &["music", "musique", "muziek", "musik", "música", "audio"], &["mp3", "ogg", "flac", "wav", "m4a", "aac", "opus", "wma"]),
    ("playlists", &["music", "musique", "muziek", "musik", "música", "audio"], &["m3u", "m3u8"]),
    ("video", &["videos", "video", "movies", "films", "vidéos"], &["mp4", "mkv", "avi", "mov", "webm", "m4v", "mpg", "mpeg", "wmv", "ts"]),
    ("pictures", &["pictures", "photos", "images", "afbeeldingen", "bilder", "fotos"], &["png", "jpg", "jpeg", "gif", "bmp", "webp"]),
    ("books", &["books", "ebooks", "docs", "documents", "livres", "boeken", "bücher", "libros"], &["txt", "pdf", "epub", "cbz"]),
];
fn media_roots() -> Vec<PathBuf> { let mut v = usb_drives(); if let Some(r) = console_roms() { v.push(r); } v }
/// Where the ports go: the games card's `ports` folder while a card is in (PortMaster is made for FAT
/// cards, the setups of big games want gigabytes, and the console's own partition is small), reached
/// through ~/roms/ports as a link so the scripts find /roms/ports/PortMaster; the console's own folder
/// when there is no card, or when it already holds ports of its own.
fn ports_dir() -> Res<PathBuf> {
    let own = console_roms().ok_or("no games folder")?.join("ports");
    if let Some(card) = usb_drives().into_iter().next() {
        let on_card = card.join("ports");
        fs::create_dir_all(&on_card).map_err(|e| e.to_string())?;
        let is_link = fs::symlink_metadata(&own).map(|m| m.file_type().is_symlink()).unwrap_or(false);
        let empty = !is_link && own.is_dir() && fs::read_dir(&own).map(|mut d| d.next().is_none()).unwrap_or(false);
        if is_link || empty || !own.exists() {
            if is_link { let _ = fs::remove_file(&own); } else if empty { let _ = fs::remove_dir(&own); }
            #[cfg(unix)] std::os::unix::fs::symlink(&on_card, &own).map_err(|e| e.to_string())?;
            return Ok(on_card);
        }
    }
    fs::create_dir_all(&own).map_err(|e| e.to_string())?;
    Ok(own)
}
fn media_walk(dir: &Path, exts: &[&str], out: &mut Vec<Value>, depth: u32) {
    if depth > 3 || out.len() > 2000 { return; }
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() { media_walk(&p, exts, out, depth + 1); continue; }
        let Some(x) = p.extension().and_then(|x| x.to_str()) else { continue };
        if !exts.iter().any(|e| e.eq_ignore_ascii_case(x)) { continue; }
        let size = e.metadata().map(|m| m.len()).unwrap_or(0);
        out.push(json!({ "name": p.file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(), "path": p.to_string_lossy(),
                         "dir": p.parent().and_then(|d| d.file_name()).map(|n| n.to_string_lossy().to_string()).unwrap_or_default(), "size": size }));
    }
}
fn media_list(kind: &str) -> Vec<Value> {
    let Some((_, folders, exts)) = MEDIA_KINDS.iter().find(|k| k.0 == kind) else { return vec![] };
    let mut out = vec![];
    for root in media_roots() {
        let Ok(rd) = fs::read_dir(&root) else { continue };
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if e.path().is_dir() && folders.iter().any(|f| f.eq_ignore_ascii_case(&n)) { media_walk(&e.path(), exts, &mut out, 0); }
        }
    }
    out.sort_by(|a, b| a["name"].as_str().unwrap_or("").to_lowercase().cmp(&b["name"].as_str().unwrap_or("").to_lowercase()));
    out
}
/// Only files inside the games cards' media folders are served or played.
fn media_allowed(p: &Path) -> bool {
    let Ok(real) = p.canonicalize() else { return false };
    media_roots().iter().any(|r| r.canonicalize().map(|r| real.starts_with(r)).unwrap_or(false)) && p.is_file()
}
/// Anything on the games cards (files and folders) is the file manager's; nothing outside.
fn files_allowed(p: &Path) -> bool {
    let Ok(real) = p.canonicalize() else { return false };
    media_roots().iter().any(|r| r.canonicalize().map(|r| real.starts_with(r)).unwrap_or(false))
}
fn hex_enc(s: &str) -> String { s.bytes().map(|b| format!("{b:02x}")).collect() }
fn hex_dec(h: &str) -> Option<String> {
    if h.len() % 2 != 0 || !h.is_ascii() { return None; }
    let bytes: Option<Vec<u8>> = (0..h.len()).step_by(2).map(|i| u8::from_str_radix(&h[i..i + 2], 16).ok()).collect();
    String::from_utf8(bytes?).ok()
}
static MUSIC_LAST: Mutex<String> = Mutex::new(String::new());
/// The songs that played, newest first (data/music-history.json), written when the status shows a new one.
fn music_note_played(data_dir: &Path, path: &str) {
    if path.is_empty() { return; }
    let mut last = MUSIC_LAST.lock().unwrap();
    if *last == path { return; }
    *last = path.to_string();
    let file = data_dir.join("music-history.json");
    let mut list: Vec<String> = fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    list.retain(|p| p != path);
    list.insert(0, path.to_string());
    list.truncate(200);
    write_json(&file, &json!(list));
}
fn music_history(data_dir: &Path) -> Vec<String> { fs::read(data_dir.join("music-history.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default() }

/// The .m3u playlists in the music folders: (name, file). New ones go next to the first, else in the first music folder.
fn playlist_file(name: &str, create: bool) -> Res<PathBuf> {
    let name = name.trim().replace(['/', '\\', ':'], "-");
    if name.is_empty() { return Err("A playlist needs a name.".into()); }
    let lists = media_list("playlists");
    if let Some(pl) = lists.iter().find(|p| s(p, "name").eq_ignore_ascii_case(&name)) { return Ok(PathBuf::from(s(pl, "path"))); }
    if !create { return Err("No such playlist.".into()); }
    let dir = match lists.first().and_then(|p| Path::new(&s(p, "path")).parent().map(Path::to_path_buf)) {
        Some(d) => d,
        None => {
            let roots = media_roots();
            let root = roots.first().ok_or("No games card for the music.")?;
            let d = fs::read_dir(root).ok().into_iter().flatten().flatten().map(|e| e.path()).find(|p| p.is_dir() && MEDIA_KINDS[0].1.iter().any(|f| p.file_name().map(|n| n.to_string_lossy().eq_ignore_ascii_case(f)).unwrap_or(false)))
                .unwrap_or_else(|| root.join("music"));
            let _ = fs::create_dir_all(&d);
            d
        }
    };
    let file = dir.join(format!("{name}.m3u"));
    if !file.exists() { fs::write(&file, "#EXTM3U
").map_err(|e| e.to_string())?; }
    Ok(file)
}
/// The lines of a playlist, whatever its encoding (lossy) and with Windows slashes made ours.
fn playlist_lines(file: &Path) -> Vec<String> { String::from_utf8_lossy(&fs::read(file).unwrap_or_default()).lines().map(|l| { let l = l.trim(); if l.starts_with('#') { l.to_string() } else { l.replace('\\', "/") } }).filter(|l| !l.is_empty()).collect() }
/// A song's line in a playlist: relative to the playlist's folder when it is inside it.
fn playlist_entry(file: &Path, song: &Path) -> String {
    let base = file.parent().unwrap_or(Path::new(""));
    match song.strip_prefix(base) { Ok(rel) => rel.to_string_lossy().replace('\\', "/"), Err(_) => song.to_string_lossy().to_string() }
}
fn playlist_has(file: &Path, song: &Path) -> bool {
    let base = file.parent().map(Path::to_path_buf).unwrap_or_default();
    let want = song.canonicalize().ok();
    playlist_lines(file).iter().filter(|l| !l.starts_with('#')).any(|l| { let q = Path::new(l); let q = if q.is_absolute() { q.to_path_buf() } else { base.join(l) }; q.canonicalize().ok() == want })
}

/// A song's name in the cache: a hash of its path.
fn music_key(song: &Path) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in song.to_string_lossy().bytes() { h ^= b as u64; h = h.wrapping_mul(0x100000001b3); }
    format!("{h:016x}")
}
/// The picture inside a song, from the cache in data/music-art or extracted now (an empty file marks a song without one).
fn music_art(data_dir: &Path, song: &Path) -> Option<(Vec<u8>, &'static str)> {
    let dir = data_dir.join("music-art");
    let _ = fs::create_dir_all(&dir);
    let key = music_key(song);
    // an empty picture file is a write that failed (the disk was full once), not "no picture": that is <key>.none
    for (ext, kind) in [("jpg", "image/jpeg"), ("png", "image/png"), ("webp", "image/webp")] {
        if let Ok(b) = fs::read(dir.join(format!("{key}.{ext}"))) { if !b.is_empty() { return Some((b, kind)); } }
    }
    if dir.join(format!("{key}.none")).exists() { return None; }
    match std::panic::catch_unwind(|| tags::embedded_art(song)).unwrap_or(None) {
        Some((bytes, kind)) => {
            let ext = match kind { "image/png" => "png", "image/webp" => "webp", _ => "jpg" };
            let tmp = dir.join(format!("{key}.tmp"));
            if fs::write(&tmp, &bytes).is_ok() && fs::rename(&tmp, dir.join(format!("{key}.{ext}"))).is_ok() {} else { let _ = fs::remove_file(&tmp); }
            Some((bytes, kind))
        }
        None => {
            for ext in ["jpg", "png", "webp"] { let _ = fs::remove_file(dir.join(format!("{key}.{ext}"))); }   // an old empty marker
            let _ = fs::write(dir.join(format!("{key}.none")), b"");
            None
        }
    }
}

// ---------------------------------------------------------------- the music player
/// The PC and the simulator have no mpv in the background: a pretend player, so the shelf's music
/// screen can be looked at (the record turns, the bar moves) and tested without the console.
struct FakeMusic { paths: Vec<String>, idx: usize, since: std::time::Instant, paused: bool, pos: f64 }
static FAKE_MUSIC: Mutex<Option<FakeMusic>> = Mutex::new(None);
fn music_fake() -> bool { cfg!(windows) || sim().is_some() }
fn fake_music_status() -> Value {
    let mut m = FAKE_MUSIC.lock().unwrap();
    let Some(f) = m.as_mut() else { return json!({"running": false}) };
    let mut pos = f.pos + if f.paused { 0.0 } else { f.since.elapsed().as_secs_f64() };
    if pos >= 214.0 { f.idx = (f.idx + 1) % f.paths.len().max(1); f.pos = 0.0; f.since = std::time::Instant::now(); pos = 0.0; }
    let path = f.paths.get(f.idx).cloned().unwrap_or_default();
    json!({ "running": true, "pause": f.paused, "pos": pos, "duration": 214.0, "index": f.idx, "path": path, "title": Path::new(&path).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default() })
}

// mpv without a window, driven over its JSON IPC socket: the shelf draws the player itself and asks for
// the status a couple of times a second. The music goes on while the shelf is browsed; a game stops it.
static MUSIC: Mutex<Option<std::process::Child>> = Mutex::new(None);
fn music_sock() -> PathBuf { std::env::temp_dir().join("cartridge-music.sock") }

#[cfg(unix)]
fn music_ipc(cmd: Value) -> Res<Value> {
    use std::io::{BufRead, BufReader, Write};
    let mut s = std::os::unix::net::UnixStream::connect(music_sock()).map_err(|_| "The music player is not running.".to_string())?;
    let _ = s.set_read_timeout(Some(Duration::from_millis(800)));
    let msg = json!({ "command": cmd, "request_id": 7 });
    s.write_all(format!("{msg}\n").as_bytes()).map_err(|e| e.to_string())?;
    let mut r = BufReader::new(s);
    for _ in 0..50 {
        let mut line = String::new();
        if r.read_line(&mut line).map_err(|e| e.to_string())? == 0 { break; }
        let v: Value = serde_json::from_str(line.trim()).unwrap_or(json!({}));
        if v["request_id"] == json!(7) {
            if v["error"].as_str().unwrap_or("success") != "success" { return Err(format!("mpv: {}", v["error"])); }
            return Ok(v["data"].clone());
        }
    }
    Err("No answer from the music player.".into())
}
#[cfg(not(unix))]
fn music_ipc(_cmd: Value) -> Res<Value> { Err("Music plays on the console.".into()) }

fn music_running() -> bool {
    let mut m = MUSIC.lock().unwrap();
    if let Some(c) = m.as_mut() { if let Ok(Some(_)) = c.try_wait() { *m = None; } }
    m.is_some()
}
#[cfg(unix)]
fn music_start() -> Res<()> {
    if music_running() { return Ok(()); }
    let mpv = ["/usr/bin/mpv", "/usr/local/bin/mpv"].iter().map(Path::new).find(|p| p.exists()).ok_or("mpv is not on this console.")?;
    let sock = music_sock();
    let _ = fs::remove_file(&sock);
    let mut cmd = std::process::Command::new(mpv);
    cmd.args(["--no-video", "--force-window=no", "--really-quiet", "--idle=yes", "--input-default-bindings=no", "--input-vo-keyboard=no", "--loop-playlist=inf", "--audio-display=no"])
        .arg(format!("--input-ipc-server={}", sock.display()));
    let run = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/run/user/1000"));
    cmd.env("XDG_RUNTIME_DIR", &run);
    cmd.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    let child = cmd.spawn().map_err(|e| format!("Could not start mpv: {e}"))?;
    *MUSIC.lock().unwrap() = Some(child);
    for _ in 0..60 { if sock.exists() { break; } std::thread::sleep(Duration::from_millis(50)); }
    Ok(())
}
#[cfg(not(unix))]
fn music_start() -> Res<()> { Err("Music plays on the console.".into()) }

fn music_stop() {
    let _ = music_ipc(json!(["quit"]));
    let mut m = MUSIC.lock().unwrap();
    if let Some(mut c) = m.take() {
        for _ in 0..20 { if let Ok(Some(_)) = c.try_wait() { break; } std::thread::sleep(Duration::from_millis(50)); }
        let _ = c.kill(); let _ = c.wait();
    }
    let _ = fs::remove_file(music_sock());
}

/// Plays music or a video with mpv, on top of the shelf like a game; the pad drives it
/// (/opt/cartridge-shelf/mpv-input.conf). Music plays the whole folder from the chosen track.
#[cfg(not(windows))]
fn launch_media(kind: &str, path: &Path) -> Res<()> {
    if music_running() { music_stop(); }   // one sound at a time
    if EMU_RUNNING.load(Ordering::SeqCst) { return Err("A game is already running.".into()); }
    let mpv = ["/usr/bin/mpv", "/usr/local/bin/mpv"].iter().map(Path::new).find(|p| p.exists()).ok_or("mpv is not on this console (it comes with the next system update).")?;
    let mut cmd = std::process::Command::new(mpv);
    cmd.args(["--fs", "--really-quiet", "--input-gamepad=yes", "--input-default-bindings=no", "--osd-level=1", "--hwdec=no", "--keep-open=no"]);
    if Path::new("/opt/cartridge-shelf/mpv-input.conf").exists() { cmd.arg("--input-conf=/opt/cartridge-shelf/mpv-input.conf"); }
    if kind == "music" {
        cmd.args(["--force-window=yes", "--osd-playing-msg=${media-title}", "--osd-duration=4000", "--loop-playlist=inf"]);
        let exts = MEDIA_KINDS[0].2;
        let mut files: Vec<PathBuf> = path.parent().and_then(|d| fs::read_dir(d).ok()).into_iter().flatten().flatten().map(|e| e.path())
            .filter(|p| p.extension().and_then(|x| x.to_str()).map(|x| exts.iter().any(|e| e.eq_ignore_ascii_case(x))).unwrap_or(false)).collect();
        files.sort();
        let start = files.iter().position(|p| p == path).unwrap_or(0);
        if files.is_empty() { files.push(path.to_path_buf()); }
        cmd.arg(format!("--playlist-start={start}"));
        for f in &files { cmd.arg(f); }
    } else {
        cmd.arg("--save-position-on-quit").arg(path);
    }
    // the screen is the cage compositor of the shelf's session: find its Wayland socket
    let run = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/run/user/1000"));
    if std::env::var_os("WAYLAND_DISPLAY").is_none() {
        if let Some(sock) = fs::read_dir(&run).ok().and_then(|d| d.flatten().map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| n.starts_with("wayland-") && !n.ends_with(".lock")).min()) {
            cmd.env("WAYLAND_DISPLAY", sock);
        }
    }
    cmd.env("XDG_RUNTIME_DIR", &run);
    let child = cmd.spawn().map_err(|e| format!("Could not start mpv: {e}"))?;
    *EMU_CHILD.lock().unwrap() = Some(child);
    EMU_RUNNING.store(true, Ordering::SeqCst);
    EMU_STOP.store(false, Ordering::SeqCst);
    std::thread::spawn(move || loop {
        std::thread::sleep(std::time::Duration::from_millis(300));
        let mut c = EMU_CHILD.lock().unwrap();
        let done = match c.as_mut() { Some(ch) => !matches!(ch.try_wait(), Ok(None)), None => true };
        if done { *c = None; EMU_RUNNING.store(false, Ordering::SeqCst); return; }
        if EMU_STOP.load(Ordering::SeqCst) { if let Some(ch) = c.as_mut() { let _ = ch.kill(); } }
    });
    Ok(())
}
#[cfg(windows)]
fn launch_media(_kind: &str, path: &Path) -> Res<()> {
    // the PC simulator: the file opens in whatever plays it here
    std::process::Command::new("cmd").args(["/C", "start", ""]).arg(path).spawn().map_err(|e| e.to_string())?;
    Ok(())
}

/// Starts the native player (Linux handhelds). It shows itself on top of the shelf in the same
/// compositor; "external-status" reports when it has quit, "external-stop" asks it to save and quit.
#[cfg(not(windows))]
fn launch_native(player: &Path, sys: &str, rom: &Path, save: &Path, states: &Path, resume: bool, host: bool, link: bool) -> Res<()> {
    if EMU_RUNNING.load(Ordering::SeqCst) {
        return Err("A game is already running.".into());
    }
    let mut cmd = std::process::Command::new(player);
    cmd.arg("--system").arg(sys).arg("--rom").arg(rom).arg("--save").arg(save).arg("--states").arg(states);
    // the bios folder for the cores that need one; the libretro core is the fallback when our own
    // core refuses a game (a coprocessor cartridge, a disc format it does not read)
    cmd.arg("--bios").arg(bios_dir());
    match libretro_core(sys) {
        Some(core) => { cmd.arg("--core").arg(core); }
        None if !NATIVE.contains(&sys) => return Err(format!("No emulator core for {sys} on this console.").into()),
        None => {}
    }
    if resume { cmd.arg("--resume"); }
    if host { cmd.arg("--host"); }
    if link { cmd.arg("--link"); }
    if let Some(ra) = states.parent().and_then(|d| d.parent()).map(|d| d.join("ra.json")) { if ra.exists() { cmd.arg("--ra").arg(ra); } }
    // the screen is the cage compositor of the shelf's session: find its Wayland socket
    let run = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/run/user/1000"));
    if std::env::var_os("WAYLAND_DISPLAY").is_none() {
        if let Some(sock) = fs::read_dir(&run).ok().and_then(|d| {
            d.flatten().map(|e| e.file_name().to_string_lossy().to_string())
                .filter(|n| n.starts_with("wayland-") && !n.ends_with(".lock")).min()
        }) {
            cmd.env("WAYLAND_DISPLAY", sock).env("SDL_VIDEODRIVER", "wayland");
        }
    }
    cmd.env("XDG_RUNTIME_DIR", &run);
    let child = cmd.spawn().map_err(|e| format!("Could not start the game player: {}", e))?;
    let pid = child.id();
    *EMU_CHILD.lock().unwrap() = Some(child);
    EMU_RUNNING.store(true, Ordering::SeqCst);
    EMU_STOP.store(false, Ordering::SeqCst);
    std::thread::spawn(move || {
        let mut asked = false;
        loop {
            std::thread::sleep(Duration::from_millis(200));
            let mut c = EMU_CHILD.lock().unwrap();
            let done = match c.as_mut() { Some(ch) => !matches!(ch.try_wait(), Ok(None)), None => true };
            if done {
                *c = None;
                EMU_RUNNING.store(false, Ordering::SeqCst);
                return;
            }
            if EMU_STOP.load(Ordering::SeqCst) && !asked {
                // SIGTERM: the player saves and quits
                let _ = std::process::Command::new("kill").arg("-TERM").arg(pid.to_string()).status();
                asked = true;
            }
        }
    });
    Ok(())
}
/// The simulator on Windows: the same player in a 640x480 window (keyboard: arrows, X/Z, S/A, Q/W, Enter, right Shift, Esc).
#[cfg(windows)]
fn launch_native(player: &Path, sys: &str, rom: &Path, save: &Path, states: &Path, resume: bool, host: bool, link: bool) -> Res<()> {
    if EMU_RUNNING.load(Ordering::SeqCst) { return Err("A game is already running.".into()); }
    let mut cmd = std::process::Command::new(player);
    cmd.arg("--system").arg(sys).arg("--rom").arg(rom).arg("--save").arg(save).arg("--states").arg(states).arg("--window");
    cmd.arg("--bios").arg(bios_dir());
    match libretro_core(sys) {
        Some(core) => { cmd.arg("--core").arg(core); }
        None if !NATIVE.contains(&sys) => return Err(format!("No emulator core for {sys} in rg40xxv/cores-bin.").into()),
        None => {}
    }
    if resume { cmd.arg("--resume"); }
    if host { cmd.arg("--host"); }
    if link { cmd.arg("--link"); }
    if let Some(ra) = states.parent().and_then(|d| d.parent()).map(|d| d.join("ra.json")) { if ra.exists() { cmd.arg("--ra").arg(ra); } }
    if let Some(d) = player.parent() { cmd.current_dir(d); }   // SDL2.dll next to it
    let child = cmd.spawn().map_err(|e| format!("Could not start the game player: {}", e))?;
    *EMU_CHILD.lock().unwrap() = Some(child);
    EMU_RUNNING.store(true, Ordering::SeqCst);
    EMU_STOP.store(false, Ordering::SeqCst);
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_millis(200));
        let mut c = EMU_CHILD.lock().unwrap();
        let done = match c.as_mut() { Some(ch) => !matches!(ch.try_wait(), Ok(None)), None => true };
        if done { *c = None; EMU_RUNNING.store(false, Ordering::SeqCst); return; }
        if EMU_STOP.load(Ordering::SeqCst) { if let Some(ch) = c.as_mut() { let _ = ch.kill(); } }
    });
    Ok(())
}

/// Runs a port's launch script on the shelf's screen, watched like the native player.
#[cfg(not(windows))]
fn launch_port(script: &Path) -> Res<()> {
    if EMU_RUNNING.load(Ordering::SeqCst) { return Err("A game is already running.".into()); }
    // PortMaster's scripts are bash (source, [[ ]], <<<): /bin/sh is dash on Debian and stops at the first one
    let mut cmd = std::process::Command::new("/bin/bash");
    cmd.arg(script);
    if let Some(d) = script.parent() { cmd.current_dir(d); }
    let run = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/run/user/1000"));
    if std::env::var_os("WAYLAND_DISPLAY").is_none() {
        if let Some(sock) = fs::read_dir(&run).ok().and_then(|d| d.flatten().map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| n.starts_with("wayland-") && !n.ends_with(".lock")).min()) {
            cmd.env("WAYLAND_DISPLAY", sock).env("SDL_VIDEODRIVER", "wayland");
        }
    }
    cmd.env("XDG_RUNTIME_DIR", &run);
    let child = cmd.spawn().map_err(|e| format!("Could not start the port: {}", e))?;
    let pid = child.id();
    *EMU_CHILD.lock().unwrap() = Some(child);
    EMU_RUNNING.store(true, Ordering::SeqCst);
    EMU_STOP.store(false, Ordering::SeqCst);
    std::thread::spawn(move || {
        let mut asked = false;
        loop {
            std::thread::sleep(Duration::from_millis(200));
            let mut c = EMU_CHILD.lock().unwrap();
            let done = match c.as_mut() { Some(ch) => !matches!(ch.try_wait(), Ok(None)), None => true };
            if done { *c = None; EMU_RUNNING.store(false, Ordering::SeqCst); return; }
            if EMU_STOP.load(Ordering::SeqCst) && !asked { let _ = std::process::Command::new("kill").arg("-TERM").arg(pid.to_string()).status(); asked = true; }
        }
    });
    Ok(())
}
#[cfg(windows)]
fn launch_port(_script: &Path) -> Res<()> { Err("Ports run on the console.".into()) }

#[cfg(not(windows))]
fn launch_external(_emu: &Path, _rom: &Path) -> Res<()> {
    Err("This console only plays games that have a built-in emulator.".into())
}
#[cfg(windows)]
fn launch_external(emu: &Path, rom: &Path) -> Res<()> {
    if EMU_RUNNING.load(Ordering::SeqCst) {
        return Err("A game is already running.".into());
    }
    let exe = emu.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    let mut cmd = std::process::Command::new(emu);
    if let Some(dir) = emu.parent() {
        cmd.current_dir(dir);
    }
    if exe.contains("cemu") {
        cmd.args(["-f", "-g"]).arg(rom);         // fullscreen
    } else if exe.contains("dolphin") {
        cmd.args(["-b", "-e"]).arg(rom);           // close Dolphin when the game stops
    } else {
        cmd.arg("-f").arg(rom);                  // Azahar / Citra: fullscreen + the game file
    }
    let child = cmd.spawn().map_err(|e| format!("Could not start {}: {}", emu.display(), e))?;
    let pid = child.id();
    *EMU_CHILD.lock().unwrap() = Some(child);
    EMU_RUNNING.store(true, Ordering::SeqCst);
    EMU_STOP.store(false, Ordering::SeqCst);
    EMU_HWND.store(0, Ordering::SeqCst);
    std::thread::spawn(move || watch_emulator(pid));
    Ok(())
}

// keeps the emulator inside the launcher, and stops it on F10 or SELECT+START (held 1 s)
#[cfg(windows)]
fn watch_emulator(pid: u32) {
    let started = std::time::Instant::now();
    let mut combo_since: Option<std::time::Instant> = None;
    let mut close_sent: Option<std::time::Instant> = None;
    loop {
        std::thread::sleep(Duration::from_millis(100));
        // finished?
        let done = {
            let mut g = EMU_CHILD.lock().unwrap();
            match g.as_mut() {
                Some(c) => !matches!(c.try_wait(), Ok(None)),
                None => true,
            }
        };
        if done {
            break;
        }
        let parent = OUR_HWND.load(Ordering::SeqCst);
        // the emulator runs fullscreen in its own window so it gets focus (otherwise it ignores
        // the controller); bring its biggest window to the front as it appears
        let _ = parent;
        if started.elapsed() < Duration::from_secs(30) {
            let wins = win::windows_of(pid);
            if let Some(&(best, _)) = wins.iter().max_by_key(|(_, a)| *a) {
                if best != EMU_HWND.load(Ordering::SeqCst) {
                    win::front(best);
                    EMU_HWND.store(best, Ordering::SeqCst);
                }
            }
        }
        // ways out: F10, or SELECT+START held for a second
        let pad = win::pad_exit_combo();
        if pad { combo_since.get_or_insert_with(std::time::Instant::now); } else { combo_since = None; }
        let want_exit = EMU_STOP.load(Ordering::SeqCst) || win::key_down(0x79 /* F10 */) || combo_since.map(|t| t.elapsed() > Duration::from_millis(1000)).unwrap_or(false);
        if want_exit && close_sent.is_none() {
            for (w, _) in win::windows_of(pid) { win::close(w); }
            close_sent = Some(std::time::Instant::now());
        }
        // emulators that ask "are you sure?" or hang get stopped after 4 s
        if close_sent.map(|t| t.elapsed() > Duration::from_secs(4)).unwrap_or(false) {
            if let Some(c) = EMU_CHILD.lock().unwrap().as_mut() { let _ = c.kill(); }
        }
    }
    *EMU_CHILD.lock().unwrap() = None;
    EMU_HWND.store(0, Ordering::SeqCst);
    EMU_RUNNING.store(false, Ordering::SeqCst);
}

// GameCube and Wii discs share extensions (.iso .rvz .ciso); the disc header tells them apart
fn disc_system(p: &Path) -> Option<&'static str> {
    use std::io::Read as _;
    let mut f = fs::File::open(p).ok()?;
    let mut h = [0u8; 0x20];
    f.read_exact(&mut h).ok()?;
    if &h[0..4] == b"RVZ\x01" || &h[0..4] == b"WIA\x01" {
        return None; // compressed Dolphin images: decided by folder name below
    }
    let be = |o: usize| u32::from_be_bytes([h[o], h[o + 1], h[o + 2], h[o + 3]]);
    if be(0x1C) == 0xC2339F3D { return Some("gc"); }
    if be(0x18) == 0x5D1C9EA3 { return Some("wii"); }
    None
}

fn rom_system(p: &Path) -> Option<&'static str> {
    let ext = p.extension()?.to_string_lossy().to_lowercase();
    // PortMaster's own runtime folder holds scripts and zips that are not games
    if p.ancestors().skip(1).any(|d| d.file_name().map(|n| n.to_string_lossy().eq_ignore_ascii_case("PortMaster")).unwrap_or(false)) { return None; }
    // a port: only scripts inside a folder called "ports" (or a port's own folder in it); everything else
    // in there belongs to the ports (their notes and licences are .md files: not Mega Drive games)
    let in_ports = p.ancestors().skip(1).any(|d| d.file_name().map(|n| n.to_string_lossy().eq_ignore_ascii_case("ports")).unwrap_or(false));
    if ext == "sh" { return if in_ports { Some("ports") } else { None }; }
    if in_ports { return None; }
    // discs and zips look the same for several systems: the folder decides first
    if ["cue", "chd", "m3u", "ccd", "iso", "zip", "7z", "bin", "pbp", "cso"].contains(&ext.as_str()) {
        let mut d = p.parent();
        while let Some(dir) = d {
            let n = dir.file_name().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
            if let Some(r) = ROM_SYSTEMS.iter().find(|r| r.folders.contains(&n.as_str())) {
                return Some(r.key);
            }
            d = dir.parent();
        }
    }
    if let Some(r) = ROM_SYSTEMS.iter().find(|r| r.ext.contains(&ext.as_str())) {
        return Some(r.key);
    }
    if ["iso", "rvz", "ciso", "gcm"].contains(&ext.as_str()) {
        if let Some(s) = disc_system(p) {
            return Some(s);
        }
    }
    // a .bin next to a .cue is part of that disc, not a game of its own
    if ext == "bin" && p.parent().and_then(|d| fs::read_dir(d).ok()).map(|rd| rd.flatten().any(|e| e.path().extension().map(|x| x.eq_ignore_ascii_case("cue")).unwrap_or(false))).unwrap_or(false) {
        return None;
    }
    if ["zip", "7z", "bin", "iso", "rvz", "ciso", "chd", "cso", "pbp"].contains(&ext.as_str()) {
        let mut d = p.parent();
        while let Some(dir) = d {
            let n = dir.file_name().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
            if let Some(r) = ROM_SYSTEMS.iter().find(|r| r.folders.contains(&n.as_str())) {
                return Some(r.key);
            }
            d = dir.parent();
        }
    }
    None
}

fn clean_rom_name(base: &str) -> String {
    let re = Regex::new(r"\s*[\(\[][^\)\]]*[\)\]]").unwrap();
    let mut n = re.replace_all(base, "").trim().to_string();
    // "Legend of Zelda, The - Link's Awakening" -> "The Legend of Zelda - Link's Awakening"
    let the = Regex::new(r"^(.*?), (The|A|An)((?: - .*)?)$").unwrap();
    if let Some(c) = the.captures(&n.clone()) {
        n = format!("{} {}{}", &c[2], &c[1], &c[3]);
    }
    if n.is_empty() { base.to_string() } else { n }
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>, depth: u32) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        // a linked folder is not walked: ~/roms/ports links to the card's ports folder, scanned on its own
        if e.file_type().map(|t| t.is_symlink()).unwrap_or(false) { continue; }
        if p.is_dir() {
            if depth < 8 {
                walk(&p, out, depth + 1);
            }
        } else {
            out.push(p);
        }
    }
}

/// A port's own pictures: PortMaster ships cover.* and screenshot.* in the port's folder, which names
/// its script in port.json ("items": ["Hollow Knight.sh", "hollowknight"]).
fn port_art(script: &Path) -> (Option<PathBuf>, Option<PathBuf>) {
    let Some(dir) = script.parent() else { return (None, None) };
    let name = script.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let folder = fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).find(|p| {
        fs::read_to_string(p.join("port.json")).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .map(|v| v["items"].as_array().into_iter().flatten().any(|i| i.as_str() == Some(name.as_str()))).unwrap_or(false)
    });
    let Some(f) = folder else { return (None, None) };
    let pick = |base: &str| ["png", "jpg", "jpeg", "webp"].iter().map(|x| f.join(format!("{base}.{x}"))).find(|p| p.is_file());
    (pick("cover"), pick("screenshot"))
}

fn import_roms(st: &mut State) -> Value {
    let paths = st.paths.clone();
    let cfg = config(&st.paths);
    let mut folders: Vec<String> = cfg["romFolders"].as_array().unwrap().iter().filter_map(|v| v.as_str().map(String::from)).collect();
    let drives = usb_drives();
    let usb_root = sim().map(|r| r.join("usb-sticks")).unwrap_or_else(|| PathBuf::from(if cfg!(target_os = "android") { "/storage" } else { "/media" }));
    let own_roms = console_roms();
    if console() {
        // the console always looks in ~/roms and on every USB stick
        if let Some(r) = console_roms() {
            let _ = fs::create_dir_all(&r);
            folders.push(r.to_string_lossy().to_string());
        }
        folders.extend(drives.iter().map(|p| p.to_string_lossy().to_string()));
    }
    let sep = std::path::MAIN_SEPARATOR;
    let lib = &mut st.lib;
    let hidden: Vec<String> = lib["hiddenRoms"].as_array().unwrap().iter().filter_map(|v| v.as_str().map(|x| x.to_lowercase())).collect();
    let mut known: Vec<String> = games(lib).iter().filter(|g| s(g, "type") == "rom").map(|g| s(g, "path").to_lowercase()).collect();
    let native = if console() { native_systems() } else { vec![] };
    let mut added = 0;
    for f in &folders {
        let mut files = vec![];
        walk(Path::new(f), &mut files, 0);
        for p in files {
            let key = p.to_string_lossy().to_lowercase();
            if known.contains(&key) || hidden.contains(&key) {
                continue;
            }
            let Some(sys) = rom_system(&p) else { continue };
            if console() && !cfg!(target_os = "android") && EXTERNAL.contains(&sys) && !native.iter().any(|n| n == sys) {
                continue; // needs a PC emulator (Android launches its own emulator apps; the console plays psx/psp with its cores)
            }
            // the built-in emulator loads the whole file into memory; external ones don't care
            if !EXTERNAL.contains(&sys) && fs::metadata(&p).map(|m| m.len() > 256 * 1024 * 1024).unwrap_or(true) {
                continue;
            }
            let base = p.file_stem().unwrap().to_string_lossy().to_string();
            let mut g = new_game(&clean_rom_name(&base), "rom");
            g["system"] = json!(sys);
            g["path"] = json!(p.to_string_lossy());
            g["romName"] = json!(base);
            g["artTried"] = json!(false);
            games(lib).push(g);
            known.push(key);
            added += 1;
        }
    }
    // a port's own cover and screenshot, once (a guess from SteamGridDB is the wrong game as often as not)
    for g in games(lib).iter_mut().filter(|g| s(g, "system") == "ports" && g["portArt"].as_bool() != Some(true)) {
        let (cover, shot) = port_art(Path::new(&s(g, "path")));
        if cover.is_none() && shot.is_none() { continue; }
        if let Some(c) = cover { let _ = set_art(&paths, g, "cover", Src::File(&c)); }
        if let Some(h) = shot { let _ = set_art(&paths, g, "hero", Src::File(&h)); }
        g["portArt"] = json!(true); g["artTried"] = json!(true);
    }
    // games on a USB stick that is unplugged stay on the shelf (with their play time and art),
    // just hidden until the stick comes back
    for g in games(lib).iter_mut().filter(|g| s(g, "type") == "rom") {
        let p = PathBuf::from(s(g, "path"));
        // (the console's own ROMs folder can sit under the same root, e.g. /storage/emulated on Android)
        if console() && own_roms.as_ref().is_some_and(|r| p.starts_with(r)) {
            g["offline"] = json!(false);
        } else if console() && p.starts_with(&usb_root) {
            g["offline"] = json!(!p.exists() || !drives.iter().any(|d| p.starts_with(d)));
        }
    }
    let before = games(lib).len();
    games(lib).retain(|g| {
        if s(g, "type") != "rom" {
            return true;
        }
        let p = s(g, "path");
        if console() && Path::new(&p).starts_with(&usb_root) && !own_roms.as_ref().is_some_and(|r| Path::new(&p).starts_with(r)) {
            return true;
        }
        let lp = p.to_lowercase();
        Path::new(&p).exists() && folders.iter().any(|f| lp.starts_with(&(f.trim_end_matches(sep).to_lowercase() + &sep.to_string())))
    });
    let removed = before - games(lib).len();
    write_json(&st.paths.lib, &st.lib);
    json!({"added": added, "removed": removed})
}

fn complete_rom_art(paths: &Paths, cache: &mut HashMap<String, Vec<String>>, g: &mut Value) {
    g["artTried"] = json!(true);
    let sys = s(g, "system");
    let Some(rs) = ROM_SYSTEMS.iter().find(|r| r.key == sys) else { return };
    let file: String = s(g, "romName").chars().map(|c| if "&*/:`<>?\\|\"".contains(c) { '_' } else { c }).collect();
    let base = format!("https://thumbnails.libretro.com/{}", pct(rs.thumbs));
    if s(g, "cover").is_empty() {
        let _ = set_art(paths, g, "cover", Src::Url(&format!("{}/Named_Boxarts/{}.png", base, pct(&file))));
    }
    if s(g, "hero").is_empty() {
        let _ = set_art(paths, g, "hero", Src::Url(&format!("{}/Named_Titles/{}.png", base, pct(&file))));
    }
    if s(g, "cover").is_empty() && sgdb_key(paths).is_some() {
        let _ = set_sgdb_art(paths, cache, g, "grids", "cover", 0);
    }
}

// ====================================================================== OS helpers
#[cfg(not(windows))]
fn shell_open(target: &str, _dir: Option<&Path>) -> Res<()> {
    Err(format!("{target} can't be started on the console"))
}
#[cfg(windows)]
fn shell_open(target: &str, dir: Option<&Path>) -> Res<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
    let w = |x: &str| std::ffi::OsStr::new(x).encode_wide().chain(Some(0)).collect::<Vec<u16>>();
    let op = w("open");
    let file = w(target);
    let d = dir.map(|p| w(&p.to_string_lossy()));
    let r = unsafe {
        ShellExecuteW(std::ptr::null_mut(), op.as_ptr(), file.as_ptr(), std::ptr::null(), d.as_ref().map(|x| x.as_ptr()).unwrap_or(std::ptr::null()), SW_SHOWNORMAL)
    };
    if (r as isize) <= 32 { Err(format!("Windows could not start {}", target)) } else { Ok(()) }
}

fn nice_name(p: &Path) -> String {
    let base = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let re = Regex::new(r"[_\.]+").unwrap();
    re.replace_all(&base, " ").split_whitespace().collect::<Vec<_>>().join(" ")
}

// ====================================================================== API
/// Folders the native shelf looks in for `<system>.glb`: the app's, next to the games, and every card.
fn model_dirs(st: &State) -> Vec<String> {
    let mut d = vec![st.paths.models.clone()];
    if let Some(r) = console_roms() { d.push(r.join("models")); }
    for u in usb_drives() { d.push(u.join("models")); }
    d.iter().map(|p| p.to_string_lossy().to_string()).collect()
}

/// The .glb files (and models.json) across those folders, by name.
fn model_files(st: &State) -> Vec<String> {
    let mut names: Vec<String> = vec![];
    for d in model_dirs(st) {
        for e in fs::read_dir(&d).into_iter().flatten().flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            let l = n.to_lowercase();
            if (l.ends_with(".glb") || l == "models.json") && !names.contains(&n) { names.push(n); }
        }
    }
    names
}

fn state_json(st: &State) -> Value {
    json!({
        "library": library_view(st),
        "sgdb": sgdb_key(&st.paths).is_some(),
        "githubToken": ota::token(&st.paths.data).is_some(),
        "artMissing": games_missing_art(&st.lib),
        "firstRun": st.first_run,
        "romFolders": config(&st.paths)["romFolders"],
        "emulators": config(&st.paths)["emulators"],
        "console": console(),
        "nativePlayer": if native_player().is_some() { json!(native_systems()) } else { json!([]) },
        "sim": sim().is_some(),
        "android": cfg!(target_os = "android"),
        "simSticks": sim_sticks().iter().map(|p| { let n = p.file_name().unwrap().to_string_lossy().to_string(); json!({"name": n, "plugged": sim_plugged(&config(&st.paths)).contains(&n)}) }).collect::<Vec<_>>(),
        "usbDrives": usb_drives().iter().map(|p| p.to_string_lossy().to_string()).collect::<Vec<_>>(),
        "backupFolder": config(&st.paths)["backupFolder"],
        "pocketFolder": config(&st.paths)["pocketFolder"],
        // folders the native shelf looks in for <system>.glb: the app's, next to the games, and every card
        "modelsDirs": model_dirs(st),
        "models": model_files(st),
    })
}

fn with_state(st: &State, extra: Value) -> Value {
    let mut v = state_json(st);
    if let (Some(o), Some(e)) = (v.as_object_mut(), extra.as_object()) {
        for (k, x) in e {
            o.insert(k.clone(), x.clone());
        }
    }
    v
}

const STORE_AREAS: [&str; 3] = ["states", "screenshots", "player"];

/// What the cores accept (cores/src/cheat.rs); a loose check so typos are caught on the shelf.
fn cheat_formats(sys: &str) -> &'static str {
    match sys {
        "gb" | "gbc" => "GameShark 01VVLLHH or Game Genie ABC-DEF(-GHI); or address:value",
        "nes" => "Game Genie, 6 or 8 letters (SXIOPO); or address:value",
        "gba" => "CodeBreaker 3AAAAAAA 00VV / 8AAAAAAA VVVV; or address:value",
        "sms" | "gg" => "address:value (C000-DFFF is the RAM)",
        "pce" => "address:value (2000-3FFF is the RAM)",
        "ngp" => "address:value (4000-7FFF is the RAM)",
        "ws" => "address:value (0000-FFFF is the RAM)",
        "vb" => "address:value (05000000-0500FFFF is the RAM)",
        "a26" => "address:value (80-FF is the RAM)",
        "a78" => "address:value (1800-27FF is the RAM)",
        "lynx" => "address:value (0000-FFFF is the RAM)",
        "md" => "address:value (FF0000-FFFFFF is the RAM)",
        "snes" => "address:value (7E0000-7FFFFF is the RAM)",
        "psx" => "address:value (80000000-801FFFFF is the RAM)",
        "nds" | "ports" => "address:value",
        _ => "the console's own codes (Game Genie, Action Replay, GameShark…), as the emulator core decodes them",
    }
}
fn check_cheat_code(sys: &str, code: &str) -> Res<()> {
    let bad = |what: &str| Err(format!("{what}. Formats for this game: {}", cheat_formats(sys)));
    for part in code.split('+').map(str::trim).filter(|p| !p.is_empty()) {
        if let Some((a, v)) = part.split_once(':') {
            if a.trim().is_empty() || v.trim().is_empty() || !a.trim().chars().all(|c| c.is_ascii_hexdigit()) || !v.trim().chars().all(|c| c.is_ascii_hexdigit()) || v.trim().len() > 4 { return bad(&format!("\"{part}\" is not address:value in hex")); }
            continue;
        }
        let clean: String = part.chars().filter(|c| *c != '-' && !c.is_whitespace()).collect();
        let hex = clean.chars().all(|c| c.is_ascii_hexdigit());
        let ok = match sys {
            "gb" | "gbc" => hex && matches!(clean.len(), 8 | 6 | 9),
            "nes" => matches!(clean.len(), 6 | 8) && clean.chars().all(|c| "APZLGITYEOXUKSVN".contains(c)),
            "gba" => hex && clean.len() == 12 && matches!(clean.chars().next(), Some('3') | Some('8')),
            "sms" | "gg" | "pce" | "ngp" | "ws" | "vb" | "a26" | "a78" | "lynx" | "md" | "snes" | "psx" | "nds" | "ports" => false,
            _ => clean.len() >= 4 && clean.chars().all(|c| c.is_ascii_alphanumeric()),   // a libretro core decodes it
        };
        if !ok { return bad(&format!("\"{part}\" is not a code this game's core knows")); }
    }
    Ok(())
}

fn save_path(paths: &Paths, id: &str) -> Res<PathBuf> {
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return Err("bad game id".into());
    }
    Ok(paths.data.join("saves").join(format!("{id}.sav")))
}

fn from_hex(hex: &str) -> Option<Vec<u8>> {
    if hex.len() % 2 != 0 || hex.len() > 0x100000 {
        return None;
    }
    (0..hex.len()).step_by(2).map(|i| u8::from_str_radix(&hex[i..i + 2], 16).ok()).collect()
}

/// Copy every file under `src` into `dst` (keeping sub-folders). Returns how many files were copied.
fn copy_tree(src: &Path, dst: &Path) -> Res<usize> {
    let Ok(rd) = fs::read_dir(src) else { return Ok(0) };
    let mut n = 0;
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            n += copy_tree(&p, &dst.join(e.file_name()))?;
        } else {
            fs::create_dir_all(dst).map_err(|e| format!("Can't write the backup: {e}"))?;
            fs::copy(&p, dst.join(e.file_name())).map_err(|e| format!("Can't write the backup: {e}"))?;
            n += 1;
        }
    }
    Ok(n)
}

fn api(st: &mut State, name: &str, body: &Value, proxy: Option<&EventLoopProxy<UserEvent>>) -> Res<Value> {
    let id = s(body, "id");
    match name {
        "library" => Ok(state_json(st)),
        "ping" => Ok(json!({"ok": true})),
        "client-log" => {
            let msg: String = s(body, "msg").chars().take(800).collect();
            log(&st.paths, &format!("ui error: {msg}"));
            Ok(json!({"ok": true}))
        }
        "quit" => {
            if let Some(p) = proxy { let _ = p.send_event(UserEvent::Quit); }
            Ok(json!({"ok": true}))
        }
        // console: turn the whole machine off or restart it (allowed by the sudoers rule install.sh adds)
        "power" => {
            if !console() {
                return Err("Only the console can be turned off from here.".into());
            }
            if cfg!(target_os = "android") {
                // the Android app turns the screen off / closes itself (see MainActivity)
                return Ok(json!({"ok": true, "android": true}));
            }
            if sim().is_some() {
                // simulator: "turn off" closes the window, "restart" reloads the page
                if s(body, "action") != "reboot" { if let Some(p) = proxy { let _ = p.send_event(UserEvent::Quit); } }
                return Ok(json!({"ok": true, "sim": true}));
            }
            let what = match s(body, "action").as_str() { "reboot" => "reboot", "suspend" => "suspend", _ => "poweroff" };
            log(&st.paths, &format!("power: {what}"));
            std::process::Command::new("sudo").args(["-n", "/usr/bin/systemctl", what]).spawn().map_err(|e| e.to_string())?;
            Ok(json!({"ok": true}))
        }
        "fullscreen" => {
            if let Some(p) = proxy { let _ = p.send_event(UserEvent::ToggleFullscreen); }
            Ok(json!({"ok": true}))
        }
        "import-steam" => {
            let r = import_steam(st);
            st.first_run = false;
            Ok(with_state(st, json!({"result": r})))
        }
        "add-game" => {
            let Some(p) = pick_file("Pick a game (.exe, shortcut or .url)", &[("Games and shortcuts", &["exe", "lnk", "url", "bat"]), ("All files", &["*"])])
            else {
                return Ok(with_state(st, json!({"cancelled": true})));
            };
            let mut g = new_game(&nice_name(&p), "exe");
            g["path"] = json!(p.to_string_lossy());
            complete_art(&st.paths, &mut st.sgdb_cache, &mut g);
            let gid = s(&g, "id");
            games(&mut st.lib).push(g);
            write_json(&st.paths.lib, &st.lib);
            Ok(with_state(st, json!({"gameId": gid})))
        }
        "set-cover" => {
            let gname = s(find_game(&mut st.lib, &id)?, "name");
            let Some(p) = pick_file(&format!("Pick a cover for {}", gname), &[("Images", &["jpg", "jpeg", "png", "webp", "gif"])])
            else {
                return Ok(with_state(st, json!({"cancelled": true})));
            };
            let paths = &st.paths;
            let g = find_game(&mut st.lib, &id)?;
            set_art(paths, g, "cover", Src::File(&p))?;
            write_json(&st.paths.lib, &st.lib);
            Ok(state_json(st))
        }
        "online-cover" | "online-hero" => {
            let (kind, field, idx_key, what) = if name == "online-cover" { ("grids", "cover", "sgdbIndex", "Cover") } else { ("heroes", "hero", "sgdbHeroIndex", "Background") };
            let State { lib, paths, sgdb_cache, .. } = st;
            let g = find_game(lib, &id)?;
            let mut next = g.get(idx_key).and_then(|v| v.as_i64()).unwrap_or(0) + 1;
            if s(g, field).is_empty() {
                next = 0;
            }
            let count = set_sgdb_art(paths, sgdb_cache, g, kind, field, next)?;
            if count == 0 {
                return Err(format!("SteamGridDB has nothing for '{}'. Try renaming it.", s(g, "name")));
            }
            let i = next.rem_euclid(count as i64);
            g[idx_key] = json!(i);
            write_json(&paths.lib, lib);
            Ok(with_state(st, json!({"message": format!("{} {} of {}", what, i + 1, count)})))
        }
        "details" => {
            let g = find_game(&mut st.lib, &id)?;
            let (minutes, last) = if s(g, "type") == "steam" { steam_play_stats(&s(g, "appId")) } else { (None, None) };
            Ok(json!({"steamMinutes": minutes, "steamLastPlayed": last}))
        }
        // battery saves for the built-in emulator cores: data/saves/<game id>.sav (hex over JSON)
        "open-folder" => {
            let area = s(body, "area");
            if !STORE_AREAS.contains(&area.as_str()) {
                return Err("bad folder".into());
            }
            let dir = st.paths.data.join(&area);
            fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            if console() && sim().is_none() {
                return Err("There is no file browser on the console. The files are in ~/cartridge-shelf/data.".into());
            }
            std::process::Command::new("explorer").arg(&dir).spawn().map_err(|e| e.to_string())?;
            Ok(json!({ "ok": true }))
        }
        "save-read" => {
            find_game(&mut st.lib, &id)?;
            let p = save_path(&st.paths, &id)?;
            let data = fs::read(&p).ok().map(|b| b.iter().map(|x| format!("{x:02x}")).collect::<String>());
            Ok(json!({ "data": data }))
        }
        "save-write" => {
            find_game(&mut st.lib, &id)?;
            let hex = s(body, "data");
            if hex.len() % 2 != 0 || hex.len() > 0x80000 {
                return Err("bad save data".into());
            }
            let bytes = (0..hex.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&hex[i..i + 2], 16))
                .collect::<Result<Vec<u8>, _>>()
                .map_err(|_| "bad save data".to_string())?;
            let p = save_path(&st.paths, &id)?;
            if let Some(dir) = p.parent() {
                fs::create_dir_all(dir).map_err(|e| e.to_string())?;
            }
            if p.exists() {
                let _ = fs::copy(&p, p.with_extension("sav.bak"));
            }
            fs::write(&p, bytes).map_err(|e| e.to_string())?;
            Ok(json!({ "ok": true }))
        }
        // copy saves and save states into a folder the user picked (a USB stick, OneDrive, ...)
        "backup-saves" => {
            let mut cfg = config(&st.paths);
            let mut folder = PathBuf::from(s(&cfg, "backupFolder"));
            if s(body, "choose") == "1" || folder.as_os_str().is_empty() || !folder.is_dir() {
                if s(body, "auto") == "1" {
                    return Ok(json!({"skipped": true}));
                }
                let Some(p) = pick_folder("Where should save backups go?") else {
                    return Ok(json!({"cancelled": true}));
                };
                folder = p;
                cfg["backupFolder"] = json!(folder.to_string_lossy());
            }
            let now_secs = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs() as i64;
            let last = cfg.get("lastBackupSecs").and_then(|v| v.as_i64()).unwrap_or(0);
            if s(body, "auto") == "1" && now_secs - last < 86400 {
                return Ok(json!({"skipped": true}));
            }
            let stamp = now_iso().replace(':', "-").replace('T', " ").trim_end_matches('Z').to_string();
            let root = folder.join("Cartridge Shelf backups");
            let dest = root.join(&stamp);
            let mut n = 0;
            for area in ["saves", "states"] {
                n += copy_tree(&st.paths.data.join(area), &dest.join(area))?;
            }
            // keep the 10 newest backups
            if let Ok(rd) = fs::read_dir(&root) {
                let mut dirs: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
                dirs.sort();
                while dirs.len() > 10 {
                    let _ = fs::remove_dir_all(dirs.remove(0));
                }
            }
            cfg["lastBackupSecs"] = json!(now_secs);
            write_json(&st.paths.cfg, &cfg);
            Ok(json!({"files": n, "folder": dest.to_string_lossy(), "base": folder.to_string_lossy()}))
        }
        // Cartridge Pocket: copy GB/GBC/NES games and labels to the SD card, sync battery saves both ways
        "pocket-sync" => {
            let mut cfg = config(&st.paths);
            let mut sd = PathBuf::from(s(&cfg, "pocketFolder"));
            if s(body, "choose") == "1" || sd.as_os_str().is_empty() || !sd.is_dir() {
                let Some(p) = pick_folder("Pick the Cartridge Pocket SD card (its top folder)") else {
                    return Ok(json!({"cancelled": true}));
                };
                sd = p;
                cfg["pocketFolder"] = json!(sd.to_string_lossy());
                write_json(&st.paths.cfg, &cfg);
            }
            let games_dir = sd.join("GAMES");
            let saves_dir = sd.join("SAVES");
            fs::create_dir_all(&games_dir).map_err(|e| format!("Can't write to the SD card: {e}"))?;
            fs::create_dir_all(&saves_dir).map_err(|e| e.to_string())?;
            let labels = body.get("labels").cloned().unwrap_or(json!({}));
            let (mut copied, mut to_sd, mut to_pc, mut skipped) = (0, 0, 0, 0);
            let list: Vec<Value> = st.lib["games"].as_array().cloned().unwrap_or_default();
            for g in list.iter().filter(|g| s(g, "type") == "rom" && ["gb", "gbc", "nes"].contains(&s(g, "system").as_str())) {
                let rom = PathBuf::from(s(g, "path"));
                let (Some(fname), Some(stem)) = (rom.file_name(), rom.file_stem()) else { continue };
                if !rom.is_file() {
                    skipped += 1;
                    continue;
                }
                let dst = games_dir.join(fname);
                let same = fs::metadata(&dst).ok().map(|m| m.len()) == fs::metadata(&rom).ok().map(|m| m.len());
                if !same {
                    fs::copy(&rom, &dst).map_err(|e| format!("Copying {} failed: {e}", s(g, "name")))?;
                    copied += 1;
                }
                let gid = s(g, "id");
                if let Some(hex) = labels.get(&gid).and_then(|v| v.as_str()) {
                    if let Some(bytes) = from_hex(hex) {
                        let _ = fs::write(games_dir.join(format!("{}.bmp", stem.to_string_lossy())), bytes);
                    }
                }
                // battery save: the newer file wins
                let pc = save_path(&st.paths, &gid)?;
                let pk = saves_dir.join(format!("{}.sav", stem.to_string_lossy()));
                let mt = |p: &Path| fs::metadata(p).and_then(|m| m.modified()).ok();
                match (mt(&pc), mt(&pk)) {
                    (Some(a), Some(b)) if a > b + Duration::from_secs(2) => { fs::copy(&pc, &pk).map_err(|e| e.to_string())?; to_sd += 1; }
                    (Some(a), Some(b)) if b > a + Duration::from_secs(2) => {
                        let _ = fs::copy(&pc, pc.with_extension("sav.bak"));
                        fs::copy(&pk, &pc).map_err(|e| e.to_string())?;
                        to_pc += 1;
                    }
                    (Some(_), None) => { fs::copy(&pc, &pk).map_err(|e| e.to_string())?; to_sd += 1; }
                    (None, Some(_)) => {
                        if let Some(d) = pc.parent() { let _ = fs::create_dir_all(d); }
                        fs::copy(&pk, &pc).map_err(|e| e.to_string())?;
                        to_pc += 1;
                    }
                    _ => {}
                }
            }
            Ok(json!({"copied": copied, "savesToSd": to_sd, "savesToPc": to_pc, "missing": skipped, "folder": sd.to_string_lossy()}))
        }
        // simulator: plug a pretend USB stick in or out, open its folders
        "sim-usb" => {
            if sim().is_none() { return Err("Only in the console simulator".into()); }
            let name = s(body, "name");
            let mut cfg = config(&st.paths);
            let mut plugged = sim_plugged(&cfg);
            plugged.retain(|n| *n != name);
            if s(body, "plugged") == "1" { plugged.push(name); }
            cfg["simPlugged"] = json!(plugged);
            write_json(&st.paths.cfg, &cfg);
            let r = import_roms(st);
            Ok(with_state(st, json!({"result": r})))
        }
        "sim-open" => {
            let Some(r) = sim() else { return Err("Only in the console simulator".into()) };
            let dir = if s(body, "what") == "roms" { r.join("roms") } else { r.join("usb-sticks") };
            #[cfg(windows)]
            { std::process::Command::new("explorer").arg(&dir).spawn().map_err(|e| e.to_string())?; }
            let _ = dir;
            Ok(json!({"ok": true}))
        }
        "add-playtime" => {
            let secs = body.get("seconds").and_then(|v| v.as_f64()).unwrap_or(0.0).clamp(0.0, 86400.0) as i64;
            let g = find_game(&mut st.lib, &id)?;
            g["playtime"] = json!(g.get("playtime").and_then(|v| v.as_i64()).unwrap_or(0) + secs);
            write_json(&st.paths.lib, &st.lib);
            Ok(state_json(st))
        }
        "sgdb-list" => {
            let key = sgdb_key(&st.paths).ok_or("Set your SteamGridDB API key first.")?;
            let kind = if s(body, "kind") == "heroes" { "heroes" } else { "grids" };
            let g = find_game(&mut st.lib, &id)?;
            let items = sgdb_items(&key, g, kind)?;
            write_json(&st.paths.lib, &st.lib);
            Ok(json!({"items": items}))
        }
        "sgdb-pick" => {
            let url = s(body, "url");
            // only ever download from SteamGridDB's own image servers
            let host = url.strip_prefix("https://").and_then(|r| r.split(['/', '?', '#', '@', '\\', ':']).next()).unwrap_or("");
            if !(host == "steamgriddb.com" || host.ends_with(".steamgriddb.com")) {
                return Err("That image isn't from SteamGridDB.".into());
            }
            let field = if s(body, "kind") == "heroes" { "hero" } else { "cover" };
            let paths = &st.paths;
            let g = find_game(&mut st.lib, &id)?;
            set_art(paths, g, field, Src::Url(&url))?;
            write_json(&st.paths.lib, &st.lib);
            Ok(state_json(st))
        }
        "refresh-covers" => {
            if sgdb_key(&st.paths).is_none() {
                return Err("Set your SteamGridDB API key first.".into());
            }
            let State { lib, paths, sgdb_cache, .. } = st;
            let mut n = 0;
            for g in games(lib).iter_mut() {
                g["sgdbIndex"] = json!(0);
                if set_sgdb_art(paths, sgdb_cache, g, "grids", "cover", 0).unwrap_or(0) > 0 {
                    n += 1;
                }
            }
            write_json(&paths.lib, lib);
            Ok(with_state(st, json!({"message": format!("Updated {} covers", n)})))
        }
        "update" => {
            {
                let g = find_game(&mut st.lib, &id)?;
                let nm = s(body, "name");
                if !nm.trim().is_empty() {
                    g["name"] = json!(nm.trim());
                    g["sgdbId"] = Value::Null;
                }
                if let Some(c) = body.get("color") {
                    g["color"] = c.clone();
                }
                if let Some(f) = body.get("favorite").and_then(|v| v.as_bool()) {
                    g["favorite"] = json!(f);
                }
            }
            st.sgdb_cache.retain(|k, _| !k.starts_with(&format!("{}|", id)));
            write_json(&st.paths.lib, &st.lib);
            Ok(state_json(st))
        }
        "remove" => {
            let g = find_game(&mut st.lib, &id)?.clone();
            match s(&g, "type").as_str() {
                "steam" => st.lib["hiddenSteam"].as_array_mut().unwrap().push(json!(s(&g, "appId"))),
                "rom" => st.lib["hiddenRoms"].as_array_mut().unwrap().push(json!(s(&g, "path"))),
                _ => {}
            }
            for k in ["cover", "hero", "icon"] {
                let f = s(&g, k);
                if !f.is_empty() {
                    let _ = fs::remove_file(st.paths.covers.join(f));
                }
            }
            games(&mut st.lib).retain(|x| s(x, "id") != id);
            write_json(&st.paths.lib, &st.lib);
            Ok(state_json(st))
        }
        "launch" => {
            if music_running() { music_stop(); }   // a game has the speaker to itself
            let g = find_game(&mut st.lib, &id)?;
            match s(g, "type").as_str() {
                "rom" => {
                    let sys = s(g, "system");
                    if sys == "ports" && console() && sim().is_none() {
                        launch_port(Path::new(&s(g, "path")))?;
                    } else if let Some(player) = native_player().filter(|_| native_systems().iter().any(|s| *s == sys)) {
                        if let Some(m) = bios_missing(&sys) { return Err(m); }
                        let save = save_path(&st.paths, &id)?;
                        let states = st.paths.data.join("states").join(&id);
                        let fresh = body.get("fresh").and_then(|v| v.as_bool()).unwrap_or(false);
                        let host = body.get("host").and_then(|v| v.as_bool()).unwrap_or(false);
                        let link = body.get("link").and_then(|v| v.as_bool()).unwrap_or(false) && matches!(sys.as_str(), "gb" | "gbc");
                        launch_native(&player, &sys, Path::new(&s(g, "path")), &save, &states, !fresh && !host, host, link)?;
                    } else if EXTERNAL.contains(&sys.as_str()) && !cfg!(target_os = "android") {
                        // (Android: the app itself starts the emulator app; this only records the play)
                        let emu = config(&st.paths)["emulators"][sys.as_str()].as_str().unwrap_or("").to_string();
                        if emu.is_empty() || !Path::new(&emu).exists() {
                            return Err(format!("NO_EMULATOR:{}", sys));
                        }
                        launch_external(Path::new(&emu), Path::new(&s(g, "path")))?;
                    }
                    // other ROMs run in the built-in emulator
                }
                "steam" => shell_open(&format!("steam://rungameid/{}", s(g, "appId")), None)?,
                _ => {
                    let p = PathBuf::from(s(g, "path"));
                    if !p.exists() {
                        return Err(format!("Can't find {}", p.display()));
                    }
                    shell_open(&p.to_string_lossy(), p.parent())?;
                }
            }
            g["lastPlayed"] = json!(now_iso());
            g["plays"] = json!(g.get("plays").and_then(|v| v.as_i64()).unwrap_or(0) + 1);
            write_json(&st.paths.lib, &st.lib);
            Ok(state_json(st))
        }
        "settings" => {
            for k in ["sort", "sound", "filter", "clean", "theme", "shelf", "achievements", "piSpeed", "lang", "bookFont", "bookPaper", "bookRtl"] {
                if let Some(v) = body.get(k) {
                    st.lib["settings"][k] = v.clone();
                }
            }
            write_json(&st.paths.lib, &st.lib);
            Ok(state_json(st))
        }
        "fetch-all-art" => {
            // the console's own loop fetches what is missing a few games at a time; this restarts it from
            // the top, games it gave up on included, and says how much is left
            if sgdb_key(&st.paths).is_none() { return Err("Set your SteamGridDB API key first.".into()); }
            ART_RETRY.store(true, Ordering::SeqCst);
            ART_KICK.store(true, Ordering::SeqCst);
            let n = games_missing_art(&st.lib);
            Ok(json!({"message": if n == 0 { "Every game has its art".to_string() } else { format!("Fetching art for {n} games in the background") }}))
        }
        "set-key" => {
            ART_RETRY.store(true, Ordering::SeqCst);
            ART_KICK.store(true, Ordering::SeqCst);
            let mut cfg = config(&st.paths);
            // keep only letters and digits: pasted keys often carry quotes or invisible characters
            let k: String = s(body, "key").chars().filter(|c| c.is_ascii_alphanumeric()).collect();
            cfg["steamGridDbApiKey"] = json!(k);
            write_json(&st.paths.cfg, &cfg);
            st.sgdb_cache.clear();
            if !k.is_empty() {
                sgdb(&k, "/search/autocomplete/portal").map_err(|e| format!("SteamGridDB rejected that key ({})", e))?;
            }
            Ok(state_json(st))
        }
        // native player (handhelds): is there an auto state to continue from, and a quick state?
        // online play on the LAN: hosts nearby, and joining one (the player gets the game from the host)
        "lan-hosts" => {
            let hosts = lan_discover(Duration::from_millis(2500));
            Ok(json!({ "hosts": hosts.iter().map(|(n, g, sys, a)| json!({ "name": n, "game": g, "system": sys, "address": a })).collect::<Vec<_>>() }))
        }
        "lan-join" => {
            let addr = s(body, "address");
            if addr.is_empty() { return Err("no address".into()); }
            // link cable: our own game and save go along (the host's Game Boy runs here too)
            let own = if id.is_empty() { None } else {
                let g = find_game(&mut st.lib, &id)?;
                let (sys, rom) = (s(g, "system"), s(g, "path"));
                if !matches!(sys.as_str(), "gb" | "gbc") { return Err("The link cable is for Game Boy and Game Boy Color games.".into()); }
                Some((sys, PathBuf::from(rom), save_path(&st.paths, &id)?))
            };
            if cfg!(windows) && sim().is_none() { return Ok(json!({ "ok": true, "fake": true })); }
            let player = native_player().ok_or("no native player")?;
            launch_join(&player, &addr, own.as_ref().map(|(a, b, c)| (a.as_str(), b.as_path(), c.as_path())))?;
            Ok(json!({ "ok": true }))
        }
        // cheats per game: data/states/<id>.cheats, `on|name|code` per line (the player reads it)
        "cheats-list" | "cheats-set" => {
            let _ = save_path(&st.paths, &id)?;
            let sys = find_game(&mut st.lib, &id).map(|g| s(g, "system")).unwrap_or_default();
            let mut f = st.paths.data.join("states").join(&id).into_os_string(); f.push(".cheats");
            let f = PathBuf::from(f);
            if name == "cheats-set" {
                let mut lines = String::new();
                for c in body.get("cheats").and_then(|v| v.as_array()).into_iter().flatten() {
                    let code = s(c, "code").trim().to_uppercase();
                    if code.is_empty() { continue; }
                    if let Err(e) = check_cheat_code(&sys, &code) { return Err(e); }
                    let nm = s(c, "name").trim().replace('|', "/");
                    lines.push_str(&format!("{}|{}|{}\n", if c["on"].as_bool() == Some(true) { "on" } else { "off" }, if nm.is_empty() { code.clone() } else { nm }, code));
                }
                if let Some(d) = f.parent() { let _ = fs::create_dir_all(d); }
                if lines.is_empty() { let _ = fs::remove_file(&f); } else { fs::write(&f, lines).map_err(|e| e.to_string())?; }
            }
            let list: Vec<Value> = fs::read_to_string(&f).unwrap_or_default().lines().filter_map(|l| {
                let mut it = l.splitn(3, '|');
                let (a, b, c) = (it.next()?, it.next()?, it.next()?);
                Some(json!({ "on": a.trim() == "on", "name": b, "code": c }))
            }).collect();
            Ok(json!({ "cheats": list, "system": sys, "formats": cheat_formats(&sys) }))
        }
        "native-state" => {
            let _ = save_path(&st.paths, &id)?;   // checks the id
            let p = st.paths.data.join("states").join(&id);
            let has = |w: &str| { let mut f = p.as_os_str().to_owned(); f.push(format!(".{w}.state")); Path::new(&f).exists() };
            let rom = find_game(&mut st.lib, &id).map(|g| s(g, "path")).unwrap_or_default();
            let shots = shots_of(&st.paths.data, &id).len();
            Ok(json!({ "auto": has("auto"), "quick": has("q"), "manual": !rom.is_empty() && manual::find(Path::new(&rom)).is_some(), "shots": shots }))
        }
        // the manual next to the game, a page at a time
        // media on the games cards: lists, play, a picture, a page of a book
        "media-list" | "music-status" => api_media(&st.paths, name, body),
        "media-play" => {
            let p = PathBuf::from(s(body, "path"));
            if !media_allowed(&p) { return Err("That file is not in a media folder of the games card.".into()); }
            launch_media(&s(body, "kind"), &p)?;
            Ok(json!({ "ok": true, "running": EMU_RUNNING.load(Ordering::SeqCst) }))
        }
        "music-play" => {
            // a playlist of files from the media folders, starting at one of them
            let files: Vec<PathBuf> = body["paths"].as_array().into_iter().flatten().filter_map(|v| v.as_str()).map(PathBuf::from).filter(|p| media_allowed(p)).collect();
            if files.is_empty() { return Err("Nothing to play.".into()); }
            let start = (body["start"].as_u64().unwrap_or(0) as usize).min(files.len() - 1);
            if music_fake() { *FAKE_MUSIC.lock().unwrap() = Some(FakeMusic { paths: files.iter().map(|p| p.to_string_lossy().to_string()).collect(), idx: start, since: std::time::Instant::now(), paused: false, pos: 0.0 }); return Ok(json!({"ok": true})); }
            music_start()?;
            let m3u = std::env::temp_dir().join("cartridge-music.m3u");
            fs::write(&m3u, files.iter().map(|p| p.to_string_lossy().to_string()).collect::<Vec<_>>().join("\n")).map_err(|e| e.to_string())?;
            music_ipc(json!(["loadlist", m3u.to_string_lossy(), "replace"]))?;
            if start > 0 { music_ipc(json!(["set_property", "playlist-pos", start]))?; }
            music_ipc(json!(["set_property", "pause", false]))?;
            Ok(json!({"ok": true}))
        }
        "playlist-create" => { playlist_file(&s(body, "name"), true)?; Ok(json!({"ok": true})) }
        "playlist-delete" => { let f = playlist_file(&s(body, "name"), false)?; fs::remove_file(&f).map_err(|e| e.to_string())?; Ok(json!({"ok": true})) }
        "playlist-add" => {
            let song = PathBuf::from(s(body, "path"));
            if !media_allowed(&song) { return Err("That file is not in a media folder of the games card.".into()); }
            let f = playlist_file(&s(body, "name"), true)?;
            if playlist_has(&f, &song) { return Ok(json!({"ok": true, "message": "Already in the playlist"})); }
            let mut text = fs::read_to_string(&f).unwrap_or_default();
            if !text.is_empty() && !text.ends_with('\n') { text.push('\n'); }
            text.push_str(&playlist_entry(&f, &song)); text.push('\n');
            fs::write(&f, text).map_err(|e| e.to_string())?;
            Ok(json!({"ok": true}))
        }
        "playlist-remove" => {
            let song = PathBuf::from(s(body, "path"));
            let f = playlist_file(&s(body, "name"), false)?;
            let base = f.parent().map(Path::to_path_buf).unwrap_or_default();
            let want = song.canonicalize().ok();
            let keep: Vec<String> = playlist_lines(&f).into_iter().filter(|l| l.starts_with('#') || { let q = Path::new(l); let q = if q.is_absolute() { q.to_path_buf() } else { base.join(l) }; match &want { Some(w) => q.canonicalize().ok().as_ref() != Some(w), None => *l != playlist_entry(&f, &song) && *l != song.to_string_lossy() } }).collect();
            fs::write(&f, keep.join("\n") + "\n").map_err(|e| e.to_string())?;
            Ok(json!({"ok": true}))
        }
        "music-cmd" => {
            if music_fake() {
                let mut m = FAKE_MUSIC.lock().unwrap();
                if let Some(f) = m.as_mut() {
                    let now = f.pos + if f.paused { 0.0 } else { f.since.elapsed().as_secs_f64() };
                    match s(body, "cmd").as_str() {
                        "pause" => { f.pos = now; f.since = std::time::Instant::now(); f.paused = !f.paused; }
                        "next" => { f.idx = (f.idx + 1) % f.paths.len().max(1); f.pos = 0.0; f.since = std::time::Instant::now(); }
                        "prev" => { f.idx = (f.idx + f.paths.len().max(1) - 1) % f.paths.len().max(1); f.pos = 0.0; f.since = std::time::Instant::now(); }
                        "seek" => { f.pos = (now + body["value"].as_f64().unwrap_or(10.0)).clamp(0.0, 213.0); f.since = std::time::Instant::now(); }
                        "stop" => { *m = None; }
                        _ => {}
                    }
                }
                return Ok(json!({"ok": true}));
            }
            match s(body, "cmd").as_str() {
                "pause" => { music_ipc(json!(["cycle", "pause"]))?; }
                "next" => { music_ipc(json!(["playlist-next", "weak"]))?; }
                "prev" => { music_ipc(json!(["playlist-prev", "weak"]))?; }
                "seek" => { music_ipc(json!(["seek", body["value"].as_f64().unwrap_or(10.0), "relative"]))?; }
                "shuffle" => { music_ipc(json!(["playlist-shuffle"]))?; }
                "stop" => music_stop(),
                _ => return Err("Unknown command.".into()),
            }
            Ok(json!({"ok": true}))
        }
        "media-pic" => {
            let p = PathBuf::from(s(body, "path"));
            if !media_allowed(&p) { return Err("That file is not in a media folder of the games card.".into()); }
            Ok(json!({ "file": format!("media/{}", hex_enc(&p.to_string_lossy())) }))
        }
        "read" | "books-info" => api_books(&st.paths, name, body),
        // the file manager: the games cards (and ~/roms), folders first; moves within a card, deletes files and empty folders
        "files-list" => {
            let path = s(body, "path");
            let mut items: Vec<Value> = vec![];
            if path.is_empty() {
                for r in media_roots() { if r.is_dir() { items.push(json!({ "name": r.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| r.to_string_lossy().to_string()), "path": r.to_string_lossy(), "dir": true, "size": 0, "root": true })); } }
                return Ok(json!({ "path": "", "parent": Value::Null, "items": items }));
            }
            let p = PathBuf::from(&path);
            if !files_allowed(&p) || !p.is_dir() { return Err("That folder is not on a games card.".into()); }
            for e in fs::read_dir(&p).map_err(|e| e.to_string())?.flatten() {
                let q = e.path(); let dir = q.is_dir();
                let name = e.file_name().to_string_lossy().to_string();
                if name.starts_with('.') || name == "System Volume Information" { continue; }
                items.push(json!({ "name": name, "path": q.to_string_lossy(), "dir": dir, "size": if dir { 0 } else { e.metadata().map(|m| m.len()).unwrap_or(0) } }));
            }
            items.sort_by(|a, b| b["dir"].as_bool().cmp(&a["dir"].as_bool()).then(a["name"].as_str().unwrap_or("").to_lowercase().cmp(&b["name"].as_str().unwrap_or("").to_lowercase())));
            let parent = if media_roots().iter().any(|r| r.canonicalize().ok() == p.canonicalize().ok()) { Value::Null } else { json!(p.parent().map(|x| x.to_string_lossy().to_string()).unwrap_or_default()) };
            Ok(json!({ "path": path, "parent": parent, "items": items }))
        }
        "file-dests" => {
            // the folders at the root of the card the file is on
            let p = PathBuf::from(s(body, "path"));
            let root = media_roots().into_iter().find(|r| p.canonicalize().ok().map(|c| r.canonicalize().map(|r| c.starts_with(r)).unwrap_or(false)).unwrap_or(false)).ok_or("That file is not on a games card.")?;
            let mut dirs: Vec<Value> = fs::read_dir(&root).map_err(|e| e.to_string())?.flatten().filter(|e| e.path().is_dir()).map(|e| json!({ "name": e.file_name().to_string_lossy(), "path": e.path().to_string_lossy() })).collect();
            dirs.sort_by(|a, b| a["name"].as_str().unwrap_or("").to_lowercase().cmp(&b["name"].as_str().unwrap_or("").to_lowercase()));
            dirs.insert(0, json!({ "name": format!("{} (the card's root)", root.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()), "path": root.to_string_lossy() }));
            Ok(json!({ "dests": dirs }))
        }
        "file-move" => {
            let (p, to) = (PathBuf::from(s(body, "path")), PathBuf::from(s(body, "to")));
            if !files_allowed(&p) || !files_allowed(&to) || !to.is_dir() { return Err("Only within the games cards.".into()); }
            let dest = to.join(p.file_name().ok_or("no name")?);
            if dest.exists() { return Err("There is already a file of that name there.".into()); }
            if fs::rename(&p, &dest).is_err() {
                // another card: copy, then remove
                if p.is_dir() { return Err("A folder can only move within its own card.".into()); }
                fs::copy(&p, &dest).map_err(|e| e.to_string())?; fs::remove_file(&p).map_err(|e| e.to_string())?;
            }
            Ok(json!({ "ok": true }))
        }
        "file-delete" => {
            let p = PathBuf::from(s(body, "path"));
            if !files_allowed(&p) { return Err("Only files on the games cards.".into()); }
            if p.is_dir() { fs::remove_dir(&p).map_err(|_| "Only empty folders can be deleted here.".to_string())?; } else { fs::remove_file(&p).map_err(|e| e.to_string())?; }
            Ok(json!({ "ok": true }))
        }
        "file-mkdir" => {
            let (p, name) = (PathBuf::from(s(body, "path")), s(body, "name"));
            if !files_allowed(&p) || name.trim().is_empty() || name.contains(['/', '\\']) { return Err("Only on the games cards, with a plain name.".into()); }
            fs::create_dir(p.join(name.trim())).map_err(|e| e.to_string())?;
            Ok(json!({ "ok": true }))
        }
        "manual" => {
            let rom = s(find_game(&mut st.lib, &id)?, "path");
            let _ = save_path(&st.paths, &id)?;
            let n = body.get("page").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            manual::page(Path::new(&rom), &st.paths.data.join("manuals"), &id, n)
        }
        // screenshots the player took (data/shots/<id>/NNNN.png), newest first
        "shots-list" => {
            let _ = save_path(&st.paths, &id)?;
            Ok(json!({ "shots": shots_of(&st.paths.data, &id) }))
        }
        // a screenshot from the web player (PNG, base64), into the same gallery as the native player's
        "shot-save" => {
            let _ = save_path(&st.paths, &id)?;
            let b64 = s(body, "png");
            let bytes = base64_decode(b64.trim_start_matches("data:image/png;base64,")).ok_or("bad image")?;
            if bytes.len() < 100 || bytes.len() > 8 << 20 || !bytes.starts_with(b"\x89PNG") { return Err("bad image".into()); }
            let dir = st.paths.data.join("shots").join(&id);
            fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let n = shots_of(&st.paths.data, &id).iter().filter_map(|f| f.trim_end_matches(".png").parse::<u32>().ok()).max().unwrap_or(0) + 1;
            let file = format!("{n:04}.png");
            fs::write(dir.join(&file), bytes).map_err(|e| e.to_string())?;
            Ok(json!({ "ok": true, "file": file, "shots": shots_of(&st.paths.data, &id) }))
        }
        "shot-cover" | "shot-delete" => {
            let _ = save_path(&st.paths, &id)?;
            let file = s(body, "file");
            if !file.chars().all(|c| c.is_ascii_alphanumeric() || c == '.') { return Err("bad file".into()); }
            let p = st.paths.data.join("shots").join(&id).join(&file);
            if !p.is_file() { return Err("That screenshot is gone".into()); }
            if name == "shot-delete" { fs::remove_file(&p).map_err(|e| e.to_string())?; return Ok(json!({ "ok": true, "shots": shots_of(&st.paths.data, &id) })); }
            let paths = &st.paths;
            let g = find_game(&mut st.lib, &id)?;
            set_art(paths, g, "cover", Src::File(&p))?;
            write_json(&st.paths.lib, &st.lib);
            Ok(state_json(st))
        }
        // cheats by name from the libretro database
        "cheats-find" => {
            let g = find_game(&mut st.lib, &id)?;
            let (sys, gname) = (s(g, "system"), s(g, "name"));
            let fake = cfg!(windows) || sim().is_some();
            cheatdb::find(&st.paths.data, &sys, &gname, fake, &|code| check_cheat_code(&sys, code).is_ok())
        }
        "external-status" => Ok(json!({"running": EMU_RUNNING.load(Ordering::SeqCst), "embedded": EMU_HWND.load(Ordering::SeqCst) != 0})),
        "external-stop" => {
            // the watcher closes it (and force-closes it after 4 s if it doesn't listen)
            EMU_STOP.store(true, Ordering::SeqCst);
            Ok(json!({"ok": true}))
        }
        "set-emulator" => {
            let sys = s(body, "system");
            let Some(p) = pick_file(&format!("Pick the emulator program for {}", sys), &[("Programs", &["exe"])])
            else {
                return Ok(with_state(st, json!({"cancelled": true})));
            };
            let mut cfg = config(&st.paths);
            cfg["emulators"][sys.as_str()] = json!(p.to_string_lossy());
            write_json(&st.paths.cfg, &cfg);
            Ok(state_json(st))
        }
        "add-rom-folder" => {
            let Some(p) = pick_folder("Pick the folder with your ROMs (subfolders are scanned too)") else {
                return Ok(with_state(st, json!({"cancelled": true})));
            };
            let mut cfg = config(&st.paths);
            let ps = p.to_string_lossy().to_string();
            let arr = cfg["romFolders"].as_array_mut().unwrap();
            if !arr.iter().any(|v| v.as_str() == Some(&ps)) {
                arr.push(json!(ps));
            }
            write_json(&st.paths.cfg, &cfg);
            let r = import_roms(st);
            Ok(with_state(st, json!({"result": r})))
        }
        "remove-rom-folder" => {
            let mut cfg = config(&st.paths);
            let path = s(body, "path");
            cfg["romFolders"].as_array_mut().unwrap().retain(|v| v.as_str() != Some(&path));
            write_json(&st.paths.cfg, &cfg);
            let r = import_roms(st);
            Ok(with_state(st, json!({"result": r})))
        }
        "scan-roms" => {
            ART_KICK.store(true, Ordering::SeqCst);
            let r = import_roms(st);
            Ok(with_state(st, json!({"result": r})))
        }
        "fetch-art" => {
            // fill in any missing cover/background for one game (used by "Download all art")
            let State { lib, paths, sgdb_cache, .. } = st;
            let g = find_game(lib, &id)?;
            if s(g, "type") == "rom" {
                complete_rom_art(paths, sgdb_cache, g);
                if s(g, "hero").is_empty() && sgdb_key(paths).is_some() {
                    let _ = set_sgdb_art(paths, sgdb_cache, g, "heroes", "hero", 0);
                }
            } else {
                complete_art(paths, sgdb_cache, g);
            }
            let out = g.clone();
            write_json(&paths.lib, lib);
            Ok(json!({"game": out}))
        }
        "rom-art" => {
            let State { lib, paths, sgdb_cache, .. } = st;
            let g = find_game(lib, &id)?;
            if s(g, "type") == "rom" {
                complete_rom_art(paths, sgdb_cache, g);
            }
            let out = g.clone();
            write_json(&paths.lib, lib);
            Ok(json!({"game": out}))
        }
        _ => Err(format!("Unknown action: {}", name)),
    }
}

// ====================================================================== HTTP
fn mime(p: &Path) -> &'static str {
    match p.extension().map(|e| e.to_string_lossy().to_lowercase()).as_deref() {
        Some("html") => "text/html; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("js") | Some("mjs") => "application/javascript; charset=utf-8",
        Some("json") => "application/json",
        Some("png") => "image/png",
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("gif") => "image/gif",
        Some("svg") => "image/svg+xml",
        Some("ico") => "image/x-icon",
        Some("wasm") => "application/wasm",
        Some("woff2") => "font/woff2",
        Some("wav") => "audio/wav",
        Some("glb") => "model/gltf-binary",
        Some("gltf") => "model/gltf+json",
        _ => "application/octet-stream",
    }
}

fn respond(req: tiny_http::Request, code: u16, ctype: &str, body: Vec<u8>, cache: &str) {
    let r = tiny_http::Response::from_data(body)
        .with_status_code(code)
        .with_header(tiny_http::Header::from_bytes(&b"Content-Type"[..], ctype.as_bytes()).unwrap())
        .with_header(tiny_http::Header::from_bytes(&b"Cache-Control"[..], cache.as_bytes()).unwrap())
        .with_header(tiny_http::Header::from_bytes(&b"X-Content-Type-Options"[..], &b"nosniff"[..]).unwrap());
    let _ = req.respond(r);
}

fn safe_join(base: &Path, rel: &str) -> Option<PathBuf> {
    let mut p = base.to_path_buf();
    for part in rel.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." || part.contains('\\') || part.contains(':') {
            return None;
        }
        p.push(part);
    }
    if p.is_file() { Some(p) } else { None }
}

fn url_encode(v: &str) -> String {
    let mut o = String::new();
    for b in v.bytes() { if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { o.push(b as char); } else { o.push_str(&format!("%{b:02X}")); } }
    o
}

fn url_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Some(v) = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(if b[i] == b'+' { b'+' } else { b[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

/// On the console the art comes by itself: whenever a SteamGridDB key is set and there is a network,
/// games without a cover or background get them a few at a time, without holding the shelf up.
/// Nudged by a Wi-Fi connection, a new key, or a scan; otherwise every two minutes.
static ART_KICK: AtomicBool = AtomicBool::new(true);
/// Set by the upload page when a file lands, so the next status call rescans.
static UPLOADED: AtomicBool = AtomicBool::new(false);
/// A new key or a new network: games already tried get another go.
static ART_RETRY: AtomicBool = AtomicBool::new(false);

fn base64_decode(s: &str) -> Option<Vec<u8>> {
    let val = |c: u8| -> Option<u32> { Some(match c { b'A'..=b'Z' => (c - b'A') as u32, b'a'..=b'z' => (c - b'a' + 26) as u32, b'0'..=b'9' => (c - b'0' + 52) as u32, b'+' | b'-' => 62, b'/' | b'_' => 63, _ => return None }) };
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0u32);
    for &c in s.as_bytes() {
        if c == b'=' || c == b'\n' || c == b'\r' { continue; }
        acc = (acc << 6) | val(c)?; bits += 6;
        if bits >= 8 { bits -= 8; out.push((acc >> bits) as u8); acc &= (1 << bits) - 1; }
    }
    Some(out)
}

/// A game's screenshots, newest first.
fn shots_of(data: &Path, id: &str) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(data.join("shots").join(id)).ok().into_iter().flatten().flatten()
        .filter_map(|e| { let n = e.file_name().to_string_lossy().to_string(); n.ends_with(".png").then_some(n) }).collect();
    v.sort(); v.reverse();
    v
}

/// The library as the shelves see it: a game without a cover shows its latest screenshot.
fn library_view(st: &State) -> Value {
    let mut lib = st.lib.clone();
    if let Some(games) = lib["games"].as_array_mut() {
        for g in games.iter_mut() {
            if s(g, "cover").is_empty() && s(g, "type") == "rom" {
                let id = s(g, "id");
                if let Some(f) = shots_of(&st.paths.data, &id).first() { g["cover"] = json!(format!("shots/{id}/{f}")); g["coverIsShot"] = json!(true); }
            }
        }
    }
    lib
}

/// (id, system, name) of every ROM game, for save sync.
fn sync_games(lib: &Value) -> Vec<(String, String, String)> {
    lib["games"].as_array().into_iter().flatten().filter(|g| s(g, "type") == "rom").map(|g| (s(g, "id"), s(g, "system"), s(g, "name"))).collect()
}

fn games_missing_art(lib: &Value) -> usize {
    lib["games"].as_array().into_iter().flatten().filter(|g| s(g, "type") == "rom" && (s(g, "cover").is_empty() || s(g, "hero").is_empty())).count()
}

/// Whether SteamGridDB can be reached right now (a cheap probe before an art round).
fn art_online() -> bool {
    ureq::AgentBuilder::new().timeout(Duration::from_secs(5)).build().head("https://www.steamgriddb.com/").call().is_ok()
}

/// Free space on the disk holding a folder, in MB (Linux: df; elsewhere unknown = plenty).
fn free_mb(dir: &Path) -> u64 {
    if cfg!(windows) { return u64::MAX; }
    std::process::Command::new("df").args(["--output=avail", "-B1M"]).arg(dir).output().ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .and_then(|s| s.lines().nth(1).and_then(|l| l.trim().parse().ok()))
        .unwrap_or(u64::MAX)
}
const ART_MIN_FREE_MB: u64 = 300;


fn auto_art(state: Arc<Mutex<State>>) {
    std::thread::spawn(move || {
        let mut cache: HashMap<String, Vec<String>> = HashMap::new();
        let mut tried: std::collections::HashSet<String> = Default::default();
        let mut waited = 0u32;
        let mut low_logged = false;
        let mut pass_all = false;   // a retry was asked: games given up on are tried again this pass
        loop {
            std::thread::sleep(Duration::from_secs(1));
            if EMU_RUNNING.load(Ordering::SeqCst) { continue; }   // a game has the processor and the card to itself
            waited += 1;
            if !ART_KICK.swap(false, Ordering::SeqCst) && waited < 120 { continue; }
            waited = 0;
            // offline: try again later without using up the games (a round marks what it tried)
            if !art_online() { continue; }
            // never fill the storage partition: saves and the library live there too
            let data = state.lock().unwrap().paths.data.clone();
            if free_mb(&data) < ART_MIN_FREE_MB { if !low_logged { let st = state.lock().unwrap(); log(&st.paths, "art: storage almost full, downloads paused"); low_logged = true; } continue; }
            low_logged = false;
            // pick a game that still lacks art (and was not tried in this round)
            let (paths, todo) = {
                let mut st = state.lock().unwrap();
                if sgdb_key(&st.paths).is_none() { continue; }
                if ART_RETRY.swap(false, Ordering::SeqCst) { tried.clear(); pass_all = true; }
                let todo: Vec<Value> = st.lib["games"].as_array().into_iter().flatten()
                    .filter(|g| s(g, "type") == "rom" && (s(g, "cover").is_empty() || s(g, "hero").is_empty()) && (pass_all || g["artTried"].as_bool() != Some(true)) && !tried.contains(&s(g, "id")))
                    .take(16).cloned().collect();
                (st.paths.clone(), todo)
            };
            if todo.is_empty() { tried.clear(); pass_all = false; continue; }
            for mut g in todo {
                let id = s(&g, "id");
                tried.insert(id.clone());
                let before = g.clone();
                complete_art(&paths, &mut cache, &mut g);   // network calls happen here, with the shelf free
                let mut st = state.lock().unwrap();
                let mut changed = false;
                if let Some(target) = games(&mut st.lib).iter_mut().find(|x| s(x, "id") == id) {
                    // only what this download filled in: the compaction may have renamed the other files meanwhile
                    // only what this download filled in, and only where the user did not pick a picture meanwhile
                    for f in ["cover", "hero", "sgdbId"] { if !g[f].is_null() && g[f] != before[f] && s(target, f).is_empty() { target[f] = g[f].clone(); changed = true; } }
                    if target["artTried"].as_bool() != Some(true) { target["artTried"] = json!(true); changed = true; }
                }
                if changed { log(&st.paths, &format!("art: {}", s(&g, "name"))); write_json(&st.paths.lib, &st.lib); }
            }
            ART_KICK.store(true, Ordering::SeqCst);   // straight on to the next few
            std::thread::sleep(Duration::from_secs(2));
        }
    });
}

/// Listing the media (tags of every song) and polling the music player are slow: they run without the
/// The Books app: a page of a book and the list of books, outside the state lock (drawing a page of a
/// scanned manga takes a second; the shelf keeps polling meanwhile).
fn api_books(paths: &Paths, name: &str, body: &Value) -> Res<Value> {
    match name {
        "read" => {
            // page: the one asked, else the one the book was left at (data/bookmarks.json); lines and
            // cols: the reader's page size (the Books app's full screen asks for more than a menu panel)
            let p = PathBuf::from(s(body, "path"));
            if !media_allowed(&p) { return Err("That file is not in a media folder of the games card.".into()); }
            let marks_file = paths.data.join("bookmarks.json");
            let mut marks: Value = fs::read_to_string(&marks_file).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(json!({}));
            let key = p.to_string_lossy().to_string();
            let kept = marks[&key]["page"].as_u64().or_else(|| marks[&key].as_u64()).unwrap_or(0) as usize;
            let (lines, cols) = (body.get("lines").and_then(|v| v.as_u64()).unwrap_or(10) as usize, body.get("cols").and_then(|v| v.as_u64()).unwrap_or(52) as usize);
            // frac: a place in the book as a fraction, for a page size that just changed
            let n = match (body.get("page").and_then(|v| v.as_u64()), body.get("frac").and_then(|v| v.as_f64())) {
                (Some(n), _) => n as usize,
                (None, Some(f)) => { let probe = manual::page_file(&p, &paths.data.join("manuals"), 0, lines, cols)?; let pages = probe["pages"].as_u64().unwrap_or(1).max(1) as f64; (f.clamp(0.0, 1.0) * (pages - 1.0)).round() as usize }
                _ => kept,
            };
            let out = manual::page_file(&p, &paths.data.join("manuals"), n, lines, cols)?;
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
            marks[key] = json!({ "page": out["page"], "pages": out["pages"], "when": now });
            write_json(&marks_file, &marks);
            Ok(out)
        }
        "books-info" => {
            // title, author and where each book was left, for the Books app's list
            let marks: Value = fs::read_to_string(paths.data.join("bookmarks.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(json!({}));
            let mut out = vec![];
            for p in body["paths"].as_array().into_iter().flatten().filter_map(|v| v.as_str()) {
                let pb = PathBuf::from(p);
                if !media_allowed(&pb) { continue; }
                let (title, author) = manual::info(&pb);
                let m = &marks[p];
                out.push(json!({ "path": p, "title": title, "author": author, "page": m["page"], "pages": m["pages"], "when": m["when"] }));
            }
            Ok(json!({ "books": out }))
        }
        _ => Err("unknown call".into()),
    }
}

/// state lock (serve() calls this before locking; api() does too, for the simulator).
fn api_media(paths: &Paths, name: &str, body: &Value) -> Res<Value> {
    match name {
        "media-list" => {
            let kind = s(body, "kind");
            let mut items = media_list(&kind);
            if kind == "music" {
                // what each file says about itself (title, artist, album, length), read once and kept
                let dir = paths.data.join("music-art");
                let _ = fs::create_dir_all(&dir);
                for it in items.iter_mut() {
                    let p = PathBuf::from(s(it, "path"));
                    let key = music_key(&p);
                    let cache = dir.join(format!("{key}.json"));
                    let info: tags::Info = match fs::read(&cache).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()) {
                        Some(v) if v.get("genre").is_some() => tags::Info { title: s(&v, "title"), artist: s(&v, "artist"), album: s(&v, "album"), genre: s(&v, "genre"), seconds: v["seconds"].as_u64().unwrap_or(0) as u32 },
                        _ => { let i = std::panic::catch_unwind(|| tags::info(&p)).unwrap_or_default(); let _ = fs::write(&cache, json!({ "title": i.title, "artist": i.artist, "album": i.album, "genre": i.genre, "seconds": i.seconds }).to_string()); i }
                    };
                    it["title"] = json!(info.title); it["artist"] = json!(info.artist); it["album"] = json!(info.album); it["genre"] = json!(info.genre); it["seconds"] = json!(info.seconds);
                }
                // playlists: .m3u files in the music folders, their lines resolved next to the file
                let mut playlists = vec![];
                for pl in media_list("playlists") {
                    let p = PathBuf::from(s(&pl, "path"));
                    let base = p.parent().map(Path::to_path_buf).unwrap_or_default();
                    let paths: Vec<String> = playlist_lines(&p).iter().map(String::as_str).filter(|l| !l.starts_with('#')).map(|l| { let q = Path::new(l); if q.is_absolute() { q.to_path_buf() } else { base.join(l) } })
                        .filter_map(|q| q.canonicalize().ok()).map(|q| q.to_string_lossy().trim_start_matches(r"\\?\").to_string()).collect();
                    playlists.push(json!({ "name": s(&pl, "name"), "paths": paths }));   // empty ones too, so they can be deleted
                }
                return Ok(json!({ "kind": kind, "items": items, "playlists": playlists, "history": music_history(&paths.data) }));
            }
            Ok(json!({ "kind": kind, "items": items }))
        }
        "music-status" => {
            if music_fake() { let v = fake_music_status(); music_note_played(&paths.data, v["path"].as_str().unwrap_or("")); return Ok(v); }
            if !music_running() { return Ok(json!({"running": false})); }
            let get = |p: &str| music_ipc(json!(["get_property", p])).unwrap_or(Value::Null);
            let path = get("path");
            music_note_played(&paths.data, path.as_str().unwrap_or(""));
            Ok(json!({ "running": true, "pause": get("pause"), "pos": get("time-pos"), "duration": get("duration"), "index": get("playlist-pos"), "path": path, "title": get("media-title") }))
        }
        _ => Err(format!("Unknown action: {}", name)),
    }
}


fn serve(server: tiny_http::Server, port: u16, token: String, state: Arc<Mutex<State>>, proxy: Option<EventLoopProxy<UserEvent>>) {
    let host_ok = format!("127.0.0.1:{}", port);
    if console() { auto_art(state.clone()); compact_art(state.clone()); }
    // the screen in a browser on the network, on or off as the shelf last left it
    if console() && sim().is_none() { let on = state.lock().unwrap().lib["settings"]["screenView"].as_bool().unwrap_or(false); screen::start(on); }
    // folders never change while running; read them once so file requests never wait on the library lock
    let dirs = {
        let st = state.lock().unwrap();
        (st.paths.app.clone(), st.paths.covers.clone(), st.paths.models.clone())
    };
    // every request gets its own thread, so images keep loading while a slow call (downloads, scans) runs
    for req in server.incoming_requests() {
        let (host_ok, token, state, proxy, dirs) = (host_ok.clone(), token.clone(), state.clone(), proxy.clone(), dirs.clone());
        std::thread::spawn(move || handle(req, &host_ok, &token, &state, proxy.as_ref(), &dirs));
    }
}

fn handle(mut req: tiny_http::Request, host_ok: &str, token: &str, state: &Arc<Mutex<State>>, proxy: Option<&EventLoopProxy<UserEvent>>, dirs: &(PathBuf, PathBuf, PathBuf)) {
    let host = req.headers().iter().find(|h| h.field.equiv("Host")).map(|h| h.value.as_str().to_string()).unwrap_or_default();
    if host != host_ok {
        respond(req, 403, "text/plain", b"forbidden".to_vec(), "no-store");
        return;
    }
    let raw = req.url().split('?').next().unwrap_or("/").to_string();
    let path = url_decode(&raw);

    if let Some(name) = path.strip_prefix("/api/") {
        let tok = req.headers().iter().find(|h| h.field.equiv("X-Launcher-Token")).map(|h| h.value.as_str().to_string()).unwrap_or_default();
        if *req.method() != tiny_http::Method::Post || tok != token {
            respond(req, 403, "application/json", br#"{"error":"forbidden"}"#.to_vec(), "no-store");
            return;
        }
        let mut body = String::new();
        let _ = req.as_reader().take(32 * 1024 * 1024).read_to_string(&mut body);
        let body: Value = serde_json::from_str(&body).unwrap_or_else(|_| json!({}));
        // system updates (handhelds): an update folder on a games card, staged for the next start
        if name == "update-check" || name == "update-apply" {
            let r: Result<Value, String> = (|| {
                let current = fs::read_to_string("/etc/cartridge-version").map(|v| v.trim().to_string()).unwrap_or_else(|_| "PC".into());
                let staged = Path::new("/flash/update/SYSTEM").exists();
                // cartridge-update/ on any card or stick (the simulator's pretend sticks too)
                let mut found: Vec<(String, PathBuf)> = vec![];
                for d in usb_drives() {
                    let u = d.join("cartridge-update");
                    if u.join("SYSTEM").exists() && u.join("SYSTEM.md5").exists() {
                        let v = fs::read_to_string(u.join("VERSION")).map(|v| v.trim().to_string()).unwrap_or_else(|_| "unknown".into());
                        found.push((v, u));
                    }
                }
                if name == "update-apply" {
                    let want = s(&body, "path");
                    let (v, dir) = found.into_iter().find(|(_, p)| p.to_string_lossy() == want).ok_or("That update is no longer there.")?;
                    if cfg!(windows) || sim().is_some() {
                        return Ok(json!({ "ok": true, "staged": v, "fake": true }));
                    }
                    let out = std::process::Command::new("sudo").args(["-n", "/usr/local/bin/cartridge-apply-update"]).arg(&dir).output().map_err(|e| e.to_string())?;
                    if !out.status.success() {
                        return Err(format!("Could not stage the update: {}", String::from_utf8_lossy(&out.stderr).trim()));
                    }
                    return Ok(json!({ "ok": true, "staged": v }));
                }
                Ok(json!({
                    "current": current, "staged": staged,
                    "found": found.iter().map(|(v, p)| json!({ "version": v, "path": p.to_string_lossy(), "same": *v == current })).collect::<Vec<_>>(),
                }))
            })();
            let (code, out) = match r { Ok(v) => (200, v), Err(e) => (400, json!({ "error": e })) };
            respond(req, code, "application/json; charset=utf-8", serde_json::to_vec(&out).unwrap(), "no-store");
            return;
        }
        // the handheld's hardware: battery, brightness, volume (hw.rs); made-up values on a PC
        if name == "hw-status" || name == "hw-set" {
            #[cfg_attr(not(target_os = "linux"), allow(unused_variables))]
            let fake = cfg!(not(target_os = "linux")) || sim().is_some();
            let r: Result<Value, String> = (|| {
                #[cfg(target_os = "linux")]
                if !fake && name == "hw-set" {
                    if let Some(b) = body.get("brightness").and_then(|v| v.as_i64()) { hw::set_brightness(b as i32)?; }
                    if let Some(v) = body.get("volume").and_then(|v| v.as_i64()) { hw::set_volume(v as i32)?; }
                }
                #[cfg(target_os = "linux")]
                return Ok(hw::status_json(fake));
                #[allow(unreachable_code)]
                Ok(json!({ "available": true, "battery": { "percent": 72, "charging": false }, "brightness": 80, "volume": 60, "fake": true }))
            })();
            let (code, out) = match r { Ok(v) => (200, v), Err(e) => (400, json!({ "error": e })) };
            respond(req, code, "application/json; charset=utf-8", serde_json::to_vec(&out).unwrap(), "no-store");
            return;
        }
        // the stick's RGB light ring (led.rs): the setting lives in config.json under "led"
        if name == "led-status" || name == "led-set" {
            let fake = cfg!(not(target_os = "linux")) || sim().is_some();
            let r: Result<Value, String> = (|| {
                let st = state.lock().unwrap();
                let mut cfg = read_json(&st.paths.cfg).unwrap_or_else(|| json!({}));
                let mut led = cfg.get("led").cloned().filter(|v| v.is_object()).unwrap_or_else(|| serde_json::from_str(led::DEFAULT).unwrap());
                if name == "led-set" {
                    for k in ["mode", "color"] { if let Some(v) = body.get(k).and_then(|v| v.as_str()) { led[k] = json!(v); } }
                    if let Some(b) = body.get("brightness").and_then(|v| v.as_i64()) { led["brightness"] = json!(b.clamp(0, 100)); }
                    cfg["led"] = led.clone();
                    write_json(&st.paths.cfg, &cfg);
                }
                let available = fake || led::available();
                let mut out = json!({ "available": available, "setting": led, "fake": fake });
                if !fake && available && name == "led-set" { match led::apply(&led) { Ok(d) => out["driver"] = d, Err(e) => out["error"] = json!(e) } }
                Ok(out)
            })();
            let (code, out) = match r { Ok(v) => (200, v), Err(e) => (400, json!({ "error": e })) };
            respond(req, code, "application/json; charset=utf-8", serde_json::to_vec(&out).unwrap(), "no-store");
            return;
        }
        // save sync with another shelf on the network, and updates over Wi-Fi: outside the state lock
        if name.starts_with("sync-") || name.starts_with("update-online") {
            let (data, games, current) = { let st = state.lock().unwrap(); (st.paths.data.clone(), sync_games(&st.lib), fs::read_to_string("/etc/cartridge-version").map(|v| v.trim().to_string()).unwrap_or_else(|_| "PC".into())) };
            let fake = cfg!(windows) || sim().is_some();
            let r: Result<Value, String> = (|| {
                match name {
                    "sync-start" => {
                        let state2 = state.clone();
                        let addr = sync::start(data.clone(), std::sync::Arc::new(move || sync_games(&state2.lock().unwrap().lib)));
                        Ok(json!({ "on": true, "address": addr, "code": sync::code() }))
                    }
                    "sync-status" => Ok(json!({ "on": sync::ON.load(Ordering::SeqCst), "address": sync::address(), "code": sync::code() })),
                    "sync-stop" => { sync::stop(); Ok(json!({ "ok": true })) }
                    "sync-run" => {
                        let r = sync::run(&data, &games, &s(&body, "address"), s(&body, "code").trim())?;
                        ART_KICK.store(true, Ordering::SeqCst);
                        Ok(r)
                    }
                    "update-online-start" => { ota::start(data, current, fake)?; Ok(ota::status()) }
                    "update-online-status" => Ok(ota::status()),
                    "update-online-apply" => {
                        let st = ota::status();
                        let dir = PathBuf::from(s(&st, "dir"));
                        if !dir.join("SYSTEM").exists() && !fake { return Err("Nothing downloaded yet".into()); }
                        let v = s(&st, "version");
                        if fake { return Ok(json!({ "ok": true, "staged": v, "fake": true })); }
                        let out = std::process::Command::new("sudo").args(["-n", "/usr/local/bin/cartridge-apply-update"]).arg(&dir).output().map_err(|e| e.to_string())?;
                        if !out.status.success() { return Err(format!("Could not stage the update: {}", String::from_utf8_lossy(&out.stderr).trim())); }
                        let _ = fs::remove_dir_all(&dir);
                        Ok(json!({ "ok": true, "staged": v }))
                    }
                    _ => Err("unknown".into()),
                }
            })();
            let (code, out) = match r { Ok(v) => (200, v), Err(e) => (400, json!({ "error": e })) };
            respond(req, code, "application/json; charset=utf-8", serde_json::to_vec(&out).unwrap(), "no-store");
            return;
        }
        // the port downloader (PortMaster's catalogue): network work, outside the state lock
        if name.starts_with("ports-") {
            let fake = cfg!(windows) || sim().is_some();
            let data = state.lock().unwrap().paths.data.clone();
            let r: Result<Value, String> = (|| {
                match name {
                    "ports-list" => {
                        let cat = ports::catalog(&data.join("ports.json"), fake)?;
                        let rtr = body.get("rtr").and_then(|v| v.as_bool()).unwrap_or(true);
                        let all = ports::list(&cat, &s(&body, "query"), rtr);
                        let offset = body.get("offset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                        Ok(json!({ "total": all.len(), "ports": all.iter().skip(offset).take(60).collect::<Vec<_>>() }))
                    }
                    "ports-install" => {
                        if ports::status()["busy"].as_bool() == Some(true) { return Err("A port is already being installed.".into()); }
                        let cat = ports::catalog(&data.join("ports.json"), fake)?;
                        let dir = ports_dir()?;
                        ports::install(cat, s(&body, "name"), dir, fake);
                        Ok(ports::status())
                    }
                    "ports-status" => {
                        let st = ports::status();
                        if st["done"].as_bool() == Some(true) && st["error"].as_str() == Some("") && !s(&st, "name").is_empty() { ART_KICK.store(true, Ordering::SeqCst); }
                        Ok(st)
                    }
                    _ => Err("unknown".into()),
                }
            })();
            let (code, out) = match r { Ok(v) => (200, v), Err(e) => (400, json!({ "error": e })) };
            respond(req, code, "application/json; charset=utf-8", serde_json::to_vec(&out).unwrap(), "no-store");
            return;
        }
        // RetroAchievements: the login happens here (password used once, the token kept in data/ra.json)
        if name.starts_with("ra-") {
            let data = state.lock().unwrap().paths.data.clone();
            let file = data.join("ra.json");
            let r: Result<Value, String> = (|| {
                match name {
                    "ra-status" => {
                        let v: Value = fs::read_to_string(&file).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(json!({}));
                        Ok(json!({ "user": v["user"] }))
                    }
                    "ra-logout" => { let _ = fs::remove_file(&file); Ok(json!({ "ok": true })) }
                    "ra-login" => {
                        let (user, pass) = (s(&body, "user"), s(&body, "password"));
                        if user.is_empty() || pass.is_empty() { return Err("User name and password, please.".into()); }
                        let url = format!("https://retroachievements.org/dorequest.php?r=login2&u={}&p={}", url_encode(&user), url_encode(&pass));
                        let b = http_get(&url, None).map_err(|e| format!("RetroAchievements: {e}"))?;
                        let v: Value = serde_json::from_slice(&b).map_err(|e| e.to_string())?;
                        if v["Success"].as_bool() != Some(true) { return Err(v["Error"].as_str().unwrap_or("Wrong user name or password").to_string()); }
                        let out = json!({ "user": v["User"].as_str().unwrap_or(&user), "token": v["Token"] });
                        fs::write(&file, serde_json::to_string_pretty(&out).unwrap()).map_err(|e| e.to_string())?;
                        Ok(json!({ "ok": true, "user": out["user"] }))
                    }
                    _ => Err("unknown".into()),
                }
            })();
            let (code, out) = match r { Ok(v) => (200, v), Err(e) => (400, json!({ "error": e })) };
            respond(req, code, "application/json; charset=utf-8", serde_json::to_vec(&out).unwrap(), "no-store");
            return;
        }
        // Bluetooth (handhelds): pairing takes a while, so it runs without holding the shelf's state
        if name.starts_with("bt-") {
            let fake = cfg!(windows) || sim().is_some();
            let mac = s(&body, "mac");
            let r = match name {
                "bt-list" => bt::list(fake),
                "bt-connect" => bt::connect(fake, &mac),
                "bt-disconnect" => bt::disconnect(fake, &mac),
                "bt-forget" => bt::forget(fake, &mac),
                _ => Err("unknown Bluetooth action".to_string()),
            };
            let (code, out) = match r { Ok(v) => (200, v), Err(e) => (400, json!({ "error": e })) };
            respond(req, code, "application/json; charset=utf-8", serde_json::to_vec(&out).unwrap(), "no-store");
            return;
        }
        // copying games over Wi-Fi: the page on port 47901, on while the shelf shows its screen
        // the screen view page: on or off, and its address
        if name.starts_with("screen-") {
            let r: Result<Value, String> = (|| {
                match name {
                    "screen-set" => {
                        let on = body.get("on").and_then(|v| v.as_bool()).unwrap_or(false);
                        screen::ON.store(on, Ordering::SeqCst);
                        let mut st = state.lock().unwrap();
                        st.lib["settings"]["screenView"] = json!(on);
                        write_json(&st.paths.lib, &st.lib);
                        Ok(json!({ "on": on, "address": screen::address() }))
                    }
                    "screen-status" => Ok(json!({ "on": screen::ON.load(Ordering::SeqCst), "address": screen::address() })),
                    _ => Err("unknown".into()),
                }
            })();
            let (code, out) = match r { Ok(v) => (200, v), Err(e) => (400, json!({ "error": e })) };
            respond(req, code, "application/json; charset=utf-8", serde_json::to_vec(&out).unwrap(), "no-store");
            return;
        }
        if name.starts_with("upload-") {
            let r: Result<Value, String> = (|| {
                match name {
                    "upload-start" => {
                        let dir = console_roms().ok_or("no games folder")?;
                        let addr = upload::start(dir, std::sync::Arc::new(|| { UPLOADED.store(true, Ordering::SeqCst); ART_KICK.store(true, Ordering::SeqCst); }));
                        Ok(json!({ "address": addr, "code": upload::code(), "on": upload::ON.load(Ordering::SeqCst) }))
                    }
                    "upload-status" => {
                        if UPLOADED.swap(false, Ordering::SeqCst) {
                            let mut st = state.lock().unwrap();
                            let _ = import_roms(&mut st);
                        }
                        Ok(json!({ "address": upload::address(), "code": upload::code(), "on": upload::ON.load(Ordering::SeqCst) }))
                    }
                    "upload-stop" => { upload::stop(); Ok(json!({ "ok": true })) }
                    _ => Err("unknown".into()),
                }
            })();
            let (code, out) = match r { Ok(v) => (200, v), Err(e) => (400, json!({ "error": e })) };
            respond(req, code, "application/json; charset=utf-8", serde_json::to_vec(&out).unwrap(), "no-store");
            return;
        }
        // Wi-Fi settings (handhelds): can take seconds, so they run without holding the shelf's state
        if name.starts_with("wifi-") {
            let fake = cfg!(windows) || sim().is_some();
            let pass = s(&body, "passphrase");
            let r = match name {
                "wifi-list" => wifi::list(fake),
                "wifi-connect" => { let r = wifi::connect(fake, &s(&body, "name"), Some(pass.as_str()).filter(|p| !p.is_empty())); if r.is_ok() { ART_RETRY.store(true, Ordering::SeqCst); ART_KICK.store(true, Ordering::SeqCst); } r }
                "wifi-disconnect" => wifi::disconnect(fake),
                "wifi-forget" => wifi::forget(fake, &s(&body, "name")),
                _ => Err("unknown Wi-Fi action".to_string()),
            };
            let (code, out) = match r { Ok(v) => (200, v), Err(e) => (400, json!({ "error": e })) };
            respond(req, code, "application/json; charset=utf-8", serde_json::to_vec(&out).unwrap(), "no-store");
            return;
        }
        if name == "media-list" || name == "music-status" || name == "read" || name == "books-info" {
            let paths = state.lock().unwrap().paths.clone();
            let (code, out) = match (if name == "read" || name == "books-info" { api_books(&paths, name, &body) } else { api_media(&paths, name, &body) }) { Ok(v) => (200, v), Err(e) => (400, json!({ "error": e })) };
            respond(req, code, "application/json; charset=utf-8", serde_json::to_vec(&out).unwrap(), "no-store");
            return;
        }
        let mut st = state.lock().unwrap();
        let (code, out) = match api(&mut st, name, &body, proxy) {
            Ok(v) => (200, v),
            Err(e) => {
                log(&st.paths, &format!("api {} failed: {}", name, e));
                (400, json!({"error": e}))
            }
        };
        drop(st);
        respond(req, code, "application/json; charset=utf-8", serde_json::to_vec(&out).unwrap(), "no-store");
        return;
    }

    // /padstate/<token>?since=<n>: the handheld's own buttons (see pad.rs), long-polled by app/console-pad.js
    if let Some(rest) = path.strip_prefix("/padstate/") {
        if rest != token {
            respond(req, 403, "text/plain", b"forbidden".to_vec(), "no-store");
            return;
        }
        let since = req.url().split("since=").nth(1).and_then(|v| v.split('&').next()).and_then(|v| v.parse().ok()).unwrap_or(u64::MAX);
        let body = pad::wait_json(since);
        respond(req, 200, "application/json", body.into_bytes(), "no-store");
        return;
    }

    // /store/<token>/<area>/<file>: player data on disk (save states, screenshots, player settings).
    // GET reads, POST writes the raw body, DELETE removes.
    if let Some(rest) = path.strip_prefix("/store/") {
        let parts: Vec<&str> = rest.splitn(3, '/').collect();
        let name_ok = |n: &str| !n.is_empty() && n.len() < 120 && !n.starts_with('.')
            && n.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c));
        if parts.len() != 3 || parts[0] != token || !STORE_AREAS.contains(&parts[1]) || !name_ok(parts[2]) {
            respond(req, 403, "text/plain", b"forbidden".to_vec(), "no-store");
            return;
        }
        let dir = state.lock().unwrap().paths.data.join(parts[1]);
        let file = dir.join(parts[2]);
        match req.method() {
            tiny_http::Method::Post => {
                let mut body = Vec::new();
                let _ = req.as_reader().take(96 * 1024 * 1024).read_to_end(&mut body);
                let ok = fs::create_dir_all(&dir).is_ok() && fs::write(&file, body).is_ok();
                respond(req, if ok { 200 } else { 500 }, "text/plain", if ok { b"ok".to_vec() } else { b"write failed".to_vec() }, "no-store");
            }
            tiny_http::Method::Delete => {
                let _ = fs::remove_file(&file);
                respond(req, 200, "text/plain", b"ok".to_vec(), "no-store");
            }
            _ => match fs::read(&file) {
                Ok(b) => respond(req, 200, mime(&file), b, "no-store"),
                Err(_) => respond(req, 404, "text/plain", b"not found".to_vec(), "no-store"),
            },
        }
        return;
    }

    let (app_dir, covers_dir, models_dir) = dirs;

    if path == "/" || path == "/index.html" {
        let html = fs::read_to_string(app_dir.join("index.html")).unwrap_or_default().replace("__TOKEN__", token);
        respond(req, 200, "text/html; charset=utf-8", html.into_bytes(), "no-cache");
    } else if let Some(rest) = path.strip_prefix("/rom/") {
        // /rom/<token>/<gameId>/<file name> - only ROMs on the shelf can be read
        let parts: Vec<&str> = rest.splitn(3, '/').collect();
        let file = if parts.len() >= 2 && parts[0] == token {
            let st = state.lock().unwrap();
            st.lib["games"].as_array().unwrap().iter().find(|g| s(g, "id") == parts[1] && s(g, "type") == "rom").map(|g| PathBuf::from(s(g, "path")))
        } else {
            None
        };
        match file.and_then(|f| fs::read(f).ok()) {
            Some(b) => respond(req, 200, "application/octet-stream", b, "no-store"),
            None => respond(req, 404, "text/plain", b"not found".to_vec(), "no-store"),
        }
    } else if let Some(rest) = path.strip_prefix("/rom-patch/") {
        // /rom-patch/<token>/<gameId>: the .ips / .bps next to the game, if any (the web player applies it)
        let parts: Vec<&str> = rest.splitn(3, '/').collect();
        let rom = if parts.len() >= 2 && parts[0] == token {
            let st = state.lock().unwrap();
            st.lib["games"].as_array().unwrap().iter().find(|g| s(g, "id") == parts[1] && s(g, "type") == "rom").map(|g| PathBuf::from(s(g, "path")))
        } else { None };
        let patch = rom.and_then(|r| {
            let (dir, stem, full) = (r.parent()?.to_path_buf(), r.file_stem()?.to_string_lossy().to_string(), r.file_name()?.to_string_lossy().to_string());
            [format!("{stem}.ips"), format!("{stem}.bps"), format!("{full}.ips"), format!("{full}.bps"), format!("{stem}.IPS"), format!("{stem}.BPS")].iter().map(|n| dir.join(n)).find(|p| p.is_file())
        });
        match patch.and_then(|p| fs::read(p).ok()) {
            Some(b) => respond(req, 200, "application/octet-stream", b, "no-store"),
            None => respond(req, 404, "text/plain", b"no patch".to_vec(), "no-store"),
        }
    } else if let Some(rest) = path.strip_prefix("/models/") {
        let mut dirs = vec![models_dir.clone()];
        if let Some(r) = console_roms() { dirs.push(r.join("models")); }
        for u in usb_drives() { dirs.push(u.join("models")); }
        match dirs.iter().find_map(|d| safe_join(d, rest).and_then(|p| fs::read(&p).ok().map(|b| (b, p)))) {
            Some((b, p)) => respond(req, 200, mime(&p), b, "no-cache"),
            None => respond(req, 404, "text/plain", b"not found".to_vec(), "no-store"),
        }
    } else if let Some(rest) = path.strip_prefix("/pi-boot/") {
        // the console boot screen (logo, chime): the simulator shows it at start
        let dir = app_dir.parent().map(|p| p.join("pi").join("files").join("plymouth")).unwrap_or_default();
        match safe_join(&dir, rest).and_then(|p| fs::read(&p).ok().map(|b| (b, p))) {
            Some((b, p)) => respond(req, 200, mime(&p), b, "no-cache"),
            None => respond(req, 404, "text/plain", b"not found".to_vec(), "no-store"),
        }
    } else if let Some(rest) = path.strip_prefix("/covers/shots/") {
        // screenshots standing in as covers (data/shots/<id>/<file>)
        let shots = state.lock().unwrap().paths.data.join("shots");
        match safe_join(&shots, rest).and_then(|p| fs::read(&p).ok().map(|b| (b, p))) {
            Some((b, p)) => respond(req, 200, mime(&p), b, "max-age=86400"),
            None => respond(req, 404, "text/plain", b"not found".to_vec(), "no-store"),
        }
    } else if let Some(rest) = path.strip_prefix("/covers/media/") {
        // a picture from the games card (its path hex-encoded by media-pic)
        match hex_dec(rest).map(PathBuf::from).filter(|p| media_allowed(p)).and_then(|p| fs::read(&p).ok().map(|b| (b, p))) {
            Some((b, p)) => respond(req, 200, mime(&p), b, "no-cache"),
            None => respond(req, 404, "text/plain", b"not found".to_vec(), "no-store"),
        }
    } else if let Some(rest) = path.strip_prefix("/music-art/") {
        // /music-art/<token>?p=<file>: the cover inside a music file on the cards, kept once extracted
        let p = req.url().split("p=").nth(1).map(|v| url_decode(v.split('&').next().unwrap_or(""))).unwrap_or_default();
        let pb = PathBuf::from(&p);
        if rest != token || !media_allowed(&pb) {
            respond(req, 403, "text/plain", b"forbidden".to_vec(), "no-store");
            return;
        }
        let data_dir = state.lock().unwrap().paths.data.clone();
        match music_art(&data_dir, &pb) {
            Some((bytes, kind)) => respond(req, 200, kind, bytes, "max-age=31536000, immutable"),
            None => respond(req, 404, "text/plain", b"no picture".to_vec(), "max-age=3600"),
        }
    } else if let Some(rest) = path.strip_prefix("/book-cover/") {
        // /book-cover/<token>?p=<file>: a book's cover, made once from the book itself
        let p = req.url().split("p=").nth(1).map(|v| url_decode(v.split('&').next().unwrap_or(""))).unwrap_or_default();
        let pb = PathBuf::from(&p);
        if rest != token || !media_allowed(&pb) {
            respond(req, 403, "text/plain", b"forbidden".to_vec(), "no-store");
            return;
        }
        let data_dir = state.lock().unwrap().paths.data.clone();
        match manual::cover(&pb, &data_dir.join("manuals")) {
            Some(bytes) => respond(req, 200, "image/jpeg", bytes, "max-age=86400"),
            None => respond(req, 404, "text/plain", b"no cover".to_vec(), "max-age=3600"),
        }
    } else if let Some(rest) = path.strip_prefix("/thumb/") {
        // /thumb/<token>?u=<url>: a SteamGridDB thumbnail fetched for the console's own shelf, which has no
        // TLS of its own; only SteamGridDB's image servers
        let u = req.url().split("u=").nth(1).map(|v| url_decode(v.split('&').next().unwrap_or(""))).unwrap_or_default();
        let host = u.strip_prefix("https://").and_then(|r| r.split(['/', '?', '#', '@', '\\', ':']).next()).unwrap_or("");
        if rest != token || !(host == "steamgriddb.com" || host.ends_with(".steamgriddb.com")) {
            respond(req, 403, "text/plain", b"forbidden".to_vec(), "no-store");
            return;
        }
        match http_get(&u, None) {
            Ok(b) => respond(req, 200, "application/octet-stream", b, "max-age=86400"),
            Err(_) => respond(req, 502, "text/plain", b"no image".to_vec(), "no-store"),
        }
    } else if let Some(rest) = path.strip_prefix("/covers/") {
        // (pages/<book>/<n>.jpg: a picture book's pages, kept beside the manuals' text)
        let target = match rest.strip_prefix("pages/") {
            // a page not made yet (the shelf reads ahead by URL) is drawn now
            Some(r) => { let data = state.lock().unwrap().paths.data.clone(); safe_join(&data.join("manuals").join("pages"), r).or_else(|| manual::page_image(&data.join("manuals"), r)) }
            None => safe_join(&covers_dir, rest),
        };
        match target.and_then(|p| fs::read(&p).ok().map(|b| (b, p))) {
            Some((b, p)) => respond(req, 200, mime(&p), b, "max-age=31536000, immutable"),
            None => respond(req, 404, "text/plain", b"not found".to_vec(), "no-store"),
        }
    } else {
        match safe_join(&app_dir, &path) .and_then(|p| fs::read(&p).ok().map(|b| (b, p))) {
            Some((b, p)) => respond(req, 200, mime(&p), b, "no-cache"),
            None => respond(req, 404, "text/plain", b"not found".to_vec(), "no-store"),
        }
    }
}

// ====================================================================== main
fn find_root() -> PathBuf {
    let exe = std::env::current_exe().unwrap_or_default();
    let mut d = exe.parent().map(Path::to_path_buf);
    while let Some(p) = d {
        if p.join("app").join("index.html").exists() {
            return p;
        }
        d = p.parent().map(Path::to_path_buf);
    }
    std::env::current_dir().unwrap_or_default()
}

#[cfg(windows)]
fn window_icon() -> Option<Icon> {
    let rgba = include_bytes!("../icon.rgba").to_vec();
    Icon::from_rgba(rgba, 64, 64).ok()
}

fn main() {
    pad::start();
    #[cfg(target_os = "linux")]
    if sim().is_none() { hw::start(|| EMU_RUNNING.load(Ordering::SeqCst)); }
    // `--root <dir>`: where app/ and data/ are (the Android app passes its own files folder)
    let argv: Vec<String> = std::env::args().collect();
    let root = argv.iter().position(|a| a == "--root").and_then(|i| argv.get(i + 1)).map(PathBuf::from).unwrap_or_else(find_root);
    // `--console-sim`: the Raspberry Pi console, simulated on this PC (its own games, sticks and saves)
    if std::env::args().any(|a| a == "--console-sim") {
        let r = root.join("console-sim");
        for d in ["data", "roms", "usb-sticks"] { let _ = fs::create_dir_all(r.join(d)); }
        // a first pretend stick to fill (copy ROMs into it, then plug it in from the Simulator menu)
        if fs::read_dir(r.join("usb-sticks")).map(|mut x| x.next().is_none()).unwrap_or(true) {
            let _ = fs::create_dir_all(r.join("usb-sticks").join("Stick 1"));
        }
        let _ = SIM_ROOT.set(r);
    }
    let data = sim().map(|r| r.join("data")).unwrap_or_else(|| root.join("data"));
    let paths = Paths {
        app: root.join("app"),
        // Android: models live in normal storage (CartridgeShelf/models) so you can copy them in yourself
        models: if cfg!(target_os = "android") { PathBuf::from("/storage/emulated/0/CartridgeShelf/models") } else { root.join("models") },
        covers: data.join("covers"),
        lib: data.join("library.json"),
        cfg: data.join("config.json"),
        data: data.clone(),
    };
    let _ = fs::create_dir_all(&paths.covers);
    let _ = fs::create_dir_all(&paths.models);
    let mut cfg = config(&paths);
    if sim().is_none() { detect_emulators(&mut cfg); }
    write_json(&paths.cfg, &cfg);
    // the stick light, as it was last set
    #[cfg(target_os = "linux")]
    if sim().is_none() && led::available() {
        let led = cfg.get("led").cloned().filter(|v| v.is_object()).unwrap_or_else(|| serde_json::from_str(led::DEFAULT).unwrap());
        match led::apply(&led) { Ok(d) => eprintln!("stick light: {}", d), Err(e) => eprintln!("stick light: {e}") }
    }
    #[cfg_attr(not(windows), allow(unused_variables))]
    let fullscreen = cfg["fullscreen"].as_bool().unwrap_or(true);
    let (lib, first_run) = load_library(&paths);
    log(&paths, "starting");

    // dev mode: `cartridge-shelf.exe --serve 47900` serves the UI on that port with no window,
    // so it can be opened in a normal browser while working on the frontend
    let args: Vec<String> = std::env::args().collect();
    // the console (Linux) always runs this way, with Chromium in kiosk mode showing the page
    let serve_at = args.iter().position(|a| a == "--serve").map(|i| args.get(i + 1).and_then(|p| p.parse().ok()).unwrap_or(47900u16));
    if serve_at.is_some() || cfg!(not(windows)) {
        let port = serve_at.unwrap_or(47900);
        let server = tiny_http::Server::http(format!("127.0.0.1:{}", port)).expect("port in use");
        let token = uuid::Uuid::new_v4().simple().to_string();
        println!("Cartridge Shelf {} on http://127.0.0.1:{}/", if console() { "console" } else { "dev server" }, port);
        let state = Arc::new(Mutex::new(State { paths, lib, first_run, sgdb_cache: HashMap::new() }));
        serve(server, port, token, state, None);
        return;
    }

    #[cfg(windows)]
    {
    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();

    let server = tiny_http::Server::http("127.0.0.1:0").expect("could not open a local port");
    let port = server.server_addr().to_ip().map(|a| a.port()).unwrap_or(0);
    let token = uuid::Uuid::new_v4().simple().to_string();
    let state = Arc::new(Mutex::new(State { paths, lib, first_run, sgdb_cache: HashMap::new() }));
    {
        let (state, proxy, token) = (state.clone(), proxy.clone(), token.clone());
        std::thread::spawn(move || serve(server, port, token, state, Some(proxy)));
    }

    let window = WindowBuilder::new()
        .with_title(if sim().is_some() { "Cartridge Shelf console (simulator)" } else { "Cartridge Shelf" })
        .with_inner_size(if sim().is_some() { LogicalSize::new(1280.0, 720.0) } else { LogicalSize::new(1600.0, 900.0) })
        .with_min_inner_size(LogicalSize::new(960.0, 600.0))
        .with_window_icon(window_icon())
        .with_fullscreen(if fullscreen && sim().is_none() { Some(Fullscreen::Borderless(None)) } else { None })
        .build(&event_loop)
        .expect("window");
    {
        use tao::platform::windows::WindowExtWindows;
        OUR_HWND.store(window.hwnd() as isize, Ordering::SeqCst);
    }

    // let sounds play before the first click
    unsafe { std::env::set_var("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS", "--autoplay-policy=no-user-gesture-required") };
    let mut web_ctx = WebContext::new(Some(data.join("webview")));
    let ipc_proxy = proxy.clone();
    let webview = WebViewBuilder::new_with_web_context(&mut web_ctx)
        .with_url(format!("http://127.0.0.1:{}/{}", port, if sim().is_some() { "?console=1&sim=1" } else { "" }))
        .with_devtools(cfg!(debug_assertions))
        .with_background_color((11, 10, 20, 255))
        .with_ipc_handler(move |req| {
            let ev = match req.body().as_str() {
                "quit" => Some(UserEvent::Quit),
                "fullscreen" => Some(UserEvent::ToggleFullscreen),
                _ => None,
            };
            if let Some(e) = ev {
                let _ = ipc_proxy.send_event(e);
            }
        })
        .build(&window)
        .expect("webview");

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        let _ = &webview;
        match event {
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } | Event::UserEvent(UserEvent::Quit) => {
                *control_flow = ControlFlow::Exit;
            }
            Event::WindowEvent { event: WindowEvent::Resized(_), .. } => {
                let e = EMU_HWND.load(Ordering::SeqCst);
                if e != 0 { win::fit(e, OUR_HWND.load(Ordering::SeqCst)); }
            }
            Event::UserEvent(UserEvent::ToggleFullscreen) => {
                let fs_now = window.fullscreen().is_some();
                window.set_fullscreen(if fs_now { None } else { Some(Fullscreen::Borderless(None)) });
            }
            _ => {}
        }
    });
}
}
