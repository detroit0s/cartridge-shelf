//! Copy games over Wi-Fi: a small page the console serves on the local network (port 47901).
//! Open it in any browser on the same Wi-Fi, type the 4-digit code the shelf shows, drop ROM files
//! on it, and they land in the console's games folder (the shelf picks them up on its next look).
//! Only on Linux handhelds (`console()`), only on the LAN, and only with the code of this session.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

pub static ON: AtomicBool = AtomicBool::new(false);
static STARTED: AtomicBool = AtomicBool::new(false);
static CODE: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());
pub const PORT: u16 = 47901;

pub fn code() -> String { CODE.lock().unwrap().clone() }

/// The console's address on the network, for the shelf to show.
pub fn address() -> String {
    let ip = std::process::Command::new("sh").arg("-c").arg("ip -4 -o addr show scope global | awk '{print $4}' | cut -d/ -f1 | head -1").output().ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
    if ip.is_empty() { format!("http://cartridge.local:{PORT}") } else { format!("http://{ip}:{PORT}") }
}

/// Starts the page (once) and makes a fresh code. Returns the address.
pub fn start(games_dir: PathBuf, kick: std::sync::Arc<dyn Fn() + Send + Sync>) -> String {
    let mut c = CODE.lock().unwrap();
    let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    *c = format!("{:04}", (seed % 9000 + 1000) as u32);
    drop(c);
    ON.store(true, Ordering::SeqCst);
    if !STARTED.swap(true, Ordering::SeqCst) {   // the listener lives on after stop(); stop() only makes it refuse
        std::thread::spawn(move || {
            let Ok(server) = tiny_http::Server::http(format!("0.0.0.0:{PORT}")) else { ON.store(false, Ordering::SeqCst); STARTED.store(false, Ordering::SeqCst); return };
            for req in server.incoming_requests() {
                let dir = games_dir.clone();
                let kick = kick.clone();
                std::thread::spawn(move || handle(req, &dir, &*kick));
            }
        });
    }
    address()
}

pub fn stop() { ON.store(false, Ordering::SeqCst); *CODE.lock().unwrap() = String::new(); }

