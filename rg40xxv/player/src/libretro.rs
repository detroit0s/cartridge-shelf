//! A libretro host: runs a libretro core (snes9x, genesis_plus_gx, pcsx_rearmed, fbneo…) as one of
//! the player's [`Core`]s, so the pause menu, save states, rewind, cheats, screenshots, online play
//! and achievements work on it like on our own cores.
//!
//! The core is a shared library (`<name>_libretro.so` / `.dll`) loaded at run time; its callbacks
//! have no user pointer, so there is one host per process (a static). Software rendering only:
//! cores that insist on OpenGL (`SET_HW_RENDER`) are refused for now, the rest draw into a buffer
//! that is converted to RGBA8888 here. Sound is resampled to [`SAMPLE_RATE`].
//!
//! GPU rendering (`SET_HW_RENDER`, N64 / PSP / Dreamcast cores): the player opens an OpenGL window
//! instead of SDL's renderer, makes a framebuffer the core draws into, and composes that texture
//! like any other; the core's `context_reset` runs once the window is there.
//!
//! Save RAM = `RETRO_MEMORY_SAVE_RAM`; states = `retro_serialize`; `peek` / `poke` read and write
//! `RETRO_MEMORY_SYSTEM_RAM` (the console's work RAM, where RetroAchievements' layouts start for
//! the consoles listed in [`ra_console`]); cheats go to `retro_cheat_set` in the core's own formats.

use retro_cores::{btn, Core, SAMPLE_RATE};
use std::ffi::{c_char, c_int, c_uint, c_void, CStr, CString};
use std::path::{Path, PathBuf};

// ---- the libretro ABI (v1), the parts we use
const RETRO_API_VERSION: c_uint = 1;
const RETRO_DEVICE_JOYPAD: c_uint = 1;
const RETRO_DEVICE_ANALOG: c_uint = 5;
const RETRO_DEVICE_ID_JOYPAD_MASK: c_uint = 256;
const RETRO_DEVICE_INDEX_ANALOG_LEFT: c_uint = 0;
const RETRO_DEVICE_INDEX_ANALOG_RIGHT: c_uint = 1;
const RETRO_MEMORY_SAVE_RAM: c_uint = 0;
const RETRO_MEMORY_SYSTEM_RAM: c_uint = 2;
const RETRO_REGION_PAL: c_uint = 1;
// environment commands
const ENV_SET_ROTATION: c_uint = 1;
const ENV_GET_OVERSCAN: c_uint = 2;
const ENV_GET_CAN_DUPE: c_uint = 3;
const ENV_SET_MESSAGE: c_uint = 6;
const ENV_SHUTDOWN: c_uint = 7;
const ENV_SET_PERFORMANCE_LEVEL: c_uint = 8;
const ENV_GET_SYSTEM_DIRECTORY: c_uint = 9;
const ENV_SET_PIXEL_FORMAT: c_uint = 10;
const ENV_SET_INPUT_DESCRIPTORS: c_uint = 11;
const ENV_SET_HW_RENDER: c_uint = 14;
const ENV_GET_VARIABLE: c_uint = 15;
const ENV_SET_VARIABLES: c_uint = 16;
const ENV_GET_VARIABLE_UPDATE: c_uint = 17;
const ENV_SET_SUPPORT_NO_GAME: c_uint = 18;
const ENV_GET_LIBRETRO_PATH: c_uint = 19;
const ENV_SET_FRAME_TIME_CALLBACK: c_uint = 21;
const ENV_GET_INPUT_DEVICE_CAPABILITIES: c_uint = 24;
const ENV_GET_LOG_INTERFACE: c_uint = 27;
const ENV_GET_CORE_ASSETS_DIRECTORY: c_uint = 30;
const ENV_GET_SAVE_DIRECTORY: c_uint = 31;
const ENV_SET_SYSTEM_AV_INFO: c_uint = 32;
const ENV_SET_SUBSYSTEM_INFO: c_uint = 34;
const ENV_SET_CONTROLLER_INFO: c_uint = 35;
const ENV_SET_MEMORY_MAPS: c_uint = 36;
const ENV_SET_GEOMETRY: c_uint = 37;
const ENV_GET_LANGUAGE: c_uint = 39;
const ENV_SET_SUPPORT_ACHIEVEMENTS: c_uint = 42;
const ENV_GET_AUDIO_VIDEO_ENABLE: c_uint = 47;
const ENV_GET_FASTFORWARDING: c_uint = 49;
const ENV_GET_INPUT_BITMASKS: c_uint = 51;
const ENV_GET_CORE_OPTIONS_VERSION: c_uint = 52;
const ENV_SET_CORE_OPTIONS: c_uint = 53;
const ENV_SET_CORE_OPTIONS_INTL: c_uint = 54;
const ENV_SET_CORE_OPTIONS_DISPLAY: c_uint = 55;
const ENV_GET_MESSAGE_INTERFACE_VERSION: c_uint = 59;
const ENV_SET_MESSAGE_EXT: c_uint = 60;
const ENV_SET_CORE_OPTIONS_V2: c_uint = 67;
const ENV_SET_CORE_OPTIONS_V2_INTL: c_uint = 68;
const ENV_GET_PREFERRED_HW_RENDER: c_uint = 56;
const RETRO_HW_FRAME_BUFFER_VALID: *const c_void = usize::MAX as *const c_void;
const ENV_GET_SAVESTATE_CONTEXT: c_uint = 72;
const ENV_EXPERIMENTAL: c_uint = 0x10000;

