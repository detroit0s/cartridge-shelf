//! Meshes, textures and the two shaders: a lit one for the 3D room and a flat one for the UI.

use crate::gl::{self, Gl};
use crate::math::{M4, V3};
use std::ffi::c_void;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Vertex { pub p: [f32; 3], pub n: [f32; 3], pub uv: [f32; 2] }

pub struct MeshData { pub v: Vec<Vertex>, pub i: Vec<u16> }
impl MeshData {
    pub fn new() -> MeshData { MeshData { v: vec![], i: vec![] } }
    pub fn quad(&mut self, a: V3, b: V3, c: V3, d: V3, n: V3, uv: [[f32; 2]; 4]) {
        let s = self.v.len() as u16;
        for (p, t) in [a, b, c, d].iter().zip(uv) { self.v.push(Vertex { p: [p.x, p.y, p.z], n: [n.x, n.y, n.z], uv: t }); }
        self.i.extend_from_slice(&[s, s + 1, s + 2, s, s + 2, s + 3]);
    }
    pub fn append(&mut self, o: &MeshData, m: &M4) {
        let s = self.v.len() as u16;
        for v in &o.v {
            let p = m.apply(V3 { x: v.p[0], y: v.p[1], z: v.p[2] });
            let n0 = V3 { x: v.n[0], y: v.n[1], z: v.n[2] };
            let n = m.apply(n0).sub(m.apply(V3::default())).norm();
            self.v.push(Vertex { p: [p.x, p.y, p.z], n: [n.x, n.y, n.z], uv: v.uv });
        }
        self.i.extend(o.i.iter().map(|i| i + s));
    }
}

pub struct Mesh { vbo: u32, ibo: u32, count: i32 }

impl Mesh {
    pub fn upload(g: &Gl, d: &MeshData) -> Mesh {
        let mut b = [0u32; 2];
        unsafe {
            (g.GenBuffers)(2, b.as_mut_ptr());
            (g.BindBuffer)(gl::ARRAY_BUFFER, b[0]);
            (g.BufferData)(gl::ARRAY_BUFFER, (d.v.len() * std::mem::size_of::<Vertex>()) as isize, d.v.as_ptr() as *const c_void, gl::STATIC_DRAW);
            (g.BindBuffer)(gl::ELEMENT_ARRAY_BUFFER, b[1]);
            (g.BufferData)(gl::ELEMENT_ARRAY_BUFFER, (d.i.len() * 2) as isize, d.i.as_ptr() as *const c_void, gl::STATIC_DRAW);
        }
        Mesh { vbo: b[0], ibo: b[1], count: d.i.len() as i32 }
    }
    pub fn delete(&self, g: &Gl) { unsafe { (g.DeleteBuffers)(2, [self.vbo, self.ibo].as_ptr()); } }
    /// New contents for a mesh drawn again and again with changing geometry (text): the buffers are
    /// kept and refilled as streaming data, so the driver recycles their memory instead of making
    /// and freeing buffers at every draw.
    pub fn refill(&mut self, g: &Gl, d: &MeshData) {
        unsafe {
            (g.BindBuffer)(gl::ARRAY_BUFFER, self.vbo);
            (g.BufferData)(gl::ARRAY_BUFFER, (d.v.len() * std::mem::size_of::<Vertex>()) as isize, d.v.as_ptr() as *const c_void, gl::STREAM_DRAW);
            (g.BindBuffer)(gl::ELEMENT_ARRAY_BUFFER, self.ibo);
            (g.BufferData)(gl::ELEMENT_ARRAY_BUFFER, (d.i.len() * 2) as isize, d.i.as_ptr() as *const c_void, gl::STREAM_DRAW);
        }
        self.count = d.i.len() as i32;
    }
}

pub struct Texture { pub id: u32, pub w: u32, pub h: u32 }

