//! cartridge-play: plays a Game Boy / Color, NES, GBA or DS game full screen on a Linux handheld
//! (the Anbernic RG40XX V running Cartridge Shelf OS) with Cartridge Shelf's own Rust cores.
//!
//! The shelf's backend starts it when a game is opened; when it exits the shelf comes back.
//!   cartridge-play --system gbc --rom game.gbc [--save data/saves/<id>.sav]
//! Screen and sound: SDL2. Controls: the console's buttons read from Linux (the same reader as the
//! shelf), plus a keyboard (arrows, X = A, Z = B, A = Y, S = X, Q/W = L/R, Enter = Start,
//! Right Shift = Select, Tab = fast-forward, Esc = quit).
//! Hold R2 (or Tab) to fast-forward. A tap on MENU opens the pause menu (resume, save / load state,
//! scaling, filter, scanlines or LCD grid, quit); SELECT + START held for one second saves and quits. With MENU held: R1 saves a state, L1 loads it (F5 / F7 on a keyboard); MENU + volume keys
//! set the brightness (in the backend). On quit the whole game is kept in an "auto" state and
//! `--resume` continues from it next time. States live in `<--states prefix>.q.state` / `.auto.state`.
//!
//! Test switches: --frames N (quit after N frames), --bench N (run N frames as fast as possible with
//! no window or sound and print the speed).

#[path = "../../../native/src/pad.rs"]
#[allow(dead_code)]
mod pad;
mod menu;
mod sdl;

use retro_cores::{btn, Core, SAMPLE_RATE};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

struct Args { system: String, rom: PathBuf, save: Option<PathBuf>, states: Option<PathBuf>, resume: bool, frames: Option<u64>, bench: Option<u64> }

fn args() -> Result<Args, String> {
    let mut a = Args { system: String::new(), rom: PathBuf::new(), save: None, states: None, resume: false, frames: None, bench: None };
    let mut it = std::env::args().skip(1);
    while let Some(k) = it.next() {
        let mut v = || it.next().ok_or(format!("{k} needs a value"));
        match k.as_str() {
            "--system" => a.system = v()?,
            "--rom" => a.rom = v()?.into(),
            "--save" => a.save = Some(v()?.into()),
            "--states" => a.states = Some(v()?.into()),
            "--resume" => a.resume = true,
            "--frames" => a.frames = Some(v()?.parse().map_err(|_| "bad --frames")?),
            "--bench" => a.bench = Some(v()?.parse().map_err(|_| "bad --bench")?),
            _ => return Err(format!("unknown option {k}")),
        }
    }
    if a.rom.as_os_str().is_empty() { return Err("usage: cartridge-play --system <gb|gbc|nes|gba|nds> --rom <file> [--save <file>]".into()); }
    if a.system.is_empty() {
        a.system = a.rom.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    }
    Ok(a)
}

/// Battery saves: loaded at start, written when they change (checked every few seconds) and at exit.
struct Saver { path: Option<PathBuf>, last: Vec<u8>, backed_up: bool }

impl Saver {
    fn load(path: Option<PathBuf>, core: &mut dyn Core) -> Saver {
        let mut last = Vec::new();
        if let Some(d) = path.as_ref().and_then(|p| std::fs::read(p).ok()) {
            core.load_save_ram(&d);
            last = d;
        }
        Saver { path, last, backed_up: false }
    }
    fn flush(&mut self, core: &dyn Core) {
        let Some(p) = &self.path else { return };
        let data = core.save_ram();
        if data.is_empty() || data == &self.last[..] { return; }
        if let Some(dir) = p.parent() { let _ = std::fs::create_dir_all(dir); }
        if !self.backed_up && p.exists() { let _ = std::fs::copy(p, p.with_extension("sav.bak")); }
        self.backed_up = true;
        let tmp = p.with_extension("sav.tmp");
        if std::fs::write(&tmp, data).and_then(|_| std::fs::rename(&tmp, p)).is_ok() {
            self.last = data.to_vec();
        } else {
            eprintln!("could not write the save to {}", p.display());
        }
    }
}

/// The console's buttons (standard gamepad layout, see pad.rs) as core buttons.
/// Returns (buttons, fast-forward held, MENU held, pad present).
fn state_file(prefix: &Path, which: &str) -> PathBuf {
    let mut p = prefix.as_os_str().to_owned();
    p.push(format!(".{which}.state"));
    PathBuf::from(p)
}
fn write_state(prefix: &Path, which: &str, data: &[u8]) -> bool {
    if data.is_empty() { return false; }
    let p = state_file(prefix, which);
    if let Some(dir) = p.parent() { let _ = std::fs::create_dir_all(dir); }
    let tmp = p.with_extension("tmp");
    std::fs::write(&tmp, data).and_then(|_| std::fs::rename(&tmp, &p)).is_ok()
}