#[repr(C)]
struct SystemInfo { library_name: *const c_char, library_version: *const c_char, valid_extensions: *const c_char, need_fullpath: bool, block_extract: bool }
#[repr(C)]
struct GameGeometry { base_width: c_uint, base_height: c_uint, max_width: c_uint, max_height: c_uint, aspect_ratio: f32 }
#[repr(C)]
struct SystemTiming { fps: f64, sample_rate: f64 }
#[repr(C)]
struct SystemAvInfo { geometry: GameGeometry, timing: SystemTiming }
#[repr(C)]
struct GameInfo { path: *const c_char, data: *const c_void, size: usize, meta: *const c_char }
#[repr(C)]
struct Variable { key: *const c_char, value: *const c_char }
#[repr(C)]
struct Message { msg: *const c_char, frames: c_uint }
#[repr(C)]
struct MemoryDescriptor { flags: u64, ptr: *mut c_void, offset: usize, start: usize, select: usize, disconnect: usize, len: usize, addrspace: *const c_char }
#[repr(C)]
struct MemoryMap { descriptors: *const MemoryDescriptor, num_descriptors: c_uint }
#[repr(C)]
struct CoreOptionValue { value: *const c_char, label: *const c_char }
#[repr(C)]
struct CoreOptionDefinition { key: *const c_char, desc: *const c_char, info: *const c_char, values: [CoreOptionValue; 128], default_value: *const c_char }
#[repr(C)]
struct CoreOptionV2Definition { key: *const c_char, desc: *const c_char, desc_categorized: *const c_char, info: *const c_char, info_categorized: *const c_char, category_key: *const c_char, values: [CoreOptionValue; 128], default_value: *const c_char }
#[repr(C)]
struct CoreOptionsV2 { categories: *const c_void, definitions: *const CoreOptionV2Definition }
#[repr(C)]
struct CoreOptionsIntl { us: *const CoreOptionDefinition, local: *const CoreOptionDefinition }
#[repr(C)]
struct CoreOptionsV2Intl { us: *const CoreOptionsV2, local: *const CoreOptionsV2 }
#[repr(C)]
struct HwRenderCallback {
    context_type: c_uint, context_reset: Option<unsafe extern "C" fn()>, get_current_framebuffer: Option<unsafe extern "C" fn() -> usize>,
    get_proc_address: Option<unsafe extern "C" fn(*const c_char) -> *const c_void>, depth: bool, stencil: bool, bottom_left_origin: bool,
    version_major: c_uint, version_minor: c_uint, cache_context: bool, context_destroy: Option<unsafe extern "C" fn()>, debug_context: bool,
}
/// What a core asked for with SET_HW_RENDER.
#[derive(Clone, Copy, Debug)]
pub struct Hw { pub context_type: u32, pub major: u32, pub minor: u32, pub depth: bool, pub stencil: bool, pub bottom_left: bool, pub max_w: u32, pub max_h: u32 }

type EnvFn = unsafe extern "C" fn(c_uint, *mut c_void) -> bool;
type VideoFn = unsafe extern "C" fn(*const c_void, c_uint, c_uint, usize);
type AudioSampleFn = unsafe extern "C" fn(i16, i16);
type AudioBatchFn = unsafe extern "C" fn(*const i16, usize) -> usize;
type InputPollFn = unsafe extern "C" fn();
type InputStateFn = unsafe extern "C" fn(c_uint, c_uint, c_uint, c_uint) -> i16;

macro_rules! api {
    ($($name:ident : fn($($a:ty),*) $(-> $r:ty)?;)*) => {
        #[allow(non_snake_case)]
        struct Api { $($name: unsafe extern "C" fn($($a),*) $(-> $r)?,)* }
        impl Api {
            unsafe fn load(lib: *mut c_void) -> Result<Api, String> {
                Ok(Api { $($name: {
                    let f = crate::sdl::sym(lib, stringify!($name));
                    if f.is_null() { return Err(format!("not a libretro core: no {}", stringify!($name))); }
                    std::mem::transmute::<*mut c_void, unsafe extern "C" fn($($a),*) $(-> $r)?>(f)
                },)* })
            }
        }
    };
}
api! {
    retro_api_version: fn() -> c_uint;
    retro_set_environment: fn(EnvFn);
    retro_set_video_refresh: fn(VideoFn);
    retro_set_audio_sample: fn(AudioSampleFn);
    retro_set_audio_sample_batch: fn(AudioBatchFn);
    retro_set_input_poll: fn(InputPollFn);
    retro_set_input_state: fn(InputStateFn);
    retro_init: fn();
    retro_deinit: fn();
    retro_get_system_info: fn(*mut SystemInfo);
    retro_get_system_av_info: fn(*mut SystemAvInfo);
    retro_set_controller_port_device: fn(c_uint, c_uint);
    retro_reset: fn();
    retro_run: fn();
    retro_serialize_size: fn() -> usize;
    retro_serialize: fn(*mut c_void, usize) -> bool;
    retro_unserialize: fn(*const c_void, usize) -> bool;
    retro_cheat_reset: fn();
    retro_cheat_set: fn(c_uint, bool, *const c_char);
    retro_load_game: fn(*const GameInfo) -> bool;
    retro_unload_game: fn();
    retro_get_region: fn() -> c_uint;
    retro_get_memory_data: fn(c_uint) -> *mut c_void;
    retro_get_memory_size: fn(c_uint) -> usize;
}

/// An option a core declared: its key, a description, the values it accepts (value, label) and
/// the default. Shown on the pause menu's Core options page.
#[derive(Clone, Debug)]
pub struct OptDef { pub key: String, pub desc: String, pub values: Vec<(String, String)>, pub default: String }
/// One row of the Core options page.
pub struct OptRow { pub key: String, pub desc: String, pub label: String, pub index: usize, pub count: usize, pub useful: bool }

/// The settings worth reaching on the console: resolution, frame skip, region, the CPU core, the
/// renderer, BIOS, controller kinds, dip switches. Matched on the key and the description.
const USEFUL: &[&str] = &["resolution", "frameskip", "frame_skip", "frame skip", "region", "cpu", "dynarec", "drc", "renderer", "render", "rdp", "rsp", "bios", "boot", "aspect", "screensize",
    "pak", "controller", "pad", "dipswitch", "dip ", "vertical", "overclock", "threaded", "thread", "skip_buffer", "buffer effects", "frameskiptype", "auto_frameskip", "internal", "hardware", "system_hw", "psxclock", "gpu"];

