//! A built-in port downloader for Linux handhelds: PortMaster's public catalogue (ports.json on
//! GitHub), downloads straight into the console's ports folder over Wi-Fi, and PortMaster's own
//! runtime (control.txt, gptokeyb, libs) fetched once so the ports' launch scripts find what they
//! expect. Experimental: Cartridge Shelf OS is not one of the systems PortMaster knows, so each port
//! may or may not run; the shelf shows installed ports as "PC port" and runs their script.
//! `fake = true` (a PC / the simulator) answers with a small made-up catalogue and pretend installs.

use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

type Res<T> = Result<T, String>;

const CATALOG_URL: &str = "https://github.com/PortsMaster/PortMaster-New/releases/latest/download/ports.json";
const RUNTIME_URL: &str = "https://github.com/PortsMaster/PortMaster-GUI/releases/latest/download/PortMaster.zip";
/// What PortMaster does not know about this console, as its "mod" file: every port's script sources
/// PortMaster/mod_<CFW_NAME>.txt after control.txt (CFW_NAME is NAME in /etc/os-release). Without it
/// get_controls hands the ports the whole controller database (472 KB, more than one environment
/// variable may carry: every program then fails with "Argument list too long"). This one gives them the
/// console's own pad: "H700 Gamepad" (rocknix-singleadc-joypad), numbered as SDL numbers evdev keys
/// (BTN_SOUTH first, the d-pad's four keys last; letters as printed, like PortMaster's line for the
/// same driver on other systems), two sticks.
const MOD_FILE: &str = "#!/bin/bash
# Cartridge Shelf OS (Anbernic RG35XX Pro): written by the shelf's port downloader, see native/src/ports.rs.
get_controls() {
  DEVICE=\"190000004b480000df14000000010000\"
  param_device=\"rg35xx-pro\"
  ANALOGSTICKS=2
  LOWRES=\"N\"
  export SDL_GAMECONTROLLERCONFIG_FILE=\"/tmp/gamecontrollerdb.txt\"
  printf '%s\\n' \"${DEVICE},H700 Gamepad,a:b1,b:b0,x:b2,y:b3,back:b8,start:b9,guide:b10,dpup:b13,dpdown:b14,dpleft:b15,dpright:b16,leftshoulder:b4,rightshoulder:b5,lefttrigger:b6,righttrigger:b7,leftstick:b11,rightstick:b12,leftx:a0,lefty:a1,rightx:a2,righty:a3,platform:Linux,\" > /tmp/gamecontrollerdb.txt
  sdl_controllerconfig=\"$(< /tmp/gamecontrollerdb.txt)\"
}
";

#[derive(Default, Clone)]
pub struct Progress { pub name: String, pub step: String, pub got: u64, pub total: u64, pub done: bool, pub error: String }
static PROGRESS: Mutex<Progress> = Mutex::new(Progress { name: String::new(), step: String::new(), got: 0, total: 0, done: true, error: String::new() });

pub fn status() -> Value {
    let p = PROGRESS.lock().unwrap().clone();
    json!({ "name": p.name, "step": p.step, "got": p.got, "total": p.total, "busy": !p.done && p.error.is_empty(), "done": p.done, "error": p.error })
}
fn set(step: &str, got: u64, total: u64) { let mut p = PROGRESS.lock().unwrap(); p.step = step.into(); p.got = got; p.total = total; }

fn get(url: &str, on_progress: &mut dyn FnMut(u64, u64)) -> Res<Vec<u8>> {
    let agent = ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(20)).timeout_read(Duration::from_secs(60)).build();
    let res = agent.get(url).set("User-Agent", "CartridgeShelf/1.0").call().map_err(|e| format!("download: {e}"))?;
    let total: u64 = res.header("Content-Length").and_then(|h| h.parse().ok()).unwrap_or(0);
    let mut out = Vec::with_capacity(total as usize);
    let mut r = res.into_reader();
    let mut buf = vec![0u8; 256 << 10];
    loop {
        let n = std::io::Read::read(&mut r, &mut buf).map_err(|e| format!("download: {e}"))?;
        if n == 0 { break; }
        out.extend_from_slice(&buf[..n]);
        on_progress(out.len() as u64, total);
    }
    Ok(out)
}

