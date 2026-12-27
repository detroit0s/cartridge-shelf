//! The console's screen in a browser on the same network: a page on port 47902 with a live picture
//! of the screen (the shelf, a game, a port: whatever the compositor shows). The backend is a
//! wlr-screencopy client of cage itself, so a frame costs a copy and a JPEG, not a program start:
//! about ten frames a second on the Pro, served as one MJPEG stream to every viewer. Captures run
//! only while someone watches. Linux handhelds only; nothing is written anywhere.

use std::io::Read;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

pub const PORT: u16 = 47902;
/// Switched on from the shelf (MENU > Screen on the PC); remembered in the library's settings.
pub static ON: AtomicBool = AtomicBool::new(false);
static STARTED: AtomicBool = AtomicBool::new(false);
/// Streams open right now: the capture loop runs while there are any (or a /shot.jpg was asked lately).
static VIEWERS: AtomicUsize = AtomicUsize::new(0);
static WANT_UNTIL: Mutex<Option<Instant>> = Mutex::new(None);
/// The latest frame as JPEG, numbered; the Condvar wakes the streams when a new one is in.
static FRAME: Mutex<(u64, Option<Arc<Vec<u8>>>)> = Mutex::new((0, None));
static FRESH: Condvar = Condvar::new();

const PAGE: &str = r#"<!doctype html><html><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>Cartridge Shelf · screen</title>
<style>body{margin:0;background:#0b0a14;color:#9a95b8;font:15px/1.5 system-ui,sans-serif;display:flex;flex-direction:column;align-items:center;min-height:100vh}
img{display:block;width:min(100vw,calc(100vh - 48px) * 4 / 3);aspect-ratio:4/3;image-rendering:pixelated;background:#000}
p{margin:10px 0}</style></head><body>
<img id="s" src="/stream.mjpg" alt="the console's screen"><p>the console's screen, live · <a href="/shot.jpg" download="cartridge-screen.jpg" style="color:#ffcc33">save a picture</a></p>
<script>const s=document.getElementById('s');s.onerror=()=>setTimeout(()=>{s.src='/stream.mjpg?t='+Date.now()},1500);</script></body></html>"#;

/// The page's address on the network, for the shelf to show.
pub fn address() -> String { crate::upload::address().replace(&format!(":{}", crate::upload::PORT), &format!(":{PORT}")) }

/// Starts the page and the capture loop (once), on or off as the shelf last left it. Nothing to do on
/// a PC: there is no screen to show.
pub fn start(on: bool) {
    ON.store(on, Ordering::SeqCst);
    if STARTED.swap(true, Ordering::SeqCst) { return; }
    std::thread::spawn(|| capture::run());
    std::thread::spawn(|| {
        let Ok(server) = tiny_http::Server::http(format!("0.0.0.0:{PORT}")) else { STARTED.store(false, Ordering::SeqCst); return };
        for req in server.incoming_requests() { std::thread::spawn(move || handle(req)); }
    });
}

/// Whether frames are wanted now.
fn wanted() -> bool {
    ON.load(Ordering::SeqCst) && (VIEWERS.load(Ordering::SeqCst) > 0 || WANT_UNTIL.lock().unwrap().map(|t| t > Instant::now()).unwrap_or(false))
}

/// A new frame for the viewers.
fn publish(jpeg: Vec<u8>) {
    let mut f = FRAME.lock().unwrap();
    f.0 += 1; f.1 = Some(Arc::new(jpeg));
    FRESH.notify_all();
}

/// Waits for a frame newer than `seq` (up to `wait`); the frame and its number.
fn next_frame(seq: u64, wait: Duration) -> Option<(u64, Arc<Vec<u8>>)> {
    let f = FRAME.lock().unwrap();
    let (f, _) = FRESH.wait_timeout_while(f, wait, |f| f.0 <= seq || f.1.is_none()).unwrap();
    if f.0 > seq { f.1.clone().map(|j| (f.0, j)) } else { None }
}

fn handle(req: tiny_http::Request) {
    let path = req.url().split('?').next().unwrap_or("").to_string();
    let reply = |req: tiny_http::Request, code: u16, body: Vec<u8>, ctype: &str| {
        let r = tiny_http::Response::from_data(body).with_status_code(code)
            .with_header(tiny_http::Header::from_bytes("Content-Type", ctype).unwrap())
            .with_header(tiny_http::Header::from_bytes("Cache-Control", "no-store").unwrap());
        let _ = req.respond(r);
    };
    if !ON.load(Ordering::SeqCst) { reply(req, 403, b"The screen view is switched off on the console (MENU > Screen on the PC).".to_vec(), "text/plain; charset=utf-8"); return; }
    match path.as_str() {
        "/" => reply(req, 200, PAGE.as_bytes().to_vec(), "text/html; charset=utf-8"),
        "/shot.jpg" => {
            *WANT_UNTIL.lock().unwrap() = Some(Instant::now() + Duration::from_secs(3));
            let seq = FRAME.lock().unwrap().0;
            match next_frame(seq, Duration::from_secs(2)) { Some((_, j)) => reply(req, 200, (*j).clone(), "image/jpeg"), None => reply(req, 503, b"no picture".to_vec(), "text/plain") }
        }
        "/stream.mjpg" => {
            let headers = vec![
                tiny_http::Header::from_bytes("Content-Type", "multipart/x-mixed-replace; boundary=frame").unwrap(),
                tiny_http::Header::from_bytes("Cache-Control", "no-store").unwrap(),
            ];
            let r = tiny_http::Response::new(tiny_http::StatusCode(200), headers, Stream::new(), None, None);
            let _ = req.respond(r);
        }
        _ => reply(req, 404, b"not found".to_vec(), "text/plain"),
    }
}

/// One viewer's MJPEG stream: each read hands out the next frame as a multipart part.
struct Stream { seq: u64, pending: Vec<u8>, pos: usize }
impl Stream {
    fn new() -> Stream { VIEWERS.fetch_add(1, Ordering::SeqCst); Stream { seq: 0, pending: vec![], pos: 0 } }
}
impl Drop for Stream { fn drop(&mut self) { VIEWERS.fetch_sub(1, Ordering::SeqCst); } }
impl Read for Stream {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.pos >= self.pending.len() {
            // the next frame (waiting up to a minute, in slices, so a closed viewer is noticed)
            let mut got = None;
            for _ in 0..30 { if let Some(f) = next_frame(self.seq, Duration::from_secs(2)) { got = Some(f); break; } }
            let Some((seq, jpeg)) = got else { return Err(std::io::Error::new(std::io::ErrorKind::TimedOut, "no frame")) };
            self.seq = seq;
            self.pending = format!("--frame\r\nContent-Type: image/jpeg\r\nContent-Length: {}\r\n\r\n", jpeg.len()).into_bytes();
            self.pending.extend_from_slice(&jpeg);
            self.pending.extend_from_slice(b"\r\n");
            self.pos = 0;
        }
        let n = (self.pending.len() - self.pos).min(buf.len());
        buf[..n].copy_from_slice(&self.pending[self.pos..self.pos + n]);
        self.pos += n;
        Ok(n)
    }
}

/// BGRX / RGBX pixels to JPEG (quality 65).
fn encode(w: u32, h: u32, stride: usize, px: &[u8], bgr: bool) -> Option<Vec<u8>> {
    let mut rgb = Vec::with_capacity((w * h * 3) as usize);
    for y in 0..h as usize {
        let row = &px[y * stride..y * stride + w as usize * 4];
        for p in row.chunks_exact(4) { if bgr { rgb.extend_from_slice(&[p[2], p[1], p[0]]); } else { rgb.extend_from_slice(&[p[0], p[1], p[2]]); } }
    }
    let mut jpg = Vec::with_capacity(64 * 1024);
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpg, 65).encode(&rgb, w, h, image::ExtendedColorType::Rgb8).ok()?;
    Some(jpg)
}