/// What the callbacks write into (one core per process).
struct Host {
    frame: Vec<u8>, w: usize, h: usize, pixel: c_uint,            // RGBA8888 of the last frame
    audio: Vec<f32>, core_rate: f64, resample_pos: f64, last: (f32, f32),
    buttons: u32, analog: [i16; 4],
    system_dir: CString, save_dir: CString, core_path: CString,
    vars: Vec<(String, String)>, vars_changed: bool, defs: Vec<OptDef>, user_opt: Option<PathBuf>,
    maps: Vec<(usize, usize, *mut u8)>,                        // (start, len, ptr) of RAM descriptors
    render: bool, shutdown: bool, fast: bool,
    hw: Option<Hw>, hw_reset: Option<unsafe extern "C" fn()>, hw_destroy: Option<unsafe extern "C" fn()>,
    hw_fbo: usize, hw_proc: Option<unsafe extern "C" fn(*const c_char) -> *mut c_void>, hw_frame: bool,
}
unsafe extern "C" fn hw_fbo_cb() -> usize { host().hw_fbo }
unsafe extern "C" fn hw_proc_cb(name: *const c_char) -> *const c_void { match host().hw_proc { Some(f) => f(name) as *const c_void, None => std::ptr::null() } }
static mut HOST: Option<Host> = None;
#[allow(static_mut_refs)]
unsafe fn host() -> &'static mut Host { HOST.as_mut().expect("libretro host") }

fn cstr(p: *const c_char) -> String { if p.is_null() { String::new() } else { unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned() } }

unsafe extern "C" fn env_cb(cmd: c_uint, data: *mut c_void) -> bool {
    let h = host();
    match cmd & !ENV_EXPERIMENTAL {
        ENV_SET_ROTATION => true,
        ENV_GET_OVERSCAN => { *(data as *mut bool) = false; true }
        ENV_GET_CAN_DUPE => { *(data as *mut bool) = true; true }
        ENV_SET_MESSAGE => { let m = &*(data as *const Message); eprintln!("core: {}", cstr(m.msg)); true }
        ENV_SET_MESSAGE_EXT => { eprintln!("core: {}", cstr(*(data as *const *const c_char))); true }
        ENV_SHUTDOWN => { h.shutdown = true; true }
        ENV_SET_PERFORMANCE_LEVEL => true,
        ENV_GET_SYSTEM_DIRECTORY => { *(data as *mut *const c_char) = h.system_dir.as_ptr(); true }
        ENV_GET_SAVE_DIRECTORY => { *(data as *mut *const c_char) = h.save_dir.as_ptr(); true }
        ENV_GET_CORE_ASSETS_DIRECTORY => { *(data as *mut *const c_char) = h.system_dir.as_ptr(); true }
        ENV_GET_LIBRETRO_PATH => { *(data as *mut *const c_char) = h.core_path.as_ptr(); true }
        ENV_SET_PIXEL_FORMAT => { let f = *(data as *const c_uint); if f <= 2 { h.pixel = f; true } else { false } }
        ENV_SET_INPUT_DESCRIPTORS | ENV_SET_SUBSYSTEM_INFO | ENV_SET_CONTROLLER_INFO | ENV_SET_SUPPORT_ACHIEVEMENTS | ENV_SET_SUPPORT_NO_GAME => true,
        ENV_SET_HW_RENDER => {
            // OpenGL (ES) only; the player opens a GL window and calls context_reset once it exists
            let cb = &mut *(data as *mut HwRenderCallback);
            if !(1..=5).contains(&cb.context_type) { return false; }
            cb.get_current_framebuffer = Some(hw_fbo_cb);
            cb.get_proc_address = Some(hw_proc_cb);
            h.hw = Some(Hw { context_type: cb.context_type, major: cb.version_major, minor: cb.version_minor, depth: cb.depth, stencil: cb.stencil, bottom_left: cb.bottom_left_origin, max_w: 0, max_h: 0 });
            h.hw_reset = cb.context_reset; h.hw_destroy = cb.context_destroy;
            true
        }
        ENV_GET_PREFERRED_HW_RENDER => { *(data as *mut c_uint) = if cfg!(windows) { 1 } else { 2 }; true }
        ENV_SET_FRAME_TIME_CALLBACK => false,
        ENV_GET_INPUT_DEVICE_CAPABILITIES => { *(data as *mut u64) = (1 << RETRO_DEVICE_JOYPAD) | (1 << RETRO_DEVICE_ANALOG); true }
        ENV_GET_LOG_INTERFACE => false,   // the core prints to stderr instead
        ENV_GET_LANGUAGE => { *(data as *mut c_uint) = 0; true }
        ENV_GET_AUDIO_VIDEO_ENABLE => { *(data as *mut c_int) = if h.render { 3 } else { 2 }; true }
        ENV_GET_FASTFORWARDING => { *(data as *mut bool) = h.fast; true }
        ENV_GET_INPUT_BITMASKS => true,
        ENV_GET_CORE_OPTIONS_VERSION => { *(data as *mut c_uint) = 2; true }
        ENV_GET_MESSAGE_INTERFACE_VERSION => { *(data as *mut c_uint) = 1; true }
        ENV_GET_SAVESTATE_CONTEXT => { *(data as *mut c_int) = 0; true }
        ENV_GET_VARIABLE => {
            let v = &mut *(data as *mut Variable);
            let key = cstr(v.key);
            match h.vars.iter().find(|(k, _)| *k == key) {
                Some((_, val)) => { let c = CString::new(val.as_str()).unwrap(); v.value = c.as_ptr(); std::mem::forget(c); true }
                None => { v.value = std::ptr::null(); false }
            }
        }
        ENV_GET_VARIABLE_UPDATE => { let c = h.vars_changed; h.vars_changed = false; *(data as *mut bool) = c; true }
        ENV_SET_VARIABLES => {
            // "Description; value1|value2|value3", the first value being the default
            let mut p = data as *const Variable;
            h.defs.clear();
            while !(*p).key.is_null() {
                let v = cstr((*p).value);
                let (desc, vals) = v.split_once(';').unwrap_or((&v, ""));
                let values: Vec<(String, String)> = vals.split('|').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).map(|x| (x.clone(), x)).collect();
                let default = values.first().map(|x| x.0.clone()).unwrap_or_default();
                h.defs.push(OptDef { key: cstr((*p).key), desc: desc.trim().to_string(), values, default });
                p = p.add(1);
            }
            true
        }
        ENV_SET_CORE_OPTIONS => { h.defs = defs_v1(data as *const CoreOptionDefinition); true }
        ENV_SET_CORE_OPTIONS_INTL => { h.defs = defs_v1((*(data as *const CoreOptionsIntl)).us); true }
        ENV_SET_CORE_OPTIONS_V2 => { h.defs = defs_v2((*(data as *const CoreOptionsV2)).definitions); true }
        ENV_SET_CORE_OPTIONS_V2_INTL => { h.defs = defs_v2((*(*(data as *const CoreOptionsV2Intl)).us).definitions); true }
        ENV_SET_CORE_OPTIONS_DISPLAY => true,
        ENV_SET_SYSTEM_AV_INFO => { let av = &*(data as *const SystemAvInfo); h.core_rate = av.timing.sample_rate; h.w = av.geometry.base_width as usize; h.h = av.geometry.base_height as usize; h.frame.clear(); if let Some(hw) = h.hw.as_mut() { hw.max_w = av.geometry.max_width; hw.max_h = av.geometry.max_height; } true }
        ENV_SET_GEOMETRY => { let g = &*(data as *const GameGeometry); h.w = g.base_width as usize; h.h = g.base_height as usize; true }
        ENV_SET_MEMORY_MAPS => {
            let m = &*(data as *const MemoryMap);
            h.maps.clear();
            for i in 0..m.num_descriptors as usize {
                let d = &*m.descriptors.add(i);
                if !d.ptr.is_null() && d.len > 0 { h.maps.push((d.start, d.len, (d.ptr as *mut u8).add(d.offset))); }
            }
            true
        }
        _ => false,
    }
}

