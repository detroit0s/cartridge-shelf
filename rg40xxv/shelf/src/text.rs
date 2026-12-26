//! Text: glyphs rasterised with fontdue into one atlas texture, drawn as textured quads.

use crate::gl::Gl;
use crate::math::{v3, M4};
use crate::render::{Mesh, MeshData, Renderer, Texture};
use std::collections::HashMap;

const ATLAS: usize = 1024;

struct Glyph { x: f32, y: f32, w: f32, h: f32, left: f32, top: f32, adv: f32 }

pub struct Font {
    font: fontdue::Font,
    atlas: Texture,
    pixels: Vec<u8>,
    glyphs: HashMap<(char, u32), Glyph>,
    cx: usize, cy: usize, row_h: usize,
    dirty: bool,
    // the quads of each string drawn lately, by text, size and place: most of the shelf's text is the same
    // every frame, and a mesh made once costs nothing after (a string's width comes with it)
    cache: HashMap<(String, u32, i32, i32), (Mesh, f32)>,
    atlas_reset: bool,
}

/// The shelf's own fonts (Press Start 2P for titles, VT323 for text; both SIL OFL), looked for
/// next to the program, in the source tree, or where the image installs them.
pub fn shelf_font(file: &str) -> Option<Vec<u8>> {
    let exe = std::env::current_exe().ok()?;
    let mut dirs: Vec<std::path::PathBuf> = vec![];
    let mut d = exe.parent();
    for _ in 0..4 { if let Some(p) = d { dirs.push(p.join("fonts")); d = p.parent(); } }
    dirs.push("/opt/cartridge-shelf/fonts".into());
    dirs.push("/usr/share/fonts/truetype/cartridge".into());
    dirs.iter().find_map(|p| std::fs::read(p.join(file)).ok())
}

pub fn find_font(prefer_mono: bool) -> Option<Vec<u8>> {
    let mono = ["/usr/share/fonts/truetype/dejavu/DejaVuSansMono-Bold.ttf", "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf", "C:/Windows/Fonts/consolab.ttf", "C:/Windows/Fonts/consola.ttf", "C:/Windows/Fonts/lucon.ttf"];
    let sans = ["/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf", "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf", "C:/Windows/Fonts/segoeuib.ttf", "C:/Windows/Fonts/segoeui.ttf", "C:/Windows/Fonts/arialbd.ttf", "C:/Windows/Fonts/arial.ttf"];
    let list: Vec<&str> = if prefer_mono { mono.iter().chain(sans.iter()).copied().collect() } else { sans.iter().chain(mono.iter()).copied().collect() };
    if let Some(p) = std::env::var_os("CARTRIDGE_FONT") { if let Ok(d) = std::fs::read(p) { return Some(d); } }
    list.iter().find_map(|p| std::fs::read(p).ok())
}

impl Font {
    pub fn new(g: &Gl, data: Vec<u8>) -> Result<Font, String> {
        let font = fontdue::Font::from_bytes(data, fontdue::FontSettings::default()).map_err(|e| e.to_string())?;
        let pixels = vec![0u8; ATLAS * ATLAS * 4];
        let atlas = Texture::rgba(g, ATLAS as u32, ATLAS as u32, &pixels, false);
        Ok(Font { font, atlas, pixels, glyphs: HashMap::new(), cx: 1, cy: 1, row_h: 0, dirty: false, cache: HashMap::new(), atlas_reset: false })
    }

