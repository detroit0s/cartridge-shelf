//! What the player draws with: RGBA textures copied to rectangles of the window, filled rectangles,
//! and a present. Two canvases: SDL's renderer (our own cores, software-rendering libretro cores)
//! and OpenGL ES 2 (`--gl`, and always when a libretro core renders with the GPU: its framebuffer's
//! texture is then one more texture to copy).

use crate::gl;
use crate::sdl::{self, Rect, Sdl, P};
use std::ffi::c_void;

/// A texture: SDL's pointer or GL's id.
pub type Tex = usize;

pub trait Canvas {
    fn output_size(&mut self) -> (i32, i32);
    /// A streaming RGBA texture of this size.
    fn texture(&mut self, w: i32, h: i32) -> Tex;
    fn update(&mut self, t: Tex, pixels: &[u8], pitch: i32);
    fn destroy(&mut self, t: Tex);
    fn clear(&mut self);
    /// The whole texture to `dst` (None: the whole window). `smooth`: bilinear; `blend`: alpha;
    /// `flip`: the texture's rows run bottom to top (a GL framebuffer).
    fn copy(&mut self, t: Tex, dst: Option<Rect>, smooth: bool, blend: bool, flip: bool);
    fn fill(&mut self, r: Rect, rgba: [u8; 4]);
    fn present(&mut self);
    /// The window's pixels (RGBA, top row first), for tests.
    fn read_back(&mut self) -> (i32, i32, Vec<u8>);
    /// Only the GL canvas has one: the OpenGL function loader and the framebuffer a libretro core
    /// renders into.
    fn gl(&mut self) -> Option<&mut GlCanvas> { None }
}

// ---------------------------------------------------------------- SDL's renderer
pub struct SdlCanvas { pub sdl: Sdl, pub ren: P, pub win: P }

impl Canvas for SdlCanvas {
    fn output_size(&mut self) -> (i32, i32) { let (mut w, mut h) = (0, 0); unsafe { (self.sdl.GetRendererOutputSize)(self.ren, &mut w, &mut h); } (w, h) }
    fn texture(&mut self, w: i32, h: i32) -> Tex {
        let t = unsafe { (self.sdl.CreateTexture)(self.ren, sdl::PIXELFORMAT_RGBA32, sdl::TEXTUREACCESS_STREAMING, w, h) };
        t as usize as Tex
    }
    fn update(&mut self, t: Tex, pixels: &[u8], pitch: i32) { unsafe { (self.sdl.UpdateTexture)(t as P, std::ptr::null(), pixels.as_ptr() as *const c_void, pitch); } }
    fn destroy(&mut self, t: Tex) { unsafe { (self.sdl.DestroyTexture)(t as P); } }
    fn clear(&mut self) { unsafe { (self.sdl.SetRenderDrawColor)(self.ren, 0, 0, 0, 255); (self.sdl.RenderClear)(self.ren); } }
    fn copy(&mut self, t: Tex, dst: Option<Rect>, smooth: bool, blend: bool, flip: bool) {
        unsafe {
            let p = t as P;
            (self.sdl.SetTextureScaleMode)(p, if smooth { sdl::SCALEMODE_LINEAR } else { sdl::SCALEMODE_NEAREST });
            (self.sdl.SetTextureBlendMode)(p, if blend { sdl::BLENDMODE_BLEND } else { sdl::BLENDMODE_NONE });
            let d = dst.as_ref().map(|r| r as *const Rect as *const c_void).unwrap_or(std::ptr::null());
            if flip { (self.sdl.RenderCopyEx)(self.ren, p, std::ptr::null(), d, 0.0, std::ptr::null(), sdl::FLIP_VERTICAL); }
            else { (self.sdl.RenderCopy)(self.ren, p, std::ptr::null(), d); }
        }
    }
    fn fill(&mut self, r: Rect, [cr, cg, cb, ca]: [u8; 4]) {
        unsafe { (self.sdl.SetRenderDrawBlendMode)(self.ren, if ca < 255 { sdl::BLENDMODE_BLEND } else { sdl::BLENDMODE_NONE }); (self.sdl.SetRenderDrawColor)(self.ren, cr, cg, cb, ca); (self.sdl.RenderFillRect)(self.ren, &r); (self.sdl.SetRenderDrawColor)(self.ren, 0, 0, 0, 255); }
    }
    fn present(&mut self) { unsafe { (self.sdl.RenderPresent)(self.ren); } }
    fn read_back(&mut self) -> (i32, i32, Vec<u8>) {
        let (w, h) = self.output_size();
        let mut v = vec![0u8; (w * h * 4) as usize];
        unsafe { (self.sdl.RenderReadPixels)(self.ren, std::ptr::null(), sdl::PIXELFORMAT_RGBA32, v.as_mut_ptr() as *mut c_void, w * 4); }
        (w, h, v)
    }
}

