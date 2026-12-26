//! Save sync between two Cartridge Shelves on the same network (the PC app and the console, or two
//! consoles): one side opens the sync page (a 4-digit code, port 47904), the other connects to its
//! address with the code. Games are matched by console and name; for every save file (battery
//! save, auto and quick states, cheats, buttons, video settings) the newer copy wins and is copied
//! over, in both directions. The newest-wins rule uses the files' modification times, which are
//! carried over with the copies.

use serde_json::{json, Value};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub static ON: AtomicBool = AtomicBool::new(false);
static STARTED: AtomicBool = AtomicBool::new(false);
static CODE: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());
pub const PORT: u16 = 47904;
const FILES: [&str; 6] = ["save", "auto", "quick", "cheats", "buttons", "video"];

pub fn code() -> String { CODE.lock().unwrap().clone() }

/// A game's save files: `(kind, path)` for the kinds that exist.
fn files(data: &Path, id: &str) -> Vec<(&'static str, PathBuf)> {
    let states = data.join("states");
    let st = |suffix: &str| { let mut p = states.join(id).into_os_string(); p.push(suffix); PathBuf::from(p) };
    [("save", data.join("saves").join(format!("{id}.sav"))), ("auto", st(".auto.state")), ("quick", st(".q.state")), ("cheats", st(".cheats")), ("buttons", st(".buttons")), ("video", st(".video"))]
        .into_iter().filter(|(_, p)| p.is_file()).collect()
}
fn path_for(data: &Path, id: &str, kind: &str) -> Option<PathBuf> {
    let states = data.join("states");
    let st = |suffix: &str| { let mut p = states.join(id).into_os_string(); p.push(suffix); PathBuf::from(p) };
    Some(match kind { "save" => data.join("saves").join(format!("{id}.sav")), "auto" => st(".auto.state"), "quick" => st(".q.state"), "cheats" => st(".cheats"), "buttons" => st(".buttons"), "video" => st(".video"), _ => return None })
}
fn mtime(p: &Path) -> u64 { p.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0) }

/// Key of a game across devices: console + normalised name.
pub fn key(system: &str, name: &str) -> String { format!("{system}|{}", crate::cheatdb::norm(name)) }

/// This device's games and their save files, as the other side sees them.
pub fn listing(data: &Path, games: &[(String, String, String)]) -> Value {
    let list: Vec<Value> = games.iter().map(|(id, system, name)| {
        let fs: Vec<Value> = files(data, id).iter().map(|(k, p)| json!({ "kind": k, "size": p.metadata().map(|m| m.len()).unwrap_or(0), "mtime": mtime(p) })).collect();
        json!({ "key": key(system, name), "name": name, "system": system, "id": id, "files": fs })
    }).filter(|g| !g["files"].as_array().unwrap().is_empty()).collect();
    json!({ "games": list })
}

/// This device's address on the local network: the address a socket would use to reach the
/// outside (nothing is sent), which works the same on the console and on a PC.
pub fn address() -> String {
    let ip = std::net::UdpSocket::bind("0.0.0.0:0").ok().and_then(|s| s.connect("10.255.255.255:9").ok().and_then(|_| s.local_addr().ok())).map(|a| a.ip().to_string())
        .filter(|ip| !ip.starts_with("127.") && !ip.starts_with("0.")).unwrap_or_default();
    if ip.is_empty() { format!("?:{PORT}") } else { format!("{ip}:{PORT}") }
}