unsafe fn values_of(v: &[CoreOptionValue; 128]) -> Vec<(String, String)> {
    let mut out = vec![];
    for x in v { if x.value.is_null() { break; } let val = cstr(x.value); let label = if x.label.is_null() { val.clone() } else { cstr(x.label) }; out.push((val, label)); }
    out
}
unsafe fn defs_v1(mut p: *const CoreOptionDefinition) -> Vec<OptDef> {
    let mut out = vec![];
    while !p.is_null() && !(*p).key.is_null() {
        let values = values_of(&(*p).values);
        let default = if (*p).default_value.is_null() { values.first().map(|x| x.0.clone()).unwrap_or_default() } else { cstr((*p).default_value) };
        out.push(OptDef { key: cstr((*p).key), desc: cstr((*p).desc), values, default });
        p = p.add(1);
    }
    out
}
unsafe fn defs_v2(mut p: *const CoreOptionV2Definition) -> Vec<OptDef> {
    let mut out = vec![];
    while !p.is_null() && !(*p).key.is_null() {
        let values = values_of(&(*p).values);
        let default = if (*p).default_value.is_null() { values.first().map(|x| x.0.clone()).unwrap_or_default() } else { cstr((*p).default_value) };
        let desc = if (*p).desc_categorized.is_null() || (*p).category_key.is_null() { cstr((*p).desc) } else { format!("{}: {}", cstr((*p).category_key), cstr((*p).desc_categorized)) };
        out.push(OptDef { key: cstr((*p).key), desc, values, default });
        p = p.add(1);
    }
    out
}

/// The options the core declared, with their current values (the Core options page).
#[allow(static_mut_refs)]
pub fn options() -> Vec<OptRow> {
    unsafe {
        let Some(h) = HOST.as_ref() else { return vec![] };
        h.defs.iter().filter(|d| !d.values.is_empty()).map(|d| {
            let cur = h.vars.iter().find(|(k, _)| *k == d.key).map(|(_, v)| v.as_str()).unwrap_or(d.default.as_str());
            let index = d.values.iter().position(|(v, _)| v == cur).unwrap_or(0);
            let hay = format!("{} {}", d.key, d.desc).to_lowercase();
            OptRow { key: d.key.clone(), desc: d.desc.clone(), label: d.values[index].1.clone(), index, count: d.values.len(), useful: USEFUL.iter().any(|u| hay.contains(u)) }
        }).collect()
    }
}
/// Left / right on an option: the next value, applied at the core's next frame.
#[allow(static_mut_refs)]
pub fn cycle_option(key: &str, dir: i32) {
    unsafe {
        let Some(h) = HOST.as_mut() else { return };
        let Some(d) = h.defs.iter().find(|d| d.key == key) else { return };
        if d.values.is_empty() { return; }
        let cur = h.vars.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone()).unwrap_or(d.default.clone());
        let i = d.values.iter().position(|(v, _)| *v == cur).unwrap_or(0) as i32;
        let n = d.values.len() as i32;
        let next = d.values[((i + dir).rem_euclid(n)) as usize].0.clone();
        h.vars.retain(|(k, _)| k != key);
        h.vars.push((key.to_string(), next));
        h.vars_changed = true;
    }
}
/// Writes the options that differ from the core's defaults to this core's file in the data folder.
#[allow(static_mut_refs)]
pub fn save_options() {
    unsafe {
        let Some(h) = HOST.as_ref() else { return };
        let Some(p) = &h.user_opt else { return };
        let mut t = String::new();
        for d in &h.defs {
            if let Some((_, v)) = h.vars.iter().find(|(k, _)| *k == d.key) { if *v != d.default { t += &format!("{}={}\n", d.key, v); } }
        }
        if let Some(dir) = p.parent() { let _ = std::fs::create_dir_all(dir); }
        let _ = std::fs::write(p, t);
    }
}