impl Texture {
    pub fn rgba(g: &Gl, w: u32, h: u32, data: &[u8], mips: bool) -> Texture {
        let mut id = 0;
        unsafe {
            (g.GenTextures)(1, &mut id);
            (g.BindTexture)(gl::TEXTURE_2D, id);
            (g.PixelStorei)(gl::UNPACK_ALIGNMENT, 1);
            (g.TexImage2D)(gl::TEXTURE_2D, 0, gl::RGBA as i32, w as i32, h as i32, 0, gl::RGBA, gl::UNSIGNED_BYTE, data.as_ptr() as *const c_void);
            (g.TexParameteri)(gl::TEXTURE_2D, gl::TEXTURE_WRAP_S, gl::CLAMP_TO_EDGE);
            (g.TexParameteri)(gl::TEXTURE_2D, gl::TEXTURE_WRAP_T, gl::CLAMP_TO_EDGE);
            (g.TexParameteri)(gl::TEXTURE_2D, gl::TEXTURE_MAG_FILTER, gl::LINEAR);
            if mips && w.is_power_of_two() && h.is_power_of_two() {
                (g.TexParameteri)(gl::TEXTURE_2D, gl::TEXTURE_MIN_FILTER, gl::LINEAR_MIPMAP_LINEAR);
                (g.GenerateMipmap)(gl::TEXTURE_2D);
            } else {
                (g.TexParameteri)(gl::TEXTURE_2D, gl::TEXTURE_MIN_FILTER, gl::LINEAR);
            }
        }
        Texture { id, w, h }
    }
    pub fn update(&self, g: &Gl, data: &[u8]) {
        unsafe {
            (g.BindTexture)(gl::TEXTURE_2D, self.id);
            (g.PixelStorei)(gl::UNPACK_ALIGNMENT, 1);
            (g.TexSubImage2D)(gl::TEXTURE_2D, 0, 0, 0, self.w as i32, self.h as i32, gl::RGBA, gl::UNSIGNED_BYTE, data.as_ptr() as *const c_void);
        }
    }
    pub fn delete(&self, g: &Gl) { unsafe { (g.DeleteTextures)(1, &self.id); } }
}

// The lighting is worked out per vertex: the console's GPU (a Mali-G31) manages a few billion
// operations a second, and per-pixel lighting over the wall, floor and cases cost it 20 ms a frame
// (48 fps). The fragment keeps the texture lookup, the tone mapping and the gamma.
const VS: &str = r#"
attribute vec3 aPos; attribute vec3 aNorm; attribute vec2 aUv;
uniform mat4 uMvp; uniform mat4 uModel;
uniform vec3 uLightDir; uniform vec3 uLightCol; uniform vec3 uSkyCol; uniform vec3 uGroundCol; uniform vec3 uRimCol; uniform vec3 uEye;
uniform float uGloss;
varying vec2 vUv; varying vec3 vLit; varying vec3 vAdd;
void main() {
  vUv = aUv;
  vec3 n = normalize((uModel * vec4(aNorm, 0.0)).xyz);
  vec3 p = (uModel * vec4(aPos, 1.0)).xyz;
  float hemi = n.y * 0.5 + 0.5;
  vec3 amb = mix(uGroundCol, uSkyCol, hemi) * 0.26;
  float diff = max(dot(n, uLightDir), 0.0) * 0.9;
  vec3 v = normalize(uEye - p);
  vec3 h = normalize(uLightDir + v);
  float spec = pow(max(dot(n, h), 0.0), 48.0) * uGloss;
  float r = 1.0 - max(dot(n, v), 0.0);
  float rim = r * r * r * r * 0.25;
  vLit = amb + uLightCol * diff;
  vAdd = uLightCol * spec * 0.6 + uRimCol * rim * 0.5;
  gl_Position = uMvp * vec4(aPos, 1.0);
}"#;

const FS: &str = r#"
precision mediump float;
varying vec2 vUv; varying vec3 vLit; varying vec3 vAdd;
uniform sampler2D uTex; uniform float uHasTex; uniform vec4 uColor; uniform float uGamma;
void main() {
  vec4 base = uColor;
  if (uHasTex > 0.5) { vec4 t = texture2D(uTex, vUv); base = vec4(mix(base.rgb, t.rgb, t.a), base.a * t.a); }
  vec3 c = base.rgb * vLit + vAdd;
  c = vec3(1.0) - exp(-c * 1.3);        // soft tone mapping
  gl_FragColor = vec4(pow(c, vec3(uGamma)), base.a);
}"#;

