//! SDL2, loaded at run time (libSDL2-2.0.so.0 on Linux, SDL2.dll on Windows), with the OpenGL
//! context functions. No SDL development files are needed to build.

use std::ffi::{c_char, c_int, c_void, CStr, CString};

#[cfg(not(windows))]
extern "C" {
    fn dlopen(file: *const c_char, flags: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
}
#[cfg(windows)]
extern "system" {
    fn LoadLibraryA(name: *const c_char) -> *mut c_void;
    fn GetProcAddress(module: *mut c_void, name: *const c_char) -> *mut c_void;
}

fn open_lib(names: &[&str]) -> Option<*mut c_void> {
    names.iter().find_map(|n| {
        let c = CString::new(*n).unwrap();
        #[cfg(not(windows))]
        let h = unsafe { dlopen(c.as_ptr(), 2) };
        #[cfg(windows)]
        let h = unsafe { LoadLibraryA(c.as_ptr()) };
        (!h.is_null()).then_some(h)
    })
}
fn sym(lib: *mut c_void, name: &str) -> *mut c_void {
    let c = CString::new(name).unwrap();
    #[cfg(not(windows))]
    unsafe { dlsym(lib, c.as_ptr()) }
    #[cfg(windows)]
    unsafe { GetProcAddress(lib, c.as_ptr()) }
}

pub type P = *mut c_void;

#[repr(C)]
pub struct AudioSpec {
    pub freq: c_int, pub format: u16, pub channels: u8, pub silence: u8, pub samples: u16, pub padding: u16, pub size: u32,
    pub callback: P, pub userdata: P,
}

pub const INIT_VIDEO: u32 = 0x20;
pub const INIT_AUDIO: u32 = 0x10;
pub const INIT_GAMECONTROLLER: u32 = 0x2000;
pub const WINDOW_FULLSCREEN_DESKTOP: u32 = 0x1001;
pub const WINDOW_OPENGL: u32 = 0x2;
pub const WINDOW_SHOWN: u32 = 0x4;
pub const WINDOW_RESIZABLE: u32 = 0x20;
pub const POS_CENTERED: c_int = 0x2FFF_0000;
pub const EV_QUIT: u32 = 0x100;
pub const EV_KEYDOWN: u32 = 0x300;
pub const EV_KEYUP: u32 = 0x301;
pub const EV_CONTROLLERAXIS: u32 = 0x650;
pub const EV_CONTROLLERBUTTONDOWN: u32 = 0x651;
pub const EV_CONTROLLERBUTTONUP: u32 = 0x652;
pub const EV_CONTROLLERDEVICEADDED: u32 = 0x653;
// SDL_GLattr
pub const GL_RED_SIZE: c_int = 0; pub const GL_GREEN_SIZE: c_int = 1; pub const GL_BLUE_SIZE: c_int = 2; pub const GL_ALPHA_SIZE: c_int = 3;
pub const GL_DEPTH_SIZE: c_int = 6; pub const GL_DOUBLEBUFFER: c_int = 5;
pub const GL_CONTEXT_MAJOR_VERSION: c_int = 17; pub const GL_CONTEXT_MINOR_VERSION: c_int = 18;
pub const GL_CONTEXT_PROFILE_MASK: c_int = 21;
pub const GL_CONTEXT_PROFILE_COMPATIBILITY: c_int = 2; pub const GL_CONTEXT_PROFILE_ES: c_int = 4;

macro_rules! api {
    ($($name:ident : fn($($a:ty),*) $(-> $r:ty)?;)*) => {
        #[allow(non_snake_case)]
        pub struct Sdl { $(pub $name: unsafe extern "C" fn($($a),*) $(-> $r)?,)* }
        impl Sdl {
            pub fn load() -> Result<Sdl, String> {
                let lib = open_lib(&["libSDL2-2.0.so.0", "libSDL2.so", "SDL2.dll"]).ok_or("SDL2 is not installed (libSDL2-2.0.so.0 / SDL2.dll)")?;
                Ok(Sdl { $($name: unsafe {
                    let f = sym(lib, concat!("SDL_", stringify!($name)));
                    if f.is_null() { return Err(format!("SDL2 has no SDL_{}", stringify!($name))); }
                    std::mem::transmute::<*mut c_void, unsafe extern "C" fn($($a),*) $(-> $r)?>(f)
                },)* })
            }
        }
    };
}

api! {
    Init: fn(u32) -> c_int;
    Quit: fn();
    GetError: fn() -> *const c_char;
    SetHint: fn(*const c_char, *const c_char) -> c_int;
    ShowCursor: fn(c_int) -> c_int;
    GetTicks: fn() -> u32;
    Delay: fn(u32);
    CreateWindow: fn(*const c_char, c_int, c_int, c_int, c_int, u32) -> P;
    GL_SetAttribute: fn(c_int, c_int) -> c_int;
    GL_CreateContext: fn(P) -> P;
    GL_DeleteContext: fn(P);
    GL_MakeCurrent: fn(P, P) -> c_int;
    GL_GetProcAddress: fn(*const c_char) -> P;
    GL_SetSwapInterval: fn(c_int) -> c_int;
    GL_SwapWindow: fn(P);
    GL_GetDrawableSize: fn(P, *mut c_int, *mut c_int);
    PollEvent: fn(*mut u8) -> c_int;
    OpenAudioDevice: fn(*const c_char, c_int, *const AudioSpec, *mut AudioSpec, c_int) -> u32;
    PauseAudioDevice: fn(u32, c_int);
    QueueAudio: fn(u32, *const c_void, u32) -> c_int;
    GetQueuedAudioSize: fn(u32) -> u32;
    GameControllerOpen: fn(c_int) -> P;
}

impl Sdl {
    pub fn error(&self) -> String { unsafe { CStr::from_ptr((self.GetError)()).to_string_lossy().into_owned() } }
    pub fn hint(&self, k: &str, v: &str) {
        let (k, v) = (CString::new(k).unwrap(), CString::new(v).unwrap());
        unsafe { (self.SetHint)(k.as_ptr(), v.as_ptr()) };
    }
    pub fn proc_address(&self, name: &str) -> P {
        let c = CString::new(name).unwrap();
        unsafe { (self.GL_GetProcAddress)(c.as_ptr()) }
    }
}

/// One SDL event, decoded as far as this program needs.
pub enum Event { Quit, Key { scancode: i32, down: bool, repeat: bool }, PadButton { button: u8, down: bool }, PadAxis { axis: u8, value: i16 }, PadAdded(i32), Other }

pub fn decode(ev: &[u8; 64]) -> Event {
    let kind = u32::from_ne_bytes(ev[0..4].try_into().unwrap());
    match kind {
        EV_QUIT => Event::Quit,
        EV_KEYDOWN | EV_KEYUP => Event::Key {
            scancode: i32::from_ne_bytes(ev[16..20].try_into().unwrap()),
            down: kind == EV_KEYDOWN,
            repeat: ev[13] != 0,
        },
        EV_CONTROLLERBUTTONDOWN | EV_CONTROLLERBUTTONUP => Event::PadButton { button: ev[12], down: kind == EV_CONTROLLERBUTTONDOWN },
        EV_CONTROLLERAXIS => Event::PadAxis { axis: ev[12], value: i16::from_ne_bytes([ev[16], ev[17]]) },
        EV_CONTROLLERDEVICEADDED => Event::PadAdded(i32::from_ne_bytes(ev[8..12].try_into().unwrap())),
        _ => Event::Other,
    }
}
