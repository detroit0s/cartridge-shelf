//! cartridge-play: plays a Game Boy / Color, NES, GBA or DS game full screen on a Linux handheld
//! (the Anbernic RG40XX V running Cartridge Shelf OS) with Cartridge Shelf's own Rust cores.
//!
//! The shelf's backend starts it when a game is opened; when it exits the shelf comes back.
//!   cartridge-play --system gbc --rom game.gbc [--save data/saves/<id>.sav]
//! Screen and sound: SDL2. Controls: the console's buttons read from Linux (the same reader as the
//! shelf), plus a keyboard (arrows, X = A, Z = B, A = Y, S = X, Q/W = L/R, Enter = Start,
//! Right Shift = Select, Tab = fast-forward, Esc = quit).
//! Hold R2 (or Tab) to fast-forward, L2 (or Backspace) to rewind (the last ~30 s, 2x backwards).
//! Cheats: `<states prefix>.cheats`, one `on|name|code` per line (see cores/src/cheat.rs), toggled in
//! the pause menu; while any is on, achievements are paused and online play refuses them.
//! A tap on MENU opens the pause menu (resume, save / load state, cheats,
//! scaling, filter, scanlines or LCD grid, quit); SELECT + START held for one second saves and quits. With MENU held: R1 saves a state, L1 loads it (F5 / F7 on a keyboard); MENU + volume keys
//! set the brightness (in the backend). On quit the whole game is kept in an "auto" state and
//! `--resume` continues from it next time. States live in `<--states prefix>.q.state` / `.auto.state`.
//!
//! Test switches: --frames N (quit after N frames), --bench N (run N frames as fast as possible with
//! no window or sound and print the speed).

#[path = "../../../native/src/pad.rs"]
#[allow(dead_code)]
mod pad;
mod buttons;
mod canvas;
mod dual;
mod gl;
mod libretro;
mod menu;
mod shot;
mod net;
mod ra;
mod sdl;

use canvas::Canvas;
use retro_cores::{btn, Core, SAMPLE_RATE};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

struct Args { system: String, rom: PathBuf, save: Option<PathBuf>, states: Option<PathBuf>, resume: bool, frames: Option<u64>, bench: Option<u64>, host: bool, join: Option<String>, ra: Option<PathBuf>, window: bool, link: bool, core: Option<PathBuf>, bios: Option<PathBuf>, gl: bool, list_options: bool }

