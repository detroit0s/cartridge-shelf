//! The 3D room: a shelf of cartridges (one shape per console, the cover on the label), the floor,
//! the back wall, the lights of the four room themes, and the camera.

use crate::backend::{Backend, Game};
use crate::math::{approach, ease_in_out, lerp, v3, M4, V3};
use crate::mesh;
use crate::render::{rgb, Lights, Mesh, Renderer, Texture};
use std::collections::HashMap;
use std::sync::mpsc::{channel, Receiver};

/// Cartridge shapes (units: 1 = about 10 cm). label: x, y, w, h from the top-left of the front face.
struct Shape { w: f32, h: f32, d: f32, r: f32, label: [f32; 4], disc: bool }
fn shape(system: &str) -> Shape {
    let u = 1.0 / 115.0;
    let s = |w: f32, h: f32, d: f32, r: f32, l: [f32; 4]| Shape { w: w * u, h: h * u, d: d * u, r: r * u, label: [l[0] * u, l[1] * u, l[2] * u, l[3] * u], disc: false };
    match system {
        "nes" => s(300.0, 330.0, 26.0, 6.0, [32.0, 22.0, 236.0, 196.0]),
        "snes" => s(330.0, 240.0, 30.0, 30.0, [56.0, 26.0, 218.0, 150.0]),
        "md" => s(320.0, 270.0, 30.0, 12.0, [24.0, 58.0, 272.0, 172.0]),
        "gb" | "gbc" => s(200.0, 230.0, 18.0, 6.0, [22.0, 48.0, 156.0, 146.0]),
        "gba" => s(260.0, 160.0, 16.0, 10.0, [24.0, 26.0, 212.0, 108.0]),
        "n64" => s(320.0, 220.0, 32.0, 24.0, [30.0, 48.0, 260.0, 148.0]),
        "nds" | "3ds" => s(170.0, 160.0, 14.0, 8.0, [14.0, 28.0, 142.0, 116.0]),
        "gc" => Shape { w: 210.0 * u, h: 210.0 * u, d: 4.0 * u, r: 0.0, label: [0.0; 4], disc: true },
        "wii" | "wiiu" | "psx" | "ps2" => Shape { w: 300.0 * u, h: 300.0 * u, d: 4.0 * u, r: 0.0, label: [0.0; 4], disc: true },
        _ => s(240.0, 340.0, 28.0, 14.0, [30.0, 40.0, 180.0, 270.0]),
    }
}

fn shell_color(key: Option<&str>, system: &str) -> (V3, f32) {
    let k = key.unwrap_or(match system { "gb" | "gbc" | "nes" | "snes" | "n64" => "grey", "gba" | "md" | "nds" | "3ds" => "charcoal", _ => "white" });
    match k {
        "lightgrey" => (rgb(0xc3c2c9), 1.0), "charcoal" => (rgb(0x35363b), 1.0), "red" => (rgb(0xb8302d), 1.0), "blue" => (rgb(0x2e5db6), 1.0),
        "green" => (rgb(0x3d8a48), 1.0), "gold" => (rgb(0xc9a23a), 1.0), "white" => (rgb(0xe2dfd6), 1.0),
        "smoke" => (rgb(0x373746), 0.78), "grape" => (rgb(0x7648be), 0.78), "lime" => (rgb(0x5abe46), 0.78),
        _ => (rgb(0x9b9aa0), 1.0),
    }
}

