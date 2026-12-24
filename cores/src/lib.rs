//! Cartridge Shelf's own emulator cores: Game Boy / Color, NES, Game Boy Advance, Nintendo DS,
//! Master System and Game Gear, PC Engine.
//! Every core implements [`Core`]; the WebAssembly exports at the bottom let the launcher
//! drive whichever core matches the loaded game.

#![cfg_attr(not(feature = "std"), no_std)]

extern crate alloc;

/// What the cores use from `alloc`, so they build with or without the standard library
/// (`--no-default-features` for the ESP32-P4 handheld, which has no operating system).
pub(crate) mod prelude {
    pub use alloc::{boxed::Box, collections::VecDeque, format, string::String, vec, vec::Vec};
}
use prelude::*;

/// A developer switch from an environment variable; always off without the standard library.
#[allow(unused_variables)]
pub(crate) fn env_flag(name: &str) -> bool {
    #[cfg(feature = "std")]
    return std::env::var_os(name).is_some();
    #[cfg(not(feature = "std"))]
    return false;
}

pub mod a26;
pub mod a78;
pub mod arm;
pub mod fmath;
pub mod gb;
pub mod gb_apu;
pub mod gba;
pub mod lynx;
#[cfg(feature = "std")]
pub mod md;   // the FM chip builds its tables with the standard maths
pub mod nes;
pub mod ngp;
pub mod nes_apu;
pub mod pce;
#[cfg(feature = "std")]
pub mod psx;   // reads disc images from files
pub mod sms;
pub mod snes;
pub mod vb;
pub mod ws;
pub mod state;
pub mod cheat;
pub mod patch;
#[cfg(feature = "std")]
pub mod samples;
#[cfg(feature = "std")]
pub mod nds;   // DS stays PC/web only

/// Buttons, as a bit mask shared by every core.
pub mod btn {
    pub const A: u32 = 1 << 0;
    pub const B: u32 = 1 << 1;
    pub const SELECT: u32 = 1 << 2;
    pub const START: u32 = 1 << 3;
    pub const RIGHT: u32 = 1 << 4;
    pub const LEFT: u32 = 1 << 5;
    pub const UP: u32 = 1 << 6;
    pub const DOWN: u32 = 1 << 7;
    pub const R: u32 = 1 << 8;
    pub const L: u32 = 1 << 9;
    pub const X: u32 = 1 << 10;
    pub const Y: u32 = 1 << 11;
    /// Triggers, for cores whose games use them (libretro: PlayStation, N64…); our cores ignore them.
    pub const L2: u32 = 1 << 12;
    pub const R2: u32 = 1 << 13;
}

pub const SAMPLE_RATE: u32 = 48_000;