/// The catalogue, cached for a day in `cache` (data/ports.json).
pub fn catalog(cache: &Path, fake: bool) -> Res<Value> {
    if fake { return Ok(fake_catalog()); }
    let fresh = std::fs::metadata(cache).and_then(|m| m.modified()).map(|t| t.elapsed().map(|e| e < Duration::from_secs(86400)).unwrap_or(false)).unwrap_or(false);
    let bytes = if fresh { std::fs::read(cache).map_err(|e| e.to_string())? } else {
        let b = get(CATALOG_URL, &mut |_, _| {})?;
        let _ = std::fs::write(cache, &b);
        b
    };
    serde_json::from_slice(&bytes).map_err(|e| format!("catalogue: {e}"))
}

/// A trimmed list for the shelf: arm64 ports, ready-to-run first, optional search.
pub fn list(cat: &Value, query: &str, rtr_only: bool) -> Vec<Value> {
    let q = query.to_lowercase();
    let mut out: Vec<Value> = cat["ports"].as_object().into_iter().flatten().filter_map(|(name, p)| {
        let a = &p["attr"];
        let arch = a["arch"].as_array().map(|x| x.iter().any(|v| v.as_str() == Some("aarch64"))).unwrap_or(true);
        if !arch { return None; }
        let rtr = a["rtr"].as_bool().unwrap_or(false);
        if rtr_only && !rtr { return None; }
        let title = a["title"].as_str().unwrap_or(name).to_string();
        if !q.is_empty() && !title.to_lowercase().contains(&q) && !a["genres"].as_array().map(|g| g.iter().any(|x| x.as_str().map(|s| s.contains(&q)).unwrap_or(false))).unwrap_or(false) { return None; }
        Some(json!({
            "name": name, "title": title, "desc": a["desc"].as_str().unwrap_or(""), "inst": a["inst"].as_str().unwrap_or(""),
            "genres": a["genres"], "porter": a["porter"], "rtr": rtr, "availability": a["availability"].as_str().unwrap_or(""),
            "runtime": a["runtime"], "size": p["source"]["size"].as_u64().unwrap_or(0), "url": p["source"]["url"].as_str().unwrap_or(""),
        }))
    }).collect();
    out.sort_by(|a, b| b["rtr"].as_bool().cmp(&a["rtr"].as_bool()).then(a["title"].as_str().unwrap_or("").to_lowercase().cmp(&b["title"].as_str().unwrap_or("").to_lowercase())));
    out
}

fn unzip(zip: &Path, into: &Path) -> Res<()> {
    std::fs::create_dir_all(into).map_err(|e| e.to_string())?;
    let out = std::process::Command::new("unzip").arg("-o").arg("-q").arg(zip).arg("-d").arg(into).output().map_err(|e| format!("unzip: {e}"))?;
    if !out.status.success() { return Err(format!("unzip failed: {}", String::from_utf8_lossy(&out.stderr).trim())); }
    Ok(())
}