pub struct Theme { pub bg: V3, pub floor: V3, pub grid: V3, pub lights: Lights, pub wall: V3 }
pub fn theme(name: &str) -> Theme {
    let l = |dir: V3, col: u32, sky: u32, ground: u32, rim: u32| Lights { dir: dir.norm(), col: rgb(col), sky: rgb(sky), ground: rgb(ground), rim: rgb(rim) };
    match name {
        "bedroom" => Theme { bg: rgb(0x1a1210), floor: rgb(0x4a3326), grid: rgb(0x5c4332), wall: rgb(0x2a1d18), lights: l(v3(0.4, 0.9, 0.8), 0xffd9a8, 0xffe6c8, 0x3a2618, 0xffa040) },
        "arcade" => Theme { bg: rgb(0x08040f), floor: rgb(0x14082a), grid: rgb(0xff2fa0), wall: rgb(0x0c0618), lights: l(v3(0.4, 0.9, 0.8), 0xf0e0ff, 0xb08cff, 0x200a30, 0x2fe0ff) },
        "night" => Theme { bg: rgb(0x05060d), floor: rgb(0x0b0e1c), grid: rgb(0x1c2850), wall: rgb(0x070910), lights: l(v3(0.4, 0.9, 0.8), 0xa8c0ff, 0x7f9cff, 0x0a0c1c, 0x3050c0) },
        _ => Theme { bg: rgb(0x0a0712), floor: rgb(0x150c22), grid: rgb(0x5a2a7a), wall: rgb(0x0f0a1c), lights: l(v3(0.4, 0.9, 0.8), 0xfff1dc, 0xcfd8ff, 0x2a1830, 0xff4f7b) },
    }
}

struct Cart { body: Mesh, label: Option<Mesh>, color: V3, alpha: f32, disc: bool, w: f32, h: f32, d: f32, label_pos: V3 }

enum Cover { Loading(Receiver<Option<(u32, u32, Vec<u8>)>>), Ready(Texture), None }

pub struct Scene {
    bodies: HashMap<String, Cart>,         // one per game id (small: a few hundred vertices)
    covers: HashMap<String, Cover>,
    floor: Mesh, floor_tex: Texture, wall: Mesh, plank: Mesh, pin: Mesh,
    pub pos: f32,                           // animated carousel position
    pub target: usize,
    pub time: f32,
    pub theme: Theme,
    pub cam: V3, cam_look: V3,
    pub play_anim: Option<(f32, usize)>,    // insert animation progress 0..1 and which game
    pub dim: f32,                           // 0..1: everything but the selected cart fades (menus)
    label_font: fontdue::Font,
}

const SPACING: f32 = 2.75;
const SHELF_Y: f32 = 0.0;
const SHELF_Z: f32 = 0.0;

impl Scene {
    pub fn new(r: &Renderer, font: Vec<u8>) -> Result<Scene, String> {
        let g = &r.g;
        // floor: a dark tile texture with a lighter grid line, repeated
        let n = 32usize;
        let mut px = vec![0u8; n * n * 4];
        for y in 0..n { for x in 0..n {
            let line = x < 2 || y < 2;
            let v: u8 = if line { 255 } else { 0 };
            let i = (y * n + x) * 4; px[i] = 255; px[i + 1] = 255; px[i + 2] = 255; px[i + 3] = v;
        } }
        let floor_tex = Texture::rgba(g, n as u32, n as u32, &px, true);
        let floor = Mesh::upload(g, &mesh::floor_quad(80.0, 80.0, 32.0));
        let wall = Mesh::upload(g, &mesh::front_quad(80.0, 40.0));
        let plank = Mesh::upload(g, &mesh::rounded_box(60.0, 0.16, 2.0, 0.03));
        let pin = Mesh::upload(g, &mesh::boxm(1.0, 1.0, 1.0));
        let label_font = fontdue::Font::from_bytes(font, fontdue::FontSettings::default()).map_err(|e| e.to_string())?;
        Ok(Scene {
            bodies: HashMap::new(), covers: HashMap::new(), floor, floor_tex, wall, plank, pin,
            pos: 0.0, target: 0, time: 0.0, theme: theme("neon"), cam: v3(0.0, 1.5, 8.2), cam_look: v3(0.0, 1.0, 0.0),
            play_anim: None, dim: 0.0, label_font,
        })
    }

    pub fn set_theme(&mut self, name: &str) { self.theme = theme(name); }