unsafe extern "C" fn video_cb(data: *const c_void, w: c_uint, h: c_uint, pitch: usize) {
    let host = host();
    let (w, h) = (w as usize, h as usize);
    if data.is_null() || w == 0 || h == 0 { return; }   // a duplicate frame: keep the last one
    if data == RETRO_HW_FRAME_BUFFER_VALID { host.hw_frame = true; host.w = w; host.h = h; return; }   // drawn into our framebuffer
    if !host.render && !host.frame.is_empty() && (host.w, host.h) == (w, h) { return; }
    host.w = w; host.h = h;
    host.frame.resize(w * h * 4, 0);
    let src = data as *const u8;
    for y in 0..h {
        let row = src.add(y * pitch);
        let out = &mut host.frame[y * w * 4..(y + 1) * w * 4];
        match host.pixel {
            1 => { // XRGB8888
                for x in 0..w { let p = *(row.add(x * 4) as *const u32); out[x * 4] = (p >> 16) as u8; out[x * 4 + 1] = (p >> 8) as u8; out[x * 4 + 2] = p as u8; out[x * 4 + 3] = 255; }
            }
            2 => { // RGB565
                for x in 0..w { let p = *(row.add(x * 2) as *const u16); let (r, g, b) = ((p >> 11) & 31, (p >> 5) & 63, p & 31); out[x * 4] = ((r << 3) | (r >> 2)) as u8; out[x * 4 + 1] = ((g << 2) | (g >> 4)) as u8; out[x * 4 + 2] = ((b << 3) | (b >> 2)) as u8; out[x * 4 + 3] = 255; }
            }
            _ => { // 0RGB1555
                for x in 0..w { let p = *(row.add(x * 2) as *const u16); let (r, g, b) = ((p >> 10) & 31, (p >> 5) & 31, p & 31); out[x * 4] = ((r << 3) | (r >> 2)) as u8; out[x * 4 + 1] = ((g << 3) | (g >> 2)) as u8; out[x * 4 + 2] = ((b << 3) | (b >> 2)) as u8; out[x * 4 + 3] = 255; }
            }
        }
    }
}

/// Sound from the core at its own rate, resampled (linear) to ours.
unsafe fn push_audio(h: &mut Host, frames: &[(i16, i16)]) {
    let step = h.core_rate / SAMPLE_RATE as f64;
    if !(step > 0.0) { return; }
    let mut i = 0usize;
    while i < frames.len() {
        let (l, r) = (frames[i].0 as f32 / 32768.0, frames[i].1 as f32 / 32768.0);
        while h.resample_pos < 1.0 {
            let t = h.resample_pos as f32;
            h.audio.push(h.last.0 + (l - h.last.0) * t);
            h.audio.push(h.last.1 + (r - h.last.1) * t);
            h.resample_pos += step;
        }
        h.resample_pos -= 1.0;
        h.last = (l, r);
        i += 1;
    }
}
unsafe extern "C" fn audio_sample_cb(l: i16, r: i16) { push_audio(host(), &[(l, r)]); }
unsafe extern "C" fn audio_batch_cb(data: *const i16, frames: usize) -> usize {
    let s = std::slice::from_raw_parts(data as *const (i16, i16), frames);
    push_audio(host(), s);
    frames
}
unsafe extern "C" fn input_poll_cb() {}
unsafe extern "C" fn input_state_cb(port: c_uint, device: c_uint, index: c_uint, id: c_uint) -> i16 {
    let h = host();
    let b = if port == 0 { h.buttons & 0xFFFF } else if port == 1 { h.buttons >> 16 } else { 0 };
    match device & 0xFF {
        RETRO_DEVICE_JOYPAD => {
            let bit = |m: u32| (b & m != 0) as i16;
            let mask = || -> i16 {
                let mut m = 0i16;
                for (i, f) in [btn::B, btn::Y, btn::SELECT, btn::START, btn::UP, btn::DOWN, btn::LEFT, btn::RIGHT, btn::A, btn::X, btn::L, btn::R, btn::L2, btn::R2].iter().enumerate() {
                    if b & f != 0 { m |= 1 << i; }
                }
                m
            };
            match id {
                0 => bit(btn::B), 1 => bit(btn::Y), 2 => bit(btn::SELECT), 3 => bit(btn::START), 4 => bit(btn::UP), 5 => bit(btn::DOWN), 6 => bit(btn::LEFT), 7 => bit(btn::RIGHT),
                8 => bit(btn::A), 9 => bit(btn::X), 10 => bit(btn::L), 11 => bit(btn::R), 12 => bit(btn::L2), 13 => bit(btn::R2),
                RETRO_DEVICE_ID_JOYPAD_MASK => mask(),
                _ => 0,
            }
        }
        RETRO_DEVICE_ANALOG if port == 0 => match (index, id) {
            (RETRO_DEVICE_INDEX_ANALOG_LEFT, 0) => h.analog[0], (RETRO_DEVICE_INDEX_ANALOG_LEFT, 1) => h.analog[1],
            (RETRO_DEVICE_INDEX_ANALOG_RIGHT, 0) => h.analog[2], (RETRO_DEVICE_INDEX_ANALOG_RIGHT, 1) => h.analog[3],
            _ => 0,
        },
        _ => 0,
    }
}

/// The sticks, for cores that read analog controls (N64, PSP, PS1 DualShock games). Nothing
/// happens when no libretro core is loaded.
#[allow(static_mut_refs)]
pub fn set_analog(lx: f32, ly: f32, rx: f32, ry: f32) {
    let s = |v: f32| (v.clamp(-1.0, 1.0) * 32767.0) as i16;
    unsafe { if let Some(h) = HOST.as_mut() { h.analog = [s(lx), s(ly), s(rx), s(ry)]; } }
}
#[allow(static_mut_refs)]
pub fn set_fast(on: bool) { unsafe { if let Some(h) = HOST.as_mut() { h.fast = on; } } }
/// What the core asked for with SET_HW_RENDER, if it renders with the GPU.
#[allow(static_mut_refs)]
pub fn hw() -> Option<Hw> { unsafe { HOST.as_ref().and_then(|h| h.hw) } }
/// The GL window is up: the framebuffer the core draws into, the function loader, then the
/// core's context_reset.
#[allow(static_mut_refs)]
pub fn hw_start(fbo: u32, get_proc: unsafe extern "C" fn(*const c_char) -> *mut c_void) {
    unsafe {
        let Some(h) = HOST.as_mut() else { return };
        h.hw_fbo = fbo as usize; h.hw_proc = Some(get_proc);
        if let Some(f) = h.hw_reset { f(); }
    }
}
/// A new framebuffer (the picture grew).
#[allow(static_mut_refs)]
pub fn hw_set_fbo(fbo: u32) { unsafe { if let Some(h) = HOST.as_mut() { h.hw_fbo = fbo as usize; } } }
/// Before the GL context goes: the core's context_destroy.
#[allow(static_mut_refs)]
pub fn hw_stop() { unsafe { if let Some(h) = HOST.as_mut() { if let Some(f) = h.hw_destroy { f(); } h.hw_destroy = None; } } }
/// The core asked to stop (a game's own exit).
#[allow(static_mut_refs)]
pub fn wants_quit() -> bool { unsafe { HOST.as_ref().map(|h| h.shutdown).unwrap_or(false) } }

