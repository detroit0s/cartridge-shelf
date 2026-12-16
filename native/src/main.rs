// Cartridge Shelf - native app.
// A native window (tao) with an embedded WebView2 (wry) that shows the UI in app/.
// A tiny local HTTP server (127.0.0.1 only, random port, per-run token) serves the UI,
// cover art and ROMs, and answers the /api/* calls from the UI.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod pack;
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
use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy},
    window::{Fullscreen, Icon, WindowBuilder},
};
use wry::{WebContext, WebViewBuilder};

#[derive(Debug, Clone)]
enum UserEvent {
    Quit,
    ToggleFullscreen,
}

#[derive(Clone)]
struct Paths {
    app: PathBuf,
    /// consoles this copy may play (from edition.json next to the program); empty = all
    only: Vec<String>,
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

fn write_json(p: &Path, v: &Value) {
    if let Ok(s) = serde_json::to_string_pretty(v) {
        let _ = fs::write(p, s);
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
    let k = k.trim().to_string();
    if k.is_empty() { None } else { Some(k) }
}

fn load_library(paths: &Paths) -> (Value, bool) {
    let first = !paths.lib.exists();
    let mut lib = read_json(&paths.lib).unwrap_or_else(|| json!({}));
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
    let name = format!("{}-{}-{}.{}", s(g, "id"), kind, ticks(), ext);
    fs::write(paths.covers.join(&name), bytes).map_err(|e| e.to_string())?;
    let old = s(g, kind);
    if !old.is_empty() {
        let _ = fs::remove_file(paths.covers.join(old));
    }
    g[kind] = json!(name);
    Ok(())
}

// ====================================================================== Steam
#[cfg(windows)]
fn steam_path() -> Option<PathBuf> {
    use winreg::{enums::HKEY_CURRENT_USER, RegKey};
    let k = RegKey::predef(HKEY_CURRENT_USER).open_subkey("Software\\Valve\\Steam").ok()?;
    let p: String = k.get_value("SteamPath").ok()?;
    Some(PathBuf::from(p.replace('/', "\\")))
}

#[cfg(not(windows))]
fn steam_path() -> Option<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME")?);
    [home.join("Library/Application Support/Steam"), home.join(".steam/steam"), home.join(".local/share/Steam")]
        .into_iter()
        .find(|p| p.join("steamapps").is_dir())
}

fn steam_games() -> Vec<(String, String)> {
    let Some(steam) = steam_path() else { return vec![] };
    let mut libs = vec![steam.clone()];
    let path_re = Regex::new(r#""path"\s+"([^"]+)""#).unwrap();
    if let Ok(t) = fs::read_to_string(steam.join("steamapps").join("libraryfolders.vdf")) {
        for c in path_re.captures_iter(&t) {
            let p = PathBuf::from(if cfg!(windows) { c[1].replace("\\\\", "\\") } else { c[1].to_string() });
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
    RomSys { key: "vb", ext: &["vb", "vboy"], folders: &["vb", "virtual boy", "virtualboy", "nintendo virtual boy"], thumbs: "Nintendo - Virtual Boy" },
    RomSys { key: "nds", ext: &["nds"], folders: &["nds", "ds", "nintendo ds"], thumbs: "Nintendo - Nintendo DS" },
    RomSys { key: "3ds", ext: &["3ds", "cia", "cci", "cxi"], folders: &["3ds", "nintendo 3ds"], thumbs: "Nintendo - Nintendo 3DS" },
    RomSys { key: "gc", ext: &["gcm", "gcz"], folders: &["gc", "gcn", "gamecube", "nintendo gamecube"], thumbs: "Nintendo - GameCube" },
    RomSys { key: "wii", ext: &["wbfs", "wad"], folders: &["wii", "nintendo wii"], thumbs: "Nintendo - Wii" },
    RomSys { key: "wiiu", ext: &["wux", "wud", "wua", "rpx"], folders: &["wiiu", "wii u", "nintendo wii u"], thumbs: "Nintendo - Wii U" },
];

// systems that are played in an external emulator (too big / heavy for the built-in one)
const EXTERNAL: &[&str] = &["3ds", "gc", "wii", "wiiu"];

// which emulator program runs each external system (names to look for in Start-menu / desktop shortcuts)
#[cfg_attr(not(windows), allow(dead_code))]
const EMU_NAMES: &[(&str, &[&str])] = &[
    ("wiiu", &["cemu"]),
    ("gc", &["dolphin"]),
    ("wii", &["dolphin"]),
    ("3ds", &["azahar", "citra", "lime3ds", "mandarine"]),
];

/// Emulators shipped with Cartridge Shelf (the installer puts them in "emulators" next to the
/// program) are used for any console whose configured emulator is missing.
fn bundled_emulators(root: &Path, cfg: &mut Value) {
    let exe = if cfg!(windows) { ".exe" } else { "" };
    for (sys, dir, name) in [("3ds", "Azahar", "azahar"), ("gc", "Dolphin", "Dolphin"), ("wii", "Dolphin", "Dolphin"), ("wiiu", "Cemu", "Cemu")] {
        let have = cfg["emulators"][sys].as_str().map(|p| Path::new(p).exists()).unwrap_or(false);
        let p = root.join("emulators").join(dir).join(format!("{name}{exe}"));
        if !have && p.exists() {
            cfg["emulators"][sys] = json!(p.to_string_lossy());
        }
    }
}

#[cfg(not(windows))]
fn detect_emulators(_cfg: &mut Value) -> bool {
    false
}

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
static EMU_ERROR: Mutex<Option<String>> = Mutex::new(None); // why the emulator was stopped, for the shelf to show

// elsewhere the emulator just runs in its own window; it is closed by stopping the process
#[cfg(not(windows))]
#[allow(dead_code)]
mod win {
    pub fn windows_of(_pid: u32) -> Vec<(isize, i64)> { vec![] }
    pub fn fit(_child: isize, _parent: isize) {}
    pub fn client_size(_w: isize) -> (i32, i32) { (0, 0) }
    pub fn refit(_child: isize, _parent: isize) {}
    pub fn title(_w: isize) -> String { String::new() }
    pub fn is_front(_w: isize) -> bool { false }
    pub fn front(_w: isize) {}
    pub fn close(_w: isize) {}
    pub fn key_down(_vk: i32) -> bool { false }
    pub fn pad_exit_combo() -> bool { false }
}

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

    pub fn title(w: isize) -> String {
        let mut buf = [0u16; 512];
        let n = unsafe { GetWindowTextW(h(w), buf.as_mut_ptr(), buf.len() as i32) };
        String::from_utf16_lossy(&buf[..n.max(0) as usize])
    }

    fn rect(w: isize) -> RECT {
        let mut r: RECT = unsafe { std::mem::zeroed() };
        unsafe { GetWindowRect(h(w), &mut r) };
        r
    }

    // the launcher's drawing area in screen coordinates
    fn client_screen(w: isize) -> RECT {
        let (cw, chh) = client_size(w);
        let mut p = windows_sys::Win32::Foundation::POINT { x: 0, y: 0 };
        unsafe { windows_sys::Win32::Graphics::Gdi::ClientToScreen(h(w), &mut p) };
        RECT { left: p.x, top: p.y, right: p.x + cw, bottom: p.y + chh }
    }

    /// Makes the emulator's game window part of the launcher: owned by it (so it always sits
    /// on top of the shelf and goes away with it), without borders, exactly over the shelf.
    /// It stays a window of its own, so it keeps the keyboard and controller focus.
    /// An emulator already running fullscreen over the shelf is left as it is.
    pub fn fit(child: isize, parent: isize) {
        if parent == 0 {
            return;
        }
        let pr = client_screen(parent);
        let cr = rect(child);
        unsafe { SetWindowLongPtrW(h(child), GWLP_HWNDPARENT, parent) };
        let covers = cr.left <= pr.left && cr.top <= pr.top && cr.right >= pr.right && cr.bottom >= pr.bottom;
        if covers {
            return;
        }
        unsafe {
            let style = GetWindowLongPtrW(h(child), GWL_STYLE) as u32;
            let style = (style & !(WS_CAPTION | WS_THICKFRAME | WS_MINIMIZEBOX | WS_MAXIMIZEBOX | WS_SYSMENU)) | WS_POPUP | WS_VISIBLE;
            SetWindowLongPtrW(h(child), GWL_STYLE, style as isize);
            let ex = GetWindowLongPtrW(h(child), GWL_EXSTYLE) as u32;
            SetWindowLongPtrW(h(child), GWL_EXSTYLE, (ex & !(WS_EX_APPWINDOW | WS_EX_WINDOWEDGE | WS_EX_CLIENTEDGE | WS_EX_DLGMODALFRAME)) as isize);
            SetWindowPos(h(child), HWND_TOP, pr.left, pr.top, pr.right - pr.left, pr.bottom - pr.top, SWP_SHOWWINDOW | SWP_FRAMECHANGED);
        }
    }

    pub fn front(w: isize) {
        unsafe {
            ShowWindow(h(w), SW_SHOW);
            // Windows only lets the foreground app hand over the foreground; a tap of Alt
            // (no key effect) lifts that lock when the launcher has just lost it
            if SetForegroundWindow(h(w)) == 0 {
                use windows_sys::Win32::UI::Input::KeyboardAndMouse::{keybd_event, KEYEVENTF_KEYUP, VK_MENU};
                keybd_event(VK_MENU as u8, 0, 0, 0);
                keybd_event(VK_MENU as u8, 0, KEYEVENTF_KEYUP, 0);
                SetForegroundWindow(h(w));
            }
        }
    }
    pub fn is_front(w: isize) -> bool { unsafe { GetForegroundWindow() as isize == w } }

    // the shelf moved or changed size: a game window we placed follows it
    pub fn refit(child: isize, parent: isize) {
        if parent == 0 { return; }
        let style = unsafe { GetWindowLongPtrW(h(child), GWL_STYLE) } as u32;
        if style & WS_CAPTION != 0 { return; } // not one we placed (its own fullscreen)
        let pr = client_screen(parent);
        unsafe { SetWindowPos(h(child), HWND_TOP, pr.left, pr.top, pr.right - pr.left, pr.bottom - pr.top, SWP_NOACTIVATE) };
    }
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
    *EMU_ERROR.lock().unwrap() = None;
    EMU_HWND.store(0, Ordering::SeqCst);
    std::thread::spawn(move || watch_emulator(pid));
    Ok(())
}

/// 3DS games use the same screen layout as DS games (the "DS screens" option in the game menu,
/// saved in data/player/settings.json): it's written into Azahar's settings just before it starts.
fn azahar_layout(emu: &Path, data: &Path) {
    let opts = read_json(&data.join("player").join("settings.json")).map(|v| v["options"].clone()).unwrap_or(Value::Null);
    let layout = opts["dsLayout"].as_str().unwrap_or("stacked").to_string();
    let swap = opts["dsSwap"].as_bool().unwrap_or(false);
    // the portable copy keeps its settings in user\, an installed one in %APPDATA%\Azahar
    let dir = emu.parent().map(|d| d.join("user")).filter(|d| d.is_dir()).or_else(|| {
        std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("Azahar"))
    });
    let Some(file) = dir.map(|d| d.join("config").join("qt-config.ini")) else { return };
    let mut keys: Vec<(&str, String)> = vec![("swap_screen", swap.to_string())];
    match layout.as_str() {
        "side" => keys.push(("layout_option", "3".into())),
        "single" => keys.push(("layout_option", "1".into())),
        "big-side" => {
            // Azahar's own "large screen": the big one, the small one beside it at the top
            keys.extend([("layout_option", "2".into()), ("large_screen_proportion", "2".into()), ("small_screen_position", "0".into())]);
        }
        "big" => {
            // big screen in the middle of the window at twice the size of the small one, which
            // sits on its right: a custom layout in pixels, sized to the shelf's window
            let (w, hgt) = win::client_size(OUR_HWND.load(Ordering::SeqCst));
            let (w, hgt) = if w > 0 && hgt > 0 { (w as f64, hgt as f64) } else { (1920.0, 1080.0) };
            // top screen 400 x 240, bottom 320 x 240
            let (big, small) = if swap { ((320.0, 240.0), (400.0, 240.0)) } else { ((400.0, 240.0), (320.0, 240.0)) };
            let u = (w / (2.0 * big.0 + 2.0 * small.0)).min(hgt / (2.0 * big.1));
            let (bw, bh) = (2.0 * big.0 * u, 2.0 * big.1 * u);
            let (bx, by) = ((w - bw) / 2.0, (hgt - bh) / 2.0);
            let (sx, sw, sh) = (bx + bw, small.0 * u, small.1 * u);
            let rect = |x: f64, y: f64, rw: f64, rh: f64| [x.round() as i64, y.round() as i64, rw.round() as i64, rh.round() as i64];
            let (top, bottom) = if swap { (rect(sx, by, sw, sh), rect(bx, by, bw, bh)) } else { (rect(bx, by, bw, bh), rect(sx, by, sw, sh)) };
            keys = vec![("swap_screen", "false".into()), ("layout_option", "6".into())];
            const NAMES: [&str; 8] = ["custom_top_x", "custom_top_y", "custom_top_width", "custom_top_height",
                "custom_bottom_x", "custom_bottom_y", "custom_bottom_width", "custom_bottom_height"];
            for (k, v) in NAMES.iter().zip(top.iter().chain(bottom.iter())) {
                keys.push((k, v.to_string()));
            }
        }
        _ => keys.push(("layout_option", "0".into())),
    }
    let text = std::fs::read_to_string(&file).unwrap_or_default();
    let out = ini_set(&text, "Layout", &keys);
    if let Some(p) = file.parent() {
        let _ = std::fs::create_dir_all(p);
    }
    let _ = std::fs::write(&file, out);
}

/// Sets keys in one [section] of a Qt .ini file (and their "\default" twins to false, the way
/// Qt-based emulators mark a changed value), keeping every other line as it was.
fn ini_set(text: &str, section: &str, keys: &[(&str, String)]) -> String {
    let head = format!("[{}]", section);
    let mut lines: Vec<String> = text.lines().map(String::from).collect();
    let start = match lines.iter().position(|l| l.trim() == head) {
        Some(i) => i,
        None => {
            if lines.last().map(|l| !l.trim().is_empty()).unwrap_or(false) {
                lines.push(String::new());
            }
            lines.push(head.clone());
            lines.len() - 1
        }
    };
    let end = lines[start + 1..].iter().position(|l| l.trim_start().starts_with('[')).map(|i| start + 1 + i).unwrap_or(lines.len());
    let mut section_lines: Vec<String> = lines[start + 1..end]
        .iter()
        .filter(|l| !keys.iter().any(|(k, _)| l.starts_with(&format!("{}=", k)) || l.starts_with(&format!("{}\\default=", k))))
        .cloned()
        .collect();
    while section_lines.last().map(|l| l.trim().is_empty()).unwrap_or(false) {
        section_lines.pop();
    }
    for (k, v) in keys {
        section_lines.push(format!("{}\\default=false", k));
        section_lines.push(format!("{}={}", k, v));
    }
    if end < lines.len() {
        section_lines.push(String::new());
    }
    lines.splice(start + 1..end, section_lines);
    let mut out = lines.join("\r\n");
    out.push_str("\r\n");
    out
}

// keeps the emulator inside the launcher, and stops it on F10 or SELECT+START (held 1 s)
fn watch_emulator(pid: u32) {
    let started = std::time::Instant::now();
    let mut combo_since: Option<std::time::Instant> = None;
    let mut close_sent: Option<std::time::Instant> = None;
    let mut answered: Vec<isize> = vec![];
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
        // Emulators can take a minute to show the game (Dolphin compiles shaders first), and show
        // pop-ups on the way. Watch for the whole game: answer or report the pop-ups, and put
        // each new game window over the shelf, in front, as soon as it appears.
        let wins = win::windows_of(pid);
        let mut game: Option<(isize, i64)> = None;
        for &(w, area) in &wins {
            let t = win::title(w);
            if t == "Update Available" {
                // Azahar asks on every start; "Ignore"
                if !answered.contains(&w) { win::close(w); answered.push(w); }
                continue;
            }
            if t.contains("Encrypted application") && EMU_ERROR.lock().unwrap().is_none() {
                *EMU_ERROR.lock().unwrap() = Some(
                    "Azahar says this 3DS game is encrypted and won't play it. Use a decrypted copy of the game (.3ds / .cci / .cxi).".into());
                EMU_STOP.store(true, Ordering::SeqCst);
                continue;
            }
            // small windows are questions from the emulator: show them, don't stretch them
            if area < 300 * 250 {
                if !answered.contains(&w) { win::front(w); answered.push(w); }
                continue;
            }
            if game.map(|g| area > g.1).unwrap_or(true) { game = Some((w, area)); }
        }
        if let Some((best, _)) = game {
            if best != EMU_HWND.load(Ordering::SeqCst) {
                win::fit(best, parent);
                win::front(best);
                EMU_HWND.store(best, Ordering::SeqCst);
            }
        }
        // the shelf itself got the focus back (a click on it, the game window re-created...):
        // the game belongs in front of it. Other apps' focus is never taken.
        let cur = EMU_HWND.load(Ordering::SeqCst);
        if cur != 0 && parent != 0 && win::is_front(parent) {
            win::front(cur);
        }
        let _ = started;
        // ways out: F10, or SELECT+START held for a second
        let pad = win::pad_exit_combo();
        if pad { combo_since.get_or_insert_with(std::time::Instant::now); } else { combo_since = None; }
        let want_exit = EMU_STOP.load(Ordering::SeqCst) || win::key_down(0x79 /* F10 */) || combo_since.map(|t| t.elapsed() > Duration::from_millis(1000)).unwrap_or(false);
        if want_exit && close_sent.is_none() {
            for (w, _) in win::windows_of(pid) { win::close(w); }
            close_sent = Some(std::time::Instant::now());
        }
        // emulators that ask "are you sure?" or hang get stopped after 4 s
        // (without Windows' window handles there is nothing to ask politely: stop it right away)
        if close_sent.map(|t| !cfg!(windows) || t.elapsed() > Duration::from_secs(4)).unwrap_or(false) {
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
    if let Some(r) = ROM_SYSTEMS.iter().find(|r| r.ext.contains(&ext.as_str())) {
        return Some(r.key);
    }
    if ["iso", "rvz", "ciso", "gcm"].contains(&ext.as_str()) {
        if let Some(s) = disc_system(p) {
            return Some(s);
        }
    }
    if ["zip", "7z", "bin", "iso", "rvz", "ciso"].contains(&ext.as_str()) {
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

fn is_zip(p: &Path) -> bool {
    p.extension().map(|e| e.eq_ignore_ascii_case("zip")).unwrap_or(false)
}

/// The ROM inside a zip: the biggest file the built-in emulators can play.
/// Returns (file name inside the zip, console, unpacked size).
fn zip_rom(p: &Path) -> Option<(String, &'static str, u64)> {
    let f = fs::File::open(p).ok()?;
    let mut z = zip::ZipArchive::new(std::io::BufReader::new(f)).ok()?;
    let mut best: Option<(String, &'static str, u64)> = None;
    for i in 0..z.len() {
        let Ok(e) = z.by_index_raw(i) else { continue };
        if e.is_dir() { continue; }
        let Ok(name) = e.name().map(|n| n.to_string()) else { continue };
        let ext = Path::new(&name).extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
        let Some(r) = ROM_SYSTEMS.iter().find(|r| r.ext.contains(&ext.as_str()) && !EXTERNAL.contains(&r.key)) else { continue };
        if best.as_ref().map(|b| e.size() > b.2).unwrap_or(true) {
            best = Some((name, r.key, e.size()));
        }
    }
    best
}

/// A ROM's bytes, unpacked first when it sits in a zip.
fn rom_bytes(p: &Path, entry: &str) -> Option<Vec<u8>> {
    use std::io::Read as _;
    if entry.is_empty() || !is_zip(p) {
        return fs::read(p).ok();
    }
    let f = fs::File::open(p).ok()?;
    let mut z = zip::ZipArchive::new(std::io::BufReader::new(f)).ok()?;
    let mut e = z.by_name(entry).ok()?;
    let mut out = Vec::with_capacity(e.size() as usize);
    e.read_to_end(&mut out).ok()?;
    Some(out)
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
        if p.is_dir() {
            if depth < 8 {
                walk(&p, out, depth + 1);
            }
        } else {
            out.push(p);
        }
    }
}

fn import_roms(st: &mut State) -> Value {
    let cfg = config(&st.paths);
    let folders: Vec<String> = cfg["romFolders"].as_array().unwrap().iter().filter_map(|v| v.as_str().map(String::from)).collect();
    let lib = &mut st.lib;
    let hidden: Vec<String> = lib["hiddenRoms"].as_array().unwrap().iter().filter_map(|v| v.as_str().map(|x| x.to_lowercase())).collect();
    let mut known: Vec<String> = games(lib).iter().filter(|g| s(g, "type") == "rom").map(|g| s(g, "path").to_lowercase()).collect();
    let mut added = 0;
    // zips added before they were looked inside
    for g in games(lib).iter_mut() {
        if s(g, "type") == "rom" && s(g, "zipEntry").is_empty() && is_zip(Path::new(&s(g, "path"))) {
            if let Some((entry, _, _)) = zip_rom(Path::new(&s(g, "path"))) {
                g["zipEntry"] = json!(entry);
            }
        }
    }
    for f in &folders {
        let mut files = vec![];
        walk(Path::new(f), &mut files, 0);
        for p in files {
            let key = p.to_string_lossy().to_lowercase();
            if known.contains(&key) || hidden.contains(&key) {
                continue;
            }
            // a zip with a ROM inside plays like the ROM itself, wherever it sits
            let inner = if is_zip(&p) { zip_rom(&p) } else { None };
            let Some(sys) = inner.as_ref().map(|z| z.1).or_else(|| rom_system(&p)) else { continue };
            if !allowed(&st.paths, sys) { continue; }
            // the built-in emulator loads the whole file into memory; external ones don't care
            let size = match &inner { Some(z) => Some(z.2), None => fs::metadata(&p).ok().map(|m| m.len()) };
            if !EXTERNAL.contains(&sys) && size.map(|n| n > 256 * 1024 * 1024).unwrap_or(true) {
                continue;
            }
            let base = p.file_stem().unwrap().to_string_lossy().to_string();
            let mut g = new_game(&clean_rom_name(&base), "rom");
            g["system"] = json!(sys);
            g["path"] = json!(p.to_string_lossy());
            g["romName"] = json!(base);
            if let Some((entry, _, _)) = &inner {
                g["zipEntry"] = json!(entry);
            }
            g["artTried"] = json!(false);
            games(lib).push(g);
            known.push(key);
            added += 1;
        }
    }
    let before = games(lib).len();
    let paths = &st.paths;
    games(lib).retain(|g| {
        if s(g, "type") != "rom" {
            return true;
        }
        if !allowed(paths, &s(g, "system")) {
            return false;
        }
        let p = s(g, "path");
        let lp = p.to_lowercase();
        let sep = std::path::MAIN_SEPARATOR;
        Path::new(&p).exists() && folders.iter().any(|f| lp.starts_with(&format!("{}{sep}", f.trim_end_matches(sep).to_lowercase())))
    });
    let removed = before - games(lib).len();
    write_json(&st.paths.lib, &st.lib);
    json!({"added": added, "removed": removed})
}

/// Box art downloads take seconds, so they run without holding the library lock. (Holding it made
/// every click, ROM load and save wait while the shelf fetched art for hundreds of new ROMs.)
fn art_job(state: &Arc<Mutex<State>>, name: &str, body: &Value) -> Res<Value> {
    let id = s(body, "id");
    let (mut g, paths, mut cache) = {
        let mut st = state.lock().unwrap();
        let g = find_game(&mut st.lib, &id)?.clone();
        (g, st.paths.clone(), st.sgdb_cache.clone())
    };
    if s(&g, "type") == "rom" {
        complete_rom_art(&paths, &mut cache, &mut g);
        if name == "fetch-art" && s(&g, "hero").is_empty() && sgdb_key(&paths).is_some() {
            let _ = set_sgdb_art(&paths, &mut cache, &mut g, "heroes", "hero", 0);
        }
    } else if name == "fetch-art" {
        complete_art(&paths, &mut cache, &mut g);
    }
    let mut st = state.lock().unwrap();
    st.sgdb_cache.extend(cache);
    // the game may have been renamed or removed meanwhile: only copy the art over
    let Ok(cur) = find_game(&mut st.lib, &id) else { return Ok(json!({"game": g})) };
    for k in ["cover", "hero", "icon", "sgdbId", "artTried"] {
        if let Some(v) = g.get(k) {
            cur[k] = v.clone();
        }
    }
    let out = cur.clone();
    let lib_path = st.paths.lib.clone();
    write_json(&lib_path, &st.lib);
    Ok(json!({"game": out}))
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
fn shell_open(target: &str, dir: Option<&Path>) -> Res<()> {
    let opener = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
    let mut cmd = std::process::Command::new(opener);
    cmd.arg(target);
    if let Some(d) = dir {
        cmd.current_dir(d);
    }
    cmd.spawn().map(|_| ()).map_err(|e| format!("Could not start {target}: {e}"))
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
fn state_json(st: &State) -> Value {
    json!({
        "library": st.lib,
        "sgdb": sgdb_key(&st.paths).is_some(),
        "firstRun": st.first_run,
        "systems": st.paths.only,
        "romFolders": config(&st.paths)["romFolders"],
        "emulators": config(&st.paths)["emulators"],
        "backupFolder": config(&st.paths)["backupFolder"],
        "pocketFolder": config(&st.paths)["pocketFolder"],
        "models": fs::read_dir(&st.paths.models).map(|rd| rd.flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|n| { let l = n.to_lowercase(); l.ends_with(".glb") || l == "models.json" })
            .collect::<Vec<_>>()).unwrap_or_default(),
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
/// The local web server's port (see main): fixed so the browser storage stays with it.
const FIXED_PORT: u16 = 47810;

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
            let dlg = rfd::FileDialog::new().set_title("Pick a game (.exe, shortcut or .url)");
            let dlg = if cfg!(windows) { dlg.add_filter("Games and shortcuts", &["exe", "lnk", "url", "bat"]).add_filter("All files", &["*"]) } else { dlg };
            let Some(p) = dlg.pick_file()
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
            let Some(p) = rfd::FileDialog::new()
                .set_title(format!("Pick a cover for {}", gname))
                .add_filter("Images", &["jpg", "jpeg", "png", "webp", "gif"])
                .pick_file()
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
            if cfg!(windows) {
                std::process::Command::new("explorer").arg(&dir).spawn().map_err(|e| e.to_string())?;
            } else {
                shell_open(&dir.to_string_lossy(), None)?;
            }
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
            // up to 8 MB, the biggest DS saves (two hex digits per byte)
            if hex.len() % 2 != 0 || hex.len() > 2 * 0x80_0000 {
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
                let Some(p) = rfd::FileDialog::new().set_title("Where should save backups go?").pick_folder() else {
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
                let Some(p) = rfd::FileDialog::new().set_title("Pick the Cartridge Pocket SD card (its top folder)").pick_folder() else {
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
                let entry = s(g, "zipEntry");
                if !rom.is_file() {
                    skipped += 1;
                    continue;
                }
                // the handheld can't open zips: it gets the ROM inside, named after the zip
                let fname = if entry.is_empty() {
                    rom.file_name().map(|x| x.to_os_string())
                } else {
                    let ext = Path::new(&entry).extension().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
                    rom.file_stem().map(|st| format!("{}.{ext}", st.to_string_lossy()).into())
                };
                let (Some(fname), Some(stem)) = (fname, rom.file_stem()) else { continue };
                let dst = games_dir.join(fname);
                if entry.is_empty() {
                    let same = fs::metadata(&dst).ok().map(|m| m.len()) == fs::metadata(&rom).ok().map(|m| m.len());
                    if !same {
                        fs::copy(&rom, &dst).map_err(|e| format!("Copying {} failed: {e}", s(g, "name")))?;
                        copied += 1;
                    }
                } else if !dst.is_file() {
                    let Some(b) = rom_bytes(&rom, &entry) else { skipped += 1; continue };
                    fs::write(&dst, b).map_err(|e| format!("Copying {} failed: {e}", s(g, "name")))?;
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
            let host = url.strip_prefix("https://").and_then(|r| r.split('/').next()).unwrap_or("");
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
                // favorites are pinned at the start of the shelf (the value is when it was pinned)
                if let Some(f) = body.get("favorite").and_then(|v| v.as_bool()) {
                    g["favorite"] = if f { json!(now_iso()) } else { Value::Null };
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
            let g = find_game(&mut st.lib, &id)?;
            match s(g, "type").as_str() {
                "rom" => {
                    let sys = s(g, "system");
                    if !allowed(&st.paths, &sys) {
                        return Err("This console isn't available in this version of Cartridge Shelf.".into());
                    }
                    if EXTERNAL.contains(&sys.as_str()) {
                        let emu = config(&st.paths)["emulators"][sys.as_str()].as_str().unwrap_or("").to_string();
                        if emu.is_empty() || !Path::new(&emu).exists() {
                            return Err(format!("NO_EMULATOR:{}", sys));
                        }
                        if sys == "3ds" {
                            azahar_layout(Path::new(&emu), &st.paths.data);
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
            for k in ["sort", "sound", "filter", "clean", "theme", "achievements", "folders"] {
                if let Some(v) = body.get(k) {
                    st.lib["settings"][k] = v.clone();
                }
            }
            write_json(&st.paths.lib, &st.lib);
            Ok(state_json(st))
        }
        "set-key" => {
            let mut cfg = config(&st.paths);
            let k = s(body, "key").trim().to_string();
            cfg["steamGridDbApiKey"] = json!(k);
            write_json(&st.paths.cfg, &cfg);
            st.sgdb_cache.clear();
            if !k.is_empty() {
                sgdb(&k, "/search/autocomplete/portal").map_err(|e| format!("SteamGridDB rejected that key ({})", e))?;
            }
            Ok(state_json(st))
        }
        "external-status" => Ok(json!({
            "running": EMU_RUNNING.load(Ordering::SeqCst),
            "embedded": EMU_HWND.load(Ordering::SeqCst) != 0,
            "error": EMU_ERROR.lock().unwrap().clone(),
        })),
        "external-stop" => {
            // the watcher closes it (and force-closes it after 4 s if it doesn't listen)
            EMU_STOP.store(true, Ordering::SeqCst);
            Ok(json!({"ok": true}))
        }
        "set-emulator" => {
            let sys = s(body, "system");
            let dlg = rfd::FileDialog::new().set_title(format!("Pick the emulator program for {}", sys));
            let dlg = if cfg!(windows) { dlg.add_filter("Programs", &["exe"]) } else { dlg };
            let Some(p) = dlg.pick_file()
            else {
                return Ok(with_state(st, json!({"cancelled": true})));
            };
            let mut cfg = config(&st.paths);
            cfg["emulators"][sys.as_str()] = json!(p.to_string_lossy());
            write_json(&st.paths.cfg, &cfg);
            Ok(state_json(st))
        }
        "add-rom-folder" => {
            let Some(p) = rfd::FileDialog::new().set_title("Pick the folder with your ROMs (subfolders are scanned too)").pick_folder() else {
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
            let r = import_roms(st);
            Ok(with_state(st, json!({"result": r})))
        }
        // "rom-art" and "fetch-art" are handled by art_job (without the lock)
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

fn url_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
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

fn serve(server: tiny_http::Server, port: u16, token: String, state: Arc<Mutex<State>>, proxy: Option<EventLoopProxy<UserEvent>>) {
    let host_ok = format!("127.0.0.1:{}", port);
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
        if name == "rom-art" || name == "fetch-art" {
            let (code, out) = match art_job(state, name, &body) {
                Ok(v) => (200, v),
                Err(e) => (400, json!({"error": e})),
            };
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
        let html = match pack::get("index.html") {
            Some(b) => String::from_utf8_lossy(b).into_owned(),
            None => fs::read_to_string(app_dir.join("index.html")).unwrap_or_default(),
        }
        .replace("__TOKEN__", token);
        respond(req, 200, "text/html; charset=utf-8", html.into_bytes(), "no-cache");
    } else if let Some(rest) = path.strip_prefix("/rom/") {
        // /rom/<token>/<gameId>/<file name> - only ROMs on the shelf can be read
        let parts: Vec<&str> = rest.splitn(3, '/').collect();
        let file = if parts.len() >= 2 && parts[0] == token {
            let st = state.lock().unwrap();
            st.lib["games"].as_array().unwrap().iter().find(|g| s(g, "id") == parts[1] && s(g, "type") == "rom").map(|g| (PathBuf::from(s(g, "path")), s(g, "zipEntry")))
        } else {
            None
        };
        // read after the lock is let go: unpacking a big zip takes a moment
        match file.and_then(|(f, entry)| rom_bytes(&f, &entry)) {
            Some(b) => respond(req, 200, "application/octet-stream", b, "no-store"),
            None => respond(req, 404, "text/plain", b"not found".to_vec(), "no-store"),
        }
    } else if let Some(rest) = path.strip_prefix("/models/") {
        match safe_join(&models_dir, rest).and_then(|p| fs::read(&p).ok().map(|b| (b, p))) {
            Some((b, p)) => respond(req, 200, mime(&p), b, "no-cache"),
            None => respond(req, 404, "text/plain", b"not found".to_vec(), "no-store"),
        }
    } else if let Some(rest) = path.strip_prefix("/covers/") {
        match safe_join(&covers_dir, rest).and_then(|p| fs::read(&p).ok().map(|b| (b, p))) {
            Some((b, p)) => respond(req, 200, mime(&p), b, "max-age=31536000, immutable"),
            None => respond(req, 404, "text/plain", b"not found".to_vec(), "no-store"),
        }
    } else if pack::packed() {
        match pack::get(&path) {
            Some(b) => respond(req, 200, mime(Path::new(&path)), b.to_vec(), "no-cache"),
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
    if pack::packed() {
        // carries its own shelf: everything else (data, models, emulators) is next to it
        return exe.parent().map(Path::to_path_buf).unwrap_or_default();
    }
    let mut d = exe.parent().map(Path::to_path_buf);
    while let Some(p) = d {
        if p.join("app").join("index.html").exists() {
            return p;
        }
        // inside a Mac app: Cartridge Shelf.app/Contents/{MacOS/the program, Resources/app}
        if p.join("Resources").join("app").join("index.html").exists() {
            return p.join("Resources");
        }
        d = p.parent().map(Path::to_path_buf);
    }
    std::env::current_dir().unwrap_or_default()
}

/// A copy made for someone else can be limited to some consoles: edition.json next to the
/// program, e.g. {"systems": ["gb", "gbc", "gba", "nes", "nds"]}. Without it, every console.
fn edition_systems(root: &Path) -> Vec<String> {
    let Ok(t) = fs::read_to_string(root.join("edition.json")) else { return vec![] };
    let v: Value = serde_json::from_str(&t).unwrap_or(Value::Null);
    v["systems"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default()
}

fn allowed(paths: &Paths, sys: &str) -> bool {
    paths.only.is_empty() || paths.only.iter().any(|s| s == sys)
}

/// Where the library, covers and saves go. Next to the program, except in a Mac app, whose
/// bundle can't be written to: there it's ~/Library/Application Support/Cartridge Shelf.
fn data_dir(root: &Path) -> PathBuf {
    if cfg!(target_os = "macos") && root.ends_with("Contents/Resources") {
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home).join("Library/Application Support/Cartridge Shelf");
        }
    }
    root.join("data")
}

#[cfg(target_os = "macos")]
fn mac_menu() -> muda::Menu {
    use muda::{Menu, PredefinedMenuItem as P, Submenu};
    let menu = Menu::new();
    let app = Submenu::with_items("Cartridge Shelf", true, &[
        &P::about(None, None), &P::separator(), &P::hide(None), &P::hide_others(None), &P::show_all(None), &P::separator(), &P::quit(None),
    ]).expect("menu");
    // without an Edit menu, Cmd+C / Cmd+V don't reach the web view (online play codes are pasted)
    let edit = Submenu::with_items("Edit", true, &[
        &P::undo(None), &P::redo(None), &P::separator(), &P::cut(None), &P::copy(None), &P::paste(None), &P::select_all(None),
    ]).expect("menu");
    let window = Submenu::with_items("Window", true, &[&P::minimize(None), &P::fullscreen(None), &P::close_window(None)]).expect("menu");
    let _ = menu.append_items(&[&app, &edit, &window]);
    menu.init_for_nsapp();
    menu
}

fn window_icon() -> Option<Icon> {
    let rgba = include_bytes!("../icon.rgba").to_vec();
    Icon::from_rgba(rgba, 64, 64).ok()
}

fn main() {
    let root = find_root();
    let data = data_dir(&root);
    let in_bundle = data != root.join("data");
    let paths = Paths {
        only: edition_systems(&root),
        app: root.join("app"),
        models: if in_bundle { data.join("models") } else { root.join("models") },
        covers: data.join("covers"),
        lib: data.join("library.json"),
        cfg: data.join("config.json"),
        data: data.clone(),
    };
    let _ = fs::create_dir_all(&paths.covers);
    let _ = fs::create_dir_all(&paths.models);
    let mut cfg = config(&paths);
    bundled_emulators(&root, &mut cfg);
    detect_emulators(&mut cfg);
    write_json(&paths.cfg, &cfg);
    let fullscreen = cfg["fullscreen"].as_bool().unwrap_or(true);
    let (lib, first_run) = load_library(&paths);
    log(&paths, "starting");

    // dev mode: `cartridge-shelf.exe --serve 47900` serves the UI on that port with no window,
    // so it can be opened in a normal browser while working on the frontend
    let args: Vec<String> = std::env::args().collect();
    if let Some(i) = args.iter().position(|a| a == "--serve") {
        let port: u16 = args.get(i + 1).and_then(|p| p.parse().ok()).unwrap_or(47900);
        let server = tiny_http::Server::http(format!("127.0.0.1:{}", port)).expect("port in use");
        let token = uuid::Uuid::new_v4().simple().to_string();
        println!("Cartridge Shelf dev server on http://127.0.0.1:{}/", port);
        let state = Arc::new(Mutex::new(State { paths, lib, first_run, sgdb_cache: HashMap::new() }));
        serve(server, port, token, state, None);
        return;
    }

    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();

    // Always the same port when it's free: the browser keeps its storage (emulator saves and
    // settings) per address, so a new port each start would make all of it seem to vanish.
    let server = (FIXED_PORT..FIXED_PORT + 10)
        .find_map(|p| tiny_http::Server::http(format!("127.0.0.1:{p}")).ok())
        .unwrap_or_else(|| tiny_http::Server::http("127.0.0.1:0").expect("could not open a local port"));
    let port = server.server_addr().to_ip().map(|a| a.port()).unwrap_or(0);
    let token = uuid::Uuid::new_v4().simple().to_string();
    let state = Arc::new(Mutex::new(State { paths, lib, first_run, sgdb_cache: HashMap::new() }));
    {
        let (state, proxy, token) = (state.clone(), proxy.clone(), token.clone());
        std::thread::spawn(move || serve(server, port, token, state, Some(proxy)));
    }

    let window = WindowBuilder::new()
        .with_title("Cartridge Shelf")
        .with_inner_size(LogicalSize::new(1600.0, 900.0))
        .with_min_inner_size(LogicalSize::new(960.0, 600.0))
        .with_window_icon(window_icon())
        .with_fullscreen(if fullscreen { Some(Fullscreen::Borderless(None)) } else { None })
        .build(&event_loop)
        .expect("window");
    #[cfg(windows)]
    {
        use tao::platform::windows::WindowExtWindows;
        OUR_HWND.store(window.hwnd() as isize, Ordering::SeqCst);
    }
    #[cfg(target_os = "macos")]
    let _menu = mac_menu();

    // let sounds play before the first click
    unsafe { std::env::set_var("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS", "--autoplay-policy=no-user-gesture-required") };
    let mut web_ctx = WebContext::new(Some(data.join("webview")));
    let ipc_proxy = proxy.clone();
    let webview = WebViewBuilder::new_with_web_context(&mut web_ctx)
        .with_url(format!("http://127.0.0.1:{}/", port))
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
            Event::WindowEvent { event: WindowEvent::Resized(_) | WindowEvent::Moved(_), .. } => {
                let e = EMU_HWND.load(Ordering::SeqCst);
                if e != 0 { win::refit(e, OUR_HWND.load(Ordering::SeqCst)); }
            }
            Event::UserEvent(UserEvent::ToggleFullscreen) => {
                let fs_now = window.fullscreen().is_some();
                window.set_fullscreen(if fs_now { None } else { Some(Fullscreen::Borderless(None)) });
            }
            _ => {}
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn azahar_big_layout() {
        let base = std::env::temp_dir().join(format!("shelf-azahar-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let emu = base.join("Azahar");
        std::fs::create_dir_all(emu.join("user").join("config")).unwrap();
        std::fs::create_dir_all(base.join("data").join("player")).unwrap();
        let ini = emu.join("user").join("config").join("qt-config.ini");
        let orig = "[Layout]\r\nlayout_option\\default=true\r\nlayout_option=0\r\nscreen_gap=0\r\n\r\n[Miscellaneous]\r\ncheck_for_update_on_start=false\r\n";
        std::fs::write(&ini, orig).unwrap();
        let set = |layout: &str, swap: bool| {
            std::fs::write(base.join("data/player/settings.json"), format!(r#"{{"options":{{"dsLayout":"{}","dsSwap":{}}}}}"#, layout, swap)).unwrap();
            azahar_layout(&emu.join("azahar.exe"), &base.join("data"));
            std::fs::read_to_string(&ini).unwrap()
        };
        let t = set("big", false);
        println!("{}", t);
        assert!(t.contains("layout_option=6") && t.contains("screen_gap=0") && t.contains("check_for_update_on_start=false"));
        // 1920 x 1080: unit 1920/1440 = 1.333 -> big 1067 x 640 centred, small 427 x 320 on its right
        assert!(t.contains("custom_top_width=1067") && t.contains("custom_top_x=427") && t.contains("custom_bottom_x=1493"));
        assert_eq!(t.matches("layout_option=").count(), 1);
        let t = set("big-side", true);
        assert!(t.contains("layout_option=2") && t.contains("swap_screen=true") && t.contains("small_screen_position=0"));
        let t = set("stacked", false);
        assert!(t.contains("layout_option=0") && t.contains("[Miscellaneous]"));
        let _ = std::fs::remove_dir_all(&base);
    }
}
