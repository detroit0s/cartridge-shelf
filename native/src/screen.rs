//! The console's screen in a browser on the same network: a page on port 47902 that shows a fresh
//! picture of the screen a few times a second (the shelf, a game, a port: whatever the compositor
//! shows). The picture comes from `grim` (wlr-screencopy under cage), raw, encoded to JPEG here;
//! one capture serves every viewer for 150 ms. Linux handhelds only; nothing is written anywhere.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub const PORT: u16 = 47902;
static STARTED: AtomicBool = AtomicBool::new(false);
static LAST: Mutex<Option<(Instant, Vec<u8>)>> = Mutex::new(None);

const PAGE: &str = r#"<!doctype html><html><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>Cartridge Shelf · screen</title>
<style>body{margin:0;background:#0b0a14;color:#9a95b8;font:15px/1.5 system-ui,sans-serif;display:flex;flex-direction:column;align-items:center;min-height:100vh}
img{display:block;width:min(100vw,calc(100vh - 48px) * 4 / 3);aspect-ratio:4/3;image-rendering:pixelated;background:#000}
p{margin:10px 0}</style></head><body>
<img id="s" alt="the console's screen"><p id="t">connecting…</p>
<script>const img=document.getElementById('s'),t=document.getElementById('t');let n=0,t0=performance.now(),fails=0;
function next(){const i=new Image();i.onload=()=>{img.src=i.src;n++;fails=0;const s=(performance.now()-t0)/1000;if(s>2){t.textContent=(n/s).toFixed(1)+' frames a second';n=0;t0=performance.now()}setTimeout(next,40)};
i.onerror=()=>{fails++;t.textContent=fails>3?'no picture: is the console on and on this network?':'…';setTimeout(next,800)};i.src='/shot.jpg?t='+Date.now()}
next();</script></body></html>"#;

/// Starts the page (once). Nothing to do on a PC: there is no screen to show.
pub fn start() {
    if STARTED.swap(true, Ordering::SeqCst) { return; }
    std::thread::spawn(|| {
        let Ok(server) = tiny_http::Server::http(format!("0.0.0.0:{PORT}")) else { STARTED.store(false, Ordering::SeqCst); return };
        for req in server.incoming_requests() { std::thread::spawn(move || handle(req)); }
    });
}

fn handle(req: tiny_http::Request) {
    let path = req.url().split('?').next().unwrap_or("").to_string();
    let reply = |req: tiny_http::Request, code: u16, body: Vec<u8>, ctype: &str| {
        let r = tiny_http::Response::from_data(body).with_status_code(code)
            .with_header(tiny_http::Header::from_bytes("Content-Type", ctype).unwrap())
            .with_header(tiny_http::Header::from_bytes("Cache-Control", "no-store").unwrap());
        let _ = req.respond(r);
    };
    match path.as_str() {
        "/" => reply(req, 200, PAGE.as_bytes().to_vec(), "text/html; charset=utf-8"),
        "/shot.jpg" => match shot() { Some(j) => reply(req, 200, j, "image/jpeg"), None => reply(req, 503, b"no picture".to_vec(), "text/plain") },
        _ => reply(req, 404, b"not found".to_vec(), "text/plain"),
    }
}

/// The screen as JPEG, at most one capture every 150 ms (viewers share it).
fn shot() -> Option<Vec<u8>> {
    {
        let last = LAST.lock().unwrap();
        if let Some((t, j)) = &*last { if t.elapsed() < Duration::from_millis(150) { return Some(j.clone()); } }
    }
    let j = capture()?;
    *LAST.lock().unwrap() = Some((Instant::now(), j.clone()));
    Some(j)
}

/// grim's raw picture (P6), encoded to JPEG (None where no compositor runs: a PC).
fn capture() -> Option<Vec<u8>> {
    let run = std::env::var_os("XDG_RUNTIME_DIR").map(std::path::PathBuf::from).unwrap_or_else(|| std::path::PathBuf::from("/run/user/1000"));
    let display = std::env::var("WAYLAND_DISPLAY").ok().or_else(|| std::fs::read_dir(&run).ok().and_then(|d| d.flatten().map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| n.starts_with("wayland-") && !n.ends_with(".lock")).min()))?;
    let out = std::process::Command::new("grim").args(["-t", "ppm", "-"]).env("XDG_RUNTIME_DIR", &run).env("WAYLAND_DISPLAY", display).output().ok()?;
    if !out.status.success() { return None; }
    let (w, h, px) = ppm(&out.stdout)?;
    let mut jpg = Vec::with_capacity(96 * 1024);
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpg, 70).encode(px, w, h, image::ExtendedColorType::Rgb8).ok()?;
    Some(jpg)
}
/// "P6 <w> <h> 255\n" then the bytes.
fn ppm(b: &[u8]) -> Option<(u32, u32, &[u8])> {
    let mut fields = vec![]; let mut i = 0;
    while fields.len() < 4 && i < b.len() {
        while i < b.len() && b[i].is_ascii_whitespace() { i += 1; }
        let s = i;
        while i < b.len() && !b[i].is_ascii_whitespace() { i += 1; }
        fields.push(std::str::from_utf8(&b[s..i]).ok()?.to_string());
    }
    if fields.len() < 4 || fields[0] != "P6" || fields[3] != "255" { return None; }
    let (w, h): (u32, u32) = (fields[1].parse().ok()?, fields[2].parse().ok()?);
    let data = &b[i + 1..];
    if data.len() < (w * h * 3) as usize { return None; }
    Some((w, h, &data[..(w * h * 3) as usize]))
}
