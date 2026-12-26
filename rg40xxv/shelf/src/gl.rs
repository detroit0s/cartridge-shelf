//! The OpenGL ES 2.0 functions the renderer uses, fetched through SDL_GL_GetProcAddress.
//! (Desktop OpenGL in compatibility mode offers the same functions, which is how it runs on a PC.)

use std::ffi::{c_char, c_void};

pub type Enum = u32; pub type Uint = u32; pub type Int = i32; pub type Sizei = i32; pub type Float = f32;

pub const DEPTH_BUFFER_BIT: u32 = 0x100; pub const COLOR_BUFFER_BIT: u32 = 0x4000;
pub const TRIANGLES: Enum = 4; pub const UNSIGNED_SHORT: Enum = 0x1403; pub const FLOAT: Enum = 0x1406;
pub const DEPTH_TEST: Enum = 0x0B71; pub const BLEND: Enum = 0x0BE2; pub const CULL_FACE: Enum = 0x0B44;
pub const SRC_ALPHA: Enum = 0x302; pub const ONE_MINUS_SRC_ALPHA: Enum = 0x303;
pub const LEQUAL: Enum = 0x203; pub const BACK: Enum = 0x405;
pub const TEXTURE_2D: Enum = 0x0DE1; pub const TEXTURE0: Enum = 0x84C0;
pub const RGBA: Enum = 0x1908; pub const UNSIGNED_BYTE: Enum = 0x1401;
pub const TEXTURE_MAG_FILTER: Enum = 0x2800; pub const TEXTURE_MIN_FILTER: Enum = 0x2801;
pub const TEXTURE_WRAP_S: Enum = 0x2802; pub const TEXTURE_WRAP_T: Enum = 0x2803;
pub const LINEAR: Int = 0x2601; pub const LINEAR_MIPMAP_LINEAR: Int = 0x2703; pub const CLAMP_TO_EDGE: Int = 0x812F;
pub const ARRAY_BUFFER: Enum = 0x8892; pub const ELEMENT_ARRAY_BUFFER: Enum = 0x8893; pub const STATIC_DRAW: Enum = 0x88E4; pub const STREAM_DRAW: Enum = 0x88E0;
pub const VERTEX_SHADER: Enum = 0x8B31; pub const FRAGMENT_SHADER: Enum = 0x8B30;
pub const COMPILE_STATUS: Enum = 0x8B81; pub const LINK_STATUS: Enum = 0x8B82;
pub const UNPACK_ALIGNMENT: Enum = 0x0CF5; pub const VERSION: Enum = 0x1F02; pub const RENDERER: Enum = 0x1F01;

macro_rules! gl_api {
    ($($name:ident : fn($($a:ty),*) $(-> $r:ty)?;)*) => {
        #[allow(non_snake_case)]
        pub struct Gl { $(pub $name: unsafe extern "system" fn($($a),*) $(-> $r)?,)* }
        impl Gl {
            pub fn load(get: &dyn Fn(&str) -> *mut c_void) -> Result<Gl, String> {
                Ok(Gl { $($name: unsafe {
                    let f = get(concat!("gl", stringify!($name)));
                    if f.is_null() { return Err(format!("OpenGL has no gl{}", stringify!($name))); }
                    std::mem::transmute::<*mut c_void, unsafe extern "system" fn($($a),*) $(-> $r)?>(f)
                },)* })
            }
        }
    };
}