/// Opens the sync page with a fresh code. `games()` gives (id, system, name) of this device's games.
pub fn start(data: PathBuf, games: std::sync::Arc<dyn Fn() -> Vec<(String, String, String)> + Send + Sync>) -> String {
    let seed = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    *CODE.lock().unwrap() = format!("{:04}", (seed % 9000 + 1000) as u32);
    ON.store(true, Ordering::SeqCst);
    if !STARTED.swap(true, Ordering::SeqCst) {   // the listener lives on after stop(); stop() only makes it refuse
        std::thread::spawn(move || {
            let Ok(server) = tiny_http::Server::http(format!("0.0.0.0:{PORT}")) else { ON.store(false, Ordering::SeqCst); STARTED.store(false, Ordering::SeqCst); return };
            for req in server.incoming_requests() {
                if !ON.load(Ordering::SeqCst) { let _ = req.respond(tiny_http::Response::from_string("off").with_status_code(403)); continue; }
                let (data, games) = (data.clone(), games.clone());
                std::thread::spawn(move || handle(req, &data, &*games));
            }
        });
    }
    address()
}
pub fn stop() { ON.store(false, Ordering::SeqCst); *CODE.lock().unwrap() = String::new(); }

fn handle(mut req: tiny_http::Request, data: &Path, games: &dyn Fn() -> Vec<(String, String, String)>) {
    let url = req.url().to_string();
    let (path, query) = url.split_once('?').map(|(p, q)| (p.to_string(), q.to_string())).unwrap_or((url.clone(), String::new()));
    let q = |k: &str| query.split('&').find_map(|kv| kv.strip_prefix(&format!("{k}="))).map(|v| crate::upload::url_decode(v)).unwrap_or_default();
    let reply = |req: tiny_http::Request, code: u16, body: Vec<u8>, ctype: &str| {
        let r = tiny_http::Response::from_data(body).with_status_code(code).with_header(tiny_http::Header::from_bytes("Content-Type", ctype).unwrap());
        let _ = req.respond(r);
    };
    if q("code") != code() || code().is_empty() { reply(req, 403, b"wrong code".to_vec(), "text/plain"); return; }
    let all = games();
    let find_id = |k: &str| all.iter().find(|(_, sys, name)| key(sys, name) == k).map(|g| g.0.clone());
    match path.as_str() {
        "/list" => reply(req, 200, serde_json::to_vec(&listing(data, &all)).unwrap(), "application/json"),
        "/file" => {
            let (Some(id), kind) = (find_id(&q("key")), q("kind")) else { reply(req, 404, b"no such game".to_vec(), "text/plain"); return };
            match path_for(data, &id, &kind).filter(|p| p.is_file()).and_then(|p| std::fs::read(&p).ok().map(|b| (b, mtime(&p)))) {
                Some((b, m)) => { let r = tiny_http::Response::from_data(b).with_header(tiny_http::Header::from_bytes("X-Mtime", m.to_string()).unwrap()); let _ = req.respond(r); }
                None => reply(req, 404, b"no such file".to_vec(), "text/plain"),
            }
        }
        "/put" => {
            let (Some(id), kind) = (find_id(&q("key")), q("kind")) else { reply(req, 404, b"no such game".to_vec(), "text/plain"); return };
            let Some(p) = path_for(data, &id, &kind) else { reply(req, 400, b"bad kind".to_vec(), "text/plain"); return };
            let mut body = Vec::new();
            if req.as_reader().take(64 << 20).read_to_end(&mut body).is_err() { reply(req, 400, b"bad upload".to_vec(), "text/plain"); return; }
            let m: u64 = q("mtime").parse().unwrap_or(0);
            match write_with_time(&p, &body, m) { Ok(()) => reply(req, 200, b"ok".to_vec(), "text/plain"), Err(e) => reply(req, 500, e.into_bytes(), "text/plain") }
        }
        _ => reply(req, 404, b"not found".to_vec(), "text/plain"),
    }
}

fn write_with_time(p: &Path, body: &[u8], mtime_secs: u64) -> Result<(), String> {
    if let Some(d) = p.parent() { let _ = std::fs::create_dir_all(d); }
    if p.is_file() { let _ = std::fs::copy(p, p.with_extension("synced.bak")); }
    let tmp = p.with_extension("sync.tmp");
    std::fs::write(&tmp, body).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, p).map_err(|e| e.to_string())?;
    if mtime_secs > 0 { if let Ok(f) = std::fs::File::options().write(true).open(p) { let _ = f.set_modified(UNIX_EPOCH + Duration::from_secs(mtime_secs)); } }
    Ok(())
}