/// The libretro core as a player core.
pub struct Libretro {
    api: Api, fps: f64, system: String, name: String, ra_console: u32,
    save: Vec<u8>, state_buf: Vec<u8>,
}

/// Which libretro core plays a system, by the names we build (first that exists wins).
pub const CORES: &[(&str, &[&str])] = &[
    ("snes", &["snes9x2010", "snes9x"]),
    ("md", &["genesis_plus_gx", "picodrive"]), ("sms", &["genesis_plus_gx"]), ("gg", &["genesis_plus_gx"]), ("segacd", &["genesis_plus_gx"]), ("32x", &["picodrive"]),
    ("pce", &["mednafen_pce_fast"]), ("pcecd", &["mednafen_pce_fast"]),
    ("neogeo", &["fbneo"]), ("arcade", &["fbneo", "mame2003_plus"]),
    ("psx", &["pcsx_rearmed"]),
    ("ngp", &["mednafen_ngp"]), ("ws", &["mednafen_wswan"]), ("vb", &["mednafen_vb"]), ("lynx", &["handy"]),
    ("a26", &["stella2014", "stella"]), ("a78", &["prosystem"]),
    ("n64", &["mupen64plus_next"]), ("psp", &["ppsspp"]), ("dc", &["flycast"]),
    ("msx", &["bluemsx", "fmsx"]), ("amiga", &["puae"]), ("c64", &["vice_x64"]), ("zx", &["fuse"]), ("dos", &["dosbox_pure"]), ("saturn", &["yabause"]),
    ("coleco", &["gearcoleco", "bluemsx"]), ("intv", &["freeintv"]), ("vectrex", &["vecx"]), ("pokemini", &["pokemini"]), ("gw", &["gw"]), ("o2", &["o2em"]),
    ("a5200", &["a5200", "atari800"]), ("a800", &["atari800"]), ("channelf", &["freechaf"]), ("supervision", &["potator"]),
];
/// Systems whose games use L2 / R2 themselves (rewind and fast-forward move to MENU + L2 / R2).
pub fn uses_triggers(system: &str) -> bool { matches!(system, "psx" | "n64" | "psp" | "dc" | "arcade" | "neogeo") }
/// BIOS files a system needs in the `bios` folder of the games card (any one of each group).
pub const BIOS: &[(&str, &[&[&str]])] = &[
    ("psx", &[&["scph1001.bin", "scph5501.bin", "scph5500.bin", "scph5502.bin", "scph7001.bin", "psxonpsp660.bin"]]),
    ("segacd", &[&["bios_CD_U.bin", "bios_CD_E.bin", "bios_CD_J.bin"]]),
    ("pcecd", &[&["syscard3.pce"]]),
    ("neogeo", &[&["neogeo.zip"]]),
    ("dc", &[&["dc_boot.bin"]]),
    ("msx", &[&["MSX.ROM", "MSX2.ROM"]]),
    ("amiga", &[&["kick34005.A500", "kick40068.A1200", "kick40063.A600"]]),
    ("saturn", &[&["saturn_bios.bin", "sega_101.bin", "mpr-17933.bin"]]),
    ("coleco", &[&["colecovision.rom", "coleco.rom"]]),
    ("intv", &[&["exec.bin"], &["grom.bin"]]),
    ("o2", &[&["o2rom.bin"]]),
    ("a5200", &[&["5200.rom"]]),
    ("a800", &[&["ATARIXL.ROM", "ATARIOSB.ROM"], &["ATARIBAS.ROM"]]),
    ("channelf", &[&["sl31253.bin"], &["sl31254.bin"]]),
];
/// RetroAchievements console ids for the systems a libretro core plays with work RAM at address 0
/// of RA's layout (the others get 0: no achievements yet).
pub fn ra_console(system: &str) -> u32 {
    // discs, N64 and arcade hash their games differently on RA: left out until that is written
    match system { "snes" => 3, "md" => 1, "sms" => 11, "gg" => 15, "32x" => 10, "pce" => 8, "ngp" => 14, "ws" => 53, "vb" => 28, "a26" => 25, "a78" => 51, "lynx" => 13, _ => 0 }
}
/// The core file for a system in a cores folder, if one is there.
pub fn find_core(dir: &Path, system: &str) -> Option<PathBuf> {
    let names = CORES.iter().find(|(s, _)| *s == system)?.1;
    for n in names {
        for ext in ["so", "dll", "dylib"] {
            let p = dir.join(format!("{n}_libretro.{ext}"));
            if p.exists() { return Some(p); }
        }
    }
    None
}
/// Core options for a core: our defaults, then `<core>.opt` next to the core (`key=value`
/// lines, the console's own tuning), then the user's file from the pause menu.
fn options_for(core: &Path, system: &str, user: &Path) -> Vec<(String, String)> {
    // speed first on a 1.5 GHz A53: dynarecs on, native resolutions, automatic frame skip, the
    // expensive accuracy options off; a <core>.opt file next to the core changes any of them
    let mut v: Vec<(String, String)> = match system {
        "psx" => vec![("pcsx_rearmed_show_bios_bootlogo", "disabled"), ("pcsx_rearmed_neon_enhancement_enable", "disabled"), ("pcsx_rearmed_neon_enhancement_no_main", "enabled"),
                      ("pcsx_rearmed_drc", "enabled"), ("pcsx_rearmed_duping_enable", "enabled"), ("pcsx_rearmed_gpu_thread_rendering", "async"),
                      ("pcsx_rearmed_frameskip_type", "auto"), ("pcsx_rearmed_frameskip_threshold", "33"), ("pcsx_rearmed_spu_reverb", "enabled"), ("pcsx_rearmed_spu_interpolation", "simple"),
                      ("pcsx_rearmed_dithering", "disabled"), ("pcsx_rearmed_psxclock", "57")],
        "snes" => vec![("snes9x_2010_overclock", "disabled"), ("snes9x_overclock_superfx", "100%"), ("snes9x_up_down_allowed", "disabled")],
        "md" | "sms" | "gg" | "segacd" => vec![("genesis_plus_gx_system_hw", "auto"), ("genesis_plus_gx_region_detect", "auto"), ("genesis_plus_gx_frameskip", "auto"), ("genesis_plus_gx_frameskip_threshold", "33")],
        "32x" => vec![("picodrive_frameskip", "auto"), ("picodrive_frameskip_threshold", "33"), ("picodrive_drc", "enabled")],
        "neogeo" | "arcade" => vec![("fbneo-frameskip-type", "Auto"), ("fbneo-frameskip-threshold", "33"), ("fbneo-cpu-speed-adjust", "100"), ("fbneo-vertical-mode", "disabled"), ("fbneo-allow-depth-32", "disabled"), ("fbneo-samplerate", "44100"), ("fbneo-sample-interpolation", "2-point 1st order"), ("fbneo-fm-interpolation", "disabled")],
        "n64" => vec![("mupen64plus-43screensize", "320x240"), ("mupen64plus-169screensize", "640x360"), ("mupen64plus-cpucore", "dynamic_recompiler"), ("mupen64plus-rdp-plugin", "gliden64"), ("mupen64plus-rsp-plugin", "hle"),
                      ("mupen64plus-ThreadedRenderer", "True"), ("mupen64plus-Framerate", "Fullspeed"), ("mupen64plus-BilinearMode", "standard"), ("mupen64plus-EnableFBEmulation", "False"),
                      ("mupen64plus-EnableCopyColorToRDRAM", "Off"), ("mupen64plus-EnableCopyDepthToRDRAM", "Off"), ("mupen64plus-EnableLegacyBlending", "True"), ("mupen64plus-EnableFragmentDepthWrite", "False"),
                      ("mupen64plus-EnableHWLighting", "False"), ("mupen64plus-EnableNativeResTexrects", "Disabled"), ("mupen64plus-MaxTxCacheSize", "4000"), ("mupen64plus-EnableOverscan", "Disabled"), ("mupen64plus-astick-deadzone", "15")],
        "psp" => vec![("ppsspp_internal_resolution", "480x272"), ("ppsspp_cpu_core", "JIT"), ("ppsspp_frameskip", "1"), ("ppsspp_frameskiptype", "Number of frames"), ("ppsspp_auto_frameskip", "enabled"),
                      ("ppsspp_skip_buffer_effects", "enabled"), ("ppsspp_skip_gpu_readbacks", "enabled"), ("ppsspp_lazy_texture_caching", "enabled"), ("ppsspp_software_skinning", "enabled"), ("ppsspp_gpu_hardware_transform", "enabled"),
                      ("ppsspp_vertex_cache", "enabled"), ("ppsspp_lower_resolution_for_effects", "aggressive"), ("ppsspp_texture_filtering", "auto"), ("ppsspp_texture_anisotropic_filtering", "off"), ("ppsspp_texture_scaling_level", "off"),
                      ("ppsspp_spline_quality", "low"), ("ppsspp_fast_memory", "enabled"), ("ppsspp_ignore_bad_memory_access", "enabled"), ("ppsspp_io_timing_method", "Fast"), ("ppsspp_rendering_mode", "buffered")],
        "dc" => vec![("reicast_internal_resolution", "640x480"), ("reicast_threaded_rendering", "enabled"), ("reicast_synchronous_rendering", "disabled"), ("reicast_frame_skipping", "auto"), ("reicast_alpha_sorting", "per-strip (fast, least accurate)"),
                     ("reicast_anisotropic_filtering", "off"), ("reicast_texupscale", "off"), ("reicast_div_matching", "auto"), ("reicast_delay_frame_swapping", "disabled")],
        _ => vec![],
    }.into_iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
    for file in [core.with_extension("opt"), user.to_path_buf()] {
        if let Ok(t) = std::fs::read_to_string(&file) {
            for l in t.lines() {
                if let Some((k, val)) = l.split_once('=') { let k = k.trim().to_string(); v.retain(|(x, _)| *x != k); v.push((k, val.trim().to_string())); }
            }
        }
    }
    v
}