fn args() -> Result<Args, String> {
    let mut a = Args { system: String::new(), rom: PathBuf::new(), save: None, states: None, resume: false, frames: None, bench: None, host: false, join: None, ra: None, window: false, link: false, core: None, bios: None, gl: false, list_options: false };
    let mut it = std::env::args().skip(1);
    while let Some(k) = it.next() {
        let mut v = || it.next().ok_or(format!("{k} needs a value"));
        match k.as_str() {
            "--system" => a.system = v()?,
            "--rom" => a.rom = v()?.into(),
            "--save" => a.save = Some(v()?.into()),
            "--states" => a.states = Some(v()?.into()),
            "--resume" => a.resume = true,
            "--host" => a.host = true,
            "--join" => a.join = Some(v()?),
            "--ra" => a.ra = Some(v()?.into()),
            "--window" => a.window = true,
            "--link" => a.link = true,
            "--gl" => a.gl = true,                        // draw with OpenGL even for software cores (tests)
            "--options" => a.list_options = true,         // tests: print the core's options, change the first, save
            "--core" => a.core = Some(v()?.into()),      // a libretro core (.so / .dll) instead of our own
            "--bios" => a.bios = Some(v()?.into()),      // the games card's bios folder, for cores that need one
            "--frames" => a.frames = Some(v()?.parse().map_err(|_| "bad --frames")?),
            "--bench" => a.bench = Some(v()?.parse().map_err(|_| "bad --bench")?),
            _ => return Err(format!("unknown option {k}")),
        }
    }
    if a.rom.as_os_str().is_empty() && a.join.is_none() { return Err("usage: cartridge-play --system <gb|gbc|nes|gba|nds|…> --rom <file> [--save <file>] [--core <x_libretro.so> --bios <dir>] [--host | --join <address>]".into()); }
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

fn pad_l2() -> bool { pad::PAD.lock().unwrap().buttons[6] }
/// The right stick (x, y in -1..1) and whether it is pressed in (R3), for the DS stylus.
fn pad_right_stick() -> (f32, f32, bool) { let p = pad::PAD.lock().unwrap(); (p.axes[2], p.axes[3], p.buttons[11]) }
/// Physical X held (with MENU: screenshot).
fn pad_x() -> bool { pad::PAD.lock().unwrap().buttons[3] }
/// Both sticks, for cores with analog controls.
fn pad_sticks() -> [f32; 4] { let p = pad::PAD.lock().unwrap(); [p.axes[0], p.axes[1], p.axes[2], p.axes[3]] }

/// The battery, as a percentage and whether it is charging (Linux handhelds; None elsewhere).
fn battery() -> Option<(i32, bool)> {
    let d = std::fs::read_dir("/sys/class/power_supply").ok()?.flatten().map(|e| e.path())
        .find(|p| std::fs::read_to_string(p.join("type")).map(|t| t.trim() == "Battery").unwrap_or(false))?;
    let cap = std::fs::read_to_string(d.join("capacity")).ok()?.trim().parse::<i32>().ok()?;
    let st = std::fs::read_to_string(d.join("status")).unwrap_or_default();
    Some((cap.clamp(0, 100), matches!(st.trim(), "Charging" | "Full")))
}

/// The DS stylus, driven by the right stick: a cursor on the bottom screen, R3 (or a mouse) taps.
struct Stylus { x: f32, y: f32, down: bool, shown: Instant, mouse: Option<(i32, i32, bool)> }
impl Stylus {
    fn new() -> Stylus { Stylus { x: 128.0, y: 96.0, down: false, shown: Instant::now() - Duration::from_secs(10), mouse: None } }
    /// Moves by the stick, taps with R3; `bottom` = where the bottom screen is drawn (x, y, w, h).
    fn frame(&mut self, core: &mut dyn Core, bottom: (i32, i32, i32, i32)) {
        let (sx, sy, r3) = pad_right_stick();
        if sx.abs() > 0.15 || sy.abs() > 0.15 {
            self.x = (self.x + sx * 4.0).clamp(0.0, 255.0); self.y = (self.y + sy * 4.0).clamp(0.0, 191.0);
            self.shown = Instant::now();
        }
        let mut down = r3;
        if let Some((mx, my, md)) = self.mouse {
            let (bx, by, bw, bh) = bottom;
            if bw > 0 && bh > 0 && mx >= bx && mx < bx + bw && my >= by && my < by + bh {
                self.x = (mx - bx) as f32 * 256.0 / bw as f32; self.y = (my - by) as f32 * 192.0 / bh as f32;
                if md { down = true; self.shown = Instant::now(); }
            }
        }
        if down { self.shown = Instant::now(); }
        if down != self.down || down { core.set_touch(self.x as i32, self.y as i32, down); }
        self.down = down;
    }
    fn visible(&self) -> bool { self.shown.elapsed() < Duration::from_secs(3) }
}

/// The rewind buffer: a state every other frame, as many as fit in about 40 MB.
struct Rewind { buf: std::collections::VecDeque<Vec<u8>>, cap: usize, tick: u32 }
impl Rewind {
    fn new() -> Rewind { Rewind { buf: Default::default(), cap: 0, tick: 0 } }
    fn push(&mut self, core: &dyn Core) {
        self.tick += 1;
        if self.tick % 2 != 0 { return; }
        let s = core.save_state();
        if s.is_empty() { return; }
        if self.cap == 0 { self.cap = (40 << 20) / s.len().max(1); self.cap = self.cap.clamp(30, 4000); }
        if self.buf.len() >= self.cap { self.buf.pop_front(); }
        self.buf.push_back(s);
    }
    fn pop(&mut self, core: &mut dyn Core) -> bool { self.buf.pop_back().is_some_and(|s| core.load_state(&s)) }
}

fn cheats_file(prefix: &Path) -> PathBuf { let mut p = prefix.as_os_str().to_owned(); p.push(".cheats"); PathBuf::from(p) }

fn pad_buttons() -> (u32, bool, bool, bool) {
    let p = pad::PAD.lock().unwrap();
    let b = &p.buttons;
    let mut m = 0;
    for (i, bit) in [(1, btn::A), (0, btn::B), (3, btn::X), (2, btn::Y), (4, btn::L), (5, btn::R), (6, btn::L2), (7, btn::R2),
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
    let mut a = match args() { Ok(a) => a, Err(e) => { eprintln!("{e}"); std::process::exit(2) } };
    let mut link: Option<net::Link> = None;
    let mut start_frame = 0u64;
    let (mut core, mut saver) = if let Some(addr) = a.join.clone() {
        // a guest: the host sends the game and where it is
        let l = net::Link::join(&addr).unwrap_or_else(|e| { eprintln!("{e}"); std::process::exit(4) });
        eprintln!("joined {}, waiting for the game…", l.peer);
        let (system, name, rom, state, frame) = match l.rx.recv_timeout(Duration::from_secs(60)) {
            Ok(net::Msg::Hello { system, name, rom, state, frame }) => (system, name, rom, state, frame),
            _ => { eprintln!("the host did not send the game"); std::process::exit(4) }
        };
        let mut l = l;
        if a.link {
            // link cable: the host's Game Boy (its game and save) runs here too; ours goes to the host
            let own = read_rom(&a.rom);
            let my_name = Path::new(&a.rom).file_stem().unwrap_or_default().to_string_lossy().to_string();
            let Some(mut mine) = create_core(&a, &a.system, &a.rom, own.clone()) else { eprintln!("no core for this {} game", a.system); std::process::exit(3) };
            let my_save = a.save.as_ref().and_then(|p| std::fs::read(p).ok()).unwrap_or_default();
            mine.load_save_ram(&my_save);
            l.send(&net::Msg::Hello { system: a.system.clone(), name: my_name, rom: own, state: my_save, frame: 0 });
            let Some(mut theirs) = create_core(&a, &system, Path::new(&name), rom) else { eprintln!("no core for the host's {} game", system); std::process::exit(3) };
            theirs.load_save_ram(&state);
            let mut d = dual::Dual::new(theirs, mine, 1);
            d.set_time(now_secs_2000());
            a.rom = PathBuf::from(format!("{name} + link")); a.resume = false; a.states = None;
            link = Some(l);
            let save_path = a.save.clone();
            let core: Box<dyn Core> = Box::new(d);
            (core, Saver { path: save_path, last: Vec::new(), backed_up: false })
        } else {
            a.system = system; a.rom = PathBuf::from(format!("{name}")); a.save = None; a.states = None; a.resume = false;
            let Some(mut core) = create_core(&a, &a.system, &a.rom, rom) else { eprintln!("no core for the host's {} game", a.system); std::process::exit(3) };
            if !state.is_empty() && !core.load_state(&state) { eprintln!("the host's state did not load"); }
            start_frame = frame;
            link = Some(l);
            (core, Saver::load(None, core_dummy()))
        }
    } else {
        let rom = read_rom(&a.rom);
        RA_ROM.set(rom.clone()).ok();
        let Some(mut core) = create_core(&a, &a.system, &a.rom, rom.clone()) else {
            eprintln!("no core can play this {} game", a.system);
            std::process::exit(3)
        };
        core.set_time(now_secs_2000());
        let saver = Saver::load(a.save.clone(), core.as_mut());
        if a.host && a.link {
            // link cable: wait for a friend, swap games and saves, run both Game Boys here
            let name = Path::new(&a.rom).file_stem().unwrap_or_default().to_string_lossy().to_string();
            eprintln!("link cable: hosting {name}, waiting for a friend…");
            let mut l = net::Link::host(&name, &format!("{}+link", a.system), Duration::from_secs(180)).unwrap_or_else(|e| { eprintln!("{e}"); std::process::exit(4) });
            l.send(&net::Msg::Hello { system: a.system.clone(), name, rom, state: core.save_ram().to_vec(), frame: 0 });
            let (system, their_name, their_rom, their_save) = match l.rx.recv_timeout(Duration::from_secs(60)) {
                Ok(net::Msg::Hello { system, name, rom, state, .. }) => (system, name, rom, state),
                _ => { eprintln!("the friend did not send their game"); std::process::exit(4) }
            };
            let Some(mut theirs) = create_core(&a, &system, Path::new(&their_name), their_rom) else { eprintln!("no core for the friend's {system} game"); std::process::exit(3) };
            theirs.load_save_ram(&their_save);
            eprintln!("linked with {their_name}");
            let mut d = dual::Dual::new(core, theirs, 0);
            d.set_time(now_secs_2000());
            link = Some(l);
            let core: Box<dyn Core> = Box::new(d);
            (core, saver)
        } else {
            if a.host {
                let name = Path::new(&a.rom).file_stem().unwrap_or_default().to_string_lossy().to_string();
                eprintln!("hosting {name}: waiting for a friend to join…");
                let mut l = net::Link::host(&name, &a.system, Duration::from_secs(180)).unwrap_or_else(|e| { eprintln!("{e}"); std::process::exit(4) });
                l.send(&net::Msg::Hello { system: a.system.clone(), name, rom, state: core.save_state(), frame: 0 });
                link = Some(l);
            }
            (core, saver)
        }
    };
    let a = a;
    if a.resume && link.is_none() {
        if let Some(d) = a.states.as_ref().and_then(|p| std::fs::read(state_file(p, "auto")).ok()) {
            if !core.load_state(&d) { eprintln!("the auto state did not match this game; starting fresh"); }
        }
    }

    if a.list_options {
        let rows = libretro::options();
        println!("{} options, {} useful", rows.len(), rows.iter().filter(|r| r.useful).count());
        for r in rows.iter().filter(|r| r.useful).take(12) { println!("  {} = {} ({}/{}): {}", r.key, r.label, r.index + 1, r.count, r.desc); }
        if let Some(r) = rows.first() {
            libretro::cycle_option(&r.key, 1);
            libretro::save_options();
            let now = libretro::options().into_iter().next().unwrap();
            println!("changed {} to {} ({}/{})", now.key, now.label, now.index + 1, now.count);
        }
        return;
    }
    if let Some(n) = a.bench {
        let t = Instant::now();
        let mut audio = Vec::new();
        for _ in 0..n { core.run_frame(); audio.clear(); core.take_audio(&mut audio); }
        let s = t.elapsed().as_secs_f64();
        println!("{n} frames in {s:.2} s = {:.0} fps ({:.0}% of full speed)", n as f64 / s, 100.0 * n as f64 / s / core.fps());
        // the picture, for tests: its size and its average colour
        let (fb, w, h) = (core.framebuffer(), core.width(), core.height());
        let px = (w * h).max(1) as u64;
        let (r, g, b) = fb.chunks_exact(4).fold((0u64, 0u64, 0u64), |(r, g, b), p| (r + p[0] as u64, g + p[1] as u64, b + p[2] as u64));
        println!("picture {w}x{h}, average colour {} {} {}", r / px, g / px, b / px);
        if std::env::var_os("CARTRIDGE_DEBUG").is_some() { println!("{}", core.debug().lines().take(3).collect::<Vec<_>>().join("\n")); }
        return;
    }

    // RetroAchievements: a file with {"user", "token"} (the backend writes it after a login)
    let ra_session = a.ra.as_ref().and_then(|p| std::fs::read_to_string(p).ok()).and_then(|t| serde_json::from_str::<serde_json::Value>(t.trim_start_matches('\u{feff}')).ok())
        .and_then(|v| Some((v["user"].as_str()?.to_string(), v["token"].as_str()?.to_string())))
        .and_then(|(user, token)| { let rom = RA_ROM.get()?; if core.ra_console() == 0 { return None; } Some(RaSession::start(user, token, &a.system, rom, core.as_ref())) }).flatten();
    pad::start();
    if let Err(e) = play(&a, core.as_mut(), &mut saver, link, start_frame, ra_session) {
        eprintln!("{e}");
        saver.flush(core.as_ref());
        std::process::exit(1);
    }
    saver.flush(core.as_ref());
}

/// A core for the game: ours for the systems we have, else the libretro core given with --core.
/// `path` is the game's file (libretro cores for discs and zips read it themselves); a game that
/// arrived over the network (online play) is written next to the states first.
fn create_core(a: &Args, system: &str, path: &Path, rom: Vec<u8>) -> Option<Box<dyn Core>> {
    if let Some(c) = retro_cores::create(system, rom.clone()) { return Some(c); }
    // our cores go first; the libretro core takes a game ours refuses (a .chd disc, a coprocessor
    // cartridge). CARTRIDGE_PSX_LIBRETRO=1 puts pcsx_rearmed first for PlayStation discs again.
    let own_first = system != "psx" || std::env::var_os("CARTRIDGE_PSX_LIBRETRO").is_none();
    if own_first { if let Some(c) = retro_cores::create_disc(system, path, a.bios.as_deref()) { return Some(c); } }
    let Some(core) = a.core.as_ref() else { return retro_cores::create_disc(system, path, a.bios.as_deref()); };
    let save_dir = a.states.as_ref().and_then(|p| p.parent()).map(|d| d.join("libretro")).unwrap_or_else(|| std::env::temp_dir().join("cartridge-play"));
    let bios = a.bios.clone().unwrap_or_else(|| save_dir.clone());
    let path = if path.exists() { path.to_path_buf() } else {
        let _ = std::fs::create_dir_all(&save_dir);
        let p = save_dir.join(path.file_name().unwrap_or_default());
        let _ = std::fs::write(&p, &rom);
        p
    };
    match libretro::Libretro::new(core, system, &path, rom, &bios, &save_dir) {
        Ok(c) => Some(Box::new(c)),
        Err(e) => { eprintln!("{e}"); if own_first { None } else { retro_cores::create_disc(system, &path, a.bios.as_deref()) } }
    }
}

/// The game's bytes, with a patch next to it (translation, hack) applied in memory.
fn read_rom(path: &Path) -> Vec<u8> {
    let mut rom = std::fs::read(path).unwrap_or_else(|e| { eprintln!("can't read {}: {e}", path.display()); std::process::exit(1) });
    if let Some(p) = retro_cores::patch::find(path) {
        match std::fs::read(&p).map_err(|e| e.to_string()).and_then(|d| retro_cores::patch::apply(&rom, &d)) {
            Ok(patched) => { eprintln!("patched with {}", p.display()); rom = patched; }
            Err(e) => eprintln!("patch {} not applied: {e}", p.display()),
        }
    }
    rom
}

/// A stand-in core for `Saver::load` when there is nothing to load (a guest has no save of its own).
fn core_dummy() -> &'static mut dyn Core {
    struct Nothing;
    impl Core for Nothing {
        fn run_frame(&mut self) {} fn framebuffer(&self) -> &[u8] { &[] } fn width(&self) -> usize { 0 } fn height(&self) -> usize { 0 }
        fn set_buttons(&mut self, _: u32) {} fn take_audio(&mut self, _: &mut Vec<f32>) {} fn save_ram(&self) -> &[u8] { &[] } fn load_save_ram(&mut self, _: &[u8]) {} fn fps(&self) -> f64 { 60.0 }
    }
    Box::leak(Box::new(Nothing))
}

static RA_ROM: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();

/// An achievements session for the game being played: the list, what is unlocked, the link to the site.
struct RaSession { api: std::sync::Arc<ra::Api>, game: u64, hash: String, title: String, list: Vec<(ra::Achievement, ra::Trigger)>, mem: ra::Memory, last_ping: Instant, popup: Option<(String, Instant)> }

impl RaSession {
    fn start(user: String, token: String, system: &str, rom: &[u8], core: &dyn Core) -> Option<RaSession> {
        let _ = core;
        let api = ra::Api::with_token(&user, &token);
        let hash = ra::rom_hash(system, rom);
        let game = match api.game_id(&hash) { Ok(g) if g > 0 => g, Ok(_) => { eprintln!("RetroAchievements: this game is not in the database"); return None; } Err(e) => { eprintln!("{e}"); return None; } };
        let (title, list) = match api.achievements(game) { Ok(x) => x, Err(e) => { eprintln!("{e}"); return None; } };
        let unlocked = api.start_session(game).unwrap_or_default();
        let mut out = vec![];
        for mut a in list {
            a.unlocked = unlocked.contains(&a.id);
            if let Some(t) = ra::Trigger::parse(&a.mem) { out.push((a, t)); }
        }
        eprintln!("RetroAchievements: {title}: {} achievements, {} unlocked", out.len(), out.iter().filter(|(a, _)| a.unlocked).count());
        Some(RaSession { api: std::sync::Arc::new(api), game, hash, title, list: out, mem: ra::Memory::new(), last_ping: Instant::now(), popup: None })
    }
    /// After each emulated frame.
    fn frame(&mut self, core: &dyn Core) {
        let peek = |a: u32| core.peek(a);
        for (a, t) in self.list.iter_mut() {
            if a.unlocked { continue; }
            if ra::evaluate(t, &mut self.mem, &peek) {
                a.unlocked = true;
                self.popup = Some((format!("{}  ({} points)", a.title, a.points), Instant::now()));
                let (api, id, hash) = (self.api.clone(), a.id, self.hash.clone());
                std::thread::spawn(move || { if let Err(e) = api.award(id, &hash) { eprintln!("{e}"); } });
            }
        }
        self.mem.end_frame(&peek);
        if self.last_ping.elapsed() > Duration::from_secs(120) {
            self.last_ping = Instant::now();
            let (api, game) = (self.api.clone(), self.game);
            std::thread::spawn(move || api.ping(game));
        }
    }
}

fn play(a: &Args, core: &mut dyn Core, saver: &mut Saver, mut link: Option<net::Link>, start_frame: u64, mut ra_session: Option<RaSession>) -> Result<(), String> {
    use menu::{Item, Overlay, Scaling};
    // online play: inputs for frames ahead, from both sides
    let mut net_local: std::collections::HashMap<u64, u32> = Default::default();
    let mut net_remote: std::collections::HashMap<u64, u32> = Default::default();
    let mut net_f = start_frame;              // the frame both sides run next
    let mut net_sent = start_frame;           // the next frame whose buttons we send
    let mut my_hashes: std::collections::HashMap<u64, u64> = Default::default();
    let mut their_hashes: std::collections::HashMap<u64, u64> = Default::default();
    let mut remote_paused = false;
    let mut wait_since: Option<Instant> = None;
    // NES: the friend is controller 2; link cable: each side drives its own Game Boy (bits 16-31 = the guest's)
    let nes2p = a.system == "nes" || a.link;
    let is_host = link.as_ref().map(|l| l.host).unwrap_or(true);
    for k in start_frame..start_frame + net::DELAY { net_local.insert(k, 0); net_remote.insert(k, 0); }
    net_sent = start_frame + net::DELAY;
    let sdl = sdl::Sdl::load()?;
    let name = Path::new(&a.rom).file_stem().unwrap_or_default().to_string_lossy().to_string();
    let title = std::ffi::CString::new(format!("Cartridge Shelf: {name}")).unwrap();
    let mut video = a.states.as_ref().map(|p| menu::Video::load(p, &a.system)).unwrap_or_else(|| menu::Video::default_for(&a.system));
    let pause = menu::Menu::new();
    let mut cheats = a.states.as_ref().and_then(|p| std::fs::read_to_string(cheats_file(p)).ok()).map(|t| retro_cores::cheat::Cheats::parse_file(&a.system, &t)).unwrap_or_else(|| retro_cores::cheat::Cheats::new(&a.system));
    if link.is_some() && cheats.any_on() { eprintln!("online play: cheats stay off"); for c in cheats.list.iter_mut() { c.on = false; } }
    cheats.sync(core);
    core.set_cheat_codes(&cheats.list.iter().map(|c| (c.on, c.code.clone())).collect::<Vec<_>>());
    if cheats.any_on() && ra_session.is_some() { eprintln!("cheats are on: achievements paused for this session"); ra_session = None; }
    let mut rewind = Rewind::new();
    let mut rewinding = false;
    let mut skipped = 0u32;   // frames drawn nothing in a row (frame skip)
    let mut cheat_page = false;
    let mut buttons_page = false;
    let mut opts_page = false;
    let mut opts_all = false;   // the Core options page: every setting, or the useful ones
    let mut key_rw = false;
    let mut bmap = a.states.as_ref().map(|p| buttons::Buttons::load(p)).unwrap_or_default();
    let is_ds = a.system == "nds";
    // PlayStation, N64, arcade…: L2 / R2 belong to the game; MENU + R2 fast-forwards, MENU + L2 rewinds
    let triggers = libretro::uses_triggers(&a.system);
    let mut stylus = Stylus::new();
    let mut want_shot = false;
    let (mut x_was, mut key_shot) = (false, false);
    let mut low_battery: Option<Instant> = None;
    let mut bat_checked = Instant::now() - Duration::from_secs(60);
    let mut notice: Option<(String, Instant)> = None;
    // the volume / brightness bar: the backend writes "Volume 60%" to this file on each key press
    let osd_path = std::path::Path::new("/tmp/cartridge-osd");
    let mut osd_seen = std::fs::metadata(osd_path).and_then(|m| m.modified()).ok();
    let mut osd: Option<(String, i32, Instant)> = None;
    unsafe {
        if (sdl.Init)(sdl::INIT_VIDEO) != 0 { return Err(format!("no screen: {}", sdl.error())); }
        let sound_ok = (sdl.Init)(sdl::INIT_AUDIO) == 0;
        sdl.hint("SDL_RENDER_SCALE_QUALITY", "0");
        // a GL window when the core renders with the GPU (or --gl); SDL's renderer otherwise
        let hw = libretro::hw();
        let use_gl = hw.is_some() || a.gl;
        let mut flags = if a.window { sdl::WINDOW_SHOWN } else { sdl::WINDOW_FULLSCREEN_DESKTOP | sdl::WINDOW_SHOWN };
        if use_gl {
            flags |= sdl::WINDOW_OPENGL;
            // 1 = OpenGL (compatibility), 2 = ES 2, 3 = OpenGL core of the given version, 4 = ES 3, 5 = ES of the given version
            let (profile, major, minor) = match hw.map(|x| (x.context_type, x.major, x.minor)) {
                Some((2, ..)) => (sdl::GL_CONTEXT_PROFILE_ES, 2, 0),
                Some((4, ..)) => (sdl::GL_CONTEXT_PROFILE_ES, 3, 0),
                Some((5, ma, mi)) => (sdl::GL_CONTEXT_PROFILE_ES, ma as i32, mi as i32),
                Some((3, ma, mi)) => (sdl::GL_CONTEXT_PROFILE_CORE, ma as i32, mi as i32),
                Some((1, ..)) => (sdl::GL_CONTEXT_PROFILE_COMPATIBILITY, 2, 1),
                _ => if cfg!(windows) { (sdl::GL_CONTEXT_PROFILE_COMPATIBILITY, 2, 1) } else { (sdl::GL_CONTEXT_PROFILE_ES, 2, 0) },
            };
            (sdl.GL_SetAttribute)(sdl::GL_CONTEXT_PROFILE_MASK, profile);
            (sdl.GL_SetAttribute)(sdl::GL_CONTEXT_MAJOR_VERSION, major);
            (sdl.GL_SetAttribute)(sdl::GL_CONTEXT_MINOR_VERSION, minor);
            (sdl.GL_SetAttribute)(sdl::GL_DOUBLEBUFFER, 1);
            (sdl.GL_SetAttribute)(sdl::GL_DEPTH_SIZE, 0);
        }
        let win = (sdl.CreateWindow)(title.as_ptr(), sdl::POS_UNDEFINED, sdl::POS_UNDEFINED, 640, 480, flags);
        if win.is_null() { return Err(format!("no window: {}", sdl.error())); }
        (sdl.ShowCursor)(0);
        let mut canvas: Box<dyn Canvas> = if use_gl {
            let ctx = (sdl.GL_CreateContext)(win);
            if ctx.is_null() { return Err(format!("no OpenGL: {}", sdl.error())); }
            (sdl.GL_MakeCurrent)(win, ctx);
            (sdl.GL_SetSwapInterval)(0);
            let mut c = canvas::GlCanvas::new(sdl.clone(), win, ctx)?;
            if let Some(x) = hw {
                let (fw, fh) = (x.max_w.clamp(core.width() as u32, 2048) as i32, x.max_h.clamp(core.height() as u32, 2048) as i32);
                let fbo = c.make_fbo(fw, fh, x.depth, x.stencil)?;
                libretro::hw_start(fbo, sdl.GL_GetProcAddress);
            }
            Box::new(c)
        } else {
            let mut ren = (sdl.CreateRenderer)(win, -1, sdl::RENDERER_ACCELERATED);
            if ren.is_null() { ren = (sdl.CreateRenderer)(win, -1, sdl::RENDERER_SOFTWARE); }
            if ren.is_null() { return Err(format!("no renderer: {}", sdl.error())); }
            Box::new(canvas::SdlCanvas { sdl: sdl.clone(), ren, win })
        };
        let hw_flip = hw.map(|x| x.bottom_left).unwrap_or(false);
        let (mut w, mut h) = (core.width(), core.height());
        let mut tex = canvas.texture(w as i32, h as i32);
        let (mut out_w, mut out_h) = canvas.output_size();
        // the overlay (scanlines / grid) at 3x the game's resolution, and the pause menu at the screen's
        let mut overlay_tex: canvas::Tex = 0;
        let mut overlay_kind = Overlay::None;
        let menu_tex = canvas.texture(out_w, out_h);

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
        // the press that opens or closes the pause menu must not reach the game: whatever is held at that
        // moment is ignored until it is released
        let mut swallow = 0u32;
        let mut paused_prev = false;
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
                        if scan == 42 { key_rw = down; }
                        if scan == 62 && down { flash = state_save(a, core, "q"); }     // F5
                        if scan == 64 && down { flash = state_load(a, core, "q"); }     // F7
                        if scan == 69 && down && !repeat { key_shot = true; }             // F12: screenshot
                        let bit = key_bit(scan);
                        if down { keys |= bit } else { keys &= !bit }
                        if down && !repeat { key_event = Some((scan, true)); }
                    }
                    sdl::EV_MOUSEMOTION => {
                        let (mx, my) = (i32::from_ne_bytes(b[20..24].try_into().unwrap()), i32::from_ne_bytes(b[24..28].try_into().unwrap()));
                        let held = stylus.mouse.map(|m| m.2).unwrap_or(false);
                        stylus.mouse = Some((mx, my, held));
                    }
                    sdl::EV_MOUSEBUTTONDOWN | sdl::EV_MOUSEBUTTONUP => {
                        let (mx, my) = (i32::from_ne_bytes(b[20..24].try_into().unwrap()), i32::from_ne_bytes(b[24..28].try_into().unwrap()));
                        stylus.mouse = Some((mx, my, kind == sdl::EV_MOUSEBUTTONDOWN));
                    }
                    _ => {}
                }
            }
            let (pb, pad_ff, menu, _) = pad_buttons();
            let pad_ff = pad_ff && (!triggers || menu);
            if triggers && menu && (pad_ff || pad_l2()) { menu_combo = true; }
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
            // MENU held + X (or F12): a screenshot of the frame
            let x_now = pad_x();
            if (menu && x_now && !x_was) || key_shot { menu_combo = true; want_shot = true; key_shot = false; }
            x_was = x_now;
            menu_was = menu;
            // the battery: at 3% save everything and quit to the shelf, which turns the console off
            if bat_checked.elapsed() > Duration::from_secs(30) {
                bat_checked = Instant::now();
                match battery() {
                    Some((p, false)) if p <= 3 => { if low_battery.is_none() { low_battery = Some(Instant::now()); notice = Some(("Battery empty: saving and closing the game".into(), Instant::now())); } }
                    _ => low_battery = None,
                }
            }
            if low_battery.is_some_and(|t| t.elapsed() > Duration::from_secs(3)) { quit = true; }
            let b = bmap.apply(pb | keys, frame);
            if paused_prev != paused { swallow = b; }
            paused_prev = paused;
            swallow &= b;
            let b = b & !swallow;
            if b & (btn::SELECT | btn::START) == btn::SELECT | btn::START {
                if combo.get_or_insert(Instant::now()).elapsed() > Duration::from_secs(1) { quit = true; }
            } else {
                combo = None;
            }

            if paused {
                if let Some(l) = link.as_mut() { if pad_prev & 0x8000_0000 == 0 { l.send(&net::Msg::Pause(true)); pad_prev |= 0x8000_0000; } }
                // ---- the pause menu: new presses only
                let pressed = b & !pad_prev;
                let confirm = pressed & btn::A != 0 || key_event.is_some_and(|(s, _)| s == 40);
                if buttons_page {
                    // ---- the buttons page: one line per button; < > picks what it plays, Y toggles turbo
                    let n = buttons::ROLES.len() + 2;
                    if pressed & btn::UP != 0 { pause_sel = (pause_sel + n - 1) % n; menu_dirty = true; }
                    if pressed & btn::DOWN != 0 { pause_sel = (pause_sel + 1) % n; menu_dirty = true; }
                    if pause_sel < buttons::ROLES.len() {
                        if pressed & btn::LEFT != 0 { bmap.cycle(pause_sel, -1); menu_dirty = true; }
                        if pressed & btn::RIGHT != 0 || (confirm) { bmap.cycle(pause_sel, 1); menu_dirty = true; }
                        if pressed & btn::Y != 0 { bmap.turbo ^= bmap.to[pause_sel]; menu_dirty = true; }
                    }
                    if confirm && pause_sel == n - 2 { bmap = buttons::Buttons::default(); menu_dirty = true; }
                    if pressed & btn::B != 0 || (confirm && pause_sel == n - 1) {
                        buttons_page = false; pause_sel = 4; menu_dirty = true;
                        if let Some(p) = &a.states { bmap.save(p); }
                    }
                } else if opts_page {
                    // ---- the core options page: the useful settings, or all of them; < > cycles a value
                    // (the core reads it at its next frame); the last rows switch the list and go back
                    let all_rows = libretro::options();
                    let rows: Vec<&libretro::OptRow> = all_rows.iter().filter(|r| opts_all || r.useful).collect();
                    let n = rows.len() + 2;
                    if pressed & btn::UP != 0 { pause_sel = (pause_sel + n - 1) % n; menu_dirty = true; }
                    if pressed & btn::DOWN != 0 { pause_sel = (pause_sel + 1) % n; menu_dirty = true; }
                    if pause_sel < rows.len() {
                        let d = if pressed & btn::LEFT != 0 { -1 } else if pressed & btn::RIGHT != 0 || confirm { 1 } else { 0 };
                        if d != 0 { libretro::cycle_option(&rows[pause_sel].key, d); libretro::save_options(); menu_dirty = true; }
                    } else if confirm && pause_sel == n - 2 { opts_all = !opts_all; pause_sel = 0; menu_dirty = true; }
                    if pressed & btn::B != 0 || (confirm && pause_sel == n - 1) { opts_page = false; pause_sel = menu::CORE_OPTIONS_AT; menu_dirty = true; }
                } else if cheat_page {
                    // ---- the cheats page: the list, then Back
                    let n = cheats.list.len().max(1) + 1;
                    if pressed & btn::UP != 0 { pause_sel = (pause_sel + n - 1) % n; menu_dirty = true; }
                    if pressed & btn::DOWN != 0 { pause_sel = (pause_sel + 1) % n; menu_dirty = true; }
                    if pressed & btn::B != 0 || (confirm && pause_sel == n - 1) { cheat_page = false; pause_sel = 3; menu_dirty = true; }
                    else if confirm && pause_sel < cheats.list.len() && link.is_none() {
                        cheats.list[pause_sel].on = !cheats.list[pause_sel].on;
                        cheats.sync(core);
                        core.set_cheat_codes(&cheats.list.iter().map(|c| (c.on, c.code.clone())).collect::<Vec<_>>());
                        if let Some(p) = &a.states { let _ = std::fs::write(cheats_file(p), cheats.to_file()); }
                        if cheats.any_on() && ra_session.is_some() { eprintln!("cheats are on: achievements paused"); ra_session = None; }
                        menu_dirty = true;
                    }
                } else {
                let n = menu::ITEMS.len();
                if pressed & btn::UP != 0 { pause_sel = (pause_sel + n - 1) % n; menu_dirty = true; }
                if pressed & btn::DOWN != 0 { pause_sel = (pause_sel + 1) % n; menu_dirty = true; }
                let m = menu::Menu { sel: pause_sel, font: pause.font.clone(), pix: pause.pix.clone() };
                if pressed & btn::LEFT != 0 { m.cycle(&mut video, -1); menu_dirty = true; }
                if pressed & btn::RIGHT != 0 { m.cycle(&mut video, 1); menu_dirty = true; }
                if pressed & btn::B != 0 { paused = false; }
                if confirm {
                    match menu::ITEMS[pause_sel] {
                        Item::Resume => paused = false,
                        Item::SaveState => { flash = state_save(a, core, "q"); paused = false; }
                        Item::LoadState => { flash = state_load(a, core, "q"); paused = false; }
                        Item::Cheats => { cheat_page = true; pause_sel = 0; menu_dirty = true; }
                        Item::Buttons => { buttons_page = true; pause_sel = 0; menu_dirty = true; }
                        Item::CoreOptions => { let o = libretro::options(); if !o.is_empty() { opts_page = true; opts_all = !o.iter().any(|r| r.useful); pause_sel = 0; menu_dirty = true; } }
                        Item::Screenshot => { want_shot = true; paused = false; }
                        Item::Quit => quit = true,
                        _ => { m.cycle(&mut video, 1); menu_dirty = true; }
                    }
                }
                }
                pad_prev = b;
                if let Some(p) = &a.states { video.save(p); }
                if dev != 0 { (sdl.ClearQueuedAudio)(dev); started = false; }
            } else if let Some(l) = link.as_mut() {
                pad_prev = b;
                // ---- online: take what the friend sent, send ours a few frames ahead, run when both are known
                let mut dropped = false;
                while let Ok(m) = l.rx.try_recv() {
                    match m {
                        net::Msg::Input { frame, buttons } => { net_remote.insert(frame, buttons); }
                        net::Msg::Hash { frame, hash } => { their_hashes.insert(frame, hash); }
                        net::Msg::State { frame, state } => { if core.load_state(&state) { net_f = frame; net_sent = frame + net::DELAY; net_local.clear(); net_remote.clear(); for k in frame..frame + net::DELAY { net_local.insert(k, 0); net_remote.insert(k, 0); } flash = (18, [60, 130, 255]); } }
                        net::Msg::Pause(on) => remote_paused = on,
                        net::Msg::Bye => dropped = true,
                        net::Msg::Hello { .. } => {}
                    }
                }
                if dropped { eprintln!("the friend left"); quit = true; }
                let mine = if menu { b & !(btn::L | btn::R) } else { b };
                while net_sent <= net_f + net::DELAY { net_local.insert(net_sent, mine); l.send(&net::Msg::Input { frame: net_sent, buttons: mine }); net_sent += 1; }
                if let Some(&theirs) = net_remote.get(&net_f) {
                    let ours = *net_local.get(&net_f).unwrap_or(&0);
                    let (p1, p2) = if is_host { (ours, theirs) } else { (theirs, ours) };
                    // NES: the friend is controller 2. Other consoles: both control the game together.
                    core.set_buttons(if nes2p { (p1 & 0xFFFF) | ((p2 & 0xFFFF) << 16) } else { p1 | p2 });
                    core.set_render(true);
                    core.run_frame();
                    if let Some(r) = ra_session.as_mut() { r.frame(core); }
                    audio.clear();
                    core.take_audio(&mut audio);
                    if dev != 0 { (sdl.QueueAudio)(dev, audio.as_ptr() as *const _, (audio.len() * 4) as u32); }
                    net_local.remove(&net_f); net_remote.remove(&net_f);
                    if net_f % 120 == 0 {
                        let h = net::hash(&core.save_state());
                        my_hashes.insert(net_f, h);
                        l.send(&net::Msg::Hash { frame: net_f, hash: h });
                    }
                    // compare checksums once both sides have them; the host puts things right
                    let both: Vec<u64> = my_hashes.keys().filter(|k| their_hashes.contains_key(k)).copied().collect();
                    for k in both {
                        let same = my_hashes.remove(&k) == their_hashes.remove(&k);
                        if !same && is_host { let st = core.save_state(); l.send(&net::Msg::State { frame: net_f + 1, state: st }); }
                    }
                    my_hashes.retain(|k, _| *k + 1200 > net_f); their_hashes.retain(|k, _| *k + 1200 > net_f);
                    net_f += 1;
                    frame += 1;
                    wait_since = None;
                } else {
                    if wait_since.is_none() { wait_since = Some(Instant::now()); }
                    if dev != 0 { (sdl.ClearQueuedAudio)(dev); started = false; }
                    std::thread::sleep(Duration::from_millis(2));
                }
            } else {
                pad_prev = b;
                core.set_buttons(if menu { b & !(btn::L | btn::R | btn::X | btn::L2 | btn::R2) } else { b });
                if libretro::wants_quit() { quit = true; }
                if is_ds {
                    // the bottom screen's place on the window, for the mouse (the stick needs no geometry)
                    let (sw, sh) = (core.width() as i32, core.height() as i32);
                    let bottom = match video.scaling {
                        Scaling::Stretch => (0, out_h / 2, out_w, out_h / 2),
                        Scaling::Fit => { let k = (out_w as f32 / sw as f32).min(out_h as f32 / sh as f32); let (dw, dh) = ((sw as f32 * k) as i32, (sh as f32 * k) as i32); ((out_w - dw) / 2, (out_h - dh) / 2 + dh / 2, dw, dh / 2) }
                        Scaling::Pixel => { let k = ((out_w / sw).min(out_h / sh)).max(1); let (dw, dh) = (sw * k, sh * k); ((out_w - dw) / 2, (out_h - dh) / 2 + dh / 2, dw, dh / 2) }
                    };
                    stylus.frame(core, bottom);
                }
                let ff = pad_ff || key_ff;
                rewinding = ((pad_l2() && (!triggers || menu)) || key_rw) && !ff;
                libretro::set_fast(ff);
                { let [lx, ly, rx, ry] = pad_sticks(); libretro::set_analog(lx, ly, rx, ry); }
                if rewinding {
                    // ---- rewind: step back through the buffer, no sound, the picture as it was
                    // two states back (4 frames), one frame forward to draw it: 3x backwards
                    if !rewind.pop(core) { rewinding = false; } else { rewind.pop(core); core.set_render(true); core.run_frame(); cheats.frame(core); }
                    audio.clear(); core.take_audio(&mut audio);
                    if dev != 0 { (sdl.ClearQueuedAudio)(dev); started = false; }
                    flash = (2, [120, 90, 255]);
                } else {
                // frame skip: when the sound queue has run below one frame we are late; skip drawing
                // (never emulating) for up to two frames in a row to catch up
                let behind = video.skip && dev != 0 && started && (sdl.GetQueuedAudioSize)(dev) < frame_bytes;
                let skip_now = behind && skipped < 2;
                skipped = if skip_now { skipped + 1 } else { 0 };
                for i in 0..if ff { 4 } else { 1 } {
                    core.set_render((!ff || i == 3) && !skip_now);
                    core.run_frame();
                    cheats.frame(core);
                    if let Some(r) = ra_session.as_mut() { r.frame(core); }
                    audio.clear();
                    core.take_audio(&mut audio);
                    if dev != 0 && !ff {
                        (sdl.QueueAudio)(dev, audio.as_ptr() as *const _, (audio.len() * 4) as u32);
                    }
                }
                rewind.push(core);
                }
                frame += 1;
                if ff && dev != 0 { (sdl.ClearQueuedAudio)(dev); }
            }

            if (core.width(), core.height()) != (w, h) {
                (w, h) = (core.width(), core.height());
                canvas.destroy(tex);
                tex = canvas.texture(w as i32, h as i32);
                if overlay_tex != 0 { canvas.destroy(overlay_tex); overlay_tex = 0; overlay_kind = Overlay::None; }
                // a GPU core whose picture outgrew its framebuffer gets a bigger one
                if let (Some(x), Some(g)) = (hw, canvas.gl()) {
                    if g.fbo.as_ref().map(|f| (f.w as usize) < w || (f.h as usize) < h).unwrap_or(false) {
                        let (fw, fh) = (w.max(x.max_w as usize).min(2048) as i32, h.max(x.max_h as usize).min(2048) as i32);
                        if let Ok(id) = g.make_fbo(fw, fh, x.depth, x.stencil) { libretro::hw_set_fbo(id); }
                    }
                }
            }
            // ---- where the picture goes: pixel-perfect (whole multiples), fit (same shape), or stretched
            (out_w, out_h) = canvas.output_size();
            let dst = match video.scaling {
                Scaling::Stretch => sdl::Rect { x: 0, y: 0, w: out_w, h: out_h },
                Scaling::Fit => { let k = (out_w as f32 / w as f32).min(out_h as f32 / h as f32); let (dw, dh) = ((w as f32 * k) as i32, (h as f32 * k) as i32); sdl::Rect { x: (out_w - dw) / 2, y: (out_h - dh) / 2, w: dw, h: dh } }
                Scaling::Pixel => { let k = ((out_w / w as i32).min(out_h / h as i32)).max(1); let (dw, dh) = (w as i32 * k, h as i32 * k); sdl::Rect { x: (out_w - dw) / 2, y: (out_h - dh) / 2, w: dw, h: dh } }
            };
            canvas.clear();
            if hw.is_some() {
                // the core drew into our framebuffer: its texture is the picture (the top-left w x h of it)
                if let Some(g) = canvas.gl() { g.copy_fbo(w as i32, h as i32, dst, video.smooth, hw_flip); }
            } else {
                canvas.update(tex, core.framebuffer(), (w * 4) as i32);
                canvas.copy(tex, Some(dst), video.smooth, false, false);
            }
            if want_shot {
                want_shot = false;
                let hw_pixels = if hw.is_some() { canvas.gl().map(|g| { let mut p = g.read_fbo(w as i32, h as i32); if hw_flip { let row = w * 4; let mut o = vec![0u8; p.len()]; for y in 0..h { o[y * row..(y + 1) * row].copy_from_slice(&p[(h - 1 - y) * row..(h - y) * row]); } p = o; } p }).unwrap_or_default() } else { vec![] };
                let pixels: &[u8] = if hw.is_some() { &hw_pixels } else { core.framebuffer() };
                match a.states.as_ref().and_then(|p| shot::dir(p)).map(|d| shot::save(&d, pixels, w, h)) {
                    Some(Ok(p)) => { eprintln!("screenshot {}", p.display()); flash = (12, [255, 255, 255]); notice = Some(("Screenshot saved".into(), Instant::now())); }
                    Some(Err(e)) => { eprintln!("screenshot: {e}"); flash = (12, [255, 60, 60]); }
                    None => { flash = (12, [255, 60, 60]); }
                }
            }
            if is_ds && stylus.visible() && !paused {
                // the stylus cursor on the bottom screen: a small cross
                let (cx, cy) = (dst.x + (stylus.x * dst.w as f32 / 256.0) as i32, dst.y + dst.h / 2 + (stylus.y * (dst.h / 2) as f32 / 192.0) as i32);
                let s = (dst.w / 64).max(3);
                for rc in [sdl::Rect { x: cx - s - 1, y: cy - 1, w: 2 * s + 3, h: 3 }, sdl::Rect { x: cx - 1, y: cy - s - 1, w: 3, h: 2 * s + 3 }] { canvas.fill(rc, [0, 0, 0, 255]); }
                let col = if stylus.down { [255, 90, 90, 255] } else { [255, 230, 80, 255] };
                for rc in [sdl::Rect { x: cx - s, y: cy, w: 2 * s + 1, h: 1 }, sdl::Rect { x: cx, y: cy - s, w: 1, h: 2 * s + 1 }] { canvas.fill(rc, col); }
            }
            if video.overlay != Overlay::None {
                if overlay_kind != video.overlay || overlay_tex == 0 {
                    if overlay_tex != 0 { canvas.destroy(overlay_tex); }
                    let img = menu::overlay_image(video.overlay, w, h, 3);
                    overlay_tex = canvas.texture((w * 3) as i32, (h * 3) as i32);
                    canvas.update(overlay_tex, &img, (w * 3 * 4) as i32);
                    overlay_kind = video.overlay;
                }
                canvas.copy(overlay_tex, Some(dst), true, true, false);
            }
            if flash.0 > 0 {
                // a coloured frame around the picture for a moment: green = state saved, blue = loaded, red = failed
                flash.0 -= 1;
                let [r, g, bl] = flash.1;
                let t = (dst.h / 48).max(2);
                for rc in [sdl::Rect { x: dst.x, y: dst.y, w: dst.w, h: t }, sdl::Rect { x: dst.x, y: dst.y + dst.h - t, w: dst.w, h: t }, sdl::Rect { x: dst.x, y: dst.y, w: t, h: dst.h }, sdl::Rect { x: dst.x + dst.w - t, y: dst.y, w: t, h: dst.h }] {
                    canvas.fill(rc, [r, g, bl, 255]);
                }
            }
            if !paused { if let Some(l) = link.as_mut() { if pad_prev & 0x8000_0000 != 0 { l.send(&net::Msg::Pause(false)); pad_prev &= !0x8000_0000; } } }
            if let Some((text, since)) = ra_session.as_ref().and_then(|r| r.popup.clone()) {
                if since.elapsed() < Duration::from_secs(4) {
                    let img = menu::banner(out_w as usize, 36, &pause, &format!("Achievement unlocked: {text}"));
                    let bt = canvas.texture(out_w, 36);
                    canvas.update(bt, &img, out_w * 4);
                    canvas.copy(bt, Some(sdl::Rect { x: 0, y: out_h - 36, w: out_w, h: 36 }), false, true, false);
                    canvas.destroy(bt);
                } else if let Some(r) = ra_session.as_mut() { r.popup = None; }
            }
            if let Ok(t) = std::fs::metadata(osd_path).and_then(|m| m.modified()) {
                if Some(t) != osd_seen { osd_seen = Some(t); if let Ok(s) = std::fs::read_to_string(osd_path) { let s = s.trim().to_string(); let pct = s.rsplit(' ').next().and_then(|p| p.trim_end_matches('%').parse().ok()).unwrap_or(0); osd = Some((s, pct, Instant::now())); } }
            }
            if let Some((text, pct, since)) = osd.clone() {
                if since.elapsed() < Duration::from_millis(1600) {
                    let img = menu::banner(out_w as usize, 36, &pause, &text);
                    let bt = canvas.texture(out_w, 36);
                    canvas.update(bt, &img, out_w * 4);
                    canvas.copy(bt, Some(sdl::Rect { x: 0, y: 0, w: out_w, h: 36 }), false, true, false);
                    canvas.destroy(bt);
                    let (bx, bw) = (out_w / 4, out_w / 2);
                    canvas.fill(sdl::Rect { x: bx, y: 40, w: bw, h: 8 }, [30, 30, 40, 230]);
                    canvas.fill(sdl::Rect { x: bx, y: 40, w: bw * pct.clamp(0, 100) / 100, h: 8 }, [255, 230, 80, 255]);
                } else { osd = None; }
            }
            if let Some((text, since)) = notice.clone() {
                if since.elapsed() < Duration::from_secs(3) {
                    let img = menu::banner(out_w as usize, 36, &pause, &text);
                    let bt = canvas.texture(out_w, 36);
                    canvas.update(bt, &img, out_w * 4);
                    canvas.copy(bt, Some(sdl::Rect { x: 0, y: 0, w: out_w, h: 36 }), false, true, false);
                    canvas.destroy(bt);
                } else { notice = None; }
            }
            if link.is_some() && !paused && wait_since.map(|t| t.elapsed() > Duration::from_millis(400)).unwrap_or(false) {
                let text = if remote_paused { "Your friend opened their menu…" } else { "Waiting for your friend…" };
                let img = menu::banner(out_w as usize, 36, &pause, text);
                let bt = canvas.texture(out_w, 36);
                canvas.update(bt, &img, out_w * 4);
                canvas.copy(bt, Some(sdl::Rect { x: 0, y: 0, w: out_w, h: 36 }), false, true, false);
                canvas.destroy(bt);
            }
            if paused {
                if menu_dirty {
                    let m = menu::Menu { sel: pause_sel, font: pause.font.clone(), pix: pause.pix.clone() };
                    let img = if cheat_page { m.render_cheats(out_w as usize, out_h as usize, &cheats, "CHEATS") }
                        else if buttons_page { m.render_buttons(out_w as usize, out_h as usize, &bmap) }
                        else if opts_page { let o = libretro::options(); let rows: Vec<libretro::OptRow> = o.iter().filter(|r| opts_all || r.useful).map(|r| libretro::OptRow { key: r.key.clone(), desc: r.desc.clone(), label: r.label.clone(), index: r.index, count: r.count, useful: r.useful }).collect(); m.render_options(out_w as usize, out_h as usize, &rows, opts_all, o.len()) }
                        else { m.render(out_w as usize, out_h as usize, &video, has_state(a), (cheats.list.len(), cheats.list.iter().filter(|c| c.on).count()), !bmap.is_default(), libretro::options().len(), &name.to_uppercase()) };
                    canvas.update(menu_tex, &img, out_w * 4);
                    menu_dirty = false;
                }
                canvas.copy(menu_tex, None, false, true, false);
            }
            canvas.present();

            // pacing: by the sound card when there is one, otherwise by the clock
            let ff = (pad_ff || key_ff) && link.is_none();
            if rewinding { deadline += frame_time; let now = Instant::now(); if deadline > now { std::thread::sleep(deadline - now) } else { deadline = now } }
            else if paused {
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
        if let Some(l) = link.as_mut() { l.send(&net::Msg::Bye); }
        if let Some(p) = &a.states { if !a.link { write_state(p, "auto", &core.save_state()); } }
        if a.frames.is_some() {
            // tests: the window's picture
            let (pw, ph, px) = canvas.read_back();
            let n = (pw * ph).max(1) as u64;
            let (r, g, b) = px.chunks_exact(4).fold((0u64, 0u64, 0u64), |(r, g, b), p| (r + p[0] as u64, g + p[1] as u64, b + p[2] as u64));
            println!("window {pw}x{ph}, average colour {} {} {}", r / n, g / n, b / n);
        }
        if hw.is_some() { libretro::hw_stop(); }
        drop(canvas);
        (sdl.Quit)();
        println!("played {frame} frames");
    }
    Ok(())
}
