//! System updates over Wi-Fi: the latest successful build of the card image on GitHub Actions is
//! fetched (the "cartridge-shelf-rg40xxv-update" artifact: SYSTEM, SYSTEM.md5, VERSION), unpacked,
//! and staged the same way as an update from a card. The repository is private, so a GitHub token
//! is needed: a file `github.txt` on the CARTRIDGE drive (copied to data/github.txt at boot) or in
//! the data folder, with the token on the first line and, optionally, `owner/repo` on the second.

use serde_json::{json, Value};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const DEFAULT_REPO: &str = "detroit0s/cartridge-shelf";
const WORKFLOW: &str = "rg40xxv-image.yml";

#[derive(Clone, Default)]
struct Progress { busy: bool, done: bool, step: String, got: u64, total: u64, error: String, version: String, dir: String }
static PROGRESS: Mutex<Option<Progress>> = Mutex::new(None);

pub fn status() -> Value {
    let p = PROGRESS.lock().unwrap().clone().unwrap_or_default();
    json!({ "busy": p.busy, "done": p.done, "step": p.step, "got": p.got, "total": p.total, "error": p.error, "version": p.version, "dir": p.dir })
}
fn set(f: impl FnOnce(&mut Progress)) { let mut g = PROGRESS.lock().unwrap(); let mut p = g.clone().unwrap_or_default(); f(&mut p); *g = Some(p); }

/// (token, owner/repo) from github.txt, if there is one.
pub fn token(data: &Path) -> Option<(String, String)> {
    for p in [data.join("github.txt"), PathBuf::from("/flash/github.txt")] {
        if let Ok(t) = std::fs::read_to_string(&p) {
            let mut lines = t.lines().map(|l| l.trim()).filter(|l| !l.is_empty() && !l.starts_with('#'));
            if let Some(tok) = lines.next() { return Some((tok.to_string(), lines.next().unwrap_or(DEFAULT_REPO).to_string())); }
        }
    }
    None
}

fn gh(url: &str, token: &str) -> Result<ureq::Response, String> {
    ureq::get(url).timeout(std::time::Duration::from_secs(30)).set("User-Agent", "CartridgeShelf/1.0").set("Accept", "application/vnd.github+json")
        .set("Authorization", &format!("Bearer {token}")).call().map_err(|e| match e { ureq::Error::Status(401, _) => "GitHub rejected the token in github.txt".to_string(), ureq::Error::Status(404, _) => "GitHub: not found (is the repository right?)".to_string(), e => e.to_string() })
}