impl Libretro {
    /// Loads the core and the game. `rom` is the game's bytes (patched); `path` its file, for cores
    /// that read it themselves (discs, zips). `system_dir` holds the BIOS files; `save_dir` is for
    /// the core's own files.
    pub fn new(core: &Path, system: &str, path: &Path, rom: Vec<u8>, system_dir: &Path, save_dir: &Path) -> Result<Libretro, String> {
        unsafe {
            #[allow(static_mut_refs)]
            if HOST.is_some() { return Err("only one libretro core per player".into()); }
            let lib = crate::sdl::open_lib(&core.to_string_lossy());
            if lib.is_null() { return Err(format!("could not load the core {}", core.display())); }
            let api = Api::load(lib)?;
            if (api.retro_api_version)() != RETRO_API_VERSION { return Err("the core speaks another libretro version".into()); }
            let cs = |p: &Path| CString::new(p.to_string_lossy().as_bytes()).unwrap();
            let _ = std::fs::create_dir_all(save_dir);
            // the options changed on the pause menu, kept per core in the data folder
            let user_opt = save_dir.join(format!("{}.opt", core.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()));
            HOST = Some(Host {
                frame: vec![], w: 0, h: 0, pixel: 0, audio: Vec::with_capacity(8192), core_rate: 44100.0, resample_pos: 0.0, last: (0.0, 0.0),
                buttons: 0, analog: [0; 4], system_dir: cs(system_dir), save_dir: cs(save_dir), core_path: cs(core),
                vars: options_for(core, system, &user_opt), vars_changed: false, defs: vec![], user_opt: Some(user_opt.clone()), maps: vec![], render: true, shutdown: false, fast: false,
                hw: None, hw_reset: None, hw_destroy: None, hw_fbo: 0, hw_proc: None, hw_frame: false,
            });
            (api.retro_set_environment)(env_cb);
            (api.retro_set_video_refresh)(video_cb);
            (api.retro_set_audio_sample)(audio_sample_cb);
            (api.retro_set_audio_sample_batch)(audio_batch_cb);
            (api.retro_set_input_poll)(input_poll_cb);
            (api.retro_set_input_state)(input_state_cb);
            (api.retro_init)();
            let mut info: SystemInfo = std::mem::zeroed();
            (api.retro_get_system_info)(&mut info);
            let name = format!("{} {}", cstr(info.library_name), cstr(info.library_version));
            let cpath = cs(path);
            let game = GameInfo { path: cpath.as_ptr(), data: if info.need_fullpath { std::ptr::null() } else { rom.as_ptr() as *const c_void }, size: if info.need_fullpath { 0 } else { rom.len() }, meta: std::ptr::null() };
            if !(api.retro_load_game)(&game) {
                (api.retro_deinit)();
                return Err(format!("{name} could not load this game"));
            }
            let mut av: SystemAvInfo = std::mem::zeroed();
            (api.retro_get_system_av_info)(&mut av);
            let h = host();
            h.core_rate = av.timing.sample_rate;
            h.w = av.geometry.base_width as usize; h.h = av.geometry.base_height as usize;
            if let Some(hw) = h.hw.as_mut() { hw.max_w = av.geometry.max_width.max(av.geometry.base_width); hw.max_h = av.geometry.max_height.max(av.geometry.base_height); eprintln!("the core renders with the GPU: {hw:?}"); }
            h.frame = vec![0; h.w.max(1) * h.h.max(1) * 4];
            (api.retro_set_controller_port_device)(0, RETRO_DEVICE_JOYPAD);
            (api.retro_set_controller_port_device)(1, RETRO_DEVICE_JOYPAD);
            let fps = if av.timing.fps > 1.0 { av.timing.fps } else if (api.retro_get_region)() == RETRO_REGION_PAL { 50.0 } else { 60.0 };
            eprintln!("{name}: {}x{} at {fps:.2} fps, sound {} Hz", h.w, h.h, h.core_rate);
            // the ROM stays alive for the core's whole life (cores keep the pointer)
            std::mem::forget(rom);
            Ok(Libretro { api, fps, system: system.to_string(), name, ra_console: ra_console(system), save: vec![], state_buf: vec![] })
        }
    }
    pub fn core_name(&self) -> &str { &self.name }
    fn ram(&self) -> (*mut u8, usize) {
        unsafe { let p = (self.api.retro_get_memory_data)(RETRO_MEMORY_SYSTEM_RAM) as *mut u8; let n = (self.api.retro_get_memory_size)(RETRO_MEMORY_SYSTEM_RAM); (p, if p.is_null() { 0 } else { n }) }
    }
    fn mem_at(&self, addr: u32) -> Option<*mut u8> {
        unsafe {
            let h = host();
            for (start, len, ptr) in &h.maps { if (addr as usize) >= *start && (addr as usize) < start + len { return Some(ptr.add(addr as usize - start)); } }
            let (p, n) = self.ram();
            if (addr as usize) < n { Some(p.add(addr as usize)) } else { None }
        }
    }
}