pub trait Core {
    /// Run until the next complete video frame.
    fn run_frame(&mut self);
    /// RGBA8888 pixels, `width() * height() * 4` bytes.
    fn framebuffer(&self) -> &[u8];
    fn width(&self) -> usize;
    fn height(&self) -> usize;
    fn set_buttons(&mut self, buttons: u32);
    /// Interleaved stereo f32 samples at [`SAMPLE_RATE`] produced since the last call.
    fn take_audio(&mut self, out: &mut Vec<f32>);
    /// Battery-backed save memory (empty when the game has none).
    fn save_ram(&self) -> &[u8];
    fn load_save_ram(&mut self, data: &[u8]);
    /// Frames per second of the real hardware.
    fn fps(&self) -> f64;
    /// Developer diagnostics (test harness only).
    fn debug(&self) -> String { String::new() }
    /// Touch screen (DS): position on the bottom screen in pixels.
    fn set_touch(&mut self, _x: i32, _y: i32, _down: bool) {}
    /// DS lid (hinge) closed.
    fn set_lid(&mut self, _closed: bool) {}
    /// Microphone: 'blowing' into it.
    fn set_mic(&mut self, _on: bool) {}
    /// Real-time clock: seconds since 2000-01-01 (local time).
    fn set_time(&mut self, _secs: f64) {}
    /// Memory holding the cartridge ROM (left out of save states; it never changes).
    fn rom_region(&self) -> (usize, usize) { (0, 0) }
    /// Skip drawing (test harness fast-forward). Emulation itself is unaffected.
    fn set_render(&mut self, _on: bool) {}
    /// The whole state of the core as bytes (see state.rs); empty when the core has no save states.
    fn save_state(&self) -> Vec<u8> { Vec::new() }
    /// Puts back a state from `save_state` of the same game. On a mismatch nothing changes.
    fn load_state(&mut self, _data: &[u8]) -> bool { false }
    /// One byte of memory in the RetroAchievements layout for this console (see each core), with no
    /// side effects; None where there is nothing (or the core has no layout).
    fn peek(&self, _addr: u32) -> Option<u8> { None }
    /// The RetroAchievements console id (0 = not supported).
    fn ra_console(&self) -> u32 { 0 }
    /// Writes one byte of RAM in the same layout as `peek` (cheats). Ignored where there is nothing.
    fn poke(&mut self, _addr: u32, _val: u8) {}
    /// Runs a small slice of a frame (about a scanline); true once the frame is complete. Cores
    /// without slices run a whole frame. Used to run two linked consoles side by side.
    fn run_slice(&mut self) -> bool { self.run_frame(); true }
    /// Link cable: the byte a transfer this console started (as the clock master) is sending, while
    /// the transfer is still open.
    fn link_master(&self) -> Option<u8> { None }
    /// Link cable: the byte this console holds ready for an external clock (as the slave), if any.
    fn link_slave(&self) -> Option<u8> { None }
    /// Link cable: the open transfer completes with `received` from the other side.
    fn link_complete(&mut self, _received: u8) {}
    /// The cartridge ROM bytes, for Game Genie style patches (empty when the core has none).
    fn rom_mut(&mut self) -> &mut [u8] { &mut [] }
    /// Cheat codes in the console's own formats, for cores that decode them themselves (libretro);
    /// our cores decode in cheat.rs instead and ignore this.
    fn set_cheat_codes(&mut self, _codes: &[(bool, String)]) {}
}

/// Pick a core from the system name ("gb", "gbc", "nes", "gba") or, if empty, from the ROM.
pub fn create(system: &str, rom: Vec<u8>) -> Option<Box<dyn Core>> {
    match system {
        "gb" | "gbc" => Some(Box::new(gb::Gb::new(rom))),
        "gba" => Some(Box::new(gba::Gba::new(rom))),
        #[cfg(feature = "std")]
        "nds" => nds::Nds::new(rom).map(|n| Box::new(n) as Box<dyn Core>),
        "nes" => nes::Nes::new(&rom).map(|n| Box::new(n) as Box<dyn Core>),
        "sms" => Some(Box::new(sms::Sms::new(rom, false))),
        "gg" => Some(Box::new(sms::Sms::new(rom, true))),
        "pce" => Some(Box::new(pce::Pce::new(rom))),
        "ngp" | "ngpc" => Some(Box::new(ngp::Ngp::new(rom))),
        "ws" | "wsc" => Some(Box::new(ws::Ws::new(rom))),
        "vb" => Some(Box::new(vb::Vb::new(rom))),
        "a26" => Some(Box::new(a26::A26::new(rom))),
        "a78" => Some(Box::new(a78::A78::new(rom))),
        "lynx" => Some(Box::new(lynx::Lynx::new(rom))),
        #[cfg(feature = "std")]
        "md" => Some(Box::new(md::Md::new(rom))),
        "snes" | "sfc" => snes::Snes::new(rom).map(|s| Box::new(s) as Box<dyn Core>),
        #[cfg(feature = "std")]
        "psx" => psx::Psx::new_exe(rom).map(|p| Box::new(p) as Box<dyn Core>),
        _ => None,
    }
}

// ---------------------------------------------------------------------------------------------
// WebAssembly interface (no bindings generator: plain exported functions + linear memory)
// ---------------------------------------------------------------------------------------------
#[cfg(all(target_arch = "wasm32", feature = "std"))]
mod wasm {
    use super::*;
    use std::cell::RefCell;