// ------------------------------------------------------------------ the capture: a Wayland client
#[cfg(target_os = "linux")]
mod capture {
    use super::{encode, publish, wanted};
    use std::os::fd::AsFd;
    use std::os::unix::fs::FileExt;
    use std::time::{Duration, Instant};
    use wayland_client::protocol::{wl_buffer, wl_output, wl_registry, wl_shm, wl_shm_pool};
    use wayland_client::{Connection, Dispatch, QueueHandle, WEnum};
    use wayland_protocols_wlr::screencopy::v1::client::{zwlr_screencopy_frame_v1 as frame, zwlr_screencopy_manager_v1 as manager};

    #[derive(Default)]
    struct State {
        shm: Option<wl_shm::WlShm>,
        output: Option<wl_output::WlOutput>,
        manager: Option<(manager::ZwlrScreencopyManagerV1, u32)>,
        // the frame being copied
        want: Option<(u32, u32, u32, u32)>,   // format, width, height, stride
        buffer: Option<wl_buffer::WlBuffer>,
        file: Option<std::fs::File>,
        done: Option<Result<(), ()>>,
    }

    impl Dispatch<wl_registry::WlRegistry, ()> for State {
        fn event(st: &mut Self, reg: &wl_registry::WlRegistry, ev: wl_registry::Event, _: &(), _: &Connection, qh: &QueueHandle<Self>) {
            if let wl_registry::Event::Global { name, interface, version } = ev {
                match interface.as_str() {
                    "wl_shm" => st.shm = Some(reg.bind::<wl_shm::WlShm, _, _>(name, 1, qh, ())),
                    "wl_output" => if st.output.is_none() { st.output = Some(reg.bind::<wl_output::WlOutput, _, _>(name, 1, qh, ())); },
                    "zwlr_screencopy_manager_v1" => { let v = version.min(3); st.manager = Some((reg.bind::<manager::ZwlrScreencopyManagerV1, _, _>(name, v, qh, ()), v)); }
                    _ => {}
                }
            }
        }
    }
    impl Dispatch<frame::ZwlrScreencopyFrameV1, ()> for State {
        fn event(st: &mut Self, fr: &frame::ZwlrScreencopyFrameV1, ev: frame::Event, _: &(), _: &Connection, qh: &QueueHandle<Self>) {
            match ev {
                frame::Event::Buffer { format, width, height, stride } => {
                    let f = match format { WEnum::Value(f) => f as u32, WEnum::Unknown(u) => u };
                    st.want = Some((f, width, height, stride));
                    if st.manager.as_ref().map(|m| m.1 < 3).unwrap_or(true) { st.begin_copy(fr, qh); }
                }
                frame::Event::BufferDone => st.begin_copy(fr, qh),
                frame::Event::Ready { .. } => st.done = Some(Ok(())),
                frame::Event::Failed => st.done = Some(Err(())),
                _ => {}
            }
        }
    }
    wayland_client::delegate_noop!(State: ignore wl_shm::WlShm);
    wayland_client::delegate_noop!(State: ignore wl_shm_pool::WlShmPool);
    wayland_client::delegate_noop!(State: ignore wl_buffer::WlBuffer);
    wayland_client::delegate_noop!(State: ignore wl_output::WlOutput);
    wayland_client::delegate_noop!(State: ignore manager::ZwlrScreencopyManagerV1);

