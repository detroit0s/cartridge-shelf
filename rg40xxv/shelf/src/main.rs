//! cartridge-shelf-ui: the Cartridge Shelf screen for Linux handhelds (the Anbernic RG40XX V running
//! Cartridge Shelf OS), drawn natively with SDL2 and OpenGL ES: the 3D shelf, the menus, Wi-Fi,
//! brightness, sleep, updates, and starting games in the native player. No browser involved.
//! It talks to the same backend as the web shelf (cartridge-shelf on 127.0.0.1:47900).
//! Runs on a PC too (SDL2.dll next to it, the backend started with --console-sim --serve 47900):
//! keys: arrows, X = A (confirm), Z = B (back), S = X, A = Y, Q/W = L1/R1, Enter = Start,
//! Shift = Select, M = Menu, Esc quits.

#[path = "../../../native/src/pad.rs"]
#[allow(dead_code)]
mod pad;
mod backend;
mod gl;
mod gltf;
mod lang;
mod math;
mod mesh;
mod render;
mod scene;
mod sdl;
mod sfx;
mod text;
mod ui;

use backend::{ago, system_name, Backend, Game, Library};
use math::{approach, v3};
use render::{rgba, Renderer};
use scene::Scene;
use serde_json::{json, Value};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};
use ui::{item, noted, Act, ArtItem, BookItem, Books, Fonts, Gallery, Item, Keyboard, Menu, Music, Open, Song, Thumb, Toast, Ui, ACCENT, DIM, INK};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Btn { Up, Down, Left, Right, Confirm, Back, X, Y, L1, R1, Select, Start, Menu }

/// What a slow backend call does once it answers.
enum Then { Library(Option<String>), Launch, WifiList(usize), WifiDone, Update, UpdateApplied, Hw, Plain, StateInfo, Settings(&'static str), KeySet, BtList(usize), BtDone, UploadStatus, LanHosts(bool), Joined, RaStatus, RaLogin, PortsList(String, bool, usize), PortsStatus, Led(usize), Cheats(usize),
    CheatsFound, Manual, Shots(usize), SyncHost, SyncDone, Ota, OtaApplied, MediaList(&'static str, usize), External, ScreenStatus(bool), Books, BooksInfo, BookPage(String), MediaPic(usize), Read(String), Files(String, usize), FileDests(String), FileDone(String), ArtList(&'static str), ArtDone(&'static str), Msg, MusicList, MusicStatus, MusicOk, NowPlaying, MusicChanged }

/// The system apps: cases on a shelf of their own, the first entry of the consoles row.
const APPS: &[(&str, &str)] = &[("music", "Music"), ("video", "Videos"), ("pictures", "Pictures"), ("books", "Books"), ("files", "Files")];
fn apps() -> Vec<Game> {
    APPS.iter().map(|(id, name)| Game { id: format!("app:{id}"), name: lang::tr(name).to_string(), system: "__apps".into(), path: String::new(), cover: None, hero: None, color: None, last_played: None, plays: 0, playtime: 0, favorite: false }).collect()
}
fn app_act(g: &Game) -> Option<Act> {
    match g.id.as_str() {
        "app:music" => Some(Act::Music), "app:video" => Some(Act::MediaList("video", 0)), "app:pictures" => Some(Act::MediaList("pictures", 0)),
        "app:books" => Some(Act::Books), "app:files" => Some(Act::Files(String::new(), 0)), _ => None,
    }
}

struct Pending { rx: Receiver<Result<Value, String>>, then: Then, busy: Option<String> }

struct App {
    backend: Backend,
    lib: Library,
    menu: Option<Menu>,
    keyboard: Option<Keyboard>,
    toast: Option<Toast>,
    pending: Vec<Pending>,
    playing: Option<Instant>,          // a native game has the screen
    launching: Option<usize>,          // insert animation running for this game
    hw: Value,
    has_auto: bool,
    held: std::collections::HashMap<Btn, (Instant, Instant)>,   // since, next repeat
    time: f32,
    quit: bool,
    wifi_cache: Value,
    row_focus: bool, row_sel: usize, row_systems: Vec<String>, filter: Option<String>, search: Option<String>,
    lib_gen: u64, view_cache: std::cell::RefCell<Option<((u64, Option<String>, Option<String>), std::rc::Rc<Vec<Game>>)>>, media: Value, files: Value, osd: Option<(String, i32, f32)>,
    bt_cache: Value, upload_open: Option<Instant>,
    screen_on: bool, screen_addr: String,   // the screen view page (MENU > Screen on the PC), as the backend last said
    led: Value, cheats: Value,
    ports_cache: Value, ports_query: String, ports_rtr: bool, ports_offset: usize, port_installing: Option<Instant>,
    sfx: sfx::Sfx,
    sfx_q: Vec<&'static str>,
    last_input: Instant,
    found: Value, shots: Value, has_manual: bool, n_shots: usize,
    sync_open: Option<Instant>, ota_running: Option<Instant>,
    progress: Option<String>,                // a download's progress line, drawn like a busy call; B hides it, the work goes on
    preview: Option<String>, hdmi: Option<bool>,
    music: Option<Music>,                   // the music player screen (mpv plays in the background)
    books: Option<Books>,                   // the Books app: the list, and the book open at a page
    now_playing: Value, np_poll: f32, np_angle: f32, ext_poll: f32,   // the song playing while the shelf is browsed (the strip under the header)
    gallery: Option<Gallery>,                // SteamGridDB covers or backgrounds for the selected game, as a grid
    dead_tex: Vec<crate::render::Texture>,   // thumbnails of a closed gallery, freed at the next frame
}

fn main() {
    if let Err(e) = run() { eprintln!("{e}"); std::process::exit(1); }
}

fn run() -> Result<(), String> {
    let base = std::env::var("CARTRIDGE_BACKEND").unwrap_or_else(|_| "http://127.0.0.1:47900".into());
    let s = sdl::Sdl::load()?;
    unsafe {
        if (s.Init)(sdl::INIT_VIDEO | sdl::INIT_GAMECONTROLLER) != 0 { return Err(format!("SDL: {}", s.error())); }
        for (k, v) in [(sdl::GL_RED_SIZE, 8), (sdl::GL_GREEN_SIZE, 8), (sdl::GL_BLUE_SIZE, 8), (sdl::GL_DEPTH_SIZE, 16), (sdl::GL_DOUBLEBUFFER, 1)] { (s.GL_SetAttribute)(k, v); }
    }
    unsafe { (s.GL_SetAttribute)(23, 0); }   // SDL_GL_FRAMEBUFFER_SRGB_CAPABLE off: we do our own gamma
    let windowed = std::env::args().any(|a| a == "--window");
    // testing: --shot out.png [--frames N] [--script start@30,down@60,confirm@90] draws N frames, pressing
    // the listed buttons at the given frames, saves the picture and quits
    let args: Vec<String> = std::env::args().collect();
    let arg = |k: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1).cloned());
    let shot = arg("--shot");
    let shot_frames: u32 = arg("--frames").and_then(|v| v.parse().ok()).unwrap_or(90);
    let script: Vec<(u32, Btn)> = arg("--script").map(|s| s.split(',').filter_map(|p| { let (b, f) = p.split_once('@')?; Some((f.parse().ok()?, match b { "up" => Btn::Up, "down" => Btn::Down, "left" => Btn::Left, "right" => Btn::Right, "confirm" => Btn::Confirm, "back" => Btn::Back, "start" => Btn::Start, "select" => Btn::Select, "menu" => Btn::Menu, "x" => Btn::X, "y" => Btn::Y, "l1" => Btn::L1, "r1" => Btn::R1, _ => return None })) }).collect()).unwrap_or_default();
    let mut frame_no = 0u32;
    // --size WxH: a bigger window, to see the TV layout on a PC
    let (win_w, win_h) = arg("--size").and_then(|v| { let (a, b) = v.split_once('x')?; Some((a.parse().ok()?, b.parse().ok()?)) }).unwrap_or((640, 480));
    let title = std::ffi::CString::new("Cartridge Shelf").unwrap();
    let flags = sdl::WINDOW_OPENGL | sdl::WINDOW_SHOWN | if windowed { 0 } else { sdl::WINDOW_FULLSCREEN_DESKTOP };
    // OpenGL ES 2 where the driver offers it (the console; most PC drivers too), else desktop GL 2.1
    let mut ctx = std::ptr::null_mut();
    let mut win = std::ptr::null_mut();
    for (profile, maj, min) in [(sdl::GL_CONTEXT_PROFILE_ES, 2, 0), (sdl::GL_CONTEXT_PROFILE_COMPATIBILITY, 2, 1)] {
        unsafe {
            (s.GL_SetAttribute)(sdl::GL_CONTEXT_PROFILE_MASK, profile);
            (s.GL_SetAttribute)(sdl::GL_CONTEXT_MAJOR_VERSION, maj);
            (s.GL_SetAttribute)(sdl::GL_CONTEXT_MINOR_VERSION, min);
            win = (s.CreateWindow)(title.as_ptr(), sdl::POS_CENTERED, sdl::POS_CENTERED, win_w, win_h, flags);
            if win.is_null() { continue; }
            ctx = (s.GL_CreateContext)(win);
            if !ctx.is_null() { break; }
        }
    }
    if ctx.is_null() { return Err(format!("no OpenGL: {}", s.error())); }
    unsafe { (s.GL_SetSwapInterval)(1); (s.ShowCursor)(0); }
    let g = gl::Gl::load(&|n| s.proc_address(n))?;
    eprintln!("OpenGL: {} / {}", g.string(gl::VERSION), g.string(gl::RENDERER));
    let r = Renderer::new(g)?;
    // is the window's framebuffer linear or sRGB-encoded? (clear to mid grey and read it back)
    unsafe {
        let mut px = [0u8; 4];
        (r.g.ClearColor)(0.5, 0.5, 0.5, 1.0); (r.g.Clear)(gl::COLOR_BUFFER_BIT); (r.g.Finish)();
        (r.g.ReadPixels)(1, 1, 1, 1, gl::RGBA, gl::UNSIGNED_BYTE, px.as_mut_ptr() as *mut _);
        eprintln!("framebuffer probe: 0.5 reads back as {}", px[0]);
        r.set_gamma(px[0] > 160);
    }
    let fallback = text::find_font(true).ok_or("no font found (set CARTRIDGE_FONT to a .ttf)")?;
    let term_bytes = text::shelf_font("VT323-Regular.ttf").unwrap_or_else(|| fallback.clone());
    let pix_bytes = text::shelf_font("PressStart2P-Regular.ttf").unwrap_or_else(|| fallback.clone());
    let mut fonts = Fonts { pix: text::Font::new(&r.g, pix_bytes)?, term: text::Font::new(&r.g, term_bytes.clone())? };
    let font_bytes = term_bytes;
    let mut ui = Ui::new(&r);
    let mut scene = Scene::new(&r, font_bytes)?;

    // the backend: wait for it (the console starts both at boot)
    let backend = loop {
        match Backend::connect(&base) { Ok(b) => break b, Err(e) => { eprintln!("waiting for the backend: {e}"); unsafe { (s.Delay)(500) }; } }
    };
    pad::start();
    let mut app = App { backend, lib: Library::default(), menu: None, keyboard: None, toast: None, pending: vec![], playing: None, launching: None,
        hw: json!({}), has_auto: false, held: Default::default(), time: 0.0, quit: false, osd: None, wifi_cache: json!({}), row_focus: false, row_sel: 1, row_systems: vec![], filter: None, search: None, media: json!({}), files: json!({}), bt_cache: json!({}), upload_open: None, screen_on: false, screen_addr: String::new(), led: json!({}), cheats: json!({}), ports_cache: json!({}), ports_query: String::new(), ports_rtr: true, ports_offset: 0, port_installing: None, sfx: sfx::Sfx::open(&s), sfx_q: vec![], last_input: Instant::now(),
        found: json!({}), shots: json!({}), has_manual: false, n_shots: 0, sync_open: None, ota_running: None, progress: None, preview: None, hdmi: None, gallery: None, music: None, books: None, now_playing: json!({}), np_poll: -10.0, ext_poll: -10.0, lib_gen: 0, view_cache: std::cell::RefCell::new(None), np_angle: 0.0, dead_tex: vec![] };
    app.reload(None);
    app.call("music-status", json!({}), Then::NowPlaying, None);
    app.call("screen-status", json!({}), Then::ScreenStatus(false), None);
    // `--start music`: open a screen at once, for a screenshot or a preview on the PC
    if arg("--start").as_deref() == Some("music") { app.act(Act::Music); }
    if arg("--start").as_deref() == Some("books") { app.act(Act::Books); }
    app.call("hw-status", json!({}), Then::Hw, None);

    let mut ev = [0u8; 64];
    let mut last = Instant::now();
    let mut pad_seen = 0u64;
    let mut last_hw = Instant::now();
    let (mut frame_ms, mut frame_log): (Vec<f32>, Instant) = (Vec::with_capacity(700), Instant::now());
    let mut phase_ms = [0.0f32; 5];   // update, scene, ui, swap, and the rest of the loop (input, polls): where a frame's time goes
    // the backend writes "Volume 60%" or "Brightness 50%" here when the keys are pressed
    let osd_path = std::path::Path::new("/tmp/cartridge-osd");
    let mut osd_seen = std::fs::metadata(osd_path).and_then(|m| m.modified()).ok();
    while !app.quit {
        let t_loop = Instant::now();
        if let Ok(t) = std::fs::metadata(osd_path).and_then(|m| m.modified()) {
            if Some(t) != osd_seen { osd_seen = Some(t); if let Ok(s) = std::fs::read_to_string(osd_path) { app.show_osd(&s); } }
        }
        // ---- input: SDL (keyboard, PC controllers) and the console's own buttons (pad.rs)
        while unsafe { (s.PollEvent)(ev.as_mut_ptr()) } != 0 {
            match sdl::decode(&ev) {
                sdl::Event::Quit => app.quit = true,
                sdl::Event::Key { scancode, down, repeat } => {
                    if scancode == 41 && down && !repeat && windowed { app.quit = true; }
                    if let Some(b) = key_btn(scancode) { if !repeat { app.button(b, down); } }
                }
                sdl::Event::PadButton { button, down } => if let Some(b) = sdl_pad_btn(button) { app.button(b, down) },
                sdl::Event::PadAdded(i) => unsafe { (s.GameControllerOpen)(i); },
                _ => {}
            }
        }
        {
            let p = pad::PAD.lock().unwrap();
            if p.seq != pad_seen {
                pad_seen = p.seq;
                let b = p.buttons;
                let (ax, ay) = (p.axes[0], p.axes[1]);
                drop(p);
                for (i, btn) in [(1, Btn::Confirm), (0, Btn::Back), (3, Btn::X), (2, Btn::Y), (4, Btn::L1), (5, Btn::R1), (8, Btn::Select), (9, Btn::Start), (16, Btn::Menu)] { app.button(btn, b[i]); }
                app.button(Btn::Up, b[12] || ay < -0.6); app.button(Btn::Down, b[13] || ay > 0.6);
                app.button(Btn::Left, b[14] || ax < -0.5); app.button(Btn::Right, b[15] || ax > 0.5);
            }
        }
        for (f, b) in &script { if *f == frame_no { app.button(*b, true); app.button(*b, false); } }
        app.repeat();
        app.poll();
        app.sfx.on = app.lib.settings["sound"].as_bool() != Some(false);
        for q in std::mem::take(&mut app.sfx_q) { match q { "move" => app.sfx.moved(&s), "select" => app.sfx.select(&s), "back" => app.sfx.back(&s), "bump" => app.sfx.bump(&s), "launch" => app.sfx.launch(&s), _ => app.sfx.error(&s) } }
        if last_hw.elapsed() > Duration::from_secs(30) { last_hw = Instant::now(); app.call("hw-status", json!({}), Then::Hw, None); }
        // a game or port started outside the shelf (the web page, a test over SSH): the shelf steps aside for it too
        if app.playing.is_none() && app.launching.is_none() && app.time - app.ext_poll > 3.0 { app.ext_poll = app.time; app.call("external-status", json!({}), Then::External, None); }
        // the song playing in the background: polled even while the shelf idles, so the history and the strip stay true
        if app.music.is_none() && app.now_playing["running"].as_bool() == Some(true) && app.time - app.np_poll > 2.0 { app.np_poll = app.time; app.call("music-status", json!({}), Then::NowPlaying, None); }
        if let Some(t) = app.upload_open { if t.elapsed() > Duration::from_secs(2) && app.pending.is_empty() { app.upload_open = Some(Instant::now()); app.call("upload-status", json!({}), Then::UploadStatus, None); } }
        if let Some(t) = app.port_installing { if t.elapsed() > Duration::from_millis(700) && app.pending.is_empty() { app.port_installing = Some(Instant::now()); app.call("ports-status", json!({}), Then::PortsStatus, None); } }
        if let Some(t) = app.ota_running { if t.elapsed() > Duration::from_millis(700) && app.pending.is_empty() { app.ota_running = Some(Instant::now()); app.call("update-online-status", json!({}), Then::Ota, None); } }

        // ---- draw
        let now = Instant::now();
        let dt = (now - last).as_secs_f32().min(0.05);
        last = now;
        app.time += dt;
        let (mut w, mut h) = (0, 0);
        unsafe { (s.GL_GetDrawableSize)(win, &mut w, &mut h); }
        ui.resize(w, h);
        if app.playing.is_some() {
            // the native player has the screen: draw nothing heavy, check if it is back
            r.begin(w, h, v3(0.0, 0.0, 0.0));
            unsafe { (s.GL_SwapWindow)(win); (s.Delay)(100); }
            continue;
        }
        if let Some(i) = app.launching {
            if scene.play_anim.is_none() { scene.play_anim = Some((0.0, i)); }
            if scene.play_anim.map(|(t, _)| t >= 1.0).unwrap_or(false) { app.launching = None; app.launch(i); }
        } else if app.playing.is_none() { scene.play_anim = None; }
        let view = app.view();
        scene.target = app.sel().min(view.len().saturating_sub(1));
        scene.row_focus = app.row_focus;
        scene.row_target = app.row_sel;
        scene.dim += (((app.menu.is_some() || app.gallery.is_some() || app.music.is_some() || app.books.is_some()) as u8 as f32) - scene.dim) * approach(dt, 10.0);
        let theme = app.lib.settings["theme"].as_str().unwrap_or("neon").to_string();
        scene.set_theme(&r, &theme);
        let shelf = app.lib.settings["shelf"].as_str().unwrap_or("wood").to_string();
        if scene.shelf_name != shelf { scene.set_shelf(&shelf); }
        scene.set_preview(&r, &app.backend, app.preview.clone());
        scene.set_model_dirs(&app.lib.model_dirs);
        let t0 = Instant::now();
        scene.update(dt, &r, &app.backend, &view, &app.lib.games);
        let t1 = Instant::now();
        scene.draw(&r, w, h, &view);
        app.row_systems = scene.row_systems.clone();
        let t2 = Instant::now();
        app.draw_ui(&r, &mut ui, &mut fonts);
        let t3 = Instant::now();
        unsafe { (s.GL_SwapWindow)(win); }
        let t4 = Instant::now();
        for (k, d) in [(t1 - t0), (t2 - t1), (t3 - t2), (t4 - t3), (t0 - t_loop)].iter().enumerate() { phase_ms[k] += d.as_secs_f32() * 1000.0; }
        if let Some(t) = &app.toast { if app.time > t.until { app.toast = None; } }
        frame_no += 1;
        // frame times to the journal every 10 s: how smooth the shelf is, seen from a PC
        frame_ms.push(last.elapsed().as_secs_f32() * 1000.0);
        if frame_log.elapsed() > Duration::from_secs(10) {
            frame_ms.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            let n = frame_ms.len().max(1);
            eprintln!("frames: {} in {:.1} s, {:.1} ms avg, {:.1} p99, {:.1} worst{}; per frame: update {:.1}, scene {:.1}, ui {:.1}, swap {:.1}, rest {:.1} ms", frame_ms.len(), frame_log.elapsed().as_secs_f32(), frame_ms.iter().sum::<f32>() / n as f32, frame_ms[(n * 99 / 100).min(n - 1)], frame_ms.last().copied().unwrap_or(0.0), if app.last_input.elapsed() < Duration::from_secs(10) { ", with input" } else { "" }, phase_ms[0] / n as f32, phase_ms[1] / n as f32, phase_ms[2] / n as f32, phase_ms[3] / n as f32, phase_ms[4] / n as f32);
            frame_ms.clear(); frame_log = Instant::now(); phase_ms = [0.0; 5];
        }
        if let Some(path) = &shot { if frame_no >= shot_frames {
            let mut px = vec![0u8; (w * h * 4) as usize];
            unsafe { (r.g.Finish)(); (r.g.ReadPixels)(0, 0, w, h, gl::RGBA, gl::UNSIGNED_BYTE, px.as_mut_ptr() as *mut _); }
            let mut img = image::RgbaImage::from_raw(w as u32, h as u32, px).unwrap();
            image::imageops::flip_vertical_in_place(&mut img);
            img.save(path).map_err(|e| e.to_string())?;
            eprintln!("saved {path}");
            app.quit = true;
        } }
    }
    unsafe { (s.Quit)(); }
    Ok(())
}

fn key_btn(sc: i32) -> Option<Btn> {
    Some(match sc { 82 => Btn::Up, 81 => Btn::Down, 80 => Btn::Left, 79 => Btn::Right, 27 => Btn::Confirm, 29 => Btn::Back, 22 => Btn::X, 4 => Btn::Y,
        20 => Btn::L1, 26 => Btn::R1, 40 => Btn::Start, 225 | 229 => Btn::Select, 16 => Btn::Menu, _ => return None })
}
/// SDL names the face buttons by position like an Xbox pad (0 = bottom, 1 = right, 2 = left, 3 = top). The
/// console's buttons are printed the Nintendo way (A right, B bottom, X top, Y left), and the player maps
/// them by position too, so on the console the right button confirms; a PC controller keeps its own layout.
fn nintendo_labels() -> bool {
    static N: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *N.get_or_init(|| std::env::var("CARTRIDGE_PAD_LABELS").map(|v| v == "nintendo").unwrap_or(false) || std::path::Path::new("/flash/VERSION").exists())
}
fn sdl_pad_btn(b: u8) -> Option<Btn> {
    let b = if nintendo_labels() { match b { 0 => 1, 1 => 0, 2 => 3, 3 => 2, x => x } } else { b };
    Some(match b { 0 => Btn::Confirm, 1 => Btn::Back, 2 => Btn::X, 3 => Btn::Y, 4 => Btn::Select, 5 => Btn::Menu, 6 => Btn::Start, 9 => Btn::L1, 10 => Btn::R1,
        11 => Btn::Up, 12 => Btn::Down, 13 => Btn::Left, 14 => Btn::Right, _ => return None })
}

impl App {
    /// The games on the shelf: all of them, or those of the console picked in the row.
    /// The games shown, kept until the library, the console or the search changes: building it
    /// cloned the whole library (1 600 games) several times a frame.
    fn view(&self) -> std::rc::Rc<Vec<Game>> {
        let key = (self.lib_gen, self.filter.clone(), self.search.clone());
        if let Some((k, v)) = &*self.view_cache.borrow() { if *k == key { return v.clone(); } }
        let mut v: Vec<Game> = match &self.filter {
            Some(f) if f == "__apps" => apps(),
            Some(f) if f == "__fav" => self.lib.games.iter().filter(|g| g.favorite).cloned().collect(),
            Some(sys) => self.lib.games.iter().filter(|g| g.system == *sys).cloned().collect(),
            None => self.lib.games.clone(),
        };
        if let Some(q) = &self.search { let q = q.to_lowercase(); v.retain(|g| g.name.to_lowercase().contains(&q)); }
        let v = std::rc::Rc::new(v);
        *self.view_cache.borrow_mut() = Some((key, v.clone()));
        v
    }
    fn sel(&self) -> usize { self.lib.settings["__sel"].as_u64().unwrap_or(0) as usize }
    fn set_sel(&mut self, i: usize) { let n = self.view().len(); self.lib.settings["__sel"] = json!(i.min(n.saturating_sub(1))); }
    fn game(&self) -> Option<Game> { self.view().get(self.sel()).cloned() }
    fn native(&self, g: &Game) -> bool { self.lib.native.iter().any(|s| *s == g.system) }
    /// "Volume 60%": the bar at the top for a moment
    fn show_osd(&mut self, s: &str) {
        let s = s.trim();
        let pct: i32 = s.rsplit(' ').next().and_then(|p| p.trim_end_matches('%').parse().ok()).unwrap_or(0);
        self.osd = Some((s.to_string(), pct, self.time));
    }
    fn toast(&mut self, t: &str, err: bool) { if err { self.sfx_q.push("error"); } self.toast = Some(Toast { text: t.into(), err, until: self.time + if err { 4.0 } else { 2.4 } }); }