    fn glyph(&mut self, c: char, px: u32) -> &Glyph {
        if !self.glyphs.contains_key(&(c, px)) {
            let (m, bitmap) = self.font.rasterize(c, px as f32);
            if self.cx + m.width + 1 >= ATLAS { self.cx = 1; self.cy += self.row_h + 1; self.row_h = 0; }
            if self.cy + m.height + 1 >= ATLAS { self.cy = 1; self.cx = 1; self.row_h = 0; self.glyphs.clear(); self.atlas_reset = true; }   // atlas full: start over
            for yy in 0..m.height { for xx in 0..m.width {
                let i = ((self.cy + yy) * ATLAS + self.cx + xx) * 4;
                self.pixels[i] = 255; self.pixels[i + 1] = 255; self.pixels[i + 2] = 255; self.pixels[i + 3] = bitmap[yy * m.width + xx];
            } }
            let gph = Glyph { x: self.cx as f32, y: self.cy as f32, w: m.width as f32, h: m.height as f32, left: m.xmin as f32, top: (m.height as i32 + m.ymin) as f32, adv: m.advance_width };
            self.cx += m.width + 1;
            self.row_h = self.row_h.max(m.height);
            self.dirty = true;
            self.glyphs.insert((c, px), gph);
        }
        &self.glyphs[&(c, px)]
    }

    pub fn width(&mut self, text: &str, px: u32) -> f32 { text.chars().map(|c| self.glyph(c, px).adv).sum() }

    /// Cuts `text` to fit `max_w`, with an ellipsis.
    pub fn fit(&mut self, text: &str, px: u32, max_w: f32) -> String {
        if self.width(text, px) <= max_w { return text.to_string(); }
        let mut s: String = text.chars().collect();
        while !s.is_empty() && self.width(&format!("{s}…"), px) > max_w { s.pop(); }
        format!("{}…", s.trim_end())
    }

    /// Word-wraps into lines of at most `max_w`.
    pub fn wrap(&mut self, text: &str, px: u32, max_w: f32) -> Vec<String> {
        let mut out = vec![];
        for para in text.split('\n') {
            let mut line = String::new();
            for w in para.split(' ') {
                let t = if line.is_empty() { w.to_string() } else { format!("{line} {w}") };
                if self.width(&t, px) > max_w && !line.is_empty() { out.push(line); line = w.to_string(); } else { line = t; }
            }
            out.push(line);
        }
        out
    }

    /// Draws text with its top-left at (x, y) in pixels. Returns the width.
    pub fn draw(&mut self, r: &Renderer, proj: &M4, text: &str, x: f32, y: f32, px: u32, color: [f32; 4]) -> f32 {
        // the atlas started over: every cached mesh points at old places in it
        if self.atlas_reset { self.atlas_reset = false; for (_, (m, _)) in self.cache.drain() { m.delete(&r.g); } }
        let key = (text.to_string(), px, (x * 4.0) as i32, (y * 4.0) as i32);
        if let Some((m, w)) = self.cache.get(&key) {
            if self.dirty { self.atlas.update(&r.g, &self.pixels); self.dirty = false; }
            r.draw2(m, proj, color, Some(&self.atlas));
            return *w;
        }
        let mut md = MeshData::new();
        let mut cx = x;
        let base = y + px as f32 * 0.8;
        for c in text.chars() {
            let gl = self.glyph(c, px);
            if gl.w > 0.0 {
                let (x0, y0) = (cx + gl.left, base - gl.top);
                let (u0, v0, u1, v1) = (gl.x / ATLAS as f32, gl.y / ATLAS as f32, (gl.x + gl.w) / ATLAS as f32, (gl.y + gl.h) / ATLAS as f32);
                md.quad(v3(x0, y0 + gl.h, 0.0), v3(x0 + gl.w, y0 + gl.h, 0.0), v3(x0 + gl.w, y0, 0.0), v3(x0, y0, 0.0), v3(0.0, 0.0, 1.0), [[u0, v1], [u1, v1], [u1, v0], [u0, v0]]);
            }
            cx += gl.adv;
        }
        if self.dirty { self.atlas.update(&r.g, &self.pixels); self.dirty = false; }
        if !md.i.is_empty() {
            let m = Mesh::upload(&r.g, &md);
            r.draw2(&m, proj, color, Some(&self.atlas));
            if self.cache.len() >= 768 { for (_, (m, _)) in self.cache.drain() { m.delete(&r.g); } }
            self.cache.insert(key, (m, cx - x));
        }
        cx - x
    }
}