// ---------------------------------------------------------------- OpenGL ES 2
/// A framebuffer a libretro core renders into: colour texture, optional depth / stencil.
pub struct Fbo { pub id: u32, pub tex: u32, pub rb: u32, pub w: i32, pub h: i32 }

pub struct GlCanvas {
    pub sdl: Sdl, pub win: P, pub ctx: P, pub gl: gl::Gl,
    prog: u32, a_pos: i32, a_uv: i32, u_tint: i32, vbo: u32, vao: u32, white: u32,
    sizes: std::collections::HashMap<u32, (i32, i32)>,
    pub fbo: Option<Fbo>,
}

impl GlCanvas {
    /// The context must be current on the window.
    pub fn new(sdl: Sdl, win: P, ctx: P) -> Result<GlCanvas, String> {
        let gl = gl::Gl::load(&|n| sdl.proc_address(n))?;
        eprintln!("OpenGL: {} ({})", gl.string(gl::VERSION), gl.string(gl::RENDERER));
        unsafe {
            let mut vao = 0;
            if let (Some(g), Some(b)) = (gl.GenVertexArrays, gl.BindVertexArray) { g(1, &mut vao); b(vao); }
            let vs = "#version 100\nattribute vec2 pos; attribute vec2 uv; varying vec2 v; void main() { v = uv; gl_Position = vec4(pos, 0.0, 1.0); }";
            let fs = "#version 100\nprecision mediump float; uniform sampler2D tex; uniform vec4 tint; varying vec2 v; void main() { gl_FragColor = texture2D(tex, v) * tint; }";
            let prog = gl.program(vs, fs)?;
            let (a_pos, a_uv, u_tint) = (gl.attrib(prog, "pos"), gl.attrib(prog, "uv"), gl.uniform(prog, "tint"));
            (gl.UseProgram)(prog);
            (gl.Uniform1i)(gl.uniform(prog, "tex"), 0);
            let mut vbo = 0; (gl.GenBuffers)(1, &mut vbo);
            let mut white = 0; (gl.GenTextures)(1, &mut white);
            (gl.BindTexture)(gl::TEXTURE_2D, white);
            (gl.TexImage2D)(gl::TEXTURE_2D, 0, gl::RGBA as i32, 1, 1, 0, gl::RGBA, gl::UNSIGNED_BYTE, [255u8; 4].as_ptr() as *const c_void);
            (gl.TexParameteri)(gl::TEXTURE_2D, gl::TEXTURE_MIN_FILTER, gl::NEAREST); (gl.TexParameteri)(gl::TEXTURE_2D, gl::TEXTURE_MAG_FILTER, gl::NEAREST);
            (gl.PixelStorei)(gl::UNPACK_ALIGNMENT, 1); (gl.PixelStorei)(gl::PACK_ALIGNMENT, 1);
            Ok(GlCanvas { sdl, win, ctx, gl, prog, a_pos, a_uv, u_tint, vbo, vao, white, sizes: Default::default(), fbo: None })
        }
    }
    /// Back to our own state after a core drew (it may have changed anything).
    fn restore(&mut self) {
        let (w, h) = self.output_size();
        let gl = &self.gl;
        unsafe {
            (gl.BindFramebuffer)(gl::FRAMEBUFFER, 0);
            (gl.Viewport)(0, 0, w, h);
            (gl.Disable)(gl::DEPTH_TEST); (gl.Disable)(gl::CULL_FACE); (gl.Disable)(gl::SCISSOR_TEST); (gl.Disable)(gl::STENCIL_TEST);
            (gl.DepthMask)(1); (gl.ColorMask)(1, 1, 1, 1);
            (gl.BlendFunc)(gl::SRC_ALPHA, gl::ONE_MINUS_SRC_ALPHA);
            (gl.UseProgram)(self.prog);
            if let Some(b) = gl.BindVertexArray { b(self.vao); }
            (gl.BindBuffer)(gl::ARRAY_BUFFER, self.vbo);
            (gl.ActiveTexture)(gl::TEXTURE0);
            (gl.PixelStorei)(gl::UNPACK_ALIGNMENT, 1);
        }
    }
    /// `uv`: the part of the texture to draw (u0, v0, u1, v1); `flip`: v0 at the bottom.
    fn quad(&mut self, tex: u32, uv: [f32; 4], dst: Rect, smooth: bool, blend: bool, flip: bool, tint: [f32; 4]) {
        let (ow, oh) = self.output_size();
        let gl = &self.gl;
        let x0 = dst.x as f32 / ow as f32 * 2.0 - 1.0; let x1 = (dst.x + dst.w) as f32 / ow as f32 * 2.0 - 1.0;
        let y0 = 1.0 - dst.y as f32 / oh as f32 * 2.0; let y1 = 1.0 - (dst.y + dst.h) as f32 / oh as f32 * 2.0;
        let [u0, v0, u1, v1] = uv;
        let (t0, t1) = if flip { (v1, v0) } else { (v0, v1) };
        let v: [f32; 16] = [x0, y0, u0, t0, x1, y0, u1, t0, x0, y1, u0, t1, x1, y1, u1, t1];
        unsafe {
            (gl.BindTexture)(gl::TEXTURE_2D, tex);
            let f = if smooth { gl::LINEAR } else { gl::NEAREST };
            (gl.TexParameteri)(gl::TEXTURE_2D, gl::TEXTURE_MIN_FILTER, f); (gl.TexParameteri)(gl::TEXTURE_2D, gl::TEXTURE_MAG_FILTER, f);
            (gl.TexParameteri)(gl::TEXTURE_2D, gl::TEXTURE_WRAP_S, gl::CLAMP_TO_EDGE); (gl.TexParameteri)(gl::TEXTURE_2D, gl::TEXTURE_WRAP_T, gl::CLAMP_TO_EDGE);
            if blend { (gl.Enable)(gl::BLEND); } else { (gl.Disable)(gl::BLEND); }
            (gl.Uniform4f)(self.u_tint, tint[0], tint[1], tint[2], tint[3]);
            (gl.BindBuffer)(gl::ARRAY_BUFFER, self.vbo);
            (gl.BufferData)(gl::ARRAY_BUFFER, 64, v.as_ptr() as *const c_void, gl::STREAM_DRAW);
            (gl.VertexAttribPointer)(self.a_pos as u32, 2, gl::FLOAT, 0, 16, std::ptr::null());
            (gl.VertexAttribPointer)(self.a_uv as u32, 2, gl::FLOAT, 0, 16, 8 as *const c_void);
            (gl.EnableVertexAttribArray)(self.a_pos as u32); (gl.EnableVertexAttribArray)(self.a_uv as u32);
            (gl.DrawArrays)(gl::TRIANGLE_STRIP, 0, 4);
        }
    }
    /// The core's picture: the `w` x `h` part of the framebuffer it drew into, to `dst`.
    pub fn copy_fbo(&mut self, w: i32, h: i32, dst: Rect, smooth: bool, flip: bool) {
        let Some(f) = &self.fbo else { return };
        let (tex, uv) = (f.tex, [0.0, 0.0, (w as f32 / f.w as f32).min(1.0), (h as f32 / f.h as f32).min(1.0)]);
        self.quad(tex, uv, dst, smooth, false, flip, [1.0; 4]);
    }
    /// A framebuffer of this size for a core to render into (replaces the previous one).
    pub fn make_fbo(&mut self, w: i32, h: i32, depth: bool, stencil: bool) -> Result<u32, String> {
        self.drop_fbo();
        let gl = &self.gl;
        unsafe {
            let (mut id, mut tex, mut rb) = (0, 0, 0);
            (gl.GenTextures)(1, &mut tex);
            (gl.BindTexture)(gl::TEXTURE_2D, tex);
            (gl.TexImage2D)(gl::TEXTURE_2D, 0, gl::RGBA as i32, w, h, 0, gl::RGBA, gl::UNSIGNED_BYTE, std::ptr::null());
            (gl.TexParameteri)(gl::TEXTURE_2D, gl::TEXTURE_MIN_FILTER, gl::LINEAR); (gl.TexParameteri)(gl::TEXTURE_2D, gl::TEXTURE_MAG_FILTER, gl::LINEAR);
            (gl.TexParameteri)(gl::TEXTURE_2D, gl::TEXTURE_WRAP_S, gl::CLAMP_TO_EDGE); (gl.TexParameteri)(gl::TEXTURE_2D, gl::TEXTURE_WRAP_T, gl::CLAMP_TO_EDGE);
            (gl.GenFramebuffers)(1, &mut id);
            (gl.BindFramebuffer)(gl::FRAMEBUFFER, id);
            (gl.FramebufferTexture2D)(gl::FRAMEBUFFER, gl::COLOR_ATTACHMENT0, gl::TEXTURE_2D, tex, 0);
            if depth || stencil {
                (gl.GenRenderbuffers)(1, &mut rb);
                (gl.BindRenderbuffer)(gl::RENDERBUFFER, rb);
                (gl.RenderbufferStorage)(gl::RENDERBUFFER, if stencil { gl::DEPTH24_STENCIL8 } else { gl::DEPTH_COMPONENT16 }, w, h);
                (gl.FramebufferRenderbuffer)(gl::FRAMEBUFFER, gl::DEPTH_ATTACHMENT, gl::RENDERBUFFER, rb);
                if stencil { (gl.FramebufferRenderbuffer)(gl::FRAMEBUFFER, gl::STENCIL_ATTACHMENT, gl::RENDERBUFFER, rb); }
            }
            let st = (gl.CheckFramebufferStatus)(gl::FRAMEBUFFER);
            (gl.ClearColor)(0.0, 0.0, 0.0, 1.0); (gl.Clear)(gl::COLOR_BUFFER_BIT);
            (gl.BindFramebuffer)(gl::FRAMEBUFFER, 0);
            if st != gl::FRAMEBUFFER_COMPLETE { return Err(format!("the core's framebuffer is incomplete (status {st:#x})")); }
            self.fbo = Some(Fbo { id, tex, rb, w, h });
            Ok(id)
        }
    }
    pub fn drop_fbo(&mut self) {
        if let Some(f) = self.fbo.take() {
            let gl = &self.gl;
            unsafe { (gl.DeleteFramebuffers)(1, &f.id); (gl.DeleteTextures)(1, &f.tex); if f.rb != 0 { (gl.DeleteRenderbuffers)(1, &f.rb); } }
        }
    }
    /// The top-left `w` × `h` of the core's framebuffer as RGBA, top row first (screenshots).
    pub fn read_fbo(&mut self, w: i32, h: i32) -> Vec<u8> {
        let Some(f) = &self.fbo else { return vec![] };
        let (w, h) = (w.min(f.w), h.min(f.h));
        let mut v = vec![0u8; (w * h * 4) as usize];
        unsafe {
            (self.gl.BindFramebuffer)(gl::FRAMEBUFFER, f.id);
            (self.gl.ReadPixels)(0, 0, w, h, gl::RGBA, gl::UNSIGNED_BYTE, v.as_mut_ptr() as *mut c_void);
            (self.gl.BindFramebuffer)(gl::FRAMEBUFFER, 0);
        }
        v
    }
}