    fn call(&mut self, name: &str, body: Value, then: Then, busy: Option<&str>) {
        let rx = self.backend.api_async(name, body);
        self.pending.push(Pending { rx, then, busy: busy.map(String::from) });
    }
    fn reload(&mut self, keep: Option<String>) { self.call("library", json!({}), Then::Library(keep), None); }

    fn poll(&mut self) {
        let mut done = vec![];
        for (i, p) in self.pending.iter().enumerate() { if let Ok(res) = p.rx.try_recv() { done.push((i, res)); } }
        for (i, res) in done.into_iter().rev() {
            let p = self.pending.remove(i);
            match res {
                Err(e) => {
                    if let (Then::ArtList(_), Some(g)) = (&p.then, &mut self.gallery) { g.loading = false; g.message = e.clone(); } else { self.toast(&e, true); }
                    if matches!(p.then, Then::Launch) { self.playing = None; }
                    if let Then::BookPage(_) = &p.then { if let Some(b) = &mut self.books { if let Some(o) = &mut b.open { o.loading = false; } } }
                }
                Ok(v) => self.finish(p.then, v),
            }
        }
    }

    fn finish(&mut self, then: Then, v: Value) {
        match then {
            Then::Library(keep) => {
                let sel_id = keep.or_else(|| self.game().map(|g| g.id));
                let s = self.sel();
                let mut lib = backend::parse_library(&v);
                lang::set(lib.settings["lang"].as_str());
                lib.settings["__sel"] = json!(sel_id.and_then(|id| lib.games.iter().position(|g| g.id == id)).unwrap_or(s));
                self.lib = lib; self.lib_gen += 1;
                if v["message"].is_string() { let m = v["message"].as_str().unwrap().to_string(); self.toast(&m, false); }
            }
            Then::Settings(key) => { self.finish(Then::Library(None), v); self.menu = Some(self.main_menu(key)); }
            Then::LanHosts(link) => { self.menu = Some(self.lan_menu(&v, link)); }
            Then::PortsList(q, rtr, off) => { self.ports_cache = v.clone(); self.ports_query = q; self.ports_rtr = rtr; self.ports_offset = off; self.menu = Some(self.ports_menu(&v)); }
            Then::Cheats(sel) => { self.cheats = v; self.menu = Some(self.cheats_menu(sel)); }
            Then::Led(sel) => {
                self.led = v.clone();
                if let Some(e) = v["error"].as_str() { self.toast(e, true); }
                if v["available"].as_bool() == Some(false) { self.toast("This console has no stick light", true); self.menu = Some(self.main_menu("Stick light")); }
                else { self.menu = Some(self.led_menu(sel)); }
            }
            Then::PortsStatus => {
                if v["done"].as_bool() == Some(true) {
                    self.port_installing = None; self.progress = None;
                    let name = v["name"].as_str().unwrap_or("").trim_end_matches(".zip").to_string();
                    if name.is_empty() {} else if v["error"].as_str().unwrap_or("").is_empty() { self.toast(&format!("{name} installed: it is on the shelf as a PC port"), false); self.call("scan-roms", json!({}), Then::Library(None), None); }
                    else { self.toast(&format!("{}: {}", name, v["error"].as_str().unwrap_or("")), true); }
                    self.menu = Some(self.ports_menu(&self.ports_cache.clone()));
                } else {
                    let (got, total) = (v["got"].as_u64().unwrap_or(0), v["total"].as_u64().unwrap_or(0));
                    let step = v["step"].as_str().unwrap_or("").to_string();
                    let text = if total > 0 { format!("{step}: {} of {} MB", got / 1_000_000, total / 1_000_000) } else { step };
                    self.progress = Some(text);
                }
            }
            Then::RaStatus => { self.menu = Some(self.ra_menu(v["user"].as_str())); }
            Then::RaLogin => { let u = v["user"].as_str().unwrap_or("").to_string(); self.toast(&format!("Logged in as {u}: achievements count from the next game"), false); self.menu = Some(self.ra_menu(Some(&u))); }
            Then::Joined => { if v["fake"].as_bool() == Some(true) { self.toast("Joining works on the console (the game comes from the host)", false); } else { self.playing = Some(Instant::now()); self.call("external-status", json!({}), Then::Plain, None); } }
            Then::BtList(sel) => { self.bt_cache = v.clone(); self.menu = Some(self.bt_menu(&v, sel)); }
            Then::BtDone => { let m = v["message"].as_str().unwrap_or("Done").to_string(); self.toast(&m, false); self.act(Act::Bluetooth); }
            Then::ScreenStatus(open) => { self.screen_on = v["on"].as_bool() == Some(true); self.screen_addr = v["address"].as_str().unwrap_or("").to_string(); if open { self.menu = Some(self.screen_menu()); } }
            Then::UploadStatus => {
                if self.upload_open.is_some() {
                    let before = self.lib.games.len();
                    self.menu = Some(self.upload_menu(&v));
                    let _ = before;
                    self.reload(None);
                }
            }
            Then::KeySet => {
                let ok = v["sgdb"].as_bool() == Some(true);
                self.finish(Then::Library(None), v);
                if ok { self.toast("SteamGridDB connected: art downloads by itself when online", false); } else { self.toast("That key was not accepted", true); }
                self.menu = Some(self.main_menu("SteamGridDB"));
            }
            Then::Launch => { self.playing = Some(Instant::now()); self.call("external-status", json!({}), Then::Plain, None); }
            Then::External => { if v["running"].as_bool() == Some(true) && self.playing.is_none() && self.launching.is_none() { self.playing = Some(Instant::now()); self.menu = None; self.keyboard = None; self.call("external-status", json!({}), Then::Plain, None); } }
            Then::Plain => {
                if self.playing.is_some() {
                    if v["running"].as_bool() == Some(false) && self.playing.map(|t| t.elapsed() > Duration::from_secs(2)).unwrap_or(false) {
                        self.playing = None;
                        self.reload(None);
                    } else {
                        std::thread::sleep(Duration::from_millis(300));
                        self.call("external-status", json!({}), Then::Plain, None);
                    }
                }
            }
            Then::Hw => {
                let hdmi = v["hdmi"].as_bool();
                if let (Some(now), Some(was)) = (hdmi, self.hdmi) { if now != was { self.toast(if now { "TV connected: the shelf and games show there" } else { "TV disconnected" }, false); } }
                self.hdmi = hdmi;
                self.hw = v;
            }
            Then::StateInfo => {
                self.has_auto = v["auto"].as_bool().unwrap_or(false);
                self.has_manual = v["manual"].as_bool().unwrap_or(false);
                self.n_shots = v["shots"].as_u64().unwrap_or(0) as usize;
                self.menu = Some(self.cart_menu());
            }
            Then::CheatsFound => { self.found = v; self.menu = Some(self.found_menu(0)); }
            Then::Manual => { self.menu = Some(self.manual_menu(&v)); }
            Then::MediaList(kind, sel) => { self.media = v; self.menu = Some(self.media_list_menu(kind, sel)); }
            Then::MediaPic(i) => { self.preview = v["file"].as_str().map(String::from); self.menu = Some(self.picture_menu(i)); }
            Then::Read(path) => { self.menu = Some(self.book_menu(&v, &path)); }
            Then::Books => {
                // the files first (shown at once), then what each says about itself and where it was left
                let items: Vec<BookItem> = v["items"].as_array().into_iter().flatten().map(|it| {
                    let path = it["path"].as_str().unwrap_or("").to_string();
                    BookItem { cover_url: self.backend.book_cover_url(&path), path, name: it["name"].as_str().unwrap_or("?").to_string(), dir: it["dir"].as_str().unwrap_or("").to_string(), size: it["size"].as_u64().unwrap_or(0), title: String::new(), author: String::new(), page: 0, pages: 0, when: 0 }
                }).collect();
                let paths: Vec<String> = items.iter().map(|i| i.path.clone()).collect();
                if let Some(b) = &mut self.books {
                    let mut items = items; items.sort_by_key(|i| i.name.to_lowercase());
                    let dead = b.take_textures(); self.dead_tex.extend(dead);
                    b.set_items(items);
                }
                if !paths.is_empty() { self.call("books-info", json!({ "paths": paths }), Then::BooksInfo, None); }
            }
            Then::BooksInfo => {
                if let Some(b) = &mut self.books {
                    let keep = if b.sel > 0 { b.items.get(b.sel).map(|i| i.path.clone()) } else { None };
                    for info in v["books"].as_array().into_iter().flatten() {
                        if let Some(it) = b.items.iter_mut().find(|i| Some(i.path.as_str()) == info["path"].as_str()) {
                            it.title = info["title"].as_str().unwrap_or("").to_string();
                            it.author = info["author"].as_str().unwrap_or("").to_string();
                            it.page = info["page"].as_u64().unwrap_or(0) as usize;
                            it.pages = info["pages"].as_u64().unwrap_or(0) as usize;
                            it.when = info["when"].as_u64().unwrap_or(0);
                        }
                    }
                    // last read first, then by title
                    let mut order: Vec<usize> = (0..b.items.len()).collect();
                    order.sort_by(|&a, &c| { let (ia, ic) = (&b.items[a], &b.items[c]); ic.when.cmp(&ia.when).then_with(|| (if ia.title.is_empty() { &ia.name } else { &ia.title }).to_lowercase().cmp(&(if ic.title.is_empty() { &ic.name } else { &ic.title }).to_lowercase())) });
                    let items: Vec<BookItem> = order.iter().map(|&i| std::mem::replace(&mut b.items[i], BookItem { path: String::new(), name: String::new(), dir: String::new(), size: 0, title: String::new(), author: String::new(), page: 0, pages: 0, when: 0, cover_url: String::new() })).collect();
                    let thumbs: Vec<Thumb> = order.iter().map(|&i| std::mem::replace(&mut b.thumbs[i], Thumb::Failed)).collect();
                    b.items = items; b.thumbs = thumbs;
                    if let Some(p) = keep { if let Some(k) = b.items.iter().position(|i| i.path == p) { b.sel = k; } }
                }
            }
            Then::BookPage(path) => {
                let base = self.backend.base.clone();
                if let Some(b) = &mut self.books {
                    if let Some(o) = &mut b.open {
                        if o.path == path {
                            o.pages = v["pages"].as_u64().unwrap_or(1).max(1) as usize;
                            // a picture book turns its own pages (the call only keeps the bookmark); text, and the
                            // first page of any book, come from here
                            if o.loading { o.page = v["page"].as_u64().unwrap_or(0) as usize; }
                            o.loading = false;
                            match v["image"].as_str() {
                                Some(_) => { o.text = String::new(); o.pictures = true; if o.book_url.is_empty() { o.book_url = format!("{base}/covers/pages/{}/", v["book"].as_str().unwrap_or("")); } }
                                None => { o.text = v["text"].as_str().unwrap_or("").to_string(); }
                            }
                        }
                    }
                }
            }
            Then::Files(path, sel) => { self.files = v; self.menu = Some(self.files_menu(&path, sel)); }
            Then::FileDests(path) => { self.menu = Some(self.file_move_menu(&path, &v)); }
            Then::FileDone(dir) => { self.toast("Done", false); self.act(Act::Files(dir, 0)); }
            Then::Shots(sel) => {
                if v["library"].is_object() { self.finish(Then::Library(None), v.clone()); self.toast("Screenshot set as the cover", false); self.act(Act::CartMenu); return; }
                self.shots = v; self.menu = Some(self.shots_menu(sel));
            }
            Then::ArtList(kind) => {
                if let Some(g) = &mut self.gallery { if g.kind == kind && g.loading {
                    let items = v["items"].as_array().cloned().unwrap_or_default().iter().map(|it| ArtItem {
                        url: it["url"].as_str().unwrap_or("").to_string(), thumb: self.backend.thumb_url(it["thumb"].as_str().unwrap_or("")),
                        w: it["w"].as_u64().unwrap_or(0), h: it["h"].as_u64().unwrap_or(0), author: it["author"].as_str().unwrap_or("").to_string() }).collect();
                    g.fill(items);
                } }
            }
            Then::MusicList => {
                if let Some(m) = &mut self.music {
                    let songs = v["items"].as_array().cloned().unwrap_or_default().iter().map(|f| { let path = f["path"].as_str().unwrap_or("").to_string(); Song { name: f["name"].as_str().unwrap_or("?").to_string(), art_url: self.backend.music_art_url(&path), path, dir: f["dir"].as_str().unwrap_or("").to_string(), title: f["title"].as_str().unwrap_or("").to_string(), artist: f["artist"].as_str().unwrap_or("").to_string(), album: f["album"].as_str().unwrap_or("").to_string(), genre: f["genre"].as_str().unwrap_or("").to_string(), seconds: f["seconds"].as_u64().unwrap_or(0) as u32 } }).collect();
                    m.history = v["history"].as_array().into_iter().flatten().filter_map(|x| x.as_str()).map(String::from).collect();
                    if let Some((k, name)) = m.filter.clone() { if k == "playlist" && !v["playlists"].as_array().into_iter().flatten().any(|p| p["name"].as_str() == Some(name.as_str())) { m.filter = None; } }
                    m.playlists = v["playlists"].as_array().into_iter().flatten().map(|p| (p["name"].as_str().unwrap_or("").to_string(), p["paths"].as_array().into_iter().flatten().filter_map(|x| x.as_str()).map(String::from).collect())).collect();
                    m.set_songs(songs);
                    m.sel = m.sel.min(m.shown().len().saturating_sub(1));
                    // the list opens on the song that is playing
                    if let Some(p) = m.playing_path().map(String::from) { let shown = m.shown(); if let Some(k) = shown.iter().position(|&i| m.songs[i].path == p) { m.sel = k; } }
                }
            }
            Then::MusicStatus => { self.now_playing = v.clone(); if let Some(m) = &mut self.music { m.status = v; } }
            Then::NowPlaying => { self.now_playing = v; }
            Then::MusicChanged => { if let Some(msg) = v["message"].as_str() { self.toast(msg, false); } else { self.toast("Done", false); } self.call("media-list", json!({ "kind": "music" }), Then::MusicList, None); }
            Then::MusicOk => { self.np_poll = -10.0; if let Some(m) = &mut self.music { m.last_poll = -10.0; } }
            Then::Msg => { if let Some(m) = v["message"].as_str() { self.toast(m, false); } self.menu = Some(self.main_menu("SteamGridDB")); }
            Then::ArtDone(kind) => {
                self.finish(Then::Library(None), v.clone());
                self.toast(if kind == "heroes" { "Background set" } else { "Cover set" }, false);
                self.act(Act::CartMenu);
            }
            Then::SyncHost => { self.menu = Some(self.sync_host_menu(&v)); }
            Then::SyncDone => {
                self.sync_open = None;
                let (m, pl, pu) = (v["matched"].as_u64().unwrap_or(0), v["pulled"].as_u64().unwrap_or(0), v["pushed"].as_u64().unwrap_or(0));
                let text = if m == 0 { format!("No game in common with that device (it has {} games with saves). Games match by console and name.", v["remoteGames"].as_u64().unwrap_or(0)) }
                    else { format!("{m} games in common.\n{pl} newer files copied here, {pu} sent over.{}", if pl + pu == 0 { " Everything was already the same." } else { "" }) };
                self.menu = Some(Menu::new("SAVES SYNCED", vec![item("OK", Act::MainMenu(0))]).text(&text).cancel(Act::MainMenu(0)));
                if pl > 0 { self.reload(None); }
            }
            Then::Ota => {
                if v["done"].as_bool() == Some(true) {
                    self.ota_running = None; self.progress = None;
                    let err = v["error"].as_str().unwrap_or("").to_string();
                    if err.is_empty() {
                        let ver = v["version"].as_str().unwrap_or("?").to_string();
                        self.menu = Some(Menu::new("UPDATE DOWNLOADED", vec![item(&format!("Install {ver}"), Act::UpdateOnlineApply), item("Not now", Act::MainMenu(0))])
                            .text(&format!("{ver} is downloaded and checked. Installing stages it for the next restart; your games, saves and settings stay.")).cancel(Act::MainMenu(0)));
                    } else { self.toast(&err, true); self.menu = Some(self.main_menu("System update")); }
                } else {
                    let (got, total) = (v["got"].as_u64().unwrap_or(0), v["total"].as_u64().unwrap_or(0));
                    let step = v["step"].as_str().unwrap_or("").to_string();
                    let text = if total > 0 { format!("{step}: {} of {} MB", got / 1_000_000, total / 1_000_000) } else { step };
                    self.progress = Some(text);
                }
            }
            Then::OtaApplied => { self.finish(Then::UpdateApplied, v); }
            Then::WifiList(sel) => { self.wifi_cache = v.clone(); self.menu = Some(self.wifi_menu(&v, sel)); }
            Then::WifiDone => { let m = v["message"].as_str().unwrap_or("Done").to_string(); self.toast(&m, false); self.act(Act::Wifi); }
            Then::Update => { self.menu = Some(self.update_menu(&v)); }
            Then::UpdateApplied => {
                let ver = v["staged"].as_str().unwrap_or("The update").to_string();
                self.menu = Some(Menu::new("SYSTEM UPDATE", vec![item("Restart now", Act::Power("reboot")), item("Later", Act::MainMenu(0))])
                    .text(&format!("{ver} is ready. The console installs it while restarting (about a minute); your games, saves and settings stay."))
                    .cancel(Act::MainMenu(0)));
            }
        }
    }