    thread_local! {
        static CORE: RefCell<Option<Box<dyn Core>>> = RefCell::new(None);
        static AUDIO: RefCell<Vec<f32>> = RefCell::new(Vec::new());
        static SYSTEM: RefCell<String> = RefCell::new(String::new());
        static CHEATS: RefCell<Option<crate::cheat::Cheats>> = RefCell::new(None);
        static STATE: RefCell<Vec<u8>> = RefCell::new(Vec::new());
        static PATCHED: RefCell<Vec<u8>> = RefCell::new(Vec::new());
    }

    /// Reserve `len` bytes the page can copy a ROM or save file into.
    #[no_mangle]
    pub extern "C" fn alloc(len: usize) -> *mut u8 {
        let mut v = vec![0u8; len];
        let p = v.as_mut_ptr();
        std::mem::forget(v);
        p
    }

    #[no_mangle]
    pub extern "C" fn dealloc(ptr: *mut u8, len: usize) {
        unsafe { drop(Vec::from_raw_parts(ptr, len, len)) };
    }

    /// system: 1 = gb/gbc, 2 = nes, 3 = gba, 4 = nds, 5 = sms, 6 = gg, 7 = pce, 8 = ngp, 9 = ws, 10 = vb, 11 = a26, 12 = a78, 13 = lynx, 14 = md, 15 = snes. Returns 1 on success.
    #[no_mangle]
    pub extern "C" fn load(system: u32, ptr: *mut u8, len: usize) -> u32 {
        let rom = unsafe { Vec::from_raw_parts(ptr, len, len) };
        let name = match system { 1 => "gb", 2 => "nes", 3 => "gba", 4 => "nds", 5 => "sms", 6 => "gg", 7 => "pce", 8 => "ngp", 9 => "ws", 10 => "vb", 11 => "a26", 12 => "a78", 13 => "lynx", 14 => "md", 15 => "snes", _ => "" };
        SYSTEM.with(|s| *s.borrow_mut() = name.into());
        CHEATS.with(|c| *c.borrow_mut() = None);
        let core = create(name, rom);
        let ok = core.is_some();
        CORE.with(|c| *c.borrow_mut() = core);
        ok as u32
    }

    fn with<R>(f: impl FnOnce(&mut Box<dyn Core>) -> R, default: R) -> R {
        CORE.with(|c| match c.borrow_mut().as_mut() { Some(core) => f(core), None => default })
    }

    #[no_mangle] pub extern "C" fn run_frame() { with(|c| c.run_frame(), ()) }
    #[no_mangle] pub extern "C" fn framebuffer() -> *const u8 { with(|c| c.framebuffer().as_ptr(), std::ptr::null()) }
    #[no_mangle] pub extern "C" fn width() -> u32 { with(|c| c.width() as u32, 0) }
    #[no_mangle] pub extern "C" fn height() -> u32 { with(|c| c.height() as u32, 0) }
    #[no_mangle] pub extern "C" fn fps() -> f64 { with(|c| c.fps(), 60.0) }
    #[no_mangle] pub extern "C" fn set_buttons(b: u32) { with(|c| c.set_buttons(b), ()) }
    #[no_mangle] pub extern "C" fn set_touch(x: i32, y: i32, down: u32) { with(|c| c.set_touch(x, y, down != 0), ()) }
    #[no_mangle] pub extern "C" fn set_lid(closed: u32) { with(|c| c.set_lid(closed != 0), ()) }
    #[no_mangle] pub extern "C" fn set_mic(on: u32) { with(|c| c.set_mic(on != 0), ()) }
    #[no_mangle] pub extern "C" fn set_time(secs: f64) { with(|c| c.set_time(secs), ()) }
    #[no_mangle] pub extern "C" fn rom_ptr() -> u32 { with(|c| c.rom_region().0 as u32, 0) }
    #[no_mangle] pub extern "C" fn rom_len() -> u32 { with(|c| c.rom_region().1 as u32, 0) }

    /// Moves new audio into an internal buffer; returns the number of f32 values.
    #[no_mangle]
    pub extern "C" fn audio_fill() -> u32 {
        AUDIO.with(|a| {
            let mut a = a.borrow_mut();
            a.clear();
            with(|c| c.take_audio(&mut a), ());
            a.len() as u32
        })
    }
    #[no_mangle] pub extern "C" fn audio_ptr() -> *const f32 { AUDIO.with(|a| a.borrow().as_ptr()) }