const PAGE: &str = r#"<!doctype html><html><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>Cartridge Shelf · copy games</title>
<style>body{margin:0;background:#0b0a14;color:#f3f1ff;font:18px/1.5 system-ui,sans-serif}main{max-width:640px;margin:0 auto;padding:28px 20px}
h1{font-size:22px;color:#ffcc33;margin:0 0 6px}p{color:#9a95b8;margin:0 0 18px}#drop{border:3px dashed #3b3566;border-radius:14px;padding:40px 20px;text-align:center;cursor:pointer}
#drop.on{border-color:#ffcc33;background:#15132a}input[type=text]{font:inherit;padding:8px 12px;width:7em;background:#000;color:#fff;border:2px solid #3b3566;border-radius:8px;letter-spacing:.3em;text-align:center}
ul{list-style:none;padding:0}li{padding:6px 0;border-bottom:1px solid #1e1b36}.ok{color:#5dcaa5}.err{color:#ff4f7b}button{font:inherit;padding:8px 16px;background:#ffcc33;border:0;border-radius:8px;cursor:pointer}</style></head>
<body><main><h1>Copy files to the console</h1><p>Drop files here: ROMs (any system), books (txt, pdf, epub, cbz), port scripts, console models (glb) or pictures. Each goes to its folder on the games card; games appear on the shelf after MENU → Look for new games, books under Books.</p>
<p>Code shown on the console: <input id="code" type="text" maxlength="4" inputmode="numeric" placeholder="0000"></p>
<div id="drop">Drop files here, or <button type="button" id="pick">choose files</button><input id="file" type="file" multiple hidden></div>
<ul id="log"></ul></main>
<script>
const $=s=>document.querySelector(s);const log=(t,c)=>{const li=document.createElement('li');li.textContent=t;li.className=c||'';$('#log').prepend(li)};
async function send(files){const code=$('#code').value.trim();if(code.length!==4){log('Type the 4-digit code shown on the console first','err');return}
for(const f of files){log('Sending '+f.name+' ('+Math.round(f.size/1024)+' KB)…');
try{const r=await fetch('/upload?code='+code+'&name='+encodeURIComponent(f.name),{method:'POST',body:f});const t=await r.text();log((r.ok?'✓ ':'✗ ')+f.name+': '+t,r.ok?'ok':'err')}catch(e){log('✗ '+f.name+': '+e.message,'err')}}}
const d=$('#drop');d.addEventListener('dragover',e=>{e.preventDefault();d.classList.add('on')});d.addEventListener('dragleave',()=>d.classList.remove('on'));
d.addEventListener('drop',e=>{e.preventDefault();d.classList.remove('on');send(e.dataTransfer.files)});$('#pick').onclick=()=>$('#file').click();$('#file').onchange=()=>send($('#file').files);
</script></body></html>"#;

fn handle(mut req: tiny_http::Request, dir: &Path, kick: &dyn Fn()) {
    let url = req.url().to_string();
    let (path, query) = url.split_once('?').map(|(p, q)| (p.to_string(), q.to_string())).unwrap_or((url.clone(), String::new()));
    let q = |k: &str| query.split('&').find_map(|kv| kv.strip_prefix(&format!("{k}="))).map(|v| url_decode(v)).unwrap_or_default();
    let reply = |req: tiny_http::Request, code: u16, body: &str, ctype: &str| {
        let r = tiny_http::Response::from_string(body).with_status_code(code)
            .with_header(tiny_http::Header::from_bytes("Content-Type", ctype).unwrap());
        let _ = req.respond(r);
    };
    if !ON.load(Ordering::SeqCst) { reply(req, 403, "Copying is switched off on the console (MENU > Copy games).", "text/plain"); return; }
    if path == "/" { reply(req, 200, PAGE, "text/html; charset=utf-8"); return; }
    if path != "/upload" || *req.method() != tiny_http::Method::Post { reply(req, 404, "not found", "text/plain"); return; }
    if q("code") != code() || code().is_empty() { std::thread::sleep(std::time::Duration::from_secs(2)); reply(req, 403, "wrong code (it is shown on the console)", "text/plain"); return; }   // no quick guessing
    let name = q("name");
    let clean: String = name.chars().filter(|c| !matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')).collect::<String>().trim().to_string();
    if clean.is_empty() || clean.starts_with('.') { reply(req, 400, "bad file name", "text/plain"); return; }
    let ext = Path::new(&clean).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let allowed = ["nes", "fds", "unf", "unif", "sfc", "smc", "fig", "swc", "gb", "gbc", "gba", "md", "gen", "smd", "68k", "n64", "z64", "v64", "nds", "3ds", "cia", "gcm", "gcz", "wbfs", "wad", "zip", "7z", "sh", "png", "jpg", "txt", "pdf", "epub", "cbz"];
    if !allowed.contains(&ext.as_str()) { reply(req, 400, "not a game file", "text/plain"); return; }
    let mut body = Vec::new();
    if req.as_reader().take(1 << 30).read_to_end(&mut body).is_err() || body.is_empty() { reply(req, 400, "empty upload", "text/plain"); return; }
    let folder = dir.join(match ext.as_str() { "sh" => "ports", "png" | "jpg" => "art", "glb" => "models", "txt" | "pdf" | "epub" | "cbz" => "books", e => e });
    let _ = std::fs::create_dir_all(&folder);
    let target = folder.join(&clean);
    match std::fs::write(&target, &body) {
        Ok(()) => { kick(); reply(req, 200, &format!("saved ({} KB)", body.len() / 1024), "text/plain"); }
        Err(e) => reply(req, 500, &format!("could not save: {e}"), "text/plain"),
    }
}

pub fn url_encode(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

pub fn url_decode(s: &str) -> String {
    let b = s.as_bytes(); let mut out = Vec::with_capacity(b.len()); let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() { if let Some(v) = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()) { out.push(v); i += 3; continue; } }
        out.push(if b[i] == b'+' { b' ' } else { b[i] }); i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}