/// Quick save / load; returns the flash to show (frames, colour).
fn state_save(a: &Args, core: &mut dyn Core, which: &str) -> (u32, [u8; 3]) {
    match &a.states {
        Some(p) if write_state(p, which, &core.save_state()) => (18, [40, 220, 90]),
        _ => (18, [230, 50, 50]),
    }
}
fn state_load(a: &Args, core: &mut dyn Core, which: &str) -> (u32, [u8; 3]) {
    let ok = a.states.as_ref().and_then(|p| std::fs::read(state_file(p, which)).ok()).is_some_and(|d| core.load_state(&d));
    if ok { (18, [60, 130, 255]) } else { (18, [230, 50, 50]) }
}

fn pad_buttons() -> (u32, bool, bool, bool) {
    let p = pad::PAD.lock().unwrap();
    let b = &p.buttons;
    let mut m = 0;
    for (i, bit) in [(1, btn::A), (0, btn::B), (3, btn::X), (2, btn::Y), (4, btn::L), (5, btn::R),
                     (8, btn::SELECT), (9, btn::START), (12, btn::UP), (13, btn::DOWN), (14, btn::LEFT), (15, btn::RIGHT)] {
        if b[i] { m |= bit; }
    }
    let (x, y) = (p.axes[0], p.axes[1]);
    if x < -0.5 { m |= btn::LEFT; }
    if x > 0.5 { m |= btn::RIGHT; }
    if y < -0.5 { m |= btn::UP; }
    if y > 0.5 { m |= btn::DOWN; }
    (m, b[7], b[16], p.present)
}

fn key_bit(scancode: i32) -> u32 {
    match scancode {
        79 => btn::RIGHT, 80 => btn::LEFT, 81 => btn::DOWN, 82 => btn::UP,
        27 => btn::A, 29 => btn::B, 4 => btn::Y, 22 => btn::X, 20 => btn::L, 26 => btn::R,
        40 => btn::START, 229 => btn::SELECT,
        _ => 0,
    }
}

fn now_secs_2000() -> f64 {
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
    t - 946_684_800.0
}

fn main() {
    let a = match args() { Ok(a) => a, Err(e) => { eprintln!("{e}"); std::process::exit(2) } };
    let rom = std::fs::read(&a.rom).unwrap_or_else(|e| { eprintln!("can't read {}: {e}", a.rom.display()); std::process::exit(1) });
    let Some(mut core) = retro_cores::create(&a.system, rom) else {
        eprintln!("no built-in core can play this {} game", a.system);
        std::process::exit(3)
    };
    core.set_time(now_secs_2000());
    let mut saver = Saver::load(a.save.clone(), core.as_mut());
    if a.resume {
        if let Some(d) = a.states.as_ref().and_then(|p| std::fs::read(state_file(p, "auto")).ok()) {
            if !core.load_state(&d) { eprintln!("the auto state did not match this game; starting fresh"); }
        }
    }

    if let Some(n) = a.bench {
        let t = Instant::now();
        let mut audio = Vec::new();
        for _ in 0..n { core.run_frame(); audio.clear(); core.take_audio(&mut audio); }
        let s = t.elapsed().as_secs_f64();
        println!("{n} frames in {s:.2} s = {:.0} fps ({:.0}% of full speed)", n as f64 / s, 100.0 * n as f64 / s / core.fps());
        return;
    }

    pad::start();
    if let Err(e) = play(&a, core.as_mut(), &mut saver) {
        eprintln!("{e}");
        saver.flush(core.as_ref());
        std::process::exit(1);
    }
    saver.flush(core.as_ref());
}