    fn cart_for(&mut self, r: &Renderer, backend: &Backend, game: &Game) {
        if self.bodies.contains_key(&game.id) { return; }
        let sh = shape(&game.system);
        let (color, alpha) = shell_color(game.color.as_deref(), &game.system);
        let body = if sh.disc { mesh::disc(sh.w / 2.0, sh.d) } else { mesh::rounded_box(sh.w, sh.h, sh.d, sh.r) };
        let body = Mesh::upload(&r.g, &body);
        let (label, label_pos) = if sh.disc {
            (Some(Mesh::upload(&r.g, &mesh::front_quad(sh.w * 0.98, sh.h * 0.98))), v3(0.0, 0.0, sh.d / 2.0 + 0.003))
        } else {
            let [lx, ly, lw, lh] = sh.label;
            (Some(Mesh::upload(&r.g, &mesh::front_quad(lw, lh))), v3(lx + lw / 2.0 - sh.w / 2.0, sh.h - ly - lh / 2.0, sh.d / 2.0 + 0.004))
        };
        self.bodies.insert(game.id.clone(), Cart { body, label, color, alpha, disc: sh.disc, w: sh.w, h: sh.h, d: sh.d, label_pos });
        // the cover: fetched and decoded on a thread, uploaded when it arrives
        let (tx, rx) = channel();
        let (base, cover, name, sys) = (backend.base.clone(), game.cover.clone(), game.name.clone(), game.system.to_string());
        let agent = ureq::AgentBuilder::new().timeout(std::time::Duration::from_secs(20)).build();
        let font = self.label_font.clone();
        std::thread::spawn(move || {
            let img = cover.and_then(|c| {
                let res = agent.get(&format!("{base}/covers/{c}")).call().ok()?;
                let mut b = Vec::new(); std::io::Read::read_to_end(&mut res.into_reader(), &mut b).ok()?;
                let im = image::load_from_memory(&b).ok()?;
                let im = im.resize(256, 256, image::imageops::FilterType::Triangle).to_rgba8();
                Some((im.width(), im.height(), im.into_raw()))
            }).or_else(|| Some(label_image(&font, &name, crate::backend::system_name(&sys))));
            let _ = tx.send(img);
        });
        self.covers.insert(game.id.clone(), Cover::Loading(rx));
    }

    fn poll_covers(&mut self, r: &Renderer) {
        let mut ready = vec![];
        for (id, c) in &self.covers {
            if let Cover::Loading(rx) = c { if let Ok(img) = rx.try_recv() { ready.push((id.clone(), img)); } }
        }
        for (id, img) in ready {
            let c = match img { Some((w, h, px)) => Cover::Ready(Texture::rgba(&r.g, w, h, &px, true)), None => Cover::None };
            self.covers.insert(id, c);
        }
    }

    fn pose(&self, i: usize) -> (V3, f32, f32) {
        let o = i as f32 - self.pos;
        let a = o.abs();
        let near = (1.0 - a).max(0.0);
        let x = o * SPACING + o.signum() * (a.min(1.0)) * 0.9;
        let z = SHELF_Z - (a * 0.25).min(2.0) + near * 1.0;
        let y = SHELF_Y + near * 0.25;
        let ry = (-o * 0.18).clamp(-0.6, 0.6);
        let sc = 1.0 + near * 0.15;
        (v3(x, y, z), ry, sc)
    }

    pub fn update(&mut self, dt: f32, r: &Renderer, backend: &Backend, games: &[Game]) {
        self.time += dt;
        let d = self.target as f32 - self.pos;
        if d.abs() > 0.0005 { self.pos += d * approach(dt, 11.0); } else { self.pos = self.target as f32; }
        if let Some((t, _)) = &mut self.play_anim { *t = (*t + dt / 0.9).min(1.0); }
        // build the carts near the camera, drop the far ones
        let mut keep = std::collections::HashSet::new();
        if !games.is_empty() {
            let lo = (self.pos - 7.0).floor().max(0.0) as usize;
            let hi = ((self.pos + 7.0).ceil().max(0.0) as usize).min(games.len() - 1);
            for g in &games[lo..=hi] { self.cart_for(r, backend, g); keep.insert(g.id.clone()); }
        }
        let far: Vec<String> = self.bodies.keys().filter(|k| !keep.contains(*k)).cloned().collect();
        for k in far {
            if let Some(c) = self.bodies.remove(&k) { c.body.delete(&r.g); if let Some(l) = c.label { l.delete(&r.g); } }
            if let Some(Cover::Ready(t)) = self.covers.remove(&k) { t.delete(&r.g); }
        }
        self.poll_covers(r);
        // camera: eases towards the shelf, or into the selected cart during the insert animation
        let (want, look) = match self.play_anim {
            Some((t, _)) => { let k = ease_in_out(t); (v3(0.0, lerp(1.5, 1.1, k), lerp(8.2, 5.0, k)), v3(0.0, lerp(1.0, 0.6, k), 0.0)) }
            None => (v3(0.0, 1.5, 8.2), v3(0.0, 1.0, 0.0)),
        };
        self.cam = self.cam.lerp(want, approach(dt, 5.0));
        self.cam_look = self.cam_look.lerp(look, approach(dt, 5.0));
    }