const VS2: &str = r#"
attribute vec3 aPos; attribute vec3 aNorm; attribute vec2 aUv;
uniform mat4 uMvp; varying vec2 vUv;
void main() { vUv = aUv; gl_Position = uMvp * vec4(aPos, 1.0); }"#;
const FS2: &str = r#"
precision mediump float;
varying vec2 vUv; uniform sampler2D uTex; uniform float uHasTex; uniform vec4 uColor;
void main() {
  vec4 c = uColor;
  if (uHasTex > 0.5) c *= texture2D(uTex, vUv);
  gl_FragColor = c;
}"#;

pub struct Lights { pub dir: V3, pub col: V3, pub sky: V3, pub ground: V3, pub rim: V3 }

pub struct Renderer {
    pub g: Gl,
    p3: u32, p2: u32,
    a3: [i32; 3], a2: [i32; 3],
    u3: [i32; 13], u2: [i32; 3],
    pub white: Texture,
}

impl Renderer {
    pub fn new(g: Gl) -> Result<Renderer, String> {
        let p3 = g.program(VS, FS)?;
        let p2 = g.program(VS2, FS2)?;
        let a3 = [g.attrib(p3, "aPos"), g.attrib(p3, "aNorm"), g.attrib(p3, "aUv")];
        let a2 = [g.attrib(p2, "aPos"), g.attrib(p2, "aNorm"), g.attrib(p2, "aUv")];
        let u3 = ["uMvp", "uModel", "uTex", "uHasTex", "uColor", "uLightDir", "uLightCol", "uSkyCol", "uGroundCol", "uRimCol", "uEye", "uGloss", "uGamma"].map(|n| g.uniform(p3, n));
        let u2 = ["uMvp", "uTex", "uHasTex", "uColor"].map(|n| g.uniform(p2, n));
        let u2 = [u2[0], u2[2], u2[3]];
        let white = Texture::rgba(&g, 1, 1, &[255, 255, 255, 255], false);
        unsafe {
            (g.Enable)(gl::DEPTH_TEST); (g.DepthFunc)(gl::LEQUAL);
            (g.Enable)(gl::BLEND); (g.BlendFunc)(gl::SRC_ALPHA, gl::ONE_MINUS_SRC_ALPHA);
            (g.Enable)(gl::CULL_FACE); (g.CullFace)(gl::BACK);
            (g.UseProgram)(p3); (g.Uniform1i)(g.uniform(p3, "uTex"), 0);
            (g.UseProgram)(p2); (g.Uniform1i)(g.uniform(p2, "uTex"), 0);
        }
        Ok(Renderer { g, p3, p2, a3, a2, u3, u2, white })
    }

    /// Some drivers encode the window as sRGB themselves (a mid grey clears to 188, not 128): then the
    /// shader must not apply gamma a second time. Called once after the first clear.
    pub fn set_gamma(&self, driver_srgb: bool) {
        unsafe { (self.g.UseProgram)(self.p3); (self.g.Uniform1f)(self.u3[12], if driver_srgb { 1.0 } else { 1.0 / 2.2 }); }
    }
    pub fn begin(&self, w: i32, h: i32, clear: V3) {
        unsafe {
            (self.g.Viewport)(0, 0, w, h);
            (self.g.ClearColor)(clear.x, clear.y, clear.z, 1.0);
            (self.g.DepthMask)(1);
            (self.g.Clear)(gl::COLOR_BUFFER_BIT | gl::DEPTH_BUFFER_BIT);
        }
    }