gl_api! {
    GetString: fn(Enum) -> *const u8;
    Enable: fn(Enum); Disable: fn(Enum);
    ClearColor: fn(Float, Float, Float, Float); Clear: fn(u32); Viewport: fn(Int, Int, Sizei, Sizei);
    BlendFunc: fn(Enum, Enum); DepthFunc: fn(Enum); DepthMask: fn(u8); CullFace: fn(Enum);
    CreateShader: fn(Enum) -> Uint; ShaderSource: fn(Uint, Sizei, *const *const c_char, *const Int); CompileShader: fn(Uint);
    GetShaderiv: fn(Uint, Enum, *mut Int); GetShaderInfoLog: fn(Uint, Sizei, *mut Sizei, *mut c_char);
    CreateProgram: fn() -> Uint; AttachShader: fn(Uint, Uint); LinkProgram: fn(Uint); GetProgramiv: fn(Uint, Enum, *mut Int);
    GetProgramInfoLog: fn(Uint, Sizei, *mut Sizei, *mut c_char); UseProgram: fn(Uint);
    GetAttribLocation: fn(Uint, *const c_char) -> Int; GetUniformLocation: fn(Uint, *const c_char) -> Int;
    Uniform1i: fn(Int, Int); Uniform1f: fn(Int, Float); Uniform3f: fn(Int, Float, Float, Float); Uniform4f: fn(Int, Float, Float, Float, Float);
    UniformMatrix4fv: fn(Int, Sizei, u8, *const Float);
    GenBuffers: fn(Sizei, *mut Uint); BindBuffer: fn(Enum, Uint); BufferData: fn(Enum, isize, *const c_void, Enum); DeleteBuffers: fn(Sizei, *const Uint);
    VertexAttribPointer: fn(Uint, Int, Enum, u8, Sizei, *const c_void); EnableVertexAttribArray: fn(Uint);
    DrawElements: fn(Enum, Sizei, Enum, *const c_void);
    GenTextures: fn(Sizei, *mut Uint); BindTexture: fn(Enum, Uint); DeleteTextures: fn(Sizei, *const Uint);
    TexImage2D: fn(Enum, Int, Int, Sizei, Sizei, Int, Enum, Enum, *const c_void); TexSubImage2D: fn(Enum, Int, Int, Int, Sizei, Sizei, Enum, Enum, *const c_void);
    TexParameteri: fn(Enum, Enum, Int); ActiveTexture: fn(Enum); GenerateMipmap: fn(Enum); PixelStorei: fn(Enum, Int);
    ReadPixels: fn(Int, Int, Sizei, Sizei, Enum, Enum, *mut c_void); Finish: fn();
}

impl Gl {
    pub fn string(&self, what: Enum) -> String {
        unsafe { let p = (self.GetString)(what); if p.is_null() { String::new() } else { std::ffi::CStr::from_ptr(p as *const c_char).to_string_lossy().into_owned() } }
    }
    pub fn shader(&self, kind: Enum, src: &str) -> Result<Uint, String> {
        unsafe {
            let s = (self.CreateShader)(kind);
            let c = std::ffi::CString::new(src).unwrap();
            let p = c.as_ptr();
            (self.ShaderSource)(s, 1, &p, std::ptr::null());
            (self.CompileShader)(s);
            let mut ok = 0; (self.GetShaderiv)(s, COMPILE_STATUS, &mut ok);
            if ok == 0 {
                let mut buf = vec![0u8; 2048]; let mut n = 0;
                (self.GetShaderInfoLog)(s, 2048, &mut n, buf.as_mut_ptr() as *mut c_char);
                return Err(format!("shader: {}", String::from_utf8_lossy(&buf[..n.max(0) as usize])));
            }
            Ok(s)
        }
    }
    pub fn program(&self, vs: &str, fs: &str) -> Result<Uint, String> {
        unsafe {
            let p = (self.CreateProgram)();
            (self.AttachShader)(p, self.shader(VERTEX_SHADER, vs)?);
            (self.AttachShader)(p, self.shader(FRAGMENT_SHADER, fs)?);
            (self.LinkProgram)(p);
            let mut ok = 0; (self.GetProgramiv)(p, LINK_STATUS, &mut ok);
            if ok == 0 {
                let mut buf = vec![0u8; 2048]; let mut n = 0;
                (self.GetProgramInfoLog)(p, 2048, &mut n, buf.as_mut_ptr() as *mut c_char);
                return Err(format!("program: {}", String::from_utf8_lossy(&buf[..n.max(0) as usize])));
            }
            Ok(p)
        }
    }
    pub fn uniform(&self, p: Uint, name: &str) -> Int {
        let c = std::ffi::CString::new(name).unwrap();
        unsafe { (self.GetUniformLocation)(p, c.as_ptr()) }
    }
    pub fn attrib(&self, p: Uint, name: &str) -> Int {
        let c = std::ffi::CString::new(name).unwrap();
        unsafe { (self.GetAttribLocation)(p, c.as_ptr()) }
    }
}