fn play(a: &Args, core: &mut dyn Core, saver: &mut Saver) -> Result<(), String> {
    use menu::{Item, Overlay, Scaling};
    let sdl = sdl::Sdl::load()?;
    let name = Path::new(&a.rom).file_stem().unwrap_or_default().to_string_lossy().to_string();
    let title = std::ffi::CString::new(format!("Cartridge Shelf: {name}")).unwrap();
    let mut video = a.states.as_ref().map(|p| menu::Video::load(p, &a.system)).unwrap_or_else(|| menu::Video::default_for(&a.system));
    let pause = menu::Menu::new();
    unsafe {
        if (sdl.Init)(sdl::INIT_VIDEO) != 0 { return Err(format!("no screen: {}", sdl.error())); }
        let sound_ok = (sdl.Init)(sdl::INIT_AUDIO) == 0;
        sdl.hint("SDL_RENDER_SCALE_QUALITY", "0");
        let win = (sdl.CreateWindow)(title.as_ptr(), sdl::POS_UNDEFINED, sdl::POS_UNDEFINED, 640, 480,
                                     sdl::WINDOW_FULLSCREEN_DESKTOP | sdl::WINDOW_SHOWN);
        if win.is_null() { return Err(format!("no window: {}", sdl.error())); }
        (sdl.ShowCursor)(0);
        let mut ren = (sdl.CreateRenderer)(win, -1, sdl::RENDERER_ACCELERATED);
        if ren.is_null() { ren = (sdl.CreateRenderer)(win, -1, sdl::RENDERER_SOFTWARE); }
        if ren.is_null() { return Err(format!("no renderer: {}", sdl.error())); }
        let (mut w, mut h) = (core.width(), core.height());
        (sdl.SetRenderDrawColor)(ren, 0, 0, 0, 255);
        let mut tex = (sdl.CreateTexture)(ren, sdl::PIXELFORMAT_RGBA32, sdl::TEXTUREACCESS_STREAMING, w as i32, h as i32);
        let (mut out_w, mut out_h) = (640, 480);
        (sdl.GetRendererOutputSize)(ren, &mut out_w, &mut out_h);
        // the overlay (scanlines / grid) at 3x the game's resolution, and the pause menu at the screen's
        let mut overlay_tex: sdl::P = std::ptr::null_mut();
        let mut overlay_kind = Overlay::None;
        let menu_tex = (sdl.CreateTexture)(ren, sdl::PIXELFORMAT_RGBA32, sdl::TEXTUREACCESS_STREAMING, out_w, out_h);
        (sdl.SetTextureBlendMode)(menu_tex, sdl::BLENDMODE_BLEND);

        let mut dev = 0;
        if sound_ok {
            let want = sdl::AudioSpec { freq: SAMPLE_RATE as i32, format: sdl::AUDIO_F32, channels: 2, silence: 0, samples: 512,
                                        padding: 0, size: 0, callback: std::ptr::null_mut(), userdata: std::ptr::null_mut() };
            let mut got = std::mem::zeroed::<sdl::AudioSpec>();
            dev = (sdl.OpenAudioDevice)(std::ptr::null(), 0, &want, &mut got, 0);
            if dev == 0 { eprintln!("no sound: {}", sdl.error()); }
        }
        // keep about 3 frames of sound queued: that paces the game at exactly the real console's speed
        let frame_bytes = (SAMPLE_RATE as f64 / core.fps()) as u32 * 8;
        let target = frame_bytes * 3;
        let mut audio = Vec::with_capacity(4096);
        let mut started = false;
        let frame_time = Duration::from_secs_f64(1.0 / core.fps());
        let mut deadline = Instant::now();
        let mut keys = 0u32;
        let (mut key_ff, mut quit) = (false, false);
        let mut combo: Option<Instant> = None;
        let mut menu_was = true; // ignore a MENU press still held from the shelf
        let mut menu_down: Option<Instant> = None;
        let mut menu_combo = false;
        let (mut l1_was, mut r1_was) = (false, false);
        let mut flash: (u32, [u8; 3]) = (0, [0; 3]);
        let mut last_save = Instant::now();
        let mut frame = 0u64;
        let mut ev = [0u64; 8];
        let mut paused = false;
        let mut pause_sel = 0usize;
        let mut pad_prev = 0u32;
        let mut menu_dirty = true;
        let has_state = |a: &Args| a.states.as_ref().map(|p| state_file(p, "q").exists()).unwrap_or(false);

        while !quit {
            let mut key_event: Option<(i32, bool)> = None;
            while (sdl.PollEvent)(ev.as_mut_ptr() as *mut u8) != 0 {
                let b = std::slice::from_raw_parts(ev.as_ptr() as *const u8, 64);
                let kind = u32::from_ne_bytes(b[0..4].try_into().unwrap());
                let scan = i32::from_ne_bytes(b[16..20].try_into().unwrap());
                match kind {
                    sdl::EV_QUIT => quit = true,
                    sdl::EV_KEYDOWN | sdl::EV_KEYUP => {
                        let down = kind == sdl::EV_KEYDOWN;
                        let repeat = b[13] != 0;
                        if scan == 41 && down && !repeat { if paused { paused = false; } else { paused = true; pause_sel = 0; menu_dirty = true; } }
                        if scan == 43 { key_ff = down; }
                        if scan == 62 && down { flash = state_save(a, core, "q"); }     // F5
                        if scan == 64 && down { flash = state_load(a, core, "q"); }     // F7
                        let bit = key_bit(scan);
                        if down { keys |= bit } else { keys &= !bit }
                        if down && !repeat { key_event = Some((scan, true)); }
                    }
                    _ => {}
                }
            }
            let (pb, pad_ff, menu, _) = pad_buttons();
            if menu && !menu_was { menu_down = Some(Instant::now()); menu_combo = false; }
            if !menu && menu_was && menu_down.take().is_some_and(|t| t.elapsed() < Duration::from_millis(600)) && !menu_combo {
                // a tap on MENU: the pause menu (or back to the game)
                paused = !paused; pause_sel = 0; menu_dirty = true;
            }
            // MENU held: R1 saves a state, L1 loads it
            let (l1, r1) = (pb & btn::L != 0, pb & btn::R != 0);
            if menu && r1 && !r1_was { menu_combo = true; flash = state_save(a, core, "q"); }
            if menu && l1 && !l1_was { menu_combo = true; flash = state_load(a, core, "q"); }
            (l1_was, r1_was) = (l1, r1);
            menu_was = menu;
            let b = pb | keys;
            if b & (btn::SELECT | btn::START) == btn::SELECT | btn::START {
                if combo.get_or_insert(Instant::now()).elapsed() > Duration::from_secs(1) { quit = true; }
            } else {
                combo = None;
            }

            if paused {
                // ---- the pause menu: new presses only
                let pressed = b & !pad_prev;
                let n = menu::ITEMS.len();
                if pressed & btn::UP != 0 { pause_sel = (pause_sel + n - 1) % n; menu_dirty = true; }
                if pressed & btn::DOWN != 0 { pause_sel = (pause_sel + 1) % n; menu_dirty = true; }
                let m = menu::Menu { sel: pause_sel, font: pause.font.clone(), pix: pause.pix.clone() };
                if pressed & btn::LEFT != 0 { m.cycle(&mut video, -1); menu_dirty = true; }
                if pressed & btn::RIGHT != 0 { m.cycle(&mut video, 1); menu_dirty = true; }
                if pressed & btn::B != 0 { paused = false; }
                if pressed & btn::A != 0 || key_event.is_some_and(|(s, _)| s == 40) {
                    match menu::ITEMS[pause_sel] {
                        Item::Resume => paused = false,
                        Item::SaveState => { flash = state_save(a, core, "q"); paused = false; }
                        Item::LoadState => { flash = state_load(a, core, "q"); paused = false; }
                        Item::Quit => quit = true,
                        _ => { m.cycle(&mut video, 1); menu_dirty = true; }
                    }
                }
                pad_prev = b;
                if let Some(p) = &a.states { video.save(p); }
                if dev != 0 { (sdl.ClearQueuedAudio)(dev); started = false; }
            } else {
                pad_prev = b;
                core.set_buttons(if menu { b & !(btn::L | btn::R) } else { b });
                let ff = pad_ff || key_ff;
                for i in 0..if ff { 4 } else { 1 } {
                    core.set_render(!ff || i == 3);
                    core.run_frame();
                    audio.clear();
                    core.take_audio(&mut audio);
                    if dev != 0 && !ff {
                        (sdl.QueueAudio)(dev, audio.as_ptr() as *const _, (audio.len() * 4) as u32);
                    }
                }
                frame += 1;
                if ff && dev != 0 { (sdl.ClearQueuedAudio)(dev); }
            }

            if (core.width(), core.height()) != (w, h) {
                (w, h) = (core.width(), core.height());
                (sdl.DestroyTexture)(tex);
                tex = (sdl.CreateTexture)(ren, sdl::PIXELFORMAT_RGBA32, sdl::TEXTUREACCESS_STREAMING, w as i32, h as i32);
                if !overlay_tex.is_null() { (sdl.DestroyTexture)(overlay_tex); overlay_tex = std::ptr::null_mut(); overlay_kind = Overlay::None; }
            }
            // ---- where the picture goes: pixel-perfect (whole multiples), fit (same shape), or stretched
            (sdl.GetRendererOutputSize)(ren, &mut out_w, &mut out_h);
            let dst = match video.scaling {
                Scaling::Stretch => sdl::Rect { x: 0, y: 0, w: out_w, h: out_h },
                Scaling::Fit => { let k = (out_w as f32 / w as f32).min(out_h as f32 / h as f32); let (dw, dh) = ((w as f32 * k) as i32, (h as f32 * k) as i32); sdl::Rect { x: (out_w - dw) / 2, y: (out_h - dh) / 2, w: dw, h: dh } }
                Scaling::Pixel => { let k = ((out_w / w as i32).min(out_h / h as i32)).max(1); let (dw, dh) = (w as i32 * k, h as i32 * k); sdl::Rect { x: (out_w - dw) / 2, y: (out_h - dh) / 2, w: dw, h: dh } }
            };
            (sdl.SetTextureScaleMode)(tex, if video.smooth { sdl::SCALEMODE_LINEAR } else { sdl::SCALEMODE_NEAREST });
            (sdl.UpdateTexture)(tex, std::ptr::null(), core.framebuffer().as_ptr() as *const _, (w * 4) as i32);
            (sdl.RenderClear)(ren);
            (sdl.RenderCopy)(ren, tex, std::ptr::null(), &dst as *const sdl::Rect as *const _);
            if video.overlay != Overlay::None {
                if overlay_kind != video.overlay || overlay_tex.is_null() {
                    if !overlay_tex.is_null() { (sdl.DestroyTexture)(overlay_tex); }
                    let img = menu::overlay_image(video.overlay, w, h, 3);
                    overlay_tex = (sdl.CreateTexture)(ren, sdl::PIXELFORMAT_RGBA32, sdl::TEXTUREACCESS_STREAMING, (w * 3) as i32, (h * 3) as i32);
                    (sdl.UpdateTexture)(overlay_tex, std::ptr::null(), img.as_ptr() as *const _, (w * 3 * 4) as i32);
                    (sdl.SetTextureBlendMode)(overlay_tex, sdl::BLENDMODE_BLEND);
                    (sdl.SetTextureScaleMode)(overlay_tex, sdl::SCALEMODE_LINEAR);
                    overlay_kind = video.overlay;
                }
                (sdl.RenderCopy)(ren, overlay_tex, std::ptr::null(), &dst as *const sdl::Rect as *const _);
            }
            if flash.0 > 0 {
                // a coloured frame around the picture for a moment: green = state saved, blue = loaded, red = failed
                flash.0 -= 1;
                let [r, g, bl] = flash.1;
                (sdl.SetRenderDrawColor)(ren, r, g, bl, 255);
                let t = (dst.h / 48).max(2);
                for rc in [sdl::Rect { x: dst.x, y: dst.y, w: dst.w, h: t }, sdl::Rect { x: dst.x, y: dst.y + dst.h - t, w: dst.w, h: t }, sdl::Rect { x: dst.x, y: dst.y, w: t, h: dst.h }, sdl::Rect { x: dst.x + dst.w - t, y: dst.y, w: t, h: dst.h }] {
                    (sdl.RenderFillRect)(ren, &rc);
                }
                (sdl.SetRenderDrawColor)(ren, 0, 0, 0, 255);
            }
            if paused {
                if menu_dirty {
                    let m = menu::Menu { sel: pause_sel, font: pause.font.clone(), pix: pause.pix.clone() };
                    let img = m.render(out_w as usize, out_h as usize, &video, has_state(a), &name.to_uppercase());
                    (sdl.UpdateTexture)(menu_tex, std::ptr::null(), img.as_ptr() as *const _, out_w * 4);
                    menu_dirty = false;
                }
                (sdl.RenderCopy)(ren, menu_tex, std::ptr::null(), std::ptr::null());
            }
            (sdl.RenderPresent)(ren);

            // pacing: by the sound card when there is one, otherwise by the clock
            let ff = pad_ff || key_ff;
            if paused {
                std::thread::sleep(Duration::from_millis(16));
                deadline = Instant::now();
            } else if dev != 0 && !ff {
                if !started && (sdl.GetQueuedAudioSize)(dev) >= target { (sdl.PauseAudioDevice)(dev, 0); started = true; }
                let t = Instant::now();
                while started && (sdl.GetQueuedAudioSize)(dev) > target && t.elapsed() < frame_time * 3 {
                    std::thread::sleep(Duration::from_micros(500));
                }
                deadline = Instant::now();
            } else if !ff {
                deadline += frame_time;
                let now = Instant::now();
                if deadline > now { std::thread::sleep(deadline - now) } else { deadline = now }
            }

            if last_save.elapsed() > Duration::from_secs(5) {
                saver.flush(core);
                last_save = Instant::now();
            }
            if a.frames.is_some_and(|n| frame >= n) { quit = true; }
        }
        saver.flush(core);
        if let Some(p) = &a.states { write_state(p, "auto", &core.save_state()); }
        (sdl.Quit)();
        println!("played {frame} frames");
    }
    Ok(())
}