    fn bind(&self, m: &Mesh, attrs: &[i32; 3]) {
        let g = &self.g;
        let st = std::mem::size_of::<Vertex>() as i32;
        unsafe {
            (g.BindBuffer)(gl::ARRAY_BUFFER, m.vbo);
            (g.BindBuffer)(gl::ELEMENT_ARRAY_BUFFER, m.ibo);
            for (i, &a) in attrs.iter().enumerate() {
                if a < 0 { continue; }
                let (n, off) = [(3, 0), (3, 12), (2, 24)][i];
                (g.VertexAttribPointer)(a as u32, n, gl::FLOAT, 0, st, off as *const c_void);
                (g.EnableVertexAttribArray)(a as u32);
            }
        }
    }

    /// Lit 3D draw. `tex` None = plain colour; with a texture, the texture's alpha mixes it over the colour.
    pub fn draw3(&self, m: &Mesh, model: &M4, vp: &M4, color: [f32; 4], tex: Option<&Texture>, gloss: f32, lights: &Lights, eye: V3) {
        let g = &self.g;
        let mvp = vp.mul(model);
        unsafe {
            (g.UseProgram)(self.p3);
            (g.UniformMatrix4fv)(self.u3[0], 1, 0, mvp.0.as_ptr());
            (g.UniformMatrix4fv)(self.u3[1], 1, 0, model.0.as_ptr());
            (g.ActiveTexture)(gl::TEXTURE0);
            (g.BindTexture)(gl::TEXTURE_2D, tex.map(|t| t.id).unwrap_or(self.white.id));
            (g.Uniform1f)(self.u3[3], if tex.is_some() { 1.0 } else { 0.0 });
            (g.Uniform4f)(self.u3[4], color[0], color[1], color[2], color[3]);
            (g.Uniform3f)(self.u3[5], lights.dir.x, lights.dir.y, lights.dir.z);
            (g.Uniform3f)(self.u3[6], lights.col.x, lights.col.y, lights.col.z);
            (g.Uniform3f)(self.u3[7], lights.sky.x, lights.sky.y, lights.sky.z);
            (g.Uniform3f)(self.u3[8], lights.ground.x, lights.ground.y, lights.ground.z);
            (g.Uniform3f)(self.u3[9], lights.rim.x, lights.rim.y, lights.rim.z);
            (g.Uniform3f)(self.u3[10], eye.x, eye.y, eye.z);
            (g.Uniform1f)(self.u3[11], gloss);
            (g.DepthMask)(if color[3] < 0.999 { 0 } else { 1 });
            self.bind(m, &self.a3);
            (g.DrawElements)(gl::TRIANGLES, m.count, gl::UNSIGNED_SHORT, std::ptr::null());
            (g.DepthMask)(1);
        }
    }

    /// Flat 2D draw (UI), in pixel coordinates through `proj`.
    pub fn draw2(&self, m: &Mesh, proj: &M4, color: [f32; 4], tex: Option<&Texture>) {
        let g = &self.g;
        unsafe {
            (g.UseProgram)(self.p2);
            (g.Disable)(gl::DEPTH_TEST);
            (g.Disable)(gl::CULL_FACE);
            (g.UniformMatrix4fv)(self.u2[0], 1, 0, proj.0.as_ptr());
            (g.ActiveTexture)(gl::TEXTURE0);
            (g.BindTexture)(gl::TEXTURE_2D, tex.map(|t| t.id).unwrap_or(self.white.id));
            (g.Uniform1f)(self.u2[1], if tex.is_some() { 1.0 } else { 0.0 });
            (g.Uniform4f)(self.u2[2], color[0], color[1], color[2], color[3]);
            self.bind(m, &self.a2);
            (g.DrawElements)(gl::TRIANGLES, m.count, gl::UNSIGNED_SHORT, std::ptr::null());
            (g.Enable)(gl::DEPTH_TEST);
            (g.Enable)(gl::CULL_FACE);
        }
    }
}

/// Colour helpers
pub fn rgb(hex: u32) -> V3 { V3 { x: ((hex >> 16) & 255) as f32 / 255.0, y: ((hex >> 8) & 255) as f32 / 255.0, z: (hex & 255) as f32 / 255.0 } }
pub fn rgba(hex: u32, a: f32) -> [f32; 4] { let c = rgb(hex); [c.x, c.y, c.z, a] }