    pub fn draw(&self, r: &Renderer, w: i32, h: i32, games: &[Game]) {
        let th = &self.theme;
        r.begin(w, h, th.bg);
        let aspect = w as f32 / h as f32;
        let proj = M4::perspective(34f32.to_radians() * (1.7f32 / aspect).max(1.0).min(1.35), aspect, 0.1, 200.0);
        let view = M4::look_at(self.cam, self.cam_look, v3(0.0, 1.0, 0.0));
        let vp = proj.mul(&view);
        let eye = self.cam;
        let lights = &th.lights;
        // room
        r.draw3(&self.wall, &M4::translate(v3(0.0, 10.0, -14.0)), &vp, [th.wall.x, th.wall.y, th.wall.z, 1.0], None, 0.0, lights, eye);
        r.draw3(&self.floor, &M4::translate(v3(0.0, -1.2, 0.0)), &vp, [th.floor.x, th.floor.y, th.floor.z, 1.0], None, 0.1, lights, eye);
        r.draw3(&self.floor, &M4::translate(v3(0.0, -1.19, 0.0)), &vp, [th.grid.x * 1.6, th.grid.y * 1.6, th.grid.z * 1.6, 1.0], Some(&self.floor_tex), 0.0, lights, eye); // the texture's alpha cuts it to the grid lines
        r.draw3(&self.plank, &M4::translate(v3(0.0, SHELF_Y - 0.17, SHELF_Z - 0.2)), &vp, [0.22, 0.17, 0.14, 1.0], None, 0.2, lights, eye);
        // carts, far to near so the see-through shells blend right
        let mut order: Vec<usize> = (0..games.len()).filter(|&i| (i as f32 - self.pos).abs() < 7.5).collect();
        order.sort_by(|a, b| (*b as f32 - self.pos).abs().partial_cmp(&(*a as f32 - self.pos).abs()).unwrap());
        for i in order {
            let Some(c) = self.bodies.get(&games[i].id) else { continue };
            let (mut p, mut ry, mut sc) = self.pose(i);
            let selected = i == self.target;
            let mut alpha = c.alpha;
            if let Some((t, pi)) = self.play_anim {
                let k = ease_in_out(t);
                if pi == i { p = p.add(v3(0.0, -0.6 * k - 0.0, 2.2 * k)); ry = lerp(ry, 0.0, k); sc = lerp(sc, 1.25, k); alpha *= 1.0 - (t * 1.6 - 0.6).clamp(0.0, 1.0); }
                else { alpha *= 1.0 - k; }
            } else if selected {
                p.y += 0.08 + (self.time * 2.2).sin() * 0.05;
                ry += (self.time * 0.8).sin() * 0.06;
            }
            if self.dim > 0.0 && !selected { alpha *= 1.0 - self.dim * 0.6; }
            if alpha <= 0.01 { continue; }
            let model = M4::translate(p).mul(&M4::rot_y(ry)).mul(&M4::scale(v3(sc, sc, sc)));
            let model = if c.disc { model.mul(&M4::translate(v3(0.0, c.h / 2.0, 0.0))) } else { model };
            let col = if c.disc { [0.85, 0.87, 0.92, alpha] } else { [c.color.x, c.color.y, c.color.z, alpha] };
            r.draw3(&c.body, &model, &vp, col, None, if c.disc { 1.2 } else { 0.5 }, lights, eye);
            if let Some(l) = &c.label {
                let tex = match self.covers.get(&games[i].id) { Some(Cover::Ready(t)) => Some(t), _ => None };
                let lm = model.mul(&M4::translate(c.label_pos));
                let lc = if tex.is_some() { [1.0, 1.0, 1.0, alpha] } else { [0.12, 0.11, 0.14, alpha] };
                r.draw3(l, &lm, &vp, lc, tex, 0.25, lights, eye);
            }
            // gold pins at the bottom edge of cartridges
            if !c.disc {
                let pm = model.mul(&M4::translate(v3(0.0, 0.02, 0.0))).mul(&M4::scale(v3(c.w * 0.7, 0.04, c.d * 0.5)));
                r.draw3(&self.pin, &pm, &vp, [0.85, 0.68, 0.25, alpha], None, 1.0, lights, eye);
            }
        }
    }
}