    #[no_mangle] pub extern "C" fn save_ptr() -> *const u8 { with(|c| c.save_ram().as_ptr(), std::ptr::null()) }
    #[no_mangle] pub extern "C" fn save_len() -> u32 { with(|c| c.save_ram().len() as u32, 0) }
    #[no_mangle]
    pub extern "C" fn load_save(ptr: *mut u8, len: usize) {
        let data = unsafe { Vec::from_raw_parts(ptr, len, len) };
        with(|c| c.load_save_ram(&data), ());
    }

    // ---- the console's extras, for the web player: cheats, core states (rewind), patches, pokes
    /// Cheats as a text of `on|name|code` lines (the shelf's file); returns how many parsed.
    /// ROM-type cheats are patched in right away, RAM ones are poked every `cheats_frame`.
    #[no_mangle]
    pub extern "C" fn cheats_set(ptr: *mut u8, len: usize) -> u32 {
        let text = unsafe { Vec::from_raw_parts(ptr, len, len) };
        let sys = SYSTEM.with(|s| s.borrow().clone());
        let mut cheats = crate::cheat::Cheats::parse_file(&sys, &String::from_utf8_lossy(&text));
        let n = cheats.list.len() as u32;
        with(|c| cheats.sync(c.as_mut()), ());
        CHEATS.with(|c| *c.borrow_mut() = Some(cheats));
        n
    }
    #[no_mangle]
    pub extern "C" fn cheats_frame() {
        CHEATS.with(|ch| { if let Some(ch) = ch.borrow().as_ref() { with(|c| ch.frame(c.as_mut()), ()); } });
    }
    /// A compact core state (what the save-state format of the console holds); returns its length.
    #[no_mangle]
    pub extern "C" fn state_save() -> u32 {
        STATE.with(|s| { let mut s = s.borrow_mut(); *s = with(|c| c.save_state(), Vec::new()); s.len() as u32 })
    }
    #[no_mangle] pub extern "C" fn state_ptr() -> *const u8 { STATE.with(|s| s.borrow().as_ptr()) }
    #[no_mangle]
    pub extern "C" fn state_load(ptr: *mut u8, len: usize) -> u32 {
        let data = unsafe { Vec::from_raw_parts(ptr, len, len) };
        with(|c| c.load_state(&data), false) as u32
    }
    /// Applies an IPS or BPS patch to a ROM; returns the patched length (0: not applied), bytes at `patched_ptr`.
    #[no_mangle]
    pub extern "C" fn patch_rom(rom: *mut u8, rom_len: usize, patch: *mut u8, patch_len: usize) -> u32 {
        let r = unsafe { Vec::from_raw_parts(rom, rom_len, rom_len) };
        let p = unsafe { Vec::from_raw_parts(patch, patch_len, patch_len) };
        match crate::patch::apply(&r, &p) {
            Ok(out) => PATCHED.with(|s| { let n = out.len() as u32; *s.borrow_mut() = out; n }),
            Err(_) => 0,
        }
    }
    #[no_mangle] pub extern "C" fn patched_ptr() -> *const u8 { PATCHED.with(|s| s.borrow().as_ptr()) }
    #[no_mangle] pub extern "C" fn peek(addr: u32) -> u32 { with(|c| c.peek(addr).map(|v| v as u32).unwrap_or(0x1_0000), 0x1_0000) }
    #[no_mangle] pub extern "C" fn poke(addr: u32, val: u32) { with(|c| c.poke(addr, val as u8), ()) }
}

/// A core for a disc image (PlayStation): the image file and the folder holding the BIOS files.
/// None when the image cannot be read, the system has no disc core, or the BIOS is missing.
#[cfg(feature = "std")]
pub fn create_disc(system: &str, path: &std::path::Path, bios_dir: Option<&std::path::Path>) -> Option<Box<dyn Core>> {
    match system {
        "psx" => psx::Psx::new_disc(path, bios_dir).map(|p| Box::new(p) as Box<dyn Core>),
        _ => None,
    }
}