    impl State {
        /// A shared-memory buffer of the asked size, and the copy into it.
        fn begin_copy(&mut self, fr: &frame::ZwlrScreencopyFrameV1, qh: &QueueHandle<Self>) {
            if self.buffer.is_some() { return; }
            let (Some((format, w, h, stride)), Some(shm)) = (self.want, self.shm.as_ref()) else { self.done = Some(Err(())); return };
            let size = (stride * h) as u64;
            let path = format!("/dev/shm/cartridge-screen-{}", std::process::id());
            let Ok(file) = std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(true).open(&path) else { self.done = Some(Err(())); return };
            let _ = std::fs::remove_file(&path);
            if file.set_len(size).is_err() { self.done = Some(Err(())); return; }
            let pool = shm.create_pool(file.as_fd(), size as i32, qh, ());
            let fmt: WEnum<wl_shm::Format> = WEnum::from(format);
            let buf = pool.create_buffer(0, w as i32, h as i32, stride as i32, match fmt { WEnum::Value(f) => f, _ => wl_shm::Format::Xrgb8888 }, qh, ());
            pool.destroy();
            fr.copy(&buf);
            self.buffer = Some(buf);
            self.file = Some(file);
        }
    }

    /// Captures while wanted, about ten times a second; connects again when the compositor is gone.
    pub fn run() {
        loop {
            if !wanted() { std::thread::sleep(Duration::from_millis(200)); continue; }
            if let Err(e) = session() { eprintln!("screen: {e}"); std::thread::sleep(Duration::from_secs(3)); }
        }
    }