    // ---------------------------------------------------------------- input
    fn button(&mut self, b: Btn, down: bool) {
        if down {
            self.last_input = Instant::now();
            if self.held.contains_key(&b) { return; }
            let now = Instant::now();
            self.held.insert(b, (now, now + Duration::from_millis(380)));
            self.press(b);
        } else {
            self.held.remove(&b);
        }
    }
    fn repeat(&mut self) {
        let now = Instant::now();
        let mut fire = vec![];
        for (b, (_, next)) in self.held.iter_mut() {
            if matches!(b, Btn::Up | Btn::Down | Btn::Left | Btn::Right | Btn::L1 | Btn::R1) && now >= *next { *next = now + Duration::from_millis(85); fire.push(*b); }
        }
        for b in fire { self.press(b); }
    }

    fn press(&mut self, b: Btn) {
        if self.playing.is_some() || self.launching.is_some() { return; }
        if self.pending.iter().any(|p| p.busy.is_some()) { return; }
        if self.progress.is_some() { if matches!(b, Btn::Back) { self.progress = None; self.toast("It goes on in the background", false); } return; }
        if let Some(k) = &mut self.keyboard {
            let done = match b {
                Btn::Left => { k.mv(-1, 0); None } Btn::Right => { k.mv(1, 0); None } Btn::Up => { k.mv(0, -1); None } Btn::Down => { k.mv(0, 1); None }
                Btn::Confirm => k.press(), Btn::Back => { k.value.pop(); None } Btn::X => { k.shift = !k.shift; None } Btn::Y => { k.type_str(" "); None }
                Btn::Start => k.ok(), Btn::Select | Btn::Menu => Some(None), _ => None,
            };
            if let Some(result) = done {
                let k = self.keyboard.take().unwrap();
                let a = (k.then)(result);
                self.act(a);
            } else if matches!(b, Btn::Confirm | Btn::Start) && self.keyboard.as_ref().map(|k| k.value.chars().count() < k.min).unwrap_or(false) && self.keyboard.as_ref().map(|k| k.y == 4 && k.x == 4 || b == Btn::Start).unwrap_or(false) {
                let min = self.keyboard.as_ref().unwrap().min;
                self.toast(&format!("At least {min} characters"), true);
            }
            return;
        }
        if self.books.is_some() && self.menu.is_none() {
            enum Op { Nothing, Page(String, usize), Toggle(&'static str), Open(usize), CloseBook, CloseApp, Menu, GridMenu }
            let (op, sfx) = {
                let bk = self.books.as_mut().unwrap();
                match &mut bk.open {
                    Some(o) => {
                        let pictures = o.pictures;
                        // pages run right to left in a manga, when asked
                        let (prev, next) = if pictures && bk.rtl { (Btn::Right, Btn::Left) } else { (Btn::Left, Btn::Right) };
                        let (prev2, next2) = if pictures && bk.rtl { (Btn::R1, Btn::L1) } else { (Btn::L1, Btn::R1) };
                        let turn = |o: &mut Open, d: i64| -> (Op, &'static str) {
                            let n = o.page as i64 + d;
                            // a picture book turns at once (the page is fetched by URL and may be there already); text waits for its page
                            if n < 0 || n >= o.pages as i64 || (o.loading && !o.pictures) { (Op::Nothing, "bump") } else { if o.pictures { o.page = n as usize; } else { o.loading = true; } (Op::Page(o.path.clone(), n as usize), "move") }
                        };
                        if let Some(t) = bk.picker {
                            // the page picker: 1, 10 or 50 pages at a time (a manga's left is forward), A goes there
                            let last = o.pages.saturating_sub(1) as i64;
                            let flip = if pictures && bk.rtl { -1 } else { 1 };
                            let step: i64 = match b { Btn::Left => -flip, Btn::Right => flip, Btn::Up => -10, Btn::Down => 10, Btn::L1 => -50 * flip, Btn::R1 => 50 * flip, _ => 0 };
                            if step != 0 { let nt = (t as i64 + step).clamp(0, last) as usize; if nt == t { (Op::Nothing, "bump") } else { bk.picker = Some(nt); (Op::Nothing, "move") } }
                            else if b == Btn::Confirm || b == Btn::Start { bk.picker = None; bk.scroll = 0.0; let r = turn(o, t as i64 - o.page as i64); if matches!(r.0, Op::Nothing) { (Op::Nothing, "select") } else { (r.0, "select") } }
                            else if b == Btn::Back || b == Btn::Select || b == Btn::Menu { bk.picker = None; (Op::Nothing, "back") }
                            else { (Op::Nothing, "") }
                        }
                        else if b == Btn::Start || b == Btn::Select { (Op::Menu, "select") }
                        else if b == prev || b == prev2 { let r = turn(o, -1); bk.scroll = 0.0; r }
                        else if b == next || b == next2 || b == Btn::Confirm { let r = turn(o, 1); bk.scroll = 0.0; r }
                        else if pictures && (b == Btn::Up || b == Btn::Down) {
                            if bk.fit_width { bk.scroll += if b == Btn::Down { 120.0 } else { -120.0 }; (Op::Nothing, "move") }
                            else { turn(o, if b == Btn::Down { 1 } else { -1 }) }
                        }
                        else if !pictures && (b == Btn::Up || b == Btn::Down) { turn(o, if b == Btn::Down { 1 } else { -1 }) }
                        else if b == Btn::X { (Op::Toggle(if pictures { "fit" } else { "font" }), "select") }
                        else if b == Btn::Y { (Op::Toggle(if pictures { "rtl" } else { "paper" }), "select") }
                        else if b == Btn::Back || b == Btn::Menu { (Op::CloseBook, "back") }
                        else { (Op::Nothing, "") }
                    }
                    None => {
                        let n = bk.items.len(); let cols = ui::BOOK_COLS;
                        match b {
                            Btn::Left => if bk.sel > 0 { bk.sel -= 1; (Op::Nothing, "move") } else { (Op::Nothing, "bump") },
                            Btn::Right => if bk.sel + 1 < n { bk.sel += 1; (Op::Nothing, "move") } else { (Op::Nothing, "bump") },
                            Btn::Up => if bk.sel >= cols { bk.sel -= cols; (Op::Nothing, "move") } else { (Op::Nothing, "bump") },
                            Btn::Down => if bk.sel + cols < n { bk.sel += cols; (Op::Nothing, "move") } else if bk.sel / cols + 1 < (n + cols - 1) / cols { bk.sel = n - 1; (Op::Nothing, "move") } else { (Op::Nothing, "bump") },
                            Btn::Confirm => if n == 0 { (Op::Nothing, "bump") } else { (Op::Open(bk.sel), "select") },
                            Btn::Start | Btn::Select => if n == 0 { (Op::Nothing, "bump") } else { (Op::GridMenu, "select") },
                            Btn::Back | Btn::Menu => (Op::CloseApp, "back"),
                            _ => (Op::Nothing, ""),
                        }
                    }
                }
            };
            if !sfx.is_empty() { self.sfx_q.push(sfx); }
            let font = self.books.as_ref().map(|b| b.font).unwrap_or(1);
            let (_, lines, cols) = ui::book_page_size(font);
            match op {
                Op::Nothing => {}
                Op::Page(path, n) => self.call("read", json!({ "path": path, "page": n, "lines": lines, "cols": cols }), Then::BookPage(path), None),
                Op::Toggle(k) => self.book_toggle(k),
                Op::Open(i) => self.act(Act::BookOpen(i)),
                Op::Menu => self.menu = Some(self.reader_menu()),
                Op::GridMenu => self.menu = Some(self.book_grid_menu()),
                Op::CloseBook => self.act(Act::BookClose),
                Op::CloseApp => { if let Some(mut b) = self.books.take() { self.dead_tex.extend(b.take_textures()); } }
            }
            return;
        }
        if self.music.is_some() && self.menu.is_none() {
            // what the button does is decided with the player borrowed, done once it is released
            enum Op { Nothing, Call(&'static str, Value, Option<&'static str>), Shuffle, Search(String), Filter, SongMenu, Close }
            let (op, sfx) = {
                let m = self.music.as_mut().unwrap();
                let shown = m.shown();
                match b {
                    Btn::Up => if m.sel > 0 { m.sel -= 1; (Op::Nothing, "move") } else { (Op::Nothing, "bump") },
                    Btn::Down => if m.sel + 1 < shown.len() { m.sel += 1; (Op::Nothing, "move") } else { (Op::Nothing, "bump") },
                    Btn::Left => (Op::Call("music-cmd", json!({ "cmd": "seek", "value": -10 }), None), ""),
                    Btn::Right => (Op::Call("music-cmd", json!({ "cmd": "seek", "value": 10 }), None), ""),
                    Btn::L1 => (Op::Call("music-cmd", json!({ "cmd": "prev" }), None), ""),
                    Btn::R1 => (Op::Call("music-cmd", json!({ "cmd": "next" }), None), ""),
                    Btn::Select => if m.status["running"].as_bool() == Some(true) { (Op::Shuffle, "select") } else { (Op::Nothing, "bump") },
                    Btn::Confirm => match shown.get(m.sel) {
                        None => (Op::Nothing, "bump"),
                        Some(&i) if m.playing_path() == Some(m.songs[i].path.as_str()) => (Op::Call("music-cmd", json!({ "cmd": "pause" }), None), "select"),
                        Some(_) => {
                            let paths: Vec<String> = shown.iter().map(|&k| m.songs[k].path.clone()).collect();
                            (Op::Call("music-play", json!({ "paths": paths, "start": m.sel }), Some("Starting")), "select")
                        }
                    },
                    Btn::X => (Op::Filter, "select"),
                    Btn::Y => (Op::Search(m.query.clone()), ""),
                    Btn::Start => (Op::SongMenu, "select"),
                    Btn::Back | Btn::Menu => (Op::Close, "back"),
                }
            };
            if !sfx.is_empty() { self.sfx_q.push(sfx); }
            match op {
                Op::Nothing => {}
                Op::Call(name, body, busy) => self.call(name, body, Then::MusicOk, busy),
                Op::Shuffle => { self.call("music-cmd", json!({ "cmd": "shuffle" }), Then::MusicOk, None); self.toast("Shuffled", false); }
                Op::Search(cur) => { self.keyboard = Some(Keyboard { title: "SEARCH SONGS (EMPTY CLEARS)".into(), value: cur, x: 0, y: 1, sym: false, shift: false, min: 0, then: Box::new(|v| Act::MusicQuery(v)) }); }
                Op::Filter => { self.menu = Some(self.music_browse_menu()); }
                Op::SongMenu => { if self.music_sel_path().is_some() { self.menu = Some(self.music_song_menu()); } }
                Op::Close => { if let Some(mut m) = self.music.take() { self.dead_tex.extend(m.take_textures()); } }
            }
            return;
        }
        if let Some(g) = &mut self.gallery {
            match b {
                Btn::Left => { if g.mv(-1, 0) { self.sfx_q.push("move"); } else { self.sfx_q.push("bump"); } }
                Btn::Right => { if g.mv(1, 0) { self.sfx_q.push("move"); } else { self.sfx_q.push("bump"); } }
                Btn::Up => { if g.mv(0, -1) { self.sfx_q.push("move"); } else { self.sfx_q.push("bump"); } }
                Btn::Down => { if g.mv(0, 1) { self.sfx_q.push("move"); } else { self.sfx_q.push("bump"); } }
                Btn::L1 => { let c = g.cols() as i32 * 3; if g.mv(0, -c) { self.sfx_q.push("move"); } }
                Btn::R1 => { let c = g.cols() as i32 * 3; if g.mv(0, c) { self.sfx_q.push("move"); } }
                Btn::Confirm => {
                    let pick = g.items.get(g.sel).map(|it| (g.kind, it.url.clone()));
                    if let (Some((kind, url)), Some(game)) = (pick, self.game()) {
                        self.sfx_q.push("select"); self.gallery_close();
                        self.call("sgdb-pick", json!({ "id": game.id, "kind": kind, "url": url }), Then::ArtDone(kind), Some(if kind == "heroes" { "Setting the background" } else { "Setting the cover" }));
                    }
                }
                Btn::Back | Btn::Start | Btn::Menu => { self.sfx_q.push("back"); self.gallery_close(); self.act(Act::CartMenu); }
                _ => {}
            }
            return;
        }
        if let Some(m) = &mut self.menu {
            match b {
                Btn::Up => { m.step(-1); self.sfx_q.push("move"); } Btn::Down => { m.step(1); self.sfx_q.push("move"); }
                Btn::Confirm => { let it = m.items.get(m.sel).cloned(); if let Some(it) = it { if it.disabled { self.sfx_q.push("bump"); } else { self.sfx_q.push("select"); self.act(it.act); } } }
                Btn::Back | Btn::Start | Btn::Menu => { self.sfx_q.push("back"); let a = m.on_cancel.clone(); self.act(a); }
                _ => {}
            }
            return;
        }
        let n = self.view().len();
        if self.row_focus {
            let rn = self.row_systems.len() + 2;   // + the system apps + "all"
            match b {
                Btn::Left => { if self.row_sel > 0 { self.row_sel -= 1; self.sfx_q.push("move"); } else { self.sfx_q.push("bump"); } }
                Btn::Right => { if self.row_sel + 1 < rn { self.row_sel += 1; self.sfx_q.push("move"); } else { self.sfx_q.push("bump"); } }
                Btn::Confirm => {
                    self.filter = match self.row_sel { 0 => Some("__apps".to_string()), 1 => None, k => self.row_systems.get(k - 2).cloned() };
                    self.set_sel(0); self.row_focus = false; self.sfx_q.push("select");
                    let t = match &self.filter { Some(s) if s == "__apps" => lang::tr("System apps").to_string(), Some(s) if s == "__fav" => lang::tr("Favourites").to_string(), Some(s) => format!("{} {}", system_name(s), lang::tr("games")), None => lang::tr("All games").to_string() };
                    self.toast(&t, false);
                }
                Btn::Back | Btn::Up => { self.row_focus = false; self.sfx_q.push("back"); }
                _ => {}
            }
            return;
        }
        match b {
            Btn::Down => {
                self.row_sel = match &self.filter { None => 1, Some(f) if f == "__apps" => 0, Some(f) => self.row_systems.iter().position(|s| s == f).map(|p| p + 2).unwrap_or(1) };
                self.row_focus = true; self.sfx_q.push("move");
            }
            Btn::Left => { if n > 0 { let s = self.sel(); self.set_sel(s.saturating_sub(1)); self.sfx_q.push(if s == 0 { "bump" } else { "move" }); } }
            Btn::Right => { if n > 0 { let s = self.sel(); self.set_sel((s + 1).min(n - 1)); self.sfx_q.push(if s + 1 >= n { "bump" } else { "move" }); } }
            Btn::L1 => { let s = self.sel(); self.set_sel(s.saturating_sub(5)); }
            Btn::R1 => { let s = self.sel(); self.set_sel((s + 5).min(n.saturating_sub(1))); }
            Btn::Y if self.now_playing["running"].as_bool() == Some(true) => { self.sfx_q.push("select"); self.act(Act::MusicMenu); }
            Btn::Confirm | Btn::Up | Btn::X | Btn::Y => { if n > 0 { self.sfx_q.push("select"); match self.game().and_then(|g| app_act(&g)) { Some(a) => self.act(a), None => self.act(Act::CartMenu) } } }
            Btn::Start | Btn::Menu | Btn::Select => { self.sfx_q.push("select"); self.act(Act::MainMenu(0)) }
            _ => {}
        }
    }

    // ---------------------------------------------------------------- actions
    fn act(&mut self, a: Act) {
        match a {
            Act::Nop => {}
            Act::Close => { self.menu = None; self.preview = None; }
            Act::Back(inner) => self.act(*inner),
            Act::MainMenu(i) => { self.menu = Some(self.main_menu_at(i)); }
            Act::CartMenu => {
                self.menu = None;
                self.preview = None;
                if let Some(g) = self.game() {
                    if self.native(&g) { self.call("native-state", json!({ "id": g.id }), Then::StateInfo, None); } else { self.has_auto = false; self.menu = Some(self.cart_menu()); }
                }
            }
            Act::Play { fresh } => {
                self.menu = None;
                if let Some(g) = self.game() {
                    let i = self.sel();
                    self.lib.settings["__fresh"] = json!(fresh);
                    self.sfx_q.push("launch");
                    let _ = &g;
                    self.launching = Some(i);
                }
            }
            Act::Rescan => { self.menu = None; self.call("scan-roms", json!({}), Then::Library(None), Some("Looking for games")); }
            Act::Setting(key) => {
                let s = &self.lib.settings;
                let body = match key {
                    "sound" => json!({ "sound": s["sound"].as_bool() == Some(false) }),
                    "sort" => { let keys = ["az", "recent", "played", "system"]; let cur = s["sort"].as_str().unwrap_or("az"); let n = keys[(keys.iter().position(|k| *k == cur).unwrap_or(0) + 1) % 4]; json!({ "sort": n }) }
                    "theme" => { let keys = ["neon", "bedroom", "arcade", "night"]; let cur = s["theme"].as_str().unwrap_or("neon"); let n = keys[(keys.iter().position(|k| *k == cur).unwrap_or(0) + 1) % 4]; json!({ "theme": n }) }
                    "lang" => { let cur = s["lang"].as_str().unwrap_or("en"); let n = lang::CODES[(lang::CODES.iter().position(|k| *k == cur).unwrap_or(0) + 1) % lang::CODES.len()]; json!({ "lang": n }) }
                    "shelf" => { let keys = ["wood", "oak", "metal", "black", "holiday"]; let cur = s["shelf"].as_str().unwrap_or("wood"); let n = keys[(keys.iter().position(|k| *k == cur).unwrap_or(0) + 1) % 5]; json!({ "shelf": n }) }
                    _ => json!({}),
                };
                self.call("settings", body, Then::Settings(key), None);
            }
            Act::Theme | Act::Sort | Act::Filter => {}
            Act::Wifi => self.call("wifi-list", json!({}), Then::WifiList(0), Some("Looking for Wi-Fi networks")),
            Act::WifiPick(i) => { let v = self.wifi_cache.clone(); self.menu = Some(self.wifi_network_menu(&v, i)); }
            Act::WifiConnect(name, pass) => {
                match pass {
                    Some(p) => self.call("wifi-connect", json!({ "name": name, "passphrase": p }), Then::WifiDone, Some(&format!("Connecting to {name}"))),
                    None => {
                        let known = self.wifi_cache["networks"].as_array().into_iter().flatten().any(|n| n["name"].as_str() == Some(&name) && (n["known"].as_bool() == Some(true) || n["security"].as_str() == Some("open")));
                        if known { self.call("wifi-connect", json!({ "name": name }), Then::WifiDone, Some(&format!("Connecting to {name}"))); }
                        else {
                            self.menu = None;
                            let nm = name.clone();
                            self.keyboard = Some(Keyboard { title: format!("PASSWORD FOR {}", name.to_uppercase()), value: String::new(), x: 0, y: 1, sym: false, shift: false, min: 8,
                                then: Box::new(move |v| match v { Some(p) => Act::WifiConnect(nm.clone(), Some(p)), None => Act::Wifi }) });
                        }
                    }
                }
            }
            Act::WifiDisconnect => self.call("wifi-disconnect", json!({}), Then::WifiDone, Some("Disconnecting")),
            Act::WifiForget(name) => self.call("wifi-forget", json!({ "name": name }), Then::WifiDone, Some("Forgetting")),
            Act::Brightness => {
                let cur = self.hw["brightness"].as_i64().unwrap_or(60);
                let next = [20, 40, 60, 80, 100].into_iter().find(|&x| x > cur).unwrap_or(20);
                self.call("hw-set", json!({ "brightness": next }), Then::Hw, None);
                self.hw["brightness"] = json!(next);
                self.menu = Some(self.main_menu("Brightness"));
            }
            Act::Sleep => { self.menu = None; self.call("power", json!({ "action": "suspend" }), Then::Plain, None); self.toast("Sleeping… press the power button to wake", false); }
            Act::Power(what) => { self.menu = None; self.call("power", json!({ "action": what }), Then::Plain, Some(if what == "reboot" { "Restarting" } else { "Turning off" })); }
            Act::Update => self.call("update-check", json!({}), Then::Update, Some("Looking for updates")),
            Act::Host => {
                self.menu = None;
                if let Some(g) = self.game() {
                    let i = self.sel();
                    self.lib.settings["__fresh"] = json!(false);
                    self.lib.settings["__host"] = json!(true);
                    self.sfx_q.push("launch");
                    self.toast(&format!("Hosting {}: a friend can join from their shelf", g.name), false);
                    self.launching = Some(i);
                }
            }
            Act::LinkHost => {
                self.menu = None;
                if let Some(g) = self.game() {
                    let i = self.sel();
                    self.lib.settings["__fresh"] = json!(false);
                    self.lib.settings["__host"] = json!(true);
                    self.lib.settings["__link"] = json!(true);
                    self.sfx_q.push("launch");
                    self.toast(&format!("Link cable: {} waits for a friend (their game's menu: Link cable, join)", g.name), false);
                    self.launching = Some(i);
                }
            }
            Act::LinkHosts => self.call("lan-hosts", json!({}), Then::LanHosts(true), Some("Looking for a link cable nearby")),
            Act::LinkJoin(addr) => { self.menu = None; if let Some(g) = self.game() { self.call("lan-join", json!({ "address": addr, "id": g.id }), Then::Joined, Some("Plugging in")); } }
            Act::Cheats(sel) => { if let Some(g) = self.game() { self.call("cheats-list", json!({ "id": g.id }), Then::Cheats(sel), None); } }
            Act::CheatPick(i) => {
                let c = self.cheats["cheats"][i].clone();
                let on = c["on"].as_bool() == Some(true);
                let text = format!("{}\n{}", c["code"].as_str().unwrap_or(""), if on { "On: applied while the game runs. Achievements pause while any cheat is on." } else { "Off." });
                self.menu = Some(Menu::new(&c["name"].as_str().unwrap_or("").to_uppercase(), vec![
                    item(if on { "Switch off" } else { "Switch on" }, Act::CheatToggle(i)), item("Remove", Act::CheatRemove(i)), item("Back", Act::Cheats(i))]).text(&text).cancel(Act::Cheats(i)));
            }
            Act::CheatToggle(i) => { let mut list = self.cheats["cheats"].clone(); if let Some(c) = list.get_mut(i) { c["on"] = json!(c["on"].as_bool() != Some(true)); } self.cheats_save(list, i); }
            Act::CheatRemove(i) => { let mut list = self.cheats["cheats"].clone(); if let Some(a) = list.as_array_mut() { if i < a.len() { a.remove(i); } } self.cheats_save(list, 0); }
            Act::CheatCode => {
                self.menu = None;
                let n = self.cheats["cheats"].as_array().map(|a| a.len()).unwrap_or(0);
                self.keyboard = Some(Keyboard { title: "CHEAT CODE".into(), value: String::new(), x: 0, y: 1, sym: false, shift: true, min: 3,
                    then: Box::new(move |v| match v { Some(code) => Act::CheatName(code), None => Act::Cheats(n) }) });
            }
            Act::CheatName(code) => {
                self.menu = None;
                let n = self.cheats["cheats"].as_array().map(|a| a.len()).unwrap_or(0);
                let code2 = code.clone();
                self.keyboard = Some(Keyboard { title: "NAME (OPTIONAL)".into(), value: String::new(), x: 0, y: 1, sym: false, shift: true, min: 0,
                    then: Box::new(move |v| Act::CheatAddDone(code2.clone(), v.unwrap_or_default(), n)) });
            }
            Act::CheatAddDone(code, name, n) => {
                let mut list = self.cheats["cheats"].clone();
                if list.as_array().is_none() { list = json!([]); }
                list.as_array_mut().unwrap().push(json!({ "on": true, "name": name, "code": code }));
                self.cheats_save(list, n);
            }
            Act::CheatsFind => { if let Some(g) = self.game() { self.call("cheats-find", json!({ "id": g.id }), Then::CheatsFound, Some("Looking the game up")); } }
            Act::CheatAddFound(i) => {
                let c = self.found["found"][i].clone();
                let mut list = self.cheats["cheats"].clone();
                if list.as_array().is_none() { list = json!([]); }
                if !list.as_array().unwrap().iter().any(|x| x["code"] == c["code"]) { list.as_array_mut().unwrap().push(json!({ "on": true, "name": c["name"], "code": c["code"] })); }
                if let Some(g) = self.game() { self.call("cheats-set", json!({ "id": g.id, "cheats": list }), Then::Cheats(0), None); }
                self.toast(&format!("{} added", c["name"].as_str().unwrap_or("Cheat")), false);
                self.menu = Some(self.found_menu(i));
            }
            Act::CheatAddAllFound => {
                let mut list = self.cheats["cheats"].clone();
                if list.as_array().is_none() { list = json!([]); }
                let mut n = 0;
                for c in self.found["found"].as_array().into_iter().flatten() {
                    if !list.as_array().unwrap().iter().any(|x| x["code"] == c["code"]) { list.as_array_mut().unwrap().push(json!({ "on": false, "name": c["name"], "code": c["code"] })); n += 1; }
                }
                self.toast(&format!("{n} cheats added, switched off"), false);
                self.cheats_save(list, 0);
            }
            Act::Manual(page) => { if let Some(g) = self.game() { self.call("manual", json!({ "id": g.id, "page": page }), Then::Manual, if page == 0 { Some("Opening the manual") } else { None }); } }
            Act::Shots(sel) => { if let Some(g) = self.game() { self.preview = None; self.call("shots-list", json!({ "id": g.id }), Then::Shots(sel), None); } }
            Act::ShotPick(i) => {
                let Some(g) = self.game() else { return };
                let file = self.shots["shots"][i].as_str().unwrap_or("").to_string();
                self.preview = Some(format!("shots/{}/{file}", g.id));
                self.menu = Some(Menu::new(&format!("SCREENSHOT {}", file.trim_end_matches(".png")), vec![item("Use as the cover", Act::ShotCover(file.clone())), item("Delete", Act::ShotDelete(file.clone())), item("Back", Act::Shots(i))])
                    .text("Shown behind the shelf.").side().cancel(Act::Shots(i)));
            }
            Act::Music => {
                self.menu = None; self.preview = None;
                if self.music.is_none() { self.music = Some(Music::new()); }
                self.call("media-list", json!({ "kind": "music" }), Then::MusicList, None);
                self.call("music-status", json!({}), Then::MusicStatus, None);
            }
            Act::MusicMenu => {
                let paused = self.now_playing["pause"].as_bool() == Some(true);
                let name = self.now_playing["title"].as_str().unwrap_or("").to_string();
                let items = vec![item(if paused { "Resume" } else { "Pause" }, Act::MusicCmd("pause")), item("Next", Act::MusicCmd("next")), item("Previous", Act::MusicCmd("prev")),
                    noted("Open the player", "the songs, the record", Act::Music), item("Stop the music", Act::MusicCmd("stop")), item("Back", Act::Close)];
                self.menu = Some(Menu::new("NOW PLAYING", items).text(&name).side());
            }
            Act::MusicCmd(cmd) => { self.menu = None; self.call("music-cmd", json!({ "cmd": cmd }), Then::MusicOk, None); }
            Act::MusicSong => { self.menu = Some(self.music_song_menu()); }
            Act::MusicAddMenu => { self.menu = Some(self.music_add_menu()); }
            Act::MusicAddTo(name) => { self.menu = None; if let Some(p) = self.music_sel_path() { self.call("playlist-add", json!({ "name": name, "path": p }), Then::MusicChanged, Some("Adding")); } }
            Act::MusicNewPlaylist(None) => {
                self.menu = None;
                self.keyboard = Some(Keyboard { title: "NEW PLAYLIST".into(), value: String::new(), x: 0, y: 1, sym: false, shift: true, min: 1, then: Box::new(|v| match v { Some(n) => Act::MusicNewPlaylist(Some(n)), None => Act::MusicAddMenu }) });
            }
            Act::MusicNewPlaylist(Some(name)) => { if let Some(p) = self.music_sel_path() { self.call("playlist-add", json!({ "name": name, "path": p }), Then::MusicChanged, Some("Creating")); } }
            Act::MusicRemoveFrom => { self.menu = None; if let (Some(p), Some(name)) = (self.music_sel_path(), self.music.as_ref().and_then(|m| m.playlist())) { self.call("playlist-remove", json!({ "name": name, "path": p }), Then::MusicChanged, None); } }
            Act::MusicDeletePlaylist(name) => { self.menu = None; self.call("playlist-delete", json!({ "name": name }), Then::MusicChanged, None); }
            Act::MusicFilter(f) => {
                // the cursor stays on its song when the narrower list still has it
                self.menu = None;
                if let Some(m) = &mut self.music {
                    let cur = m.shown().get(m.sel).map(|&i| m.songs[i].path.clone());
                    m.filter = f;
                    let shown = m.shown();
                    m.sel = cur.and_then(|p| shown.iter().position(|&i| m.songs[i].path == p)).unwrap_or(0);
                }
            }
            Act::MusicBrowse(None) => { self.menu = Some(self.music_browse_menu()); }
            Act::MusicBrowse(Some(kind)) => { self.menu = Some(self.music_values_menu(kind)); }
            Act::MusicCreatePlaylist(None) => {
                self.menu = None;
                self.keyboard = Some(Keyboard { title: "NEW PLAYLIST".into(), value: String::new(), x: 0, y: 1, sym: false, shift: true, min: 1, then: Box::new(|v| match v { Some(n) => Act::MusicCreatePlaylist(Some(n)), None => Act::MusicBrowse(Some("playlist")) }) });
            }
            Act::MusicCreatePlaylist(Some(name)) => { self.call("playlist-create", json!({ "name": name }), Then::MusicChanged, Some("Creating")); }
            Act::MusicQuery(q) => {
                if let Some(m) = &mut self.music { m.query = q.unwrap_or_default().trim().to_string(); m.sel = 0; }
            }
            Act::Art(kind) => {
                if !self.lib.sgdb { self.act(Act::Sgdb); return; }
                if let Some(g) = self.game() {
                    self.menu = None; self.preview = None; self.gallery_close();
                    self.gallery = Some(Gallery::new(kind, &g.name));
                    self.call("sgdb-list", json!({ "id": g.id, "kind": kind }), Then::ArtList(kind), None);
                }
            }
            Act::ShotCover(file) => { if let Some(g) = self.game() { self.preview = None; self.call("shot-cover", json!({ "id": g.id, "file": file }), Then::Shots(0), Some("Setting the cover")); } }
            Act::ShotDelete(file) => { if let Some(g) = self.game() { self.preview = None; self.call("shot-delete", json!({ "id": g.id, "file": file }), Then::Shots(0), None); } }
            Act::Sync => { self.preview = None; self.menu = Some(self.sync_menu()); }
            Act::SyncHost => { self.sync_open = Some(Instant::now()); self.call("sync-start", json!({}), Then::SyncHost, Some("Opening")); }
            Act::SyncStop => { self.sync_open = None; self.call("sync-stop", json!({}), Then::Plain, None); self.menu = Some(self.sync_menu()); }
            Act::SyncAddr => {
                self.menu = None;
                self.keyboard = Some(Keyboard { title: "ADDRESS SHOWN ON THE OTHER DEVICE".into(), value: String::new(), x: 0, y: 0, sym: false, shift: false, min: 7,
                    then: Box::new(|v| match v { Some(a) => Act::SyncCode(a), None => Act::Sync }) });
            }
            Act::SyncCode(addr) => {
                self.menu = None;
                let a = addr.clone();
                self.keyboard = Some(Keyboard { title: "ITS 4-DIGIT CODE".into(), value: String::new(), x: 0, y: 0, sym: false, shift: false, min: 4,
                    then: Box::new(move |v| match v { Some(c) => Act::SyncRun(a.clone(), c), None => Act::Sync }) });
            }
            Act::SyncRun(addr, code) => self.call("sync-run", json!({ "address": addr, "code": code }), Then::SyncDone, Some("Comparing saves")),
            Act::UpdateOnline => {
                self.menu = None;
                self.pending.retain(|p| p.busy.is_none());
                self.call("update-online-start", json!({}), Then::Ota, Some("Looking for the latest build"));
                self.ota_running = Some(Instant::now());
            }
            Act::UpdateOnlineApply => self.call("update-online-apply", json!({}), Then::OtaApplied, Some("Copying the update to the system card")),
            Act::Led(sel) => self.call("led-status", json!({}), Then::Led(sel), None),
            Act::LedSet(key, value, sel) => {
                let body = if key == "brightness" { json!({ "brightness": value.parse::<i64>().unwrap_or(60) }) } else { json!({ key: value }) };
                self.call("led-set", body, Then::Led(sel), None);
            }
            Act::Ports(q, rtr, off) => { let body = json!({ "query": q, "rtr": rtr, "offset": off }); self.call("ports-list", body, Then::PortsList(q, rtr, off), Some("Reading PortMaster's catalogue")); }
            Act::PortsSearch => {
                self.menu = None;
                let rtr = self.ports_rtr;
                self.keyboard = Some(Keyboard { title: "SEARCH PORTS".into(), value: String::new(), x: 0, y: 1, sym: false, shift: false, min: 1,
                    then: Box::new(move |v| match v { Some(q) => Act::Ports(q, false, 0), None => Act::Ports(String::new(), rtr, 0) }) });
            }
            Act::PortPick(i) => { let v = self.ports_cache.clone(); self.menu = Some(self.port_menu(&v, i)); }
            Act::PortInstall(name) => {
                self.menu = None;
                self.pending.retain(|p| p.busy.is_none());
                self.call("ports-install", json!({ "name": name }), Then::PortsStatus, Some("Starting the download"));
                self.port_installing = Some(Instant::now());
            }
            Act::Favorite => { if let Some(g) = self.game() { self.menu = None; self.call("update", json!({ "id": g.id, "favorite": !g.favorite }), Then::Library(Some(g.id.clone())), None); self.toast(if g.favorite { "Taken out of the favourites" } else { "Added to the favourites" }, false); } }
            Act::SearchKey => {
                self.menu = None;
                let cur = self.search.clone().unwrap_or_default();
                self.keyboard = Some(Keyboard { title: "SEARCH GAMES (EMPTY CLEARS)".into(), value: cur, x: 0, y: 1, sym: false, shift: false, min: 0,
                    then: Box::new(|v| Act::SearchDone(v.filter(|q| !q.trim().is_empty()))) });
            }
            Act::SearchDone(q) => {
                self.search = q.map(|q| q.trim().to_string());
                self.set_sel(0);
                let n = self.view().len();
                let t = match &self.search { Some(q) => format!("{n} {} for \"{q}\"", if n == 1 { "game" } else { "games" }), None => "Search cleared".to_string() };
                self.toast(&t, false);
            }
            Act::Media => { self.preview = None; self.menu = Some(self.media_menu()); }
            Act::Files(path, sel) => { self.call("files-list", json!({ "path": path }), Then::Files(path, sel), None); }
            Act::FileMenu(path, dir) => { self.menu = Some(self.file_menu(&path, dir)); }
            Act::FileMoveList(path) => { self.call("file-dests", json!({ "path": path }), Then::FileDests(path), None); }
            Act::FileMoveTo(path, to) => { let dir = self.files["path"].as_str().unwrap_or("").to_string(); self.call("file-move", json!({ "path": path, "to": to }), Then::FileDone(dir), Some("Moving")); }
            Act::FileDelete(path) => { let dir = self.files["path"].as_str().unwrap_or("").to_string(); self.call("file-delete", json!({ "path": path }), Then::FileDone(dir), Some("Deleting")); }
            Act::FileMkdir(dir) => {
                self.menu = None;
                self.keyboard = Some(Keyboard { title: "NEW FOLDER".into(), value: String::new(), x: 0, y: 1, sym: false, shift: false, min: 1,
                    then: Box::new(move |v| Act::FileMkdirDone(dir.clone(), v)) });
            }
            Act::FileMkdirDone(dir, name) => { match name { Some(n) => self.call("file-mkdir", json!({ "path": dir, "name": n }), Then::FileDone(dir), None), None => self.act(Act::Files(dir, 0)) } }
            Act::MediaList(kind, sel) => { self.preview = None; self.call("media-list", json!({ "kind": kind }), Then::MediaList(kind, sel), Some("Looking on the cards")); }
            Act::MediaPlay(path, kind) => { self.menu = None; self.call("media-play", json!({ "path": path, "kind": kind }), Then::Launch, Some("Starting")); }
            Act::MediaPic(i) => { let items: Vec<Value> = self.media["items"].as_array().cloned().unwrap_or_default(); if let Some(p) = items.get(i).and_then(|p| p["path"].as_str()) { self.call("media-pic", json!({ "path": p }), Then::MediaPic(i), None); } }
            Act::MediaRead(path, page) => { self.call("read", json!({ "path": path, "page": page }), Then::Read(path), if page == 0 { Some("Opening") } else { None }); }
            // the Books app: the list of the cards' books, then one open at the page it was left at
            Act::Books => {
                self.menu = None; self.preview = None;
                if self.books.is_none() {
                    let s = &self.lib.settings;
                    self.books = Some(Books::new(s["bookFont"].as_u64().unwrap_or(1) as u8, s["bookPaper"].as_bool() == Some(true), s["bookRtl"].as_bool() == Some(true)));
                }
                self.call("media-list", json!({ "kind": "books" }), Then::Books, None);
            }
            Act::BookOpen(i) => self.book_open(i, None),
            Act::BookOpenAt(i, n) => { self.menu = None; self.book_open(i, Some(n)); }
            Act::BookMenu => { self.menu = Some(self.reader_menu()); }
            Act::BookGoto => { self.menu = None; if let Some(b) = &mut self.books { if let Some(o) = &b.open { b.picker = Some(o.page); } } }
            Act::BookPage(n) => { self.menu = None; self.book_go(n); }
            Act::BookToggle(k) => { self.menu = None; self.book_toggle(k); }
            Act::BookClose => { self.menu = None; if let Some(b) = &mut self.books { b.picker = None; let dead = b.take_open_texture(); b.open = None; self.dead_tex.extend(dead); } }
            Act::Ra => self.call("ra-status", json!({}), Then::RaStatus, None),
            Act::RaUser(_) => {
                self.menu = None;
                self.keyboard = Some(Keyboard { title: "RETROACHIEVEMENTS USER NAME".into(), value: String::new(), x: 0, y: 1, sym: false, shift: false, min: 1,
                    then: Box::new(|v| match v { Some(u) => Act::RaPassword(u, String::new()), None => Act::Ra }) });
            }
            Act::RaPassword(user, pass) if pass.is_empty() => {
                self.menu = None;
                let u = user.clone();
                self.keyboard = Some(Keyboard { title: format!("PASSWORD FOR {}", user.to_uppercase()), value: String::new(), x: 0, y: 1, sym: false, shift: false, min: 1,
                    then: Box::new(move |v| match v { Some(p) => Act::RaPassword(u.clone(), p), None => Act::Ra }) });
            }
            Act::RaPassword(user, pass) => self.call("ra-login", json!({ "user": user, "password": pass }), Then::RaLogin, Some("Logging in")),
            Act::RaLogout => { self.call("ra-logout", json!({}), Then::Plain, None); self.menu = Some(self.ra_menu(None)); }
            Act::LanHosts => self.call("lan-hosts", json!({}), Then::LanHosts(false), Some("Looking for games nearby")),
            Act::LanJoin(addr) => { self.menu = None; self.call("lan-join", json!({ "address": addr }), Then::Joined, Some("Joining")); }
            Act::Bluetooth => self.call("bt-list", json!({}), Then::BtList(0), Some("Looking for Bluetooth devices")),
            Act::BtPick(i) => { let v = self.bt_cache.clone(); self.menu = Some(self.bt_device_menu(&v, i)); }
            Act::BtConnect(mac) => self.call("bt-connect", json!({ "mac": mac }), Then::BtDone, Some("Pairing and connecting")),
            Act::BtDisconnect(mac) => self.call("bt-disconnect", json!({ "mac": mac }), Then::BtDone, Some("Disconnecting")),
            Act::BtForget(mac) => self.call("bt-forget", json!({ "mac": mac }), Then::BtDone, Some("Forgetting")),
            Act::Upload => { self.upload_open = Some(Instant::now()); self.call("upload-start", json!({}), Then::UploadStatus, Some("Opening the page")); }
            Act::UploadStop => { self.upload_open = None; self.call("upload-stop", json!({}), Then::Plain, None); self.menu = Some(self.main_menu("Copy games over Wi-Fi")); self.reload(None); }
            Act::ScreenBack => { self.menu = Some(self.main_menu("Screen on the PC")); }
            Act::ScreenView => { self.menu = None; self.call("screen-status", json!({}), Then::ScreenStatus(true), Some("Asking")); }
            Act::ScreenSet(on) => { self.menu = None; self.call("screen-set", json!({ "on": on }), Then::ScreenStatus(true), Some(if on { "Turning on" } else { "Turning off" })); }
            Act::Stats => { self.menu = Some(self.stats_menu()); }
            Act::Sgdb => {
                self.menu = None;
                let text = if self.lib.sgdb { "Connected. Covers and backgrounds download by themselves when the console is online.".to_string() } else { "Free, nicer cover art and backgrounds for every game:\n1. Log in at steamgriddb.com\n2. Preferences > API > Generate a key\n3. Type it here (or put it in sgdb.txt on the card)".to_string() };
                let mut items = vec![item(if self.lib.sgdb { "Change the key" } else { "Enter the key" }, Act::SgdbKey(String::new()))];
                if self.lib.sgdb { items.insert(0, noted("Download all art", &if self.lib.art_missing == 0 { "complete".to_string() } else { format!("{} missing", self.lib.art_missing) }, Act::ArtAll)); }
                items.push(item("Back", Act::MainMenu(0)));
                self.menu = Some(Menu::new("STEAMGRIDDB", items).text(&text).cancel(Act::MainMenu(0)));
            }
            Act::SgdbKey(k) if k.is_empty() => {
                self.menu = None;
                self.keyboard = Some(Keyboard { title: "STEAMGRIDDB API KEY".into(), value: String::new(), x: 0, y: 1, sym: false, shift: false, min: 8,
                    then: Box::new(|v| match v { Some(k) => Act::SgdbKey(k), None => Act::Sgdb }) });
            }
            Act::ArtAll => self.call("fetch-all-art", json!({}), Then::Msg, Some("Asking SteamGridDB")),
            Act::SgdbKey(k) => self.call("set-key", json!({ "key": k }), Then::KeySet, Some("Checking the key")),
            Act::UpdateApply(path) => self.call("update-apply", json!({ "path": path }), Then::UpdateApplied, Some("Copying the update to the system card")),
            Act::Remove => { if let Some(g) = self.game() { self.menu = None; self.call("remove", json!({ "id": g.id }), Then::Library(None), Some("Removing")); } }
            Act::Ask(title, text, then) => {
                self.menu = Some(Menu::new(&title, vec![item("Yes", *then), item("No", Act::CartMenu)]).text(&text).cancel(Act::CartMenu));
            }
        }
    }

    fn launch(&mut self, i: usize) {
        let Some(g) = self.view().get(i).cloned() else { return };
        let fresh = self.lib.settings["__fresh"].as_bool().unwrap_or(false);
        let host = self.lib.settings["__host"].as_bool().unwrap_or(false);
        let link = self.lib.settings["__link"].as_bool().unwrap_or(false);
        self.lib.settings["__host"] = json!(false);
        self.lib.settings["__link"] = json!(false);
        if self.native(&g) {
            self.call("launch", json!({ "id": g.id, "fresh": fresh, "host": host, "link": link }), Then::Launch, None);
        } else {
            // a PC (the simulator): the web player is not here; just count the play
            self.call("launch", json!({ "id": g.id }), Then::Library(None), None);
            self.toast(&format!("{} would start now (games play on the console)", g.name), false);
        }
    }

    // ---------------------------------------------------------------- menus
    fn main_menu(&self, at: &str) -> Menu { let m = self.main_menu_at(0); m.at(at) }
    fn main_menu_at(&self, i: usize) -> Menu {
        let s = &self.lib.settings;
        let sorts = [("az", "A to Z"), ("recent", "Recently played"), ("played", "Most played"), ("system", "By console")];
        let sort = sorts.iter().find(|(k, _)| Some(*k) == s["sort"].as_str()).map(|x| x.1).unwrap_or("A to Z");
        let themes = [("neon", "Neon"), ("bedroom", "Bedroom"), ("arcade", "Arcade"), ("night", "Night")];
        let theme = themes.iter().find(|(k, _)| Some(*k) == s["theme"].as_str()).map(|x| x.1).unwrap_or("Neon");
        let bright = self.hw["brightness"].as_i64().map(|b| format!("{b}%")).unwrap_or_default();
        let shelves = [("wood", "Dark wood"), ("oak", "Light oak"), ("metal", "Brushed metal"), ("black", "Black"), ("holiday", "Holiday red")];
        let shelf = shelves.iter().find(|(k, _)| Some(*k) == s["shelf"].as_str()).map(|x| x.1).unwrap_or("Dark wood");
        let mut items = vec![
            noted("Search", match &self.search { Some(q) => q.as_str(), None => "find a game by name" }, Act::SearchKey),
            item("Look for new games", Act::Rescan),
            noted("Sort", sort, Act::Setting("sort")),
            noted("Sound", if s["sound"].as_bool() == Some(false) { "OFF" } else { "ON" }, Act::Setting("sound")),
            noted("Room", theme, Act::Setting("theme")),
            noted("Wi-Fi", "networks", Act::Wifi),
            noted("Shelf", shelf, Act::Setting("shelf")),
            noted("Language", lang::name(), Act::Setting("lang")),
        ];
        if !bright.is_empty() { items.push(noted("Brightness", &bright, Act::Brightness)); }
        items.push(noted("Stick light", "colour, effect", Act::Led(0)));
        items.push(noted("Sleep", "power button wakes", Act::Sleep));
        items.push(noted("System update", "from a card", Act::Update));
        let art = if !self.lib.sgdb { "set up".to_string() } else if self.lib.art_missing > 0 { format!("{} to fetch", self.lib.art_missing) } else { "connected".to_string() };
        items.push(noted("SteamGridDB", &art, Act::Sgdb));
        items.push(noted("Get ports", "PortMaster catalogue", Act::Ports(String::new(), true, 0)));
        items.push(noted("Join a game nearby", "online play", Act::LanHosts));
        items.push(noted("RetroAchievements", "log in", Act::Ra));
        items.push(noted("Bluetooth", "controllers, audio", Act::Bluetooth));
        items.push(noted("Copy games over Wi-Fi", "from any browser", Act::Upload));
        items.push(noted("Screen on the PC", if self.screen_on { "on" } else { "off" }, Act::ScreenView));
        items.push(noted("Sync saves", "with the PC or another console", Act::Sync));
        let (have, all) = self.achievements();
        items.push(noted("Stats & achievements", &format!("{}/{}", have.iter().filter(|x| **x).count(), all), Act::Stats));
        items.push(item("Restart console", Act::Ask("RESTART?".into(), "Restart the console?".into(), Box::new(Act::Power("reboot")))));
        items.push(item("Turn off console", Act::Ask("TURN OFF?".into(), "Turn the console off? Wait for the light to stop blinking before unplugging it.".into(), Box::new(Act::Power("poweroff")))));
        Menu::new("MENU", items).sel_at(i)
    }

    fn cart_menu(&self) -> Menu {
        let Some(g) = self.game() else { return Menu::new("", vec![]) };
        let g = &g;
        let native = self.native(g);
        let mut items = vec![item(if native && self.has_auto { "Continue" } else { "Play" }, Act::Play { fresh: false })];
        if native && self.has_auto { items.push(noted("Start over", "from the title", Act::Play { fresh: true })); }
        if native && g.system != "ports" { items.push(noted("Play online", "host, friends join nearby", Act::Host)); }
        if native && matches!(g.system.as_str(), "gb" | "gbc") {
            items.push(noted("Host a link cable", "trade, battle, 2 players", Act::LinkHost));
            items.push(noted("Join a link cable…", "with this game", Act::LinkHosts));
        }
        // our cores decode cheats for these; a libretro core decodes its own, so every native system but DS and ports
        if native && !matches!(g.system.as_str(), "nds" | "ports") { items.push(noted("Cheats", "codes", Act::Cheats(0))); }
        items.push(noted(if g.favorite { "Remove from favourites" } else { "Add to favourites" }, "★", Act::Favorite));
        let art_note = if self.lib.sgdb { "SteamGridDB" } else { "set up" };
        items.push(noted("Browse covers…", art_note, Act::Art("grids")));
        items.push(noted("Browse backgrounds…", art_note, Act::Art("heroes")));
        if self.has_manual { items.push(noted("Manual", "read it here", Act::Manual(0))); }
        if self.n_shots > 0 { items.push(noted("Screenshots", &self.n_shots.to_string(), Act::Shots(0))); }
        items.push(item("Remove from shelf", Act::Ask("REMOVE CARTRIDGE?".into(), format!("Take \"{}\" off the shelf? (The game itself stays on the card.)", g.name), Box::new(Act::Remove))));
        let text = format!("{}\n{} · played {} · {}", system_name(&g.system), match g.plays { 0 => "never launched".to_string(), 1 => "launched once".to_string(), n => format!("launched {n} times") },
            fmt_time(g.playtime), g.last_played.as_deref().map(ago).unwrap_or_else(|| "never".into()));
        Menu::new(&g.name.to_uppercase(), items).text(&text).side()
    }

    fn wifi_menu(&self, st: &Value, sel: usize) -> Menu {
        if st["available"].as_bool() != Some(true) {
            return Menu::new("WI-FI", vec![item("Back", Act::MainMenu(4))]).text(st["message"].as_str().unwrap_or("No Wi-Fi on this console.")).cancel(Act::MainMenu(4));
        }
        let nets: Vec<&Value> = st["networks"].as_array().into_iter().flatten().collect();
        let bars = ["●○○○", "●●○○", "●●●○", "●●●●"];
        let mut items: Vec<Item> = nets.iter().enumerate().map(|(i, n)| {
            let note = if n["connected"].as_bool() == Some(true) { "connected".to_string() } else {
                format!("{}{}{}", if n["known"].as_bool() == Some(true) { "saved · " } else { "" }, if n["security"].as_str() == Some("open") { "open · " } else { "" }, bars[(n["bars"].as_u64().unwrap_or(1).clamp(1, 4) - 1) as usize])
            };
            noted(n["name"].as_str().unwrap_or("?"), &note, Act::WifiPick(i))
        }).collect();
        items.push(item("Search again", Act::Wifi));
        items.push(item("Back", Act::MainMenu(4)));
        let text = match st["connected"].as_str() {
            Some(c) => format!("Connected to {c}{}", st["ip"].as_str().map(|ip| format!(" · address {ip}")).unwrap_or_default()),
            None => if nets.is_empty() { "No networks found nearby.".into() } else { "Not connected. Pick your network:".into() },
        };
        Menu::new("WI-FI", items).text(&text).sel_at(sel).cancel(Act::MainMenu(4))
    }

    fn wifi_network_menu(&self, st: &Value, i: usize) -> Menu {
        let n = &st["networks"][i];
        let name = n["name"].as_str().unwrap_or("").to_string();
        let connected = n["connected"].as_bool() == Some(true);
        let known = n["known"].as_bool() == Some(true);
        if !connected && !known {
            if n["security"].as_str() == Some("8021x") {
                return Menu::new(&name.to_uppercase(), vec![item("Back", Act::Wifi)]).text("Work and school networks (802.1X) are not supported yet.").cancel(Act::Wifi);
            }
            return Menu::new(&name.to_uppercase(), vec![item("Connect", Act::WifiConnect(name.clone(), None)), item("Back", Act::Wifi)]).cancel(Act::Wifi);
        }
        let mut items = vec![];
        if !connected { items.push(item("Connect", Act::WifiConnect(name.clone(), None))); }
        if connected { items.push(item("Disconnect", Act::WifiDisconnect)); }
        items.push(item("Forget this network", Act::WifiForget(name.clone())));
        items.push(item("Back", Act::Wifi));
        let text = if connected { format!("Connected{}", st["ip"].as_str().map(|ip| format!(". Address: {ip}")).unwrap_or_default()) } else { "Saved network.".into() };
        Menu::new(&name.to_uppercase(), items).text(&text).cancel(Act::Wifi)
    }

    fn cheats_save(&mut self, list: Value, sel: usize) {
        let Some(g) = self.game() else { return };
        self.call("cheats-set", json!({ "id": g.id, "cheats": list }), Then::Cheats(sel), None);
    }

    fn cheats_menu(&self, sel: usize) -> Menu {
        let list: Vec<&Value> = self.cheats["cheats"].as_array().into_iter().flatten().collect();
        let mut items: Vec<Item> = list.iter().enumerate().map(|(i, c)| noted(c["name"].as_str().unwrap_or("?"), if c["on"].as_bool() == Some(true) { "ON" } else { "off" }, Act::CheatPick(i))).collect();
        items.push(item("Add a code…", Act::CheatCode));
        items.push(noted("Find cheats online", "libretro database", Act::CheatsFind));
        items.push(item("Back", Act::CartMenu));
        let text = format!("{}\nCheats pause achievements and are off in online play. Rewind: hold L2 in the game.", self.cheats["formats"].as_str().unwrap_or(""));
        Menu::new("CHEATS", items).text(&text).sel_at(sel).cancel(Act::CartMenu)
    }

    fn found_menu(&self, sel: usize) -> Menu {
        let list: Vec<&Value> = self.found["found"].as_array().into_iter().flatten().collect();
        let have: Vec<String> = self.cheats["cheats"].as_array().into_iter().flatten().filter_map(|c| c["code"].as_str().map(String::from)).collect();
        let mut items: Vec<Item> = list.iter().enumerate().map(|(i, c)| {
            let added = have.contains(&c["code"].as_str().unwrap_or("").to_string());
            noted(c["name"].as_str().unwrap_or("?"), if added { "added" } else { c["code"].as_str().unwrap_or("") }, Act::CheatAddFound(i))
        }).collect();
        if list.len() > 1 { items.push(item("Add them all (switched off)", Act::CheatAddAllFound)); }
        items.push(item("Back", Act::Cheats(0)));
        let file = self.found["file"].as_str().unwrap_or("");
        let text = if list.is_empty() {
            let cands: Vec<&str> = self.found["candidates"].as_array().into_iter().flatten().filter_map(|c| c.as_str()).collect();
            if !file.is_empty() { format!("The database has {file}, but none of its {} codes are in a form this player can use (it reads GameShark, Game Genie and CodeBreaker codes).", self.found["skipped"].as_u64().unwrap_or(0)) }
            else if cands.is_empty() { "Nothing in the database under this game's name.".to_string() } else { format!("No exact match. Names nearby: {}", cands.join(", ")) }
        } else { format!("From {}. A adds one, switched on.{}", self.found["file"].as_str().unwrap_or("the database"), match self.found["skipped"].as_u64() { Some(1) => " 1 code in a form this player can't use was left out.".to_string(), Some(n) if n > 0 => format!(" {n} codes in a form this player can't use were left out."), _ => String::new() }) };
        Menu::new("CHEATS FOUND", items).text(&text).sel_at(sel).cancel(Act::Cheats(0))
    }

    // ---------------------------------------------------------------- media
    fn media_menu(&self) -> Menu {
        let items = vec![
            noted("Music", "mp3, flac, ogg…", Act::Music),
            noted("Videos", "mp4, mkv, avi…", Act::MediaList("video", 0)),
            noted("Pictures", "jpg, png…", Act::MediaList("pictures", 0)),
            noted("Books", "txt, pdf, epub, cbz", Act::Books),
            item("Back", Act::Close),
        ];
        Menu::new("MEDIA", items).text("Files from the games card, in folders named music, videos, pictures and books (any subfolders). Music and videos play on top of the shelf: A pauses, left and right seek, L and R change track, up and down set the volume, B or START leaves.").cancel(Act::Close)
    }
    fn media_list_menu(&self, kind: &'static str, sel: usize) -> Menu {
        let list: Vec<Value> = self.media["items"].as_array().cloned().unwrap_or_default();
        let mut items: Vec<Item> = list.iter().enumerate().map(|(i, f)| {
            let (name, dir, size) = (f["name"].as_str().unwrap_or("?"), f["dir"].as_str().unwrap_or(""), f["size"].as_u64().unwrap_or(0));
            let note = if size >= 1 << 20 { format!("{} · {} MB", dir, size >> 20) } else { format!("{} · {} KB", dir, size >> 10) };
            let path = f["path"].as_str().unwrap_or("").to_string();
            let act = match kind { "pictures" => Act::MediaPic(i), "books" => Act::MediaRead(path, 0), _ => Act::MediaPlay(path, kind) };
            noted(name, &note, act)
        }).collect();
        items.push(item("Back", Act::Media));
        let title = match kind { "music" => "MUSIC", "video" => "VIDEOS", "pictures" => "PICTURES", _ => "BOOKS" };
        let text = if list.is_empty() { format!("Nothing found. Put the files in a folder named {} on the games card.", match kind { "music" => "music", "video" => "videos", "pictures" => "pictures", _ => "books" }) } else { format!("{} files", list.len()) };
        Menu::new(title, items).text(&text).sel_at(sel).cancel(Act::Media)
    }
    /// The song the list's cursor is on.
    fn music_sel_path(&self) -> Option<String> { let m = self.music.as_ref()?; let shown = m.shown(); shown.get(m.sel).map(|&i| m.songs[i].path.clone()) }
    /// START on a song: the playlists it can go into, or out of.
    fn music_song_menu(&self) -> Menu {
        let Some(m) = &self.music else { return Menu::new("", vec![]) };
        let shown = m.shown();
        let Some(&i) = shown.get(m.sel) else { return Menu::new("", vec![]) };
        let s = &m.songs[i];
        let mut items = vec![noted("Add to a playlist", "or a new one", Act::MusicAddMenu)];
        // the rest of the artist's songs, the whole album: the list narrowed to them, this song kept under the cursor
        if !s.artist.is_empty() && !matches!(&m.filter, Some((k, v)) if *k == "artist" && *v == s.artist) { items.push(noted("Songs by this artist", &s.artist, Act::MusicFilter(Some(("artist", s.artist.clone()))))); }
        if !s.album.is_empty() && !matches!(&m.filter, Some((k, v)) if *k == "album" && *v == s.album) { items.push(noted("The whole album", &s.album, Act::MusicFilter(Some(("album", s.album.clone()))))); }
        if let Some(pl) = m.playlist() {
            items.push(noted("Remove from this playlist", &pl, Act::MusicRemoveFrom));
            items.push(item("Delete this playlist", Act::Ask("DELETE PLAYLIST?".into(), format!("Delete the playlist \"{pl}\"? The songs stay on the card."), Box::new(Act::MusicDeletePlaylist(pl.clone())))));
        }
        items.push(item("Back", Act::Close));
        Menu::new(&s.label().to_uppercase(), items).text(&s.by()).side().cancel(Act::Close)
    }
    fn music_add_menu(&self) -> Menu {
        let Some(m) = &self.music else { return Menu::new("", vec![]) };
        let mut items = vec![noted("New playlist", "type a name", Act::MusicNewPlaylist(None))];
        for (n, ps) in &m.playlists { items.push(noted(n, &format!("{} {}", ps.len(), lang::tr("songs")), Act::MusicAddTo(n.clone()))); }
        items.push(item("Back", Act::MusicSong));
        Menu::new("ADD TO A PLAYLIST", items).side().cancel(Act::MusicSong)
    }
    /// X on the music screen: where to look — all the songs, the history, then the playlists, artists,
    /// albums, genres and folders, each with how many it holds; one opens the list of its values.
    fn music_browse_menu(&self) -> Menu {
        let Some(m) = &self.music else { return Menu::new("", vec![]) };
        let n = |k: usize| format!("{} {}", k, lang::tr("songs"));
        let mut items = vec![noted("All songs", &n(m.songs.len()), Act::MusicFilter(None))];
        if !m.history.is_empty() { items.push(noted("History", &n(m.history.len()), Act::MusicFilter(Some(("history", lang::tr("History").to_string()))))); }
        for (kind, label) in [("playlist", "Playlists"), ("artist", "Artists"), ("album", "Albums"), ("genre", "Genres"), ("folder", "Folders")] {
            let c = m.counts(kind);
            if c.is_empty() && kind != "playlist" { continue; }
            items.push(noted(label, &c.len().to_string(), Act::MusicBrowse(Some(kind))));
        }
        items.push(item("Back", Act::Close));
        let cur = match &m.filter { None => "All songs", Some((k, _)) => match *k { "history" => "History", "playlist" => "Playlists", "artist" => "Artists", "album" => "Albums", "genre" => "Genres", _ => "Folders" } };
        Menu::new("BROWSE", items).at(cur).side().cancel(Act::Close)
    }
    /// The values of one kind (every artist, say), each with its number of songs; playlists can be made here.
    fn music_values_menu(&self, kind: &'static str) -> Menu {
        let Some(m) = &self.music else { return Menu::new("", vec![]) };
        let mut items = vec![];
        if kind == "playlist" { items.push(noted("New playlist", "type a name", Act::MusicCreatePlaylist(None))); }
        for (v, c) in m.counts(kind) { items.push(noted(&v, &format!("{} {}", c, lang::tr("songs")), Act::MusicFilter(Some((kind, v.clone()))))); }
        items.push(item("Back", Act::MusicBrowse(None)));
        let title = match kind { "playlist" => "PLAYLISTS", "artist" => "ARTISTS", "album" => "ALBUMS", "genre" => "GENRES", _ => "FOLDERS" };
        let cur = match &m.filter { Some((k, v)) if *k == kind => v.clone(), _ => String::new() };
        Menu::new(title, items).at(&cur).side().cancel(Act::MusicBrowse(None))
    }
    fn gallery_close(&mut self) { if let Some(mut g) = self.gallery.take() { self.dead_tex.extend(g.take_textures()); } }
    fn picture_menu(&self, i: usize) -> Menu {
        let list: Vec<Value> = self.media["items"].as_array().cloned().unwrap_or_default();
        let name = list.get(i).and_then(|f| f["name"].as_str()).unwrap_or("").to_uppercase();
        let mut items = vec![];
        if i + 1 < list.len() { items.push(noted("Next", &format!("{} of {}", i + 2, list.len()), Act::MediaPic(i + 1))); }
        if i > 0 { items.push(noted("Previous", &format!("{} of {}", i, list.len()), Act::MediaPic(i - 1))); }
        items.push(item("Back", Act::MediaList("pictures", i)));
        Menu::new(&name, items).side().cancel(Act::MediaList("pictures", i))
    }
    // ---------------------------------------------------------------- the Books app
    /// Open book `i` of the grid, at page `at` or where it was left.
    fn book_open(&mut self, i: usize, at: Option<usize>) {
        let Some(b) = &mut self.books else { return };
        let Some(it) = b.items.get(i) else { return };
        let (path, name) = (it.path.clone(), if it.title.is_empty() { it.name.clone() } else { it.title.clone() });
        b.open = Some(Open::new(&path, &name));
        b.scroll = 0.0; b.picker = None;
        let (_, lines, cols) = ui::book_page_size(b.font);
        let mut body = json!({ "path": path, "lines": lines, "cols": cols });
        if let Some(n) = at { body["page"] = json!(n); }
        self.call("read", body, Then::BookPage(path), None);
    }
    /// Go to page `n` of the open book: a picture book shows it at once, text waits for the page.
    fn book_go(&mut self, n: usize) {
        let Some(b) = &mut self.books else { return };
        let Some(o) = &mut b.open else { return };
        let n = n.min(o.pages.saturating_sub(1));
        if o.pictures { o.page = n; } else { if o.loading { return; } o.loading = true; }
        b.scroll = 0.0;
        let path = o.path.clone();
        let (_, lines, cols) = ui::book_page_size(b.font);
        self.call("read", json!({ "path": path, "page": n, "lines": lines, "cols": cols }), Then::BookPage(path), None);
    }
    /// One of the reader's options turned: fit (pictures: whole page / fit width), rtl, font (text: the
    /// three sizes, the place kept as a fraction), paper. All remembered in settings.
    fn book_toggle(&mut self, k: &str) {
        let Some(b) = &mut self.books else { return };
        let Some(o) = &mut b.open else { return };
        let mut refit = None;
        match k {
            "fit" => { b.fit_width = !b.fit_width; b.scroll = 0.0; return; }
            "rtl" => { b.rtl = !b.rtl; }
            "paper" => { b.paper = !b.paper; }
            "font" => {
                if o.loading { return; }
                b.font = (b.font + 1) % 3;
                let frac = if o.pages > 1 { o.page as f32 / (o.pages - 1) as f32 } else { 0.0 };
                o.loading = true;
                refit = Some((o.path.clone(), frac));
            }
            _ => return,
        }
        let (font, paper, rtl) = (b.font, b.paper, b.rtl);
        if let Some((path, frac)) = refit {
            let (_, lines, cols) = ui::book_page_size(font);
            self.call("read", json!({ "path": path, "frac": frac, "lines": lines, "cols": cols }), Then::BookPage(path), None);
            self.call("settings", json!({ "bookFont": font }), Then::Plain, None);
        } else {
            self.call("settings", json!({ "bookPaper": paper, "bookRtl": rtl }), Then::Plain, None);
        }
    }
    /// Start in an open book: where to go, and the reader's options.
    fn reader_menu(&self) -> Menu {
        let (Some(b), ) = (self.books.as_ref(), ) else { return Menu::new("BOOK", vec![item("Back", Act::Close)]) };
        let Some(o) = &b.open else { return Menu::new("BOOK", vec![item("Back", Act::Close)]) };
        let (page, pages) = (o.page, o.pages);
        let mut items = vec![noted("Go to page…", &format!("{} / {pages}", page + 1), Act::BookGoto)];
        if page > 0 { items.push(item("First page", Act::BookPage(0))); }
        if page + 1 < pages { items.push(noted("Last page", &pages.to_string(), Act::BookPage(pages - 1))); }
        if o.pictures {
            items.push(noted(if b.fit_width { "Whole page" } else { "Fit width" }, "X", Act::BookToggle("fit")));
            items.push(noted(if b.rtl { "Left to right" } else { "Right to left" }, "Y", Act::BookToggle("rtl")));
        } else {
            items.push(noted("Text size", ["small", "medium", "large"][b.font.min(2) as usize], Act::BookToggle("font")));
            items.push(noted(if b.paper { "Dark page" } else { "Paper" }, "Y", Act::BookToggle("paper")));
        }
        items.push(item("Close book", Act::BookClose));
        items.push(item("Back", Act::Close));
        Menu::new(&format!("{} · {}/{pages}", o.name.to_uppercase(), page + 1), items).side()
    }
    /// Start on a book of the grid: continue, or start over.
    fn book_grid_menu(&self) -> Menu {
        let Some(b) = self.books.as_ref() else { return Menu::new("BOOK", vec![item("Back", Act::Close)]) };
        let Some(it) = b.items.get(b.sel) else { return Menu::new("BOOK", vec![item("Back", Act::Close)]) };
        let name = if it.title.is_empty() { it.name.clone() } else { it.title.clone() };
        let mut items = vec![];
        if it.page > 0 && it.pages > 1 { items.push(noted("Continue", &format!("{} / {}", it.page + 1, it.pages), Act::BookOpen(b.sel))); items.push(item("Start from the beginning", Act::BookOpenAt(b.sel, 0))); }
        else { items.push(item("Open", Act::BookOpen(b.sel))); }
        items.push(item("Back", Act::Close));
        let text = if it.author.is_empty() { it.dir.clone() } else { it.author.clone() };
        Menu::new(&name.to_uppercase(), items).text(&text)
    }

    fn book_menu(&self, v: &Value, path: &str) -> Menu {
        let (page, pages) = (v["page"].as_u64().unwrap_or(0) as usize, v["pages"].as_u64().unwrap_or(1) as usize);
        let mut items = vec![];
        if page + 1 < pages { items.push(noted("Next page", &format!("{} of {pages}", page + 2), Act::MediaRead(path.to_string(), page + 1))); }
        if page > 0 { items.push(noted("Previous page", &format!("{page} of {pages}"), Act::MediaRead(path.to_string(), page - 1))); }
        items.push(item("Close", Act::MediaList("books", 0)));
        let name = v["file"].as_str().unwrap_or("").to_uppercase();
        Menu::new(&format!("{name} · PAGE {}/{pages}", page + 1), items).text(v["text"].as_str().unwrap_or("")).cancel(Act::MediaList("books", 0))
    }

    // ---------------------------------------------------------------- files
    fn files_menu(&self, path: &str, sel: usize) -> Menu {
        let list: Vec<Value> = self.files["items"].as_array().cloned().unwrap_or_default();
        let mut items: Vec<Item> = vec![];
        if let Some(parent) = self.files["parent"].as_str() { items.push(noted("..", "up", Act::Files(parent.to_string(), 0))); }
        for f in &list {
            let (name, p, dir, size) = (f["name"].as_str().unwrap_or("?"), f["path"].as_str().unwrap_or("").to_string(), f["dir"].as_bool().unwrap_or(false), f["size"].as_u64().unwrap_or(0));
            let note = if dir { "folder".to_string() } else if size >= 1 << 20 { format!("{} MB", size >> 20) } else { format!("{} KB", (size >> 10).max(1)) };
            let act = if path.is_empty() || (dir && f["root"].as_bool() == Some(true)) { Act::Files(p, 0) } else { Act::FileMenu(p, dir) };
            items.push(noted(name, &note, act));
        }
        if !path.is_empty() { items.push(item("New folder…", Act::FileMkdir(path.to_string()))); }
        items.push(item("Back", if path.is_empty() { Act::Close } else { Act::Files(String::new(), 0) }));
        let title = if path.is_empty() { "FILES".to_string() } else { std::path::Path::new(path).file_name().map(|n| n.to_string_lossy().to_uppercase()).unwrap_or_else(|| "FILES".into()) };
        let text = if path.is_empty() { "The games cards. Pick one to browse it; on a file or folder, A offers to open, move or delete it.".to_string() } else { format!("{} · {} items", path, list.len()) };
        Menu::new(&title, items).text(&text).sel_at(sel).cancel(if path.is_empty() { Act::Close } else { Act::Files(String::new(), 0) })
    }
    fn file_menu(&self, path: &str, dir: bool) -> Menu {
        let name = std::path::Path::new(path).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let here = self.files["path"].as_str().unwrap_or("").to_string();
        let mut items = vec![];
        if dir { items.push(item("Open", Act::Files(path.to_string(), 0))); }
        items.push(noted("Move to…", "a folder of this card", Act::FileMoveList(path.to_string())));
        items.push(item("Delete", Act::Ask("DELETE?".into(), format!("Delete \"{name}\" from the card? This cannot be undone.{}", if dir { " Only an empty folder can be deleted." } else { "" }), Box::new(Act::FileDelete(path.to_string())))));
        items.push(item("Back", Act::Files(here.clone(), 0)));
        Menu::new(&name.to_uppercase(), items).side().cancel(Act::Files(here, 0))
    }
    fn file_move_menu(&self, path: &str, v: &Value) -> Menu {
        let dests: Vec<&Value> = v["dests"].as_array().into_iter().flatten().collect();
        let mut items: Vec<Item> = dests.iter().map(|d| item(d["name"].as_str().unwrap_or("?"), Act::FileMoveTo(path.to_string(), d["path"].as_str().unwrap_or("").to_string()))).collect();
        let here = self.files["path"].as_str().unwrap_or("").to_string();
        items.push(item("Back", Act::Files(here.clone(), 0)));
        Menu::new("MOVE TO", items).text(&format!("Where should \"{}\" go?", std::path::Path::new(path).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default())).cancel(Act::Files(here, 0))
    }

    fn manual_menu(&self, v: &Value) -> Menu {
        let (page, pages) = (v["page"].as_u64().unwrap_or(0) as usize, v["pages"].as_u64().unwrap_or(1) as usize);
        let mut items = vec![];
        if page + 1 < pages { items.push(noted("Next page", &format!("{} of {pages}", page + 2), Act::Manual(page + 1))); }
        if page > 0 { items.push(noted("Previous page", &format!("{page} of {pages}"), Act::Manual(page - 1))); }
        items.push(item("Close", Act::CartMenu));
        let name = self.game().map(|g| g.name.to_uppercase()).unwrap_or_default();
        Menu::new(&format!("{name} · PAGE {}/{pages}", page + 1), items).text(v["text"].as_str().unwrap_or("")).cancel(Act::CartMenu)
    }

    fn shots_menu(&self, sel: usize) -> Menu {
        let list: Vec<&Value> = self.shots["shots"].as_array().into_iter().flatten().collect();
        let mut items: Vec<Item> = list.iter().enumerate().map(|(i, f)| noted(&format!("Screenshot {}", f.as_str().unwrap_or("").trim_end_matches(".png")), "", Act::ShotPick(i))).collect();
        items.push(item("Back", Act::CartMenu));
        let text = if list.is_empty() { "No screenshots yet. In a game: MENU + X, or Screenshot in the pause menu.".to_string() } else { "A screenshot can be the cover of a game that has none. Pick one to see it behind the shelf.".to_string() };
        Menu::new("SCREENSHOTS", items).text(&text).sel_at(sel).side().cancel(Act::CartMenu)
    }

    fn sync_menu(&self) -> Menu {
        let items = vec![
            noted("Let the other device connect", "shows an address and a code", Act::SyncHost),
            noted("Connect to the other device…", "type its address and code", Act::SyncAddr),
            item("Back", Act::MainMenu(0)),
        ];
        Menu::new("SYNC SAVES", items).text("Saves, auto and quick states, cheats and button maps go both ways between this console and the PC app or another console on the same Wi-Fi: the newer copy wins. Games match by console and name.").cancel(Act::MainMenu(0))
    }

    fn sync_host_menu(&self, st: &Value) -> Menu {
        let text = if st["on"].as_bool() == Some(true) {
            format!("On the other device, pick MENU > Sync saves > Sync with another device, and type\n{}\nand the code  {}", st["address"].as_str().unwrap_or("?"), st["code"].as_str().unwrap_or("????"))
        } else { "The sync page could not start. Is Wi-Fi connected?".to_string() };
        Menu::new("SYNC SAVES", vec![item("Done", Act::SyncStop)]).text(&text).cancel(Act::SyncStop)
    }

    fn led_menu(&self, sel: usize) -> Menu {
        let s = &self.led["setting"];
        let mode = s["mode"].as_str().unwrap_or("solid");
        let color = s["color"].as_str().unwrap_or("#20b4ff").to_lowercase();
        let bright = s["brightness"].as_i64().unwrap_or(60);
        let modes = [("off", "Off"), ("solid", "Solid"), ("breathe", "Breathe"), ("rainbow", "Rainbow")];
        let colors = [("#20b4ff", "Sky blue"), ("#ff2bd6", "Pink"), ("#ff3030", "Red"), ("#ff9a00", "Orange"), ("#ffe600", "Yellow"), ("#2bff5a", "Green"), ("#8a4dff", "Purple"), ("#ffffff", "White")];
        let mode_name = modes.iter().find(|m| m.0 == mode).map(|m| m.1).unwrap_or("Solid");
        let color_name = colors.iter().find(|c| c.0 == color).map(|c| c.1.to_string()).unwrap_or(color.clone());
        let next_mode = modes.iter().cycle().skip_while(|m| m.0 != mode).nth(1).map(|m| m.0).unwrap_or("solid");
        let next_color = colors.iter().cycle().skip_while(|c| c.0 != color).nth(1).map(|c| c.0).unwrap_or("#20b4ff");
        let next_bright = [20, 40, 60, 80, 100].into_iter().find(|&x| x > bright).unwrap_or(20);
        let items = vec![
            noted("Effect", mode_name, Act::LedSet("mode", next_mode.into(), 0)),
            noted("Colour", &color_name, Act::LedSet("color", next_color.into(), 1)),
            noted("Brightness", &format!("{bright}%"), Act::LedSet("brightness", next_bright.to_string(), 2)),
            item("Back", Act::MainMenu(0)),
        ];
        let text = if self.led["fake"].as_bool() == Some(true) { "The light ring around the left stick. On a PC this only remembers the setting." } else { "The light ring around the left stick. Remembered, and set again at every start." };
        Menu::new("STICK LIGHT", items).text(text).sel_at(sel).cancel(Act::MainMenu(0))
    }

    fn ports_menu(&self, st: &Value) -> Menu {
        let ports: Vec<&Value> = st["ports"].as_array().into_iter().flatten().collect();
        let total = st["total"].as_u64().unwrap_or(0) as usize;
        let mut items: Vec<Item> = vec![];
        items.push(noted(if self.ports_query.is_empty() { "Search…" } else { "Search again…" }, &self.ports_query, Act::PortsSearch));
        items.push(noted(if self.ports_rtr { "Showing: ready to run" } else { "Showing: all ports" }, if self.ports_rtr { "A: show all" } else { "A: ready-to-run only" }, Act::Ports(self.ports_query.clone(), !self.ports_rtr, 0)));
        for (i, p) in ports.iter().enumerate() {
            let mb = p["size"].as_u64().unwrap_or(0) / 1_000_000;
            let note = format!("{}{} MB", if p["rtr"].as_bool() == Some(true) { "" } else { "needs game files · " }, mb);
            items.push(noted(p["title"].as_str().unwrap_or("?"), &note, Act::PortPick(i)));
        }
        if self.ports_offset + ports.len() < total { items.push(noted("More…", &format!("{} of {}", self.ports_offset + ports.len(), total), Act::Ports(self.ports_query.clone(), self.ports_rtr, self.ports_offset + 60))); }
        if self.ports_offset > 0 { items.push(item("Previous page", Act::Ports(self.ports_query.clone(), self.ports_rtr, self.ports_offset.saturating_sub(60)))); }
        items.push(item("Back", Act::MainMenu(0)));
        let text = format!("{total} ports from PortMaster, downloaded over Wi-Fi into the ports folder. Ready-to-run ones need nothing else; the others need the game's own files. Experimental: whether a port runs depends on the port.");
        Menu::new("GET PORTS", items).text(&text).sel_at(2).cancel(Act::MainMenu(0))
    }

    fn port_menu(&self, st: &Value, i: usize) -> Menu {
        let p = &st["ports"][i];
        let name = p["name"].as_str().unwrap_or("").to_string();
        let genres: Vec<&str> = p["genres"].as_array().into_iter().flatten().filter_map(|g| g.as_str()).collect();
        let porter: Vec<&str> = p["porter"].as_array().into_iter().flatten().filter_map(|g| g.as_str()).collect();
        let mut text = p["desc"].as_str().unwrap_or("").chars().take(260).collect::<String>();
        if p["desc"].as_str().map(|d| d.chars().count() > 260).unwrap_or(false) { text.push('…'); }
        text.push_str(&format!("\n{} MB · {} · by {}", p["size"].as_u64().unwrap_or(0) / 1_000_000, genres.join(", "), porter.join(", ")));
        if p["rtr"].as_bool() != Some(true) { text.push_str(&format!("\nNeeds game files: {}", p["inst"].as_str().unwrap_or("see the port's notes"))); }
        Menu::new(&p["title"].as_str().unwrap_or("").to_uppercase(), vec![item("Install", Act::PortInstall(name)), item("Back", Act::Ports(self.ports_query.clone(), self.ports_rtr, self.ports_offset))])
            .text(&text).cancel(Act::Ports(self.ports_query.clone(), self.ports_rtr, self.ports_offset))
    }

    fn ra_menu(&self, user: Option<&str>) -> Menu {
        match user {
            Some(u) => Menu::new("RETROACHIEVEMENTS", vec![item("Log out", Act::RaLogout), item("Back", Act::MainMenu(0))])
                .text(&format!("Logged in as {u}. Achievements are checked while you play (softcore, as save states are allowed) and a banner shows each unlock; they count on retroachievements.org."))
                .cancel(Act::MainMenu(0)),
            None => Menu::new("RETROACHIEVEMENTS", vec![item("Log in", Act::RaUser(String::new())), item("Back", Act::MainMenu(0))])
                .text("Earn the achievements of retroachievements.org while you play Game Boy, Game Boy Color, NES and Game Boy Advance games (free account at retroachievements.org).")
                .cancel(Act::MainMenu(0)),
        }
    }

    fn lan_menu(&self, st: &Value, linking: bool) -> Menu {
        let hosts: Vec<&Value> = st["hosts"].as_array().into_iter().flatten().collect();
        // from a Game Boy game's menu: only link cable hosts, joined with that game; from the main menu: the rest
        let is_link = |h: &&Value| h["system"].as_str().unwrap_or("").ends_with("+link");
        let shown: Vec<&&Value> = hosts.iter().filter(|h| is_link(h) == linking).collect();
        let mut items: Vec<Item> = shown.iter().map(|h| {
            let sys = h["system"].as_str().unwrap_or("").trim_end_matches("+link");
            let addr = h["address"].as_str().unwrap_or("").to_string();
            noted(&format!("{} on {}", h["game"].as_str().unwrap_or("?"), h["name"].as_str().unwrap_or("?")), &format!("{}{}", system_name(sys), if linking { " · link cable" } else { "" }), if linking { Act::LinkJoin(addr) } else { Act::LanJoin(addr) })
        }).collect();
        items.push(item("Search again", if linking { Act::LinkHosts } else { Act::LanHosts }));
        items.push(item("Back", if linking { Act::CartMenu } else { Act::MainMenu(0) }));
        let text = if linking {
            if shown.is_empty() { "Nobody is holding out a link cable nearby. On the other console, open their game's menu and pick Link cable: host." } else { "Plug your game into theirs: both Game Boys run on both consoles, like two consoles on one cable. Trades, battles and two-player games work; each side keeps its own save." }
        } else if shown.is_empty() { "No game is being hosted nearby. On the other console, open a game's menu and pick Play online." } else { "Games friends are hosting on this network. You get the game from them; NES: you are controller 2." };
        Menu::new(if linking { "LINK CABLE" } else { "JOIN A GAME NEARBY" }, items).text(text).cancel(if linking { Act::CartMenu } else { Act::MainMenu(0) })
    }

    fn bt_menu(&self, st: &Value, sel: usize) -> Menu {
        if st["available"].as_bool() != Some(true) {
            return Menu::new("BLUETOOTH", vec![item("Back", Act::MainMenu(0))]).text(st["message"].as_str().unwrap_or("No Bluetooth on this console.")).cancel(Act::MainMenu(0));
        }
        let devs: Vec<&Value> = st["devices"].as_array().into_iter().flatten().collect();
        let mut items: Vec<Item> = devs.iter().enumerate().map(|(i, d)| {
            let kind = match d["kind"].as_str() { Some("controller") => "controller", Some("audio") => "audio", _ => "" };
            let state = if d["connected"].as_bool() == Some(true) { "connected" } else if d["paired"].as_bool() == Some(true) { "paired" } else { "new" };
            noted(d["name"].as_str().unwrap_or("?"), &format!("{}{}", if kind.is_empty() { String::new() } else { format!("{kind} · ") }, state), Act::BtPick(i))
        }).collect();
        items.push(item("Search again", Act::Bluetooth));
        items.push(item("Back", Act::MainMenu(0)));
        let text = if devs.is_empty() { "Nothing found. Put the controller or headphones in pairing mode and search again." } else { "Controllers and headphones nearby. Put a new device in pairing mode first." };
        Menu::new("BLUETOOTH", items).text(text).sel_at(sel).cancel(Act::MainMenu(0))
    }

    fn bt_device_menu(&self, st: &Value, i: usize) -> Menu {
        let d = &st["devices"][i];
        let mac = d["mac"].as_str().unwrap_or("").to_string();
        let connected = d["connected"].as_bool() == Some(true);
        let paired = d["paired"].as_bool() == Some(true);
        let mut items = vec![];
        if !connected { items.push(item(if paired { "Connect" } else { "Pair and connect" }, Act::BtConnect(mac.clone()))); }
        if connected { items.push(item("Disconnect", Act::BtDisconnect(mac.clone()))); }
        if paired { items.push(item("Forget this device", Act::BtForget(mac.clone()))); }
        items.push(item("Back", Act::Bluetooth));
        let text = match d["kind"].as_str() { Some("controller") => "A controller: once connected it works in the shelf and in games.", Some("audio") => "Headphones or a speaker: sound goes there while connected.", _ => "" };
        Menu::new(&d["name"].as_str().unwrap_or("").to_uppercase(), items).text(text).cancel(Act::Bluetooth)
    }

    /// MENU > Screen on the PC: the live view page, on or off, and where to open it.
    fn screen_menu(&self) -> Menu {
        let text = if self.screen_on {
            format!("On a phone or PC on the same Wi-Fi, open\n{}\nThe console's screen, live. It costs the console nothing until a browser watches.", self.screen_addr)
        } else { "Off. When on, a page on the Wi-Fi shows the console's screen live, about ten pictures a second.".to_string() };
        let toggle = if self.screen_on { item("Turn off", Act::ScreenSet(false)) } else { item("Turn on", Act::ScreenSet(true)) };
        Menu::new("SCREEN ON THE PC", vec![toggle, item("Back", Act::ScreenBack)]).text(&text).side().cancel(Act::ScreenBack)
    }
    fn upload_menu(&self, st: &Value) -> Menu {
        let text = if st["on"].as_bool() == Some(true) {
            format!("On a phone or PC on the same Wi-Fi, open
{}
and type the code  {}
Drop ROM files on the page: they appear here by themselves.", st["address"].as_str().unwrap_or("?"), st["code"].as_str().unwrap_or("????"))
        } else { "The page could not start. Is Wi-Fi connected?".to_string() };
        Menu::new("COPY GAMES OVER WI-FI", vec![item("Done", Act::UploadStop)]).text(&text).cancel(Act::UploadStop)
    }

    /// The shelf's own achievements, the same tests as the PC app.
    fn achievements(&self) -> (Vec<bool>, usize) {
        let gs = &self.lib.games;
        let played: Vec<&Game> = gs.iter().filter(|g| g.plays > 0 || g.playtime > 0).collect();
        let systems: std::collections::HashSet<&str> = played.iter().map(|g| g.system.as_str()).collect();
        let total: i64 = gs.iter().map(|g| g.playtime).sum();
        let best = gs.iter().map(|g| g.playtime).max().unwrap_or(0);
        let most = gs.iter().map(|g| g.plays).max().unwrap_or(0);
        let saved = &self.lib.settings["achievements"];
        let flag = |k: &str| saved[k].as_bool() == Some(true) || saved[k].is_number() || saved[k].is_string();
        let have = vec![
            played.len() >= 1, played.len() >= 5, systems.len() >= 3, total >= 3600, total >= 36000, best >= 10800, most >= 10,
            systems.contains("nes"), systems.contains("nds"), gs.len() >= 25, gs.len() >= 100, gs.iter().any(|g| g.color.is_some()),
            flag("decorator"), flag("safe"), flag("pocket"),
        ];
        (have, 15)
    }

    fn stats_menu(&self) -> Menu {
        let names = [("Press Start", "Play any game"), ("Variety Pack", "Play 5 different games"), ("Console Hopper", "Play games on 3 different consoles"), ("Settling In", "Play for 1 hour in total"),
            ("Dedicated", "Play for 10 hours in total"), ("Marathon", "Spend 3 hours in one game"), ("Regular", "Launch the same game 10 times"), ("8-bit Heart", "Play an NES game"),
            ("Two Screens", "Play a DS game"), ("Collector", "Have 25 games on the shelf"), ("Archivist", "Have 100 games on the shelf"), ("Custom Paint", "Change a cartridge colour"),
            ("Interior Designer", "Change the room"), ("Safe Keeping", "Back up your saves"), ("Take It With You", "Send games to the handheld")];
        let (have, _) = self.achievements();
        let total: i64 = self.lib.games.iter().map(|g| g.playtime).sum();
        let played = self.lib.games.iter().filter(|g| g.plays > 0 || g.playtime > 0).count();
        let text = format!("{} games · {} played · {} in total", self.lib.games.len(), played, fmt_time(total));
        let mut items: Vec<Item> = names.iter().enumerate().map(|(i, (n, d))| { let mut it = noted(n, d, Act::Nop); it.disabled = !have[i]; it }).collect();
        items.push(item("Back", Act::MainMenu(0)));
        Menu::new("STATS & ACHIEVEMENTS", items).text(&text).cancel(Act::MainMenu(0))
    }

    fn update_menu(&self, st: &Value) -> Menu {
        let found: Vec<&Value> = st["found"].as_array().into_iter().flatten().filter(|u| u["same"].as_bool() != Some(true)).collect();
        let staged = st["staged"].as_bool() == Some(true);
        let text = format!("This console: {}{}", st["current"].as_str().unwrap_or("?"),
            if staged { "\n\nAn update is ready and installs at the next restart.".to_string() }
            else if let Some(u) = found.first() { format!("\n\nUpdate found on a card: {}", u["version"].as_str().unwrap_or("?")) }
            else { "\n\nNo update on the cards. Put the \"cartridge-update\" folder from a new build on the games card.".to_string() });
        let mut items = vec![];
        if staged { items.push(item("Restart now and install", Act::Power("reboot"))); }
        for u in &found { items.push(item(&format!("Install {}", u["version"].as_str().unwrap_or("?")), Act::UpdateApply(u["path"].as_str().unwrap_or("").to_string()))); }
        if self.lib.github { items.push(noted("Download the latest build", "over Wi-Fi", Act::UpdateOnline)); }
        else { items.push(noted("Download the latest build", "needs github.txt on the card", Act::UpdateOnline)); }
        items.push(item("Check again", Act::Update));
        items.push(item("Back", Act::MainMenu(0)));
        Menu::new("SYSTEM UPDATE", items).text(&text).cancel(Act::MainMenu(0))
    }

    // ---------------------------------------------------------------- 2D layer
    fn draw_ui(&mut self, r: &Renderer, ui: &mut Ui, fonts: &mut Fonts) {
        let (w, h) = (ui.w, ui.h);
        for t in self.dead_tex.drain(..) { t.delete(&r.g); }
        let clean = self.last_input.elapsed() > Duration::from_secs(20) && self.menu.is_none() && self.keyboard.is_none() && self.gallery.is_none() && self.music.is_none();
        if clean { if let Some(t) = &self.toast { ui.draw_toast(r, fonts, t); } return; }
        {
        let Fonts { pix, term } = &mut *fonts;
        // header: the brand with its hard shadow, the count, the battery
        pix.draw(r, &ui.proj, "CARTRIDGE", 20.0, 16.0, 11, rgba(0xff4f7b, 1.0));
        pix.draw(r, &ui.proj, "CARTRIDGE", 18.0, 14.0, 11, rgba(INK, 1.0));
        let w1 = pix.width("CARTRIDGE ", 11);
        pix.draw(r, &ui.proj, "SHELF", 20.0 + w1, 16.0, 11, rgba(0xff4f7b, 1.0));
        pix.draw(r, &ui.proj, "SHELF", 18.0 + w1, 14.0, 11, rgba(ACCENT, 1.0));
        let count = match (&self.search, &self.filter) {
            (Some(q), _) => format!("{} · \"{}\"", self.view().len(), q),
            (None, Some(sys)) => format!("{} · {}", self.view().len(), system_name(sys)),
            (None, None) => format!("{} {}", self.lib.games.len(), lang::tr("games")),
        };
        term.draw(r, &ui.proj, &count, 30.0 + w1 + pix.width("SHELF", 11), 11.0, 18, rgba(DIM, 1.0));
        if let Some(p) = self.hw["battery"]["percent"].as_i64() {
            let charging = self.hw["battery"]["charging"].as_bool() == Some(true);
            let t = format!("{}{}{p}%", if self.hdmi == Some(true) { "TV · " } else { "" }, if charging { "+" } else { "" });
            let tw = term.width(&t, 18);
            term.draw(r, &ui.proj, &t, w - 18.0 - tw, 11.0, 18, if p <= 15 && !charging { rgba(0xff5a5a, 1.0) } else { rgba(DIM, 1.0) });
        }
        // the selected game, or the console under the cursor
        if self.row_focus {
            let name = match self.row_sel { 0 => lang::tr("System apps").to_string(), 1 => lang::tr("All games").to_string(), k => self.row_systems.get(k - 2).map(|s| lang::tr(system_name(s)).to_string()).unwrap_or_default() };
            let tw = pix.width(&name, 14);
            pix.draw(r, &ui.proj, &name, (w - tw) / 2.0 + 3.0, h * 0.62 + 3.0, 14, [0.0, 0.0, 0.0, 0.9]);
            pix.draw(r, &ui.proj, &name, (w - tw) / 2.0, h * 0.62, 14, rgba(INK, 1.0));
            let n = match self.row_sel { 0 => APPS.len(), 1 => self.lib.games.len(), k => self.row_systems.get(k - 2).map(|s| if s == "__fav" { self.lib.games.iter().filter(|g| g.favorite).count() } else { self.lib.games.iter().filter(|g| g.system == *s).count() }).unwrap_or(0) };
            let meta = format!("{n} {} · A TO SHOW THEM", if self.row_sel == 0 { "APPS" } else if n == 1 { "GAME" } else { "GAMES" });
            let mw = term.width(&meta, 18);
            term.draw(r, &ui.proj, &meta, (w - mw) / 2.0, h * 0.62 + 26.0, 18, rgba(DIM, 1.0));
        } else if let Some(g) = self.game() {
            if self.menu.is_none() && self.launching.is_none() {
                let name = pix.fit(&g.name, 14, w * 0.86);
                let tw = pix.width(&name, 14);
                pix.draw(r, &ui.proj, &name, (w - tw) / 2.0 + 3.0, h * 0.665 + 3.0, 14, [0.0, 0.0, 0.0, 0.9]);
                pix.draw(r, &ui.proj, &name, (w - tw) / 2.0, h * 0.665, 14, rgba(INK, 1.0));
                let played = g.last_played.as_deref().map(|d| format!("PLAYED {}", ago(d).to_uppercase())).unwrap_or_else(|| "NEVER PLAYED".into());
                let sys = system_name(&g.system).to_uppercase();
                let rest = if g.id.starts_with("app:") { format!(" · {}/{}", self.sel() + 1, self.view().len()) } else { format!(" · {played} · {}/{}", self.sel() + 1, self.view().len()) };
                let mw = term.width(&sys, 18) + term.width(&rest, 18);
                let x0 = (w - mw) / 2.0;
                let sw = term.draw(r, &ui.proj, &sys, x0, h * 0.665 + 26.0, 18, rgba(ACCENT, 1.0));
                term.draw(r, &ui.proj, &rest, x0 + sw, h * 0.665 + 26.0, 18, rgba(DIM, 1.0));
            }
        } else if self.lib.games.is_empty() {
            let t = "NO CARTRIDGES"; let tw = pix.width(t, 18);
            pix.draw(r, &ui.proj, t, (w - tw) / 2.0 + 3.0, h * 0.42 + 3.0, 18, rgba(0xff4f7b, 1.0));
            pix.draw(r, &ui.proj, t, (w - tw) / 2.0, h * 0.42, 18, rgba(INK, 1.0));
            let t2 = "Put your games on the second card, then MENU > Look for new games"; let tw2 = term.width(t2, 20);
            term.draw(r, &ui.proj, t2, (w - tw2) / 2.0, h * 0.42 + 34.0, 20, rgba(DIM, 1.0));
        }
        // hints with key caps, like the PC's bar
        if self.menu.is_none() && self.keyboard.is_none() {
            ui.rect(r, 0.0, h - 40.0, w, 40.0, [0.0, 0.0, 0.0, 0.5]);
            let hints: &[(&str, &str)] = if self.row_focus { &[("<", ""), (">", "CONSOLE"), ("A", "SHOW"), ("B", "BACK")] } else { &[("<", ""), (">", "SLIDE"), ("A", "OPEN"), ("v", "CONSOLES"), ("START", "MENU")] };
            let total: f32 = hints.iter().map(|(k, t)| pix.width(k, 7) + 12.0 + 4.0 + term.width(t, 17) + 22.0).sum::<f32>() - 22.0;
            let mut x = (w - total) / 2.0;
            for (k, t) in hints {
                let kw = ui.kbd(r, pix, k, x, h - 29.0);
                x += kw + 4.0;
                x += term.draw(r, &ui.proj, t, x, h - 30.0, 17, rgba(DIM, 1.0)) + 22.0;
            }
        }
        }
        if self.music.is_none() && self.now_playing["running"].as_bool() == Some(true) {
            if self.now_playing["pause"].as_bool() != Some(true) { self.np_angle += 0.04; }
            let name = self.now_playing["title"].as_str().unwrap_or("").to_string();
            if self.gallery.is_none() { ui.draw_now_playing(r, fonts, &self.now_playing, &name, self.np_angle); }
        }
        if let Some(m) = &mut self.music {
            if self.time - m.last_poll > 0.5 { m.last_poll = self.time; self.pending.push(Pending { rx: self.backend.api_async("music-status", json!({})), then: Then::MusicStatus, busy: None }); }
            ui.draw_music(r, fonts, m, self.time);
        }
        if let Some(g) = &mut self.gallery { ui.draw_gallery(r, fonts, g); }
        if let Some(b) = &mut self.books { ui.draw_books(r, fonts, b, self.time); }
        if let Some(m) = &self.menu { ui.draw_menu(r, fonts, m); }
        if let Some(k) = &self.keyboard { ui.draw_keyboard(r, fonts, k); }
        if let Some(b) = self.pending.iter().find_map(|p| p.busy.clone()).or_else(|| self.progress.clone()) {
            let dots = ".".repeat(((self.time * 3.0) as usize % 3) + 1);
            let t = format!("{b}{dots}"); let tw = fonts.pix.width(&t, 10) + 40.0;
            ui.panel(r, (w - tw) / 2.0, 24.0, tw, 40.0);
            fonts.pix.draw(r, &ui.proj, &t, (w - tw) / 2.0 + 20.0, 38.0, 10, rgba(INK, 1.0));
        }
        if let Some(t) = &self.toast { ui.draw_toast(r, fonts, t); }
        if let Some((text, pct, at)) = &self.osd { if self.time - at < 1.6 { ui.draw_osd(r, fonts, text, *pct as f32 / 100.0); } }
    }
}

fn fmt_time(secs: i64) -> String {
    match secs { 0..=59 => "under a minute".into(), 60..=3599 => format!("{} min", secs / 60), _ => format!("{}h {:02}m", secs / 3600, (secs % 3600) / 60) }
}