/// A label for a game without a cover: its name on a coloured card.
fn label_image(font: &fontdue::Font, name: &str, sys: &str) -> (u32, u32, Vec<u8>) {
    let (w, h) = (256usize, 256usize);
    let mut px = vec![0u8; w * h * 4];
    let hue = name.bytes().fold(0u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32)) % 360;
    let (r, g, b) = hsl(hue as f32, 0.45, 0.32);
    for i in 0..w * h { px[i * 4] = r; px[i * 4 + 1] = g; px[i * 4 + 2] = b; px[i * 4 + 3] = 255; }
    let mut draw = |text: &str, px_size: f32, y0: usize, color: [u8; 3]| {
        // word-wrap to the card width
        let mut lines: Vec<String> = vec![]; let mut line = String::new();
        for wd in text.split_whitespace() {
            let t = if line.is_empty() { wd.to_string() } else { format!("{line} {wd}") };
            let tw: f32 = t.chars().map(|c| font.metrics(c, px_size).advance_width).sum();
            if tw > (w - 24) as f32 && !line.is_empty() { lines.push(line); line = wd.to_string(); } else { line = t; }
            if lines.len() == 4 { break; }
        }
        if !line.is_empty() && lines.len() < 4 { lines.push(line); }
        let mut y = y0;
        for l in lines {
            let tw: f32 = l.chars().map(|c| font.metrics(c, px_size).advance_width).sum();
            let mut x = ((w as f32 - tw) / 2.0).max(4.0);
            for c in l.chars() {
                let (m, bm) = font.rasterize(c, px_size);
                for yy in 0..m.height { for xx in 0..m.width {
                    let (sx, sy) = (x as i32 + m.xmin + xx as i32, y as i32 + (px_size as i32 - m.height as i32 - m.ymin) + yy as i32);
                    if sx < 0 || sy < 0 || sx >= w as i32 || sy >= h as i32 { continue; }
                    let a = bm[yy * m.width + xx] as u32; let i = (sy as usize * w + sx as usize) * 4;
                    for k in 0..3 { px[i + k] = ((px[i + k] as u32 * (255 - a) + color[k] as u32 * a) / 255) as u8; }
                } }
                x += m.advance_width;
            }
            y += px_size as usize + 4;
        }
    };
    draw(sys, 18.0, 22, [230, 225, 240]);
    draw(name, 30.0, 92, [255, 255, 255]);
    (w as u32, h as u32, px)
}
fn hsl(h: f32, s: f32, l: f32) -> (u8, u8, u8) {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s; let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs()); let m = l - c / 2.0;
    let (r, g, b) = match (h / 60.0) as u32 { 0 => (c, x, 0.0), 1 => (x, c, 0.0), 2 => (0.0, c, x), 3 => (0.0, x, c), 4 => (x, 0.0, c), _ => (c, 0.0, x) };
    (((r + m) * 255.0) as u8, ((g + m) * 255.0) as u8, ((b + m) * 255.0) as u8)
}
