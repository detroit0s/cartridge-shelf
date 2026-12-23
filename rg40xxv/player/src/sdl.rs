//! The few SDL2 functions the player needs, loaded at run time from libSDL2-2.0.so.0
//! (no SDL development files are needed to build, which keeps the arm64 cross-build simple).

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
pub fn open_lib(name: &str) -> *mut c_void {
    let c = CString::new(name).unwrap();
    #[cfg(not(windows))]
    unsafe { dlopen(c.as_ptr(), 2) }
    #[cfg(windows)]
    unsafe { LoadLibraryA(c.as_ptr()) }
}
pub fn sym(lib: *mut c_void, name: &str) -> *mut c_void {
    let c = CString::new(name).unwrap();
    #[cfg(not(windows))]
    unsafe { dlsym(lib, c.as_ptr()) }
    #[cfg(windows)]
    unsafe { GetProcAddress(lib, c.as_ptr()) }
}

pub type P = *mut c_void;

#[repr(C)]
pub struct AudioSpec {
    pub freq: c_int,
    pub format: u16,
    pub channels: u8,
    pub silence: u8,
    pub samples: u16,
    pub padding: u16,
    pub size: u32,
    pub callback: P,
    pub userdata: P,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Rect { pub x: c_int, pub y: c_int, pub w: c_int, pub h: c_int }

pub const INIT_VIDEO: u32 = 0x20;
pub const INIT_AUDIO: u32 = 0x10;
pub const WINDOW_FULLSCREEN_DESKTOP: u32 = 0x1001;
pub const WINDOW_SHOWN: u32 = 0x4;
pub const POS_UNDEFINED: c_int = 0x1FFF_0000;
pub const RENDERER_ACCELERATED: u32 = 0x2;
pub const RENDERER_SOFTWARE: u32 = 0x1;
pub const PIXELFORMAT_RGBA32: u32 = 0x1676_2004; // ABGR8888 = bytes R,G,B,A on little-endian
pub const TEXTUREACCESS_STREAMING: c_int = 1;
pub const BLENDMODE_NONE: c_int = 0;
pub const BLENDMODE_BLEND: c_int = 1;
pub const FLIP_VERTICAL: c_int = 2;
pub const WINDOW_OPENGL: u32 = 0x2;
// SDL_GLattr
pub const GL_DEPTH_SIZE: c_int = 6; pub const GL_DOUBLEBUFFER: c_int = 5; pub const GL_STENCIL_SIZE: c_int = 7;
pub const GL_CONTEXT_MAJOR_VERSION: c_int = 17; pub const GL_CONTEXT_MINOR_VERSION: c_int = 18;
pub const GL_CONTEXT_PROFILE_MASK: c_int = 21;
pub const GL_CONTEXT_PROFILE_CORE: c_int = 1; pub const GL_CONTEXT_PROFILE_COMPATIBILITY: c_int = 2; pub const GL_CONTEXT_PROFILE_ES: c_int = 4;
pub const SCALEMODE_NEAREST: c_int = 0;
pub const SCALEMODE_LINEAR: c_int = 1;
pub const AUDIO_F32: u16 = 0x8120;
pub const EV_QUIT: u32 = 0x100;
pub const EV_KEYDOWN: u32 = 0x300;
pub const EV_KEYUP: u32 = 0x301;
pub const EV_MOUSEMOTION: u32 = 0x400;
pub const EV_MOUSEBUTTONDOWN: u32 = 0x401;
pub const EV_MOUSEBUTTONUP: u32 = 0x402;

macro_rules! api {
    ($($name:ident : fn($($a:ty),*) $(-> $r:ty)?;)*) => {
        #[allow(non_snake_case)]
        #[derive(Clone)]
        pub struct Sdl { $(pub $name: unsafe extern "C" fn($($a),*) $(-> $r)?,)* }
        impl Sdl {
            pub fn load() -> Result<Sdl, String> {
                let lib = ["libSDL2-2.0.so.0", "libSDL2.so", "SDL2.dll"].iter().find_map(|n| { let h = open_lib(n); (!h.is_null()).then_some(h) }).ok_or("SDL2 is not installed (libSDL2-2.0.so.0 / SDL2.dll)")?;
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
    CreateWindow: fn(*const c_char, c_int, c_int, c_int, c_int, u32) -> P;
    CreateRenderer: fn(P, c_int, u32) -> P;
    RenderSetLogicalSize: fn(P, c_int, c_int) -> c_int;
    RenderSetIntegerScale: fn(P, c_int) -> c_int;
    SetRenderDrawColor: fn(P, u8, u8, u8, u8) -> c_int;
    CreateTexture: fn(P, u32, c_int, c_int, c_int) -> P;
    DestroyTexture: fn(P);
    UpdateTexture: fn(P, *const c_void, *const c_void, c_int) -> c_int;
    RenderClear: fn(P) -> c_int;
    RenderCopy: fn(P, P, *const c_void, *const c_void) -> c_int;
    RenderCopyEx: fn(P, P, *const c_void, *const c_void, f64, *const c_void, c_int) -> c_int;
    RenderReadPixels: fn(P, *const c_void, u32, *mut c_void, c_int) -> c_int;
    SetRenderDrawBlendMode: fn(P, c_int) -> c_int;
    DestroyRenderer: fn(P);
    DestroyWindow: fn(P);
    GL_SetAttribute: fn(c_int, c_int) -> c_int;
    GL_CreateContext: fn(P) -> P;
    GL_DeleteContext: fn(P);
    GL_MakeCurrent: fn(P, P) -> c_int;
    GL_GetProcAddress: fn(*const c_char) -> P;
    GL_SetSwapInterval: fn(c_int) -> c_int;
    GL_SwapWindow: fn(P);
    GL_GetDrawableSize: fn(P, *mut c_int, *mut c_int);
    RenderPresent: fn(P);
    RenderFillRect: fn(P, *const Rect) -> c_int;
    SetTextureBlendMode: fn(P, c_int) -> c_int;
    SetTextureAlphaMod: fn(P, u8) -> c_int;
    SetTextureScaleMode: fn(P, c_int) -> c_int;
    GetRendererOutputSize: fn(P, *mut c_int, *mut c_int) -> c_int;
    PollEvent: fn(*mut u8) -> c_int;
    OpenAudioDevice: fn(*const c_char, c_int, *const AudioSpec, *mut AudioSpec, c_int) -> u32;
    PauseAudioDevice: fn(u32, c_int);
    QueueAudio: fn(u32, *const c_void, u32) -> c_int;
    GetQueuedAudioSize: fn(u32) -> u32;
    ClearQueuedAudio: fn(u32);
}

impl Sdl {
    pub fn error(&self) -> String {
        unsafe { CStr::from_ptr((self.GetError)()).to_string_lossy().into_owned() }
    }
    pub fn hint(&self, k: &str, v: &str) {
        let (k, v) = (CString::new(k).unwrap(), CString::new(v).unwrap());
        unsafe { (self.SetHint)(k.as_ptr(), v.as_ptr()) };
    }
    pub fn proc_address(&self, name: &str) -> *mut c_void {
        let c = CString::new(name).unwrap();
        unsafe { (self.GL_GetProcAddress)(c.as_ptr()) }
    }
}