/// Syncs with the device at `addr` (host:port) showing `code`: newer files are pulled, and ours
/// pushed. Returns what happened.
pub fn run(data: &Path, games: &[(String, String, String)], addr: &str, code: &str) -> Result<Value, String> {
    let addr = addr.trim().trim_start_matches("http://").trim_end_matches('/');
    let addr = if addr.contains(':') { addr.to_string() } else { format!("{addr}:{PORT}") };
    let agent = ureq::AgentBuilder::new().timeout(Duration::from_secs(20)).build();
    let base = format!("http://{addr}");
    let remote: Value = agent.get(&format!("{base}/list?code={code}")).call().map_err(|e| match e { ureq::Error::Status(403, _) => "Wrong code".to_string(), e => format!("No sync page at {addr}: {e}") })?
        .into_string().map_err(|e| e.to_string()).and_then(|t| serde_json::from_str::<Value>(&t).map_err(|e| e.to_string()))?;
    let mine = listing(data, games);
    let my_games = mine["games"].as_array().cloned().unwrap_or_default();
    let (mut pulled, mut pushed, mut matched) = (0, 0, 0);
    let mut names = vec![];
    for rg in remote["games"].as_array().into_iter().flatten() {
        let k = rg["key"].as_str().unwrap_or("");
        let Some((id, _, _)) = games.iter().find(|(_, sys, name)| key(sys, name) == k) else { continue };
        matched += 1;
        let local = my_games.iter().find(|g| g["key"].as_str() == Some(k));
        for kind in FILES {
            let rf = rg["files"].as_array().into_iter().flatten().find(|f| f["kind"].as_str() == Some(kind));
            let lf = local.and_then(|g| g["files"].as_array()).into_iter().flatten().find(|f| f["kind"].as_str() == Some(kind));
            let (rm, lm) = (rf.map(|f| f["mtime"].as_u64().unwrap_or(0)).unwrap_or(0), lf.map(|f| f["mtime"].as_u64().unwrap_or(0)).unwrap_or(0));
            let (rs, ls) = (rf.map(|f| f["size"].as_u64().unwrap_or(0)), lf.map(|f| f["size"].as_u64().unwrap_or(0)));
            if rf.is_some() && (lf.is_none() || rm > lm + 1) {
                let resp = agent.get(&format!("{base}/file?code={code}&key={}&kind={kind}", crate::upload::url_encode(k))).call().map_err(|e| e.to_string())?;
                let m: u64 = resp.header("X-Mtime").and_then(|v| v.parse().ok()).unwrap_or(rm);
                let mut b = Vec::new(); resp.into_reader().take(64 << 20).read_to_end(&mut b).map_err(|e| e.to_string())?;
                let p = path_for(data, id, kind).ok_or("bad kind")?;
                write_with_time(&p, &b, m)?;
                pulled += 1;
            } else if lf.is_some() && (rf.is_none() || lm > rm + 1) && ls != rs.filter(|_| lm == rm) {
                let p = path_for(data, id, kind).ok_or("bad kind")?;
                let b = std::fs::read(&p).map_err(|e| e.to_string())?;
                agent.post(&format!("{base}/put?code={code}&key={}&kind={kind}&mtime={lm}", crate::upload::url_encode(k))).send_bytes(&b).map_err(|e| e.to_string())?;
                pushed += 1;
            }
        }
        if names.len() < 6 { names.push(rg["name"].as_str().unwrap_or("?").to_string()); }
    }
    Ok(json!({ "matched": matched, "pulled": pulled, "pushed": pushed, "games": names, "remoteGames": remote["games"].as_array().map(|a| a.len()).unwrap_or(0) }))
}