/// Starts the download in the background; poll `status()`. `current` is this console's version.
pub fn start(data: PathBuf, current: String, fake: bool) -> Result<(), String> {
    if PROGRESS.lock().unwrap().as_ref().map(|p| p.busy).unwrap_or(false) { return Err("An update is already being fetched.".into()); }
    *PROGRESS.lock().unwrap() = Some(Progress { busy: true, step: "Looking for the latest build".into(), ..Default::default() });
    std::thread::spawn(move || {
        let r = (|| -> Result<(), String> {
            if fake {
                for i in 0..20 { std::thread::sleep(std::time::Duration::from_millis(120)); set(|p| { p.step = "Downloading".into(); p.got = i * 15_000_000; p.total = 295_000_000; }); }
                let dir = data.join("update-dl").join("cartridge-update");
                std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
                std::fs::write(dir.join("VERSION"), "20261230-abc1234\n").map_err(|e| e.to_string())?;
                set(|p| { p.version = "20261230-abc1234".into(); p.dir = dir.to_string_lossy().to_string(); });
                return Ok(());
            }
            let (tok, repo) = token(&data).ok_or("No GitHub token: put github.txt (the token on one line) on the CARTRIDGE drive")?;
            let runs: Value = gh(&format!("https://api.github.com/repos/{repo}/actions/workflows/{WORKFLOW}/runs?branch=rg40xxv-os&status=success&per_page=1"), &tok)?.into_string().map_err(|e| e.to_string()).and_then(|t| serde_json::from_str::<Value>(&t).map_err(|e| e.to_string()))?;
            let run = runs["workflow_runs"].get(0).ok_or("No finished build on GitHub yet")?;
            let run_id = run["id"].as_u64().ok_or("bad run")?;
            let sha = run["head_sha"].as_str().unwrap_or("").chars().take(7).collect::<String>();
            if !sha.is_empty() && current.ends_with(&sha) { set(|p| { p.version = current.clone(); }); return Err(format!("This console already runs the latest build ({current}).")); }
            set(|p| p.step = "Finding the update file".into());
            let arts: Value = gh(&format!("https://api.github.com/repos/{repo}/actions/runs/{run_id}/artifacts"), &tok)?.into_string().map_err(|e| e.to_string()).and_then(|t| serde_json::from_str::<Value>(&t).map_err(|e| e.to_string()))?;
            let art = arts["artifacts"].as_array().into_iter().flatten().find(|a| a["name"].as_str() == Some("cartridge-shelf-rg40xxv-update")).ok_or("That build has no update file (expired?)")?;
            let art_id = art["id"].as_u64().ok_or("bad artifact")?;
            // the zip comes from a signed address: ask without following, then fetch that address plainly
            let first = ureq::AgentBuilder::new().redirects(0).build().get(&format!("https://api.github.com/repos/{repo}/actions/artifacts/{art_id}/zip"))
                .set("User-Agent", "CartridgeShelf/1.0").set("Authorization", &format!("Bearer {tok}")).call();
            let url = match first { Ok(r) if r.status() == 302 => r.header("Location").unwrap_or("").to_string(), Ok(r) => return Err(format!("GitHub answered {}", r.status())), Err(ureq::Error::Status(302, r)) => r.header("Location").unwrap_or("").to_string(), Err(e) => return Err(e.to_string()) };
            if url.is_empty() { return Err("GitHub gave no download address".into()); }
            set(|p| p.step = "Downloading".into());
            let dl = data.join("update-dl");
            let _ = std::fs::remove_dir_all(&dl);
            std::fs::create_dir_all(&dl).map_err(|e| e.to_string())?;
            let zip = dl.join("update.zip");
            let resp = ureq::get(&url).timeout(std::time::Duration::from_secs(1800)).set("User-Agent", "CartridgeShelf/1.0").call().map_err(|e| e.to_string())?;
            let total: u64 = resp.header("Content-Length").and_then(|v| v.parse().ok()).unwrap_or(0);
            set(|p| p.total = total);
            let mut reader = resp.into_reader();
            let mut file = std::fs::File::create(&zip).map_err(|e| e.to_string())?;
            let mut buf = vec![0u8; 256 * 1024];
            let mut got = 0u64;
            loop {
                let n = reader.read(&mut buf).map_err(|e| e.to_string())?;
                if n == 0 { break; }
                std::io::Write::write_all(&mut file, &buf[..n]).map_err(|e| e.to_string())?;
                got += n as u64;
                set(|p| p.got = got);
            }
            drop(file);
            set(|p| p.step = "Unpacking".into());
            let dir = dl.join("cartridge-update");
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let out = std::process::Command::new("unzip").arg("-o").arg(&zip).arg("-d").arg(&dir).output().map_err(|e| format!("unzip: {e}"))?;
            if !out.status.success() { return Err(format!("Could not unpack the update: {}", String::from_utf8_lossy(&out.stderr).trim())); }
            let _ = std::fs::remove_file(&zip);
            if !dir.join("SYSTEM").exists() { return Err("The download has no SYSTEM file".into()); }
            let version = std::fs::read_to_string(dir.join("VERSION")).map(|v| v.trim().to_string()).unwrap_or_default();
            set(|p| { p.version = version; p.dir = dir.to_string_lossy().to_string(); });
            Ok(())
        })();
        set(|p| { p.busy = false; p.done = true; if let Err(e) = r { p.error = e; } });
    });
    Ok(())
}