impl Drop for Libretro {
    fn drop(&mut self) { unsafe { (self.api.retro_unload_game)(); (self.api.retro_deinit)(); } }
}

impl Core for Libretro {
    fn run_frame(&mut self) { unsafe { (self.api.retro_run)(); } }
    fn framebuffer(&self) -> &[u8] { unsafe { &host().frame } }
    fn width(&self) -> usize { unsafe { host().w } }
    fn height(&self) -> usize { unsafe { host().h } }
    fn set_buttons(&mut self, buttons: u32) { unsafe { host().buttons = buttons; } }
    fn take_audio(&mut self, out: &mut Vec<f32>) { unsafe { out.append(&mut host().audio); } }
    fn save_ram(&self) -> &[u8] {
        unsafe {
            let p = (self.api.retro_get_memory_data)(RETRO_MEMORY_SAVE_RAM) as *const u8;
            let n = (self.api.retro_get_memory_size)(RETRO_MEMORY_SAVE_RAM);
            if p.is_null() || n == 0 { return &[]; }
            std::slice::from_raw_parts(p, n)
        }
    }
    fn load_save_ram(&mut self, data: &[u8]) {
        unsafe {
            let p = (self.api.retro_get_memory_data)(RETRO_MEMORY_SAVE_RAM) as *mut u8;
            let n = (self.api.retro_get_memory_size)(RETRO_MEMORY_SAVE_RAM);
            if p.is_null() || n == 0 || data.is_empty() { return; }
            let k = n.min(data.len());
            std::ptr::copy_nonoverlapping(data.as_ptr(), p, k);
            self.save = data[..k].to_vec();
        }
    }
    fn fps(&self) -> f64 { self.fps }
    fn set_render(&mut self, on: bool) { unsafe { host().render = on; } }
    fn save_state(&self) -> Vec<u8> {
        unsafe {
            let n = (self.api.retro_serialize_size)();
            if n == 0 { return vec![]; }
            let mut v = vec![0u8; n];
            if (self.api.retro_serialize)(v.as_mut_ptr() as *mut c_void, n) { v } else { vec![] }
        }
    }
    fn load_state(&mut self, data: &[u8]) -> bool {
        if data.is_empty() { return false; }
        unsafe { (self.api.retro_unserialize)(data.as_ptr() as *const c_void, data.len()) }
    }
    fn peek(&self, addr: u32) -> Option<u8> { self.mem_at(addr).map(|p| unsafe { *p }) }
    fn poke(&mut self, addr: u32, val: u8) { if let Some(p) = self.mem_at(addr) { unsafe { *p = val; } } }
    fn ra_console(&self) -> u32 { self.ra_console }
    fn set_cheat_codes(&mut self, codes: &[(bool, String)]) {
        unsafe {
            (self.api.retro_cheat_reset)();
            for (i, (on, code)) in codes.iter().enumerate() {
                if let Ok(c) = CString::new(code.trim()) { (self.api.retro_cheat_set)(i as c_uint, *on, c.as_ptr()); }
            }
        }
    }
    fn debug(&self) -> String { let _ = &self.state_buf; format!("{} ({})", self.name, self.system) }
}