impl Canvas for GlCanvas {
    fn output_size(&mut self) -> (i32, i32) { let (mut w, mut h) = (0, 0); unsafe { (self.sdl.GL_GetDrawableSize)(self.win, &mut w, &mut h); } (w.max(1), h.max(1)) }
    fn texture(&mut self, w: i32, h: i32) -> Tex {
        let gl = &self.gl;
        let mut t = 0;
        unsafe {
            (gl.GenTextures)(1, &mut t);
            (gl.BindTexture)(gl::TEXTURE_2D, t);
            (gl.TexImage2D)(gl::TEXTURE_2D, 0, gl::RGBA as i32, w, h, 0, gl::RGBA, gl::UNSIGNED_BYTE, std::ptr::null());
        }
        self.sizes.insert(t, (w, h));
        t as Tex
    }
    fn update(&mut self, t: Tex, pixels: &[u8], pitch: i32) {
        let t = t as u32;
        let Some(&(w, h)) = self.sizes.get(&t) else { return };
        let gl = &self.gl;
        unsafe {
            (gl.BindTexture)(gl::TEXTURE_2D, t);
            (gl.PixelStorei)(gl::UNPACK_ALIGNMENT, 1);
            if pitch == w * 4 {
                (gl.TexSubImage2D)(gl::TEXTURE_2D, 0, 0, 0, w, h, gl::RGBA, gl::UNSIGNED_BYTE, pixels.as_ptr() as *const c_void);
            } else {
                for y in 0..h { (gl.TexSubImage2D)(gl::TEXTURE_2D, 0, 0, y, w, 1, gl::RGBA, gl::UNSIGNED_BYTE, pixels[(y * pitch) as usize..].as_ptr() as *const c_void); }
            }
        }
    }
    fn destroy(&mut self, t: Tex) { let t = t as u32; unsafe { (self.gl.DeleteTextures)(1, &t); } self.sizes.remove(&t); }
    fn clear(&mut self) { self.restore(); unsafe { (self.gl.ClearColor)(0.0, 0.0, 0.0, 1.0); (self.gl.Clear)(gl::COLOR_BUFFER_BIT); } }
    fn copy(&mut self, t: Tex, dst: Option<Rect>, smooth: bool, blend: bool, flip: bool) {
        let (w, h) = self.output_size();
        let dst = dst.unwrap_or(Rect { x: 0, y: 0, w, h });
        self.quad(t as u32, [0.0, 0.0, 1.0, 1.0], dst, smooth, blend, flip, [1.0; 4]);
    }
    fn fill(&mut self, r: Rect, c: [u8; 4]) {
        let white = self.white;
        self.quad(white, [0.0, 0.0, 1.0, 1.0], r, false, c[3] < 255, false, [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0, c[3] as f32 / 255.0]);
    }
    fn present(&mut self) { unsafe { (self.sdl.GL_SwapWindow)(self.win); } }
    fn read_back(&mut self) -> (i32, i32, Vec<u8>) {
        let (w, h) = self.output_size();
        let mut v = vec![0u8; (w * h * 4) as usize];
        unsafe { (self.gl.Finish)(); (self.gl.ReadPixels)(0, 0, w, h, gl::RGBA, gl::UNSIGNED_BYTE, v.as_mut_ptr() as *mut c_void); }
        // GL reads bottom row first
        let row = (w * 4) as usize;
        let mut out = vec![0u8; v.len()];
        for y in 0..h as usize { out[y * row..(y + 1) * row].copy_from_slice(&v[(h as usize - 1 - y) * row..(h as usize - y) * row]); }
        (w, h, out)
    }
    fn gl(&mut self) -> Option<&mut GlCanvas> { Some(self) }
}