/// Downloads and unpacks a port (and PortMaster's runtime and the port's extra runtimes if missing)
/// into `<ports_dir>`. Runs on its own thread; `status()` tells how far it is.
pub fn install(cat: Value, name: String, ports_dir: PathBuf, fake: bool) {
    { let mut p = PROGRESS.lock().unwrap(); *p = Progress { name: name.clone(), step: "starting".into(), done: false, ..Default::default() }; }
    std::thread::spawn(move || {
        let r = (|| -> Res<()> {
            if fake { for i in 0..10 { set("downloading", i * 1_000_000, 10_000_000); std::thread::sleep(Duration::from_millis(250)); } set("unpacking", 0, 0); std::thread::sleep(Duration::from_millis(600)); return Ok(()); }
            let port = cat["ports"][&name].clone();
            let url = port["source"]["url"].as_str().ok_or("no download for this port")?.to_string();
            std::fs::create_dir_all(&ports_dir).map_err(|e| e.to_string())?;
            // PortMaster's runtime once: the scripts source /roms/ports/PortMaster/control.txt
            let pm = ports_dir.join("PortMaster");
            if !pm.join("control.txt").exists() {
                set("getting PortMaster's runtime", 0, 0);
                let b = get(RUNTIME_URL, &mut |g, t| set("getting PortMaster's runtime", g, t))?;
                let z = ports_dir.join("PortMaster.zip");
                std::fs::write(&z, &b).map_err(|e| e.to_string())?;
                unzip(&z, &pm)?;
                let _ = std::fs::remove_file(&z);
                // the zip may hold a PortMaster/ folder itself
                if !pm.join("control.txt").exists() && pm.join("PortMaster").join("control.txt").exists() {
                    for e in std::fs::read_dir(pm.join("PortMaster")).map_err(|e| e.to_string())?.flatten() { let _ = std::fs::rename(e.path(), pm.join(e.file_name())); }
                }
                // its Python helpers (the dialogs) ship zipped; PortMaster.sh would unpack them on its first run
                if pm.join("pylibs.zip").exists() && !pm.join("pylibs").exists() { unzip(&pm.join("pylibs.zip"), &pm)?; }
                // the zip carries no Unix modes: everything executable, the scripts call the binaries by name
                // (on a FAT card every file is executable already and chmod is a no-op)
                let _ = std::process::Command::new("chmod").arg("-R").arg("a+rX,u+x").arg(&pm).status();
            }
            // this console's own settings for the ports, kept current with each install
            std::fs::write(pm.join("mod_Cartridge Shelf OS.txt"), MOD_FILE).map_err(|e| e.to_string())?;
            // extra runtimes the port lists (dotnet, godot, ...), from the catalogue's utils
            for rt in port["attr"]["runtime"].as_array().into_iter().flatten().filter_map(|v| v.as_str()) {
                let dest = pm.join("libs").join(rt);
                if dest.exists() { continue; }
                if let Some(u) = cat["utils"][rt]["url"].as_str().or_else(|| cat["utils"][rt]["source"]["url"].as_str()) {
                    set(&format!("getting {rt}"), 0, 0);
                    let b = get(u, &mut |g, t| set(&format!("getting {rt}"), g, t))?;
                    std::fs::create_dir_all(pm.join("libs")).map_err(|e| e.to_string())?;
                    std::fs::write(&dest, &b).map_err(|e| e.to_string())?;
                }
            }
            set("downloading", 0, port["source"]["size"].as_u64().unwrap_or(0));
            let b = get(&url, &mut |g, t| set("downloading", g, t))?;
            let z = ports_dir.join(&name);
            std::fs::write(&z, &b).map_err(|e| e.to_string())?;
            set("unpacking", 0, 0);
            unzip(&z, &ports_dir)?;
            let _ = std::fs::remove_file(&z);
            // scripts and the port's own binaries must be executable; the zips carry no Unix modes
            for e in std::fs::read_dir(&ports_dir).map_err(|e| e.to_string())?.flatten() {
                if e.path().extension().map(|x| x == "sh").unwrap_or(false) { let _ = std::process::Command::new("chmod").arg("+x").arg(e.path()).status(); }
            }
            if let Some(dir) = name.strip_suffix(".zip") { let d = ports_dir.join(dir); if d.is_dir() { let _ = std::process::Command::new("chmod").arg("-R").arg("a+rX,u+x").arg(&d).status(); } }
            Ok(())
        })();
        let mut p = PROGRESS.lock().unwrap();
        p.done = true;
        if let Err(e) = r { p.error = e; }
    });
}

fn fake_catalog() -> Value {
    let mk = |name: &str, title: &str, desc: &str, genre: &str, rtr: bool, size: u64, avail: &str| json!({ "attr": { "title": title, "desc": desc, "genres": [genre], "rtr": rtr, "availability": avail, "arch": ["aarch64"], "porter": ["someone"], "inst": if rtr { "" } else { "Needs the game's data files from your own copy." }, "runtime": [] }, "source": { "size": size, "url": format!("https://example.invalid/{name}") }, "name": name });
    json!({ "ports": {
        "cavestory.zip": mk("cavestory.zip", "Cave Story", "A classic free platform adventure.", "platformer", true, 24_000_000, "free"),
        "openttd.zip": mk("openttd.zip", "OpenTTD", "Build a transport empire.", "strategy", true, 60_000_000, "free"),
        "supertux.zip": mk("supertux.zip", "SuperTux", "A free jump'n'run with a penguin.", "platformer", true, 110_000_000, "free"),
        "stardew.zip": mk("stardew.zip", "Stardew Valley", "Farm, mine and make friends.", "rpg", false, 8_000_000, "paid"),
        "celeste.zip": mk("celeste.zip", "Celeste", "A precision platformer about climbing a mountain.", "platformer", false, 5_000_000, "paid"),
    }, "utils": {} })
}