    fn session() -> Result<(), String> {
        // the kiosk's compositor socket, found in the runtime folder (the backend is started with no
        // WAYLAND_DISPLAY of its own)
        let run = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/run/user/1000".into());
        let sock = match std::env::var("WAYLAND_DISPLAY") {
            Ok(s) if s.starts_with('/') => std::path::PathBuf::from(s),
            Ok(s) => std::path::Path::new(&run).join(s),
            Err(_) => {
                let name = std::fs::read_dir(&run).ok().and_then(|d| d.flatten().map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| n.starts_with("wayland-") && !n.ends_with(".lock")).min()).ok_or("no compositor socket")?;
                std::path::Path::new(&run).join(name)
            }
        };
        let stream = std::os::unix::net::UnixStream::connect(&sock).map_err(|e| format!("connect {}: {e}", sock.display()))?;
        let conn = Connection::from_socket(stream).map_err(|e| format!("connect: {e}"))?;
        let mut queue = conn.new_event_queue::<State>();
        let qh = queue.handle();
        let _registry = conn.display().get_registry(&qh, ());
        let mut st = State::default();
        queue.roundtrip(&mut st).map_err(|e| format!("registry: {e}"))?;
        let (mgr, _) = st.manager.clone().ok_or("the compositor offers no screencopy")?;
        let output = st.output.clone().ok_or("no output")?;
        if st.shm.is_none() { return Err("no wl_shm".into()); }
        let mut idle_since: Option<Instant> = None;
        loop {
            if !wanted() {
                // nobody watching: leave after a few seconds (the connection is cheap to make again)
                match idle_since { None => idle_since = Some(Instant::now()), Some(t) if t.elapsed() > Duration::from_secs(5) => return Ok(()), _ => {} }
                std::thread::sleep(Duration::from_millis(200));
                continue;
            }
            idle_since = None;
            let t0 = Instant::now();
            st.want = None; st.buffer = None; st.file = None; st.done = None;
            let fr = mgr.capture_output(0, &output, &qh, ());
            while st.done.is_none() { queue.blocking_dispatch(&mut st).map_err(|e| format!("dispatch: {e}"))?; }
            let ok = st.done == Some(Ok(()));
            if ok {
                if let (Some((format, w, h, stride)), Some(file)) = (st.want, st.file.as_ref()) {
                    let mut raw = vec![0u8; (stride * h) as usize];
                    if file.read_exact_at(&mut raw, 0).is_ok() {
                        // wl_shm: argb8888 = 0, xrgb8888 = 1 (bytes B G R A); abgr8888 / xbgr8888 (R G B A) otherwise
                        let bgr = format == 0 || format == 1;
                        if let Some(j) = encode(w, h, stride as usize, &raw, bgr) { publish(j); }
                    }
                }
            }
            if let Some(b) = st.buffer.take() { b.destroy(); }
            fr.destroy();
            st.file = None;
            if !ok { std::thread::sleep(Duration::from_millis(250)); }
            // about ten a second: the copy and the JPEG take most of it on the Pro
            let spent = t0.elapsed();
            if spent < Duration::from_millis(90) { std::thread::sleep(Duration::from_millis(90) - spent); }
        }
    }
}

#[cfg(not(target_os = "linux"))]
mod capture {
    /// No compositor on a PC: nothing to capture.
    pub fn run() { let _ = (super::encode, super::publish, super::wanted); }
}
