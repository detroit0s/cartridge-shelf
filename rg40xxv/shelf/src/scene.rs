//! The 3D room, as on the PC: game cases standing on a shelf (the cover on the lid, which opens on
//! the selected one to show the cartridge inside), the consoles row below, the floor of the chosen
//! room theme, the game's artwork fading in behind, and the insert animation when a game starts.

use crate::backend::{Backend, Game};
use crate::math::{approach, ease_in_out, lerp, v3, M4, V3};
use crate::mesh;
use crate::render::{rgb, Lights, Mesh, Renderer, Texture};
use std::collections::HashMap;
use std::sync::mpsc::{channel, Receiver};

// ---------------------------------------------------------------- shapes
const CASE_W: f32 = 3.6 * 0.58;
const CASE_H: f32 = 5.0 * 0.58;
const CASE_D: f32 = 0.62 * 0.58;
const SHELF_Y: f32 = 0.75;
const CONSOLE_Z: f32 = 4.2;
/// The consoles row drawn smaller than the models are: it is a selector under the shelf, not the show.
const CONSOLE_SCALE: f32 = 0.8;
const FLOOR_Y: f32 = -1.2;
const SPACING: f32 = 2.5;

/// Cartridge shapes (units: 1 = about 10 cm). label: x, y, w, h from the top-left of the front face.
struct Shape { w: f32, h: f32, d: f32, r: f32, label: [f32; 4], disc: bool }
fn shape(system: &str) -> Shape {
    let u = 1.0 / 160.0;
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
        "wii" | "wiiu" | "psx" | "ps2" | "segacd" | "pcecd" | "dc" => Shape { w: 300.0 * u, h: 300.0 * u, d: 4.0 * u, r: 0.0, label: [0.0; 4], disc: true },
        "sms" => s(300.0, 260.0, 26.0, 8.0, [30.0, 40.0, 240.0, 180.0]),
        "gg" | "ngp" | "ws" | "lynx" => s(180.0, 160.0, 14.0, 6.0, [16.0, 26.0, 148.0, 110.0]),
        "32x" | "a26" | "a78" => s(280.0, 300.0, 28.0, 10.0, [28.0, 36.0, 224.0, 200.0]),
        "pce" => s(180.0, 220.0, 8.0, 4.0, [18.0, 30.0, 144.0, 150.0]),
        "neogeo" | "arcade" => s(320.0, 300.0, 36.0, 10.0, [30.0, 40.0, 260.0, 200.0]),
        "vb" => s(250.0, 300.0, 24.0, 10.0, [26.0, 40.0, 198.0, 220.0]),
        _ => s(240.0, 340.0, 28.0, 14.0, [30.0, 40.0, 180.0, 270.0]),
    }
}

fn shell_color(key: Option<&str>, system: &str) -> (V3, f32) {
    let k = key.unwrap_or(match system { "gb" | "nes" | "nds" | "gc" | "wii" | "wiiu" => "grey", "snes" => "lightgrey", "gba" | "md" | "n64" | "gbc" | "sms" | "gg" | "32x" | "neogeo" | "arcade" | "ngp" | "a26" | "a78" | "lynx" => "charcoal", "vb" => "red", _ => "white" });
    match k {
        "lightgrey" => (rgb(0xc3c2c9), 1.0), "charcoal" => (rgb(0x35363b), 1.0), "red" => (rgb(0xb8302d), 1.0), "blue" => (rgb(0x2e5db6), 1.0),
        "green" => (rgb(0x3d8a48), 1.0), "gold" => (rgb(0xc9a23a), 1.0), "white" => (rgb(0xe2dfd6), 1.0),
        "smoke" => (rgb(0x373746), 0.78), "grape" => (rgb(0x7648be), 0.78), "lime" => (rgb(0x5abe46), 0.78),
        _ => (rgb(0x9b9aa0), 1.0),
    }
}

// ---------------------------------------------------------------- room themes
pub struct Theme { pub bg: V3, pub wall: V3, pub lights: Lights, pub floor_gloss: f32 }
pub fn theme(name: &str) -> Theme {
    let l = |col: u32, sky: u32, ground: u32, rim: u32| Lights { dir: v3(0.35, 0.8, 0.75).norm(), col: rgb(col), sky: rgb(sky), ground: rgb(ground), rim: rgb(rim) };
    match name {
        "bedroom" => Theme { bg: rgb(0x1a1210), wall: rgb(0x3a2a22), lights: l(0xffd9a8, 0xffe6c8, 0x3a2618, 0xffa040), floor_gloss: 0.5 },
        "arcade" => Theme { bg: rgb(0x08040f), wall: rgb(0x130a24), lights: l(0xf0e0ff, 0xb08cff, 0x200a30, 0x2fe0ff), floor_gloss: 0.3 },
        "night" => Theme { bg: rgb(0x04050c), wall: rgb(0x0b0e1c), lights: l(0xa8c0ff, 0x7f9cff, 0x0a0c1c, 0x3050c0), floor_gloss: 0.4 },
        _ => Theme { bg: rgb(0x07060f), wall: rgb(0x120b22), lights: l(0xfff1dc, 0xcfd8ff, 0x2a1830, 0xff4f7b), floor_gloss: 0.6 },
    }
}

/// The floor tile of a theme, 128 x 128 RGBA, like the PC's canvas patterns.
fn floor_tile(name: &str) -> Vec<u8> {
    let n = 128usize;
    let mut px = vec![0u8; n * n * 4];
    for y in 0..n { for x in 0..n {
        let c: [u8; 4] = match name {
            "bedroom" => {
                let board = if y < 64 { 0 } else { 1 };
                let base: [i32; 3] = if board == 0 { [0x64, 0x42, 0x2a] } else { [0x5a, 0x3a, 0x22] };
                let grain = (((x as f32 * 0.19 + (y as f32 * 0.7).sin() * 2.0).sin() * 0.5 + 0.5) * 18.0) as i32;
                let seam = y % 64 >= 62 || (board == 0 && (30..32).contains(&x)) || (board == 1 && (95..97).contains(&x));
                if seam { [20, 10, 4, 255] } else { [(base[0] - grain).max(0) as u8, (base[1] - grain).max(0) as u8, (base[2] - grain / 2).max(0) as u8, 255] }
            }
            "arcade" => {
                let mut c = [0x12u8, 0x0a, 0x24, 255];
                let cols = [[0xffu8, 0x3e, 0xa5], [0x36, 0xe0, 0xff], [0xff, 0xe1, 0x4a], [0x8a, 0x5c, 0xff]];
                for k in 0..9usize {
                    let (cx, cy) = (((k * 97) % 128) as i32, ((k * 61 + 30) % 128) as i32);
                    let (dx, dy) = (x as i32 - cx, y as i32 - cy);
                    let d2 = dx * dx + dy * dy;
                    let hit = if k % 3 == 0 { (28..52).contains(&d2) } else if k % 3 == 1 { dy.abs() < 2 && dx.abs() < 7 } else { (dx - dy).abs() < 2 && dx.abs() < 7 };
                    if hit { let col = cols[k % 4]; c = [col[0] / 2 + 0x09, col[1] / 2 + 0x05, col[2] / 2 + 0x12, 255]; }
                }
                c
            }
            "night" => if x < 5 || y < 5 { [40, 55, 95, 255] } else { [0x07, 0x0b, 0x18, 255] },
            _ => if x < 5 || y < 5 { [0xff, 0x4f, 0x7b, 255] } else { [0x0b, 0x0a, 0x14, 255] },
        };
        let i = (y * n + x) * 4; px[i..i + 4].copy_from_slice(&c);
    } }
    px
}

// ---------------------------------------------------------------- console models (original, stylised)
pub struct ConsoleModel { parts: Vec<(Mesh, V3, [f32; 4], f32)>, pub slot: V3, custom: Option<(Vec<(Mesh, Option<usize>, [f32; 4], f32)>, Vec<Option<Texture>>)> }
/// A `models/<system>.glb` being read on a thread (None when none exists or it can't be used).
type ModelRx = Receiver<Option<crate::gltf::Loaded>>;
/// A model read from the card, being handed to the GPU over several frames.
struct Staging { sys: String, images: Vec<Option<(u32, u32, Vec<u8>)>>, parts: Vec<crate::gltf::Part>, slot: [f32; 3], texs: Vec<Option<Texture>>, meshes: Vec<(Mesh, Option<usize>, [f32; 4], f32)>, part: usize, chunk: usize }

fn console_model(r: &Renderer, system: &str) -> ConsoleModel {
    let g = &r.g;
    let bx = |w: f32, h: f32, d: f32, rr: f32| Mesh::upload(g, &mesh::rounded_box(w, h, d, rr));
    let plain = |w: f32, h: f32, d: f32| Mesh::upload(g, &mesh::boxm(w, h, d));
    let grey = [0.63, 0.63, 0.66, 1.0]; let light = [0.78, 0.78, 0.8, 1.0]; let dark = [0.12, 0.12, 0.14, 1.0]; let black = [0.03, 0.03, 0.04, 1.0];
    let red = [0.8, 0.15, 0.15, 1.0]; let screen = [0.35, 0.45, 0.3, 1.0];
    let mut p: Vec<(Mesh, V3, [f32; 4], f32)> = vec![];
    let slot = match system {
        "nes" => { p.push((bx(2.4, 0.7, 1.8, 0.05), v3(0.0, 0.0, 0.0), grey, 0.3)); p.push((plain(1.6, 0.25, 0.1), v3(-0.2, 0.3, 0.9), dark, 0.0)); p.push((plain(0.5, 0.12, 0.05), v3(0.85, 0.2, 0.92), red, 0.2)); v3(-0.2, 0.42, 0.6) }
        "snes" => { p.push((bx(2.3, 0.6, 1.9, 0.18), v3(0.0, 0.0, 0.0), light, 0.3)); p.push((plain(0.9, 0.08, 0.5), v3(0.0, 0.6, -0.2), dark, 0.0)); p.push((plain(0.3, 0.1, 0.12), v3(-0.7, 0.3, 0.95), [0.5, 0.5, 0.55, 1.0], 0.2)); v3(0.0, 0.62, -0.2) }
        "md" => { p.push((bx(2.3, 0.5, 1.9, 0.3), v3(0.0, 0.0, 0.0), dark, 0.4)); p.push((plain(0.9, 0.06, 0.5), v3(0.0, 0.5, 0.0), black, 0.0)); p.push((plain(0.1, 0.06, 0.1), v3(-0.8, 0.5, 0.6), red, 0.5)); v3(0.0, 0.52, 0.0) }
        "n64" => { p.push((bx(2.2, 0.55, 1.8, 0.35), v3(0.0, 0.0, 0.0), [0.2, 0.2, 0.24, 1.0], 0.3)); p.push((plain(0.8, 0.08, 0.35), v3(0.0, 0.55, -0.1), black, 0.0)); v3(0.0, 0.58, -0.1) }
        "gb" | "gbc" => { let c = if system == "gb" { light } else { [0.55, 0.2, 0.6, 1.0] }; p.push((bx(1.0, 1.7, 0.35, 0.08), v3(0.0, 0.0, 0.0), c, 0.3)); p.push((plain(0.6, 0.55, 0.02), v3(0.0, 1.2, 0.18), screen, 0.6)); p.push((plain(0.3, 0.3, 0.03), v3(-0.25, 0.5, 0.18), dark, 0.0)); p.push((plain(0.14, 0.14, 0.04), v3(0.25, 0.55, 0.18), red, 0.2)); p.push((plain(0.14, 0.14, 0.04), v3(0.42, 0.45, 0.18), red, 0.2)); v3(0.0, 1.72, -0.1) }
        "gba" => { p.push((bx(1.9, 0.85, 0.3, 0.3), v3(0.0, 0.0, 0.0), [0.3, 0.3, 0.55, 1.0], 0.3)); p.push((plain(0.8, 0.55, 0.02), v3(0.0, 0.42, 0.16), screen, 0.6)); p.push((plain(0.3, 0.3, 0.03), v3(-0.65, 0.4, 0.16), dark, 0.0)); p.push((plain(0.14, 0.14, 0.04), v3(0.6, 0.45, 0.16), dark, 0.2)); v3(0.0, 0.87, -0.1) }
        "nds" | "3ds" => { p.push((bx(1.6, 0.35, 0.95, 0.12), v3(0.0, 0.0, 0.0), light, 0.3)); p.push((bx(1.6, 0.12, 0.95, 0.1), v3(0.0, 0.33, -0.45), light, 0.3)); p.push((plain(0.75, 0.55, 0.02), v3(0.0, 0.25, 0.3), screen, 0.6)); v3(0.0, 0.05, -0.5) }
        "gc" => { p.push((bx(1.5, 1.3, 1.5, 0.12), v3(0.0, 0.0, 0.0), [0.35, 0.25, 0.6, 1.0], 0.3)); p.push((plain(0.6, 0.05, 0.6), v3(0.0, 1.3, 0.0), dark, 0.0)); v3(0.0, 1.3, 0.0) }
        // the system apps: a small slab with four coloured tiles, like a home screen
        "__apps" => { p.push((bx(1.5, 0.12, 1.1, 0.06), v3(0.0, 0.0, 0.0), dark, 0.4)); p.push((bx(1.3, 0.06, 0.9, 0.03), v3(0.0, 0.12, 0.0), [0.1, 0.11, 0.16, 1.0], 0.6)); for (i, c) in [[0.25, 0.55, 0.85, 1.0], [0.9, 0.3, 0.35, 1.0], [0.3, 0.75, 0.45, 1.0], [0.9, 0.75, 0.2, 1.0]].iter().enumerate() { p.push((bx(0.42, 0.1, 0.32, 0.04), v3(-0.32 + 0.64 * (i % 2) as f32, 0.2, -0.22 + 0.44 * (i / 2) as f32), *c, 0.5)); } v3(0.0, 1.0, 0.0) }
        "all" => { p.push((bx(1.6, 0.25, 1.2, 0.1), v3(0.0, 0.0, 0.0), dark, 0.3)); for (i, c) in [[0.75, 0.25, 0.3, 1.0], [0.25, 0.55, 0.85, 1.0], [0.9, 0.75, 0.2, 1.0]].iter().enumerate() { p.push((bx(0.9, 0.22, 0.8, 0.04), v3(0.08 * (i as f32 - 1.0), 0.25 + 0.23 * i as f32, 0.0), *c, 0.35)); } v3(0.0, 1.0, 0.0) }
        "wii" | "wiiu" => { p.push((bx(0.5, 2.0, 1.8, 0.08), v3(0.0, 0.0, 0.0), [0.92, 0.92, 0.95, 1.0], 0.5)); p.push((plain(0.06, 1.2, 0.08), v3(0.26, 1.0, 0.3), dark, 0.0)); v3(0.3, 1.0, 0.3) }
        _ => { p.push((bx(1.2, 2.2, 2.0, 0.08), v3(0.0, 0.0, 0.0), [0.15, 0.15, 0.18, 1.0], 0.5)); p.push((plain(0.05, 0.05, 0.05), v3(0.3, 1.6, 1.0), [0.2, 0.8, 1.0, 1.0], 0.0)); v3(0.0, 2.2, 0.5) }
    };
    ConsoleModel { parts: p, slot, custom: None }
}

// ---------------------------------------------------------------- per-game objects
struct Case { cart: Mesh, cart_label: Option<Mesh>, cart_color: V3, cart_alpha: f32, cart_disc: bool, cart_w: f32, cart_h: f32, cart_d: f32, cart_label_pos: V3, lid: f32 }
enum Img { Loading(Receiver<Option<(u32, u32, Vec<u8>)>>), Ready(Texture), None }

pub struct Scene {
    cases: HashMap<String, Case>,
    covers: HashMap<String, Img>,
    heroes: HashMap<String, Img>,
    art: HashMap<String, (Option<String>, Option<String>)>,   // the cover and background files each case was built from
    hero_shown: Option<String>, hero_fade: f32,
    consoles: HashMap<String, ConsoleModel>,
    model_loads: HashMap<String, ModelRx>, model_dirs: Vec<String>, model_queue: Vec<(String, std::path::PathBuf)>,
    systems_for: usize, systems_tick: u32,   // the consoles row was worked out for this many games, and when
    staging: Vec<Staging>,
    floor: Mesh, floor_tex: Texture, floor_theme: String, wall: Mesh, plank: Mesh, pin: Mesh, case_body: Mesh, case_lid: Mesh, case_front: Mesh, backdrop: Mesh,
    plank_look: ([f32; 4], f32), pub shelf_name: String, preview: Option<String>,
    pub pos: f32, pub target: usize, pub time: f32, pub theme: Theme,
    pub cam: V3, cam_look: V3,
    pub play_anim: Option<(f32, usize)>,
    pub dim: f32,
    pub row_focus: bool, pub row_pos: f32, pub row_target: usize, pub row_systems: Vec<String>,
    label_font: fontdue::Font,
}

impl Scene {
    pub fn new(r: &Renderer, font: Vec<u8>) -> Result<Scene, String> {
        let g = &r.g;
        let floor_tex = Texture::rgba(g, 128, 128, &floor_tile("neon"), true);
        let floor = Mesh::upload(g, &mesh::floor_quad(80.0, 80.0, 26.0));
        let wall = Mesh::upload(g, &mesh::front_quad(80.0, 40.0));
        let backdrop = Mesh::upload(g, &mesh::front_quad(2.0, 2.0));
        let plank = Mesh::upload(g, &mesh::rounded_box(60.0, 0.16, 1.6, 0.03));
        let pin = Mesh::upload(g, &mesh::boxm(1.0, 1.0, 1.0));
        let case_body = Mesh::upload(g, &mesh::rounded_box(CASE_W, CASE_H, CASE_D - 0.06, 0.05));
        let case_lid = Mesh::upload(g, &mesh::rounded_box(CASE_W, CASE_H, 0.06, 0.03));
        let case_front = Mesh::upload(g, &mesh::front_quad(CASE_W - 0.1, CASE_H - 0.1));
        let label_font = fontdue::Font::from_bytes(font, fontdue::FontSettings::default()).map_err(|e| e.to_string())?;
        Ok(Scene {
            cases: HashMap::new(), covers: HashMap::new(), heroes: HashMap::new(), art: HashMap::new(), hero_shown: None, hero_fade: 0.0, consoles: HashMap::new(), model_loads: HashMap::new(), model_dirs: vec![], model_queue: vec![], systems_for: usize::MAX, systems_tick: 0, staging: vec![],
            plank_look: ([0.16, 0.12, 0.11, 1.0], 0.25), shelf_name: "wood".into(), preview: None,
            floor, floor_tex, floor_theme: "neon".into(), wall, plank, pin, case_body, case_lid, case_front, backdrop,
            pos: 0.0, target: 0, time: 0.0, theme: theme("neon"), cam: v3(0.0, 1.9, 12.0), cam_look: v3(0.0, 1.4, 0.0),
            play_anim: None, dim: 0.0, row_focus: false, row_pos: 1.0, row_target: 1, row_systems: vec![], label_font,
        })
    }

    pub fn set_theme(&mut self, r: &Renderer, name: &str) {
        if self.floor_theme != name {
            self.floor_theme = name.to_string();
            self.floor_tex.delete(&r.g);
            self.floor_tex = Texture::rgba(&r.g, 128, 128, &floor_tile(name), true);
        }
        self.theme = theme(name);
    }
    /// The plank the games stand on: wood (the default), light oak, brushed metal, or holiday red.
    pub fn set_shelf(&mut self, name: &str) {
        self.plank_look = match name {
            "oak" => ([0.58, 0.42, 0.26, 1.0], 0.35),
            "metal" => ([0.52, 0.55, 0.60, 1.0], 0.85),
            "holiday" => ([0.62, 0.10, 0.12, 1.0], 0.45),
            "black" => ([0.06, 0.06, 0.07, 1.0], 0.7),
            _ => ([0.16, 0.12, 0.11, 1.0], 0.25),
        };
        self.shelf_name = name.to_string();
    }
    /// A picture shown behind the shelf instead of the selected game's artwork (a screenshot being
    /// looked at), by its path under /covers/; None goes back to the artwork.
    pub fn set_preview(&mut self, r: &Renderer, backend: &Backend, path: Option<String>) {
        if self.preview == path { return; }
        if let Some(Img::Ready(t)) = self.heroes.remove("__preview") { t.delete(&r.g); } else { self.heroes.remove("__preview"); }
        if let Some(p) = &path { self.heroes.insert("__preview".into(), Img::Loading(Self::fetch(backend, Some(p.clone()), String::new(), String::new(), self.label_font.clone(), 512, false))); }
        self.preview = path;
    }

    fn fetch(backend: &Backend, file: Option<String>, name: String, sys: String, font: fontdue::Font, max: u32, label: bool) -> Receiver<Option<(u32, u32, Vec<u8>)>> {
        let (tx, rx) = channel();
        let base = backend.base.clone();
        let agent = ureq::AgentBuilder::new().timeout(std::time::Duration::from_secs(20)).build();
        std::thread::spawn(move || {
            let img = file.and_then(|c| {
                // a SteamGridDB thumbnail while browsing art, else one of our files
                let url = if c.starts_with("https://") || c.starts_with("http://") { c } else { format!("{base}/covers/{c}") };
                let res = agent.get(&url).call().ok()?;
                let mut b = Vec::new(); std::io::Read::read_to_end(&mut res.into_reader(), &mut b).ok()?;
                let im = image::load_from_memory(&b).ok()?;
                let im = im.resize(max, max, image::imageops::FilterType::Triangle).to_rgba8();
                Some((im.width(), im.height(), im.into_raw()))
            }).or_else(|| if label { Some(label_image(&font, &name, crate::backend::system_name(&sys))) } else { None });
            let _ = tx.send(img);
        });
        rx
    }

    fn case_for(&mut self, r: &Renderer, backend: &Backend, game: &Game) {
        if self.cases.contains_key(&game.id) { return; }
        let sh = shape(&game.system);
        let (color, alpha) = shell_color(game.color.as_deref(), &game.system);
        let body = if sh.disc { mesh::disc(sh.w / 2.0, sh.d) } else { mesh::rounded_box(sh.w, sh.h, sh.d, sh.r) };
        let cart = Mesh::upload(&r.g, &body);
        let (label, label_pos) = if sh.disc {
            (Some(Mesh::upload(&r.g, &mesh::front_quad(sh.w * 0.98, sh.h * 0.98))), v3(0.0, 0.0, sh.d / 2.0 + 0.003))
        } else {
            let [lx, ly, lw, lh] = sh.label;
            (Some(Mesh::upload(&r.g, &mesh::front_quad(lw, lh))), v3(lx + lw / 2.0 - sh.w / 2.0, sh.h - ly - lh / 2.0, sh.d / 2.0 + 0.004))
        };
        self.cases.insert(game.id.clone(), Case { cart, cart_label: label, cart_color: color, cart_alpha: alpha, cart_disc: sh.disc, cart_w: sh.w, cart_h: sh.h, cart_d: sh.d, cart_label_pos: label_pos, lid: 0.0 });
        self.art.insert(game.id.clone(), (game.cover.clone(), game.hero.clone()));
        self.covers.insert(game.id.clone(), Img::Loading(Self::fetch(backend, game.cover.clone(), game.name.clone(), game.system.clone(), self.label_font.clone(), 256, true)));
        if game.hero.is_some() { self.heroes.insert(game.id.clone(), Img::Loading(Self::fetch(backend, game.hero.clone(), String::new(), String::new(), self.label_font.clone(), 512, false))); }
    }

    /// The library names other art files for this game than the case was built from (a cover picked in the
    /// gallery, a screenshot made the cover): drop the old textures and fetch the new ones.
    fn refresh_art(&mut self, r: &Renderer, backend: &Backend, game: &Game) {
        let key = (game.cover.clone(), game.hero.clone());
        match self.art.get(&game.id) { Some(k) if *k == key => return, None => return, _ => {} }
        if let Some(Img::Ready(t)) = self.covers.remove(&game.id) { t.delete(&r.g); }
        if let Some(Img::Ready(t)) = self.heroes.remove(&game.id) { t.delete(&r.g); }
        self.covers.insert(game.id.clone(), Img::Loading(Self::fetch(backend, game.cover.clone(), game.name.clone(), game.system.clone(), self.label_font.clone(), 256, true)));
        if game.hero.is_some() { self.heroes.insert(game.id.clone(), Img::Loading(Self::fetch(backend, game.hero.clone(), String::new(), String::new(), self.label_font.clone(), 512, false))); }
        self.art.insert(game.id.clone(), key);
    }

    /// The library told us where models may be: (re)start the loads if the folders changed.
    pub fn set_model_dirs(&mut self, dirs: &[String]) {
        if dirs == self.model_dirs.as_slice() { return; }
        self.model_dirs = dirs.to_vec();
        self.model_queue.clear();
        for s in self.row_systems.clone() { self.start_model(&s); }
    }
    /// Queues a console model. They load one at a time: a model from the card can carry 4096-px textures
    /// (64 MB each once decoded), and loading every console at once took 550 MB of the 1 GB and aborted the shelf.
    fn start_model(&mut self, sys: &str) {
        let Some(path) = self.model_dirs.iter().map(|d| std::path::Path::new(d).join(format!("{sys}.glb"))).find(|p| p.exists()) else { return };
        if self.model_queue.iter().any(|(s, _)| s == sys) || self.model_loads.contains_key(sys) { return; }
        self.model_queue.push((sys.to_string(), path));
        self.pump_models();
    }
    fn pump_models(&mut self) {
        if !self.model_loads.is_empty() || self.model_queue.is_empty() { return; }
        let (sys2, path) = self.model_queue.remove(0);
        let (tx, rx) = channel();
        let sys = sys2.clone();
        std::thread::spawn(move || { let t = std::time::Instant::now(); let m = crate::gltf::load(&path, &sys2); eprintln!("model {}: {} in {:.1} s", path.display(), if m.is_some() { "loaded" } else { "not usable" }, t.elapsed().as_secs_f32()); let _ = tx.send(m); });
        self.model_loads.insert(sys, rx);
    }
    fn poll_models(&mut self, r: &Renderer) {
        let mut done = vec![];
        for (sys, rx) in self.model_loads.iter() { if let Ok(m) = rx.try_recv() { done.push((sys.clone(), m)); } }
        for (sys, m) in done {
            self.model_loads.remove(&sys);
            let Some(m) = m else { continue };
            // handed to the GPU a little per frame (a model's textures took half a second in one frame)
            self.staging.push(Staging { sys, images: m.images, parts: m.parts, slot: m.slot, texs: vec![], meshes: vec![], part: 0, chunk: 0 });
        }
        self.pump_staging(r);
        self.pump_models();
    }
    /// One texture or a few mesh chunks of the model being installed, per frame; the console
    /// switches to the model once everything is up.
    fn pump_staging(&mut self, r: &Renderer) {
        let Some(st) = self.staging.first_mut() else { return };
        if st.texs.len() < st.images.len() {
            let i = st.texs.len();
            let t = st.images[i].take().map(|(w, h, px)| Texture::rgba(&r.g, w, h, &px, true));
            st.texs.push(t);
            return;
        }
        let mut budget = 6;
        while st.part < st.parts.len() && budget > 0 {
            let p = &st.parts[st.part];
            if st.chunk < p.chunks.len() { st.meshes.push((Mesh::upload(&r.g, &p.chunks[st.chunk]), p.tex, p.color, p.gloss)); st.chunk += 1; budget -= 1; }
            else { st.part += 1; st.chunk = 0; }
        }
        if st.part < st.parts.len() { return; }
        let st = self.staging.remove(0);
        let Some(cm) = self.consoles.get_mut(&st.sys) else { for (m, ..) in st.meshes { m.delete(&r.g); } for t in st.texs.into_iter().flatten() { t.delete(&r.g); } return };
        if let Some((parts, texs)) = cm.custom.take() { for (mesh, ..) in parts { mesh.delete(&r.g); } for t in texs.into_iter().flatten() { t.delete(&r.g); } }
        cm.custom = Some((st.meshes, st.texs));
        cm.slot = v3(st.slot[0], st.slot[1], st.slot[2]);
    }

    fn poll_images(&mut self, r: &Renderer) {
        // two pictures a frame at most: the rest wait in their channels
        let mut budget = 2;
        for map in [&mut self.covers, &mut self.heroes] {
            let mut ready = vec![];
            for (id, c) in map.iter() { if budget == 0 { break; } if let Img::Loading(rx) = c { if let Ok(img) = rx.try_recv() { ready.push((id.clone(), img)); budget -= 1; } } }
            for (id, img) in ready {
                let c = match img { Some((w, h, px)) => Img::Ready(Texture::rgba(&r.g, w, h, &px, true)), None => Img::None };
                map.insert(id, c);
            }
        }
    }

    /// Where case i sits on the shelf for the current carousel position.
    fn pose(&self, i: usize) -> (V3, f32, f32) {
        let o = i as f32 - self.pos;
        let a = o.abs();
        let near = (1.0 - a).max(0.0);
        let x = o * SPACING + o.signum() * a.min(1.0) * 0.6;
        let z = -(a * 0.22).min(2.5) + near * 0.8;
        let y = SHELF_Y + near * 0.3;
        let ry = (-o * 0.16).clamp(-0.55, 0.55);
        let sc = 1.0 + near * 0.12;
        (v3(x, y, z), ry, sc)
    }

    pub fn update(&mut self, dt: f32, r: &Renderer, backend: &Backend, games: &[Game], all_games: &[Game]) {
        self.time += dt;
        let d = self.target as f32 - self.pos;
        if d.abs() > 0.0005 { self.pos += d * approach(dt, 11.0); } else { self.pos = self.target as f32; }
        let rd = self.row_target as f32 - self.row_pos;
        if rd.abs() > 0.0005 { self.row_pos += rd * approach(dt, 11.0); } else { self.row_pos = self.row_target as f32; }
        if let Some((t, _)) = &mut self.play_anim { *t = (*t + dt / 2.2).min(1.0); }
        // the consoles present in the whole library, in a fixed order
        let order = ["nes", "snes", "md", "n64", "gb", "gbc", "gba", "nds", "3ds", "gc", "wii", "wiiu", "psx", "ps2", "sms", "gg", "segacd", "32x", "pce", "pcecd", "neogeo", "arcade", "ngp", "ws", "vb", "a26", "a78", "lynx", "dc", "psp", "pc"];
        // (worked out once a second, or when the library's size changes: over 1 600 games it costs milliseconds)
        self.systems_tick += 1;
        if self.systems_for != all_games.len() || self.systems_tick % 60 == 1 {
            self.systems_for = all_games.len();
            let mut systems: Vec<String> = order.iter().filter(|s| all_games.iter().any(|g| g.system == **s)).map(|s| s.to_string()).collect();
            for g in all_games { if !systems.contains(&g.system) { systems.push(g.system.clone()); } }
            if all_games.iter().any(|g| g.favorite) { systems.insert(0, "__fav".to_string()); }   // the favourites come first
            if systems != self.row_systems { self.row_systems = systems; self.row_target = self.row_target.min(self.row_systems.len() + 1); }
        }
        if let Some((_, pi)) = self.play_anim {
            if let Some(k) = games.get(pi).and_then(|g| self.row_systems.iter().position(|s| *s == g.system)) { self.row_target = k + 2; }
        }
        if !self.consoles.contains_key("all") { let m = console_model(r, "all"); self.consoles.insert("all".into(), m); }
        if !self.consoles.contains_key("__apps") { let m = console_model(r, "__apps"); self.consoles.insert("__apps".into(), m); }
        for s in self.row_systems.clone() { if !self.consoles.contains_key(&s) { let m = console_model(r, &s); self.consoles.insert(s.clone(), m); self.start_model(&s); } }
        self.poll_models(r);
        // build the cases near the camera, drop the far ones
        let mut keep = std::collections::HashSet::new();
        if !games.is_empty() {
            let lo = (self.pos - 6.0).floor().max(0.0) as usize;
            let hi = ((self.pos + 6.0).ceil().max(0.0) as usize).min(games.len() - 1);
            let lo = lo.min(hi);   // the list may have shrunk under a far-right position
            // one new case a frame, the nearest first: building one (its meshes, its label, the fetch of
            // its pictures) is a few milliseconds, and a scroll brings several into view at once
            let mut near: Vec<usize> = (lo..=hi).collect();
            near.sort_by(|a, b| (*a as f32 - self.pos).abs().partial_cmp(&(*b as f32 - self.pos).abs()).unwrap());
            let mut built = false;
            for i in near {
                let g = &games[i];
                if !self.cases.contains_key(&g.id) { if built { keep.insert(g.id.clone()); continue; } built = true; }
                self.case_for(r, backend, g); self.refresh_art(r, backend, g); keep.insert(g.id.clone());
            }
        }
        let far: Vec<String> = self.cases.keys().filter(|k| !keep.contains(*k)).cloned().collect();
        for k in far {
            if let Some(c) = self.cases.remove(&k) { c.cart.delete(&r.g); if let Some(l) = c.cart_label { l.delete(&r.g); } }
            if let Some(Img::Ready(t)) = self.covers.remove(&k) { t.delete(&r.g); }
            if let Some(Img::Ready(t)) = self.heroes.remove(&k) { t.delete(&r.g); }
            self.art.remove(&k);
        }
        self.poll_images(r);
        // lids: the selected case opens a little; during the insert animation it opens wide, then closes
        let playing = self.play_anim;
        for (i, g) in games.iter().enumerate() {
            if let Some(c) = self.cases.get_mut(&g.id) {
                let want = match playing { Some((t, pi)) if pi == i => if t < 0.55 { 1.3 } else { 0.0 }, Some(_) => 0.0, None => if i == self.target && !self.row_focus { 0.55 } else { 0.0 } };
                c.lid += (want - c.lid) * approach(dt, 7.0);
            }
        }
        // the artwork behind the shelf follows the selection
        let sel_id = if self.preview.is_some() { Some("__preview".to_string()) } else { games.get(self.target).map(|g| g.id.clone()) };
        if sel_id != self.hero_shown { self.hero_fade -= dt * 2.5; if self.hero_fade <= 0.0 { self.hero_fade = 0.0; self.hero_shown = sel_id; } }
        else if self.hero_shown.as_ref().map(|id| matches!(self.heroes.get(id), Some(Img::Ready(_)))).unwrap_or(false) { self.hero_fade = (self.hero_fade + dt * 1.5).min(1.0); }
        // camera
        let (want, look) = match self.play_anim {
            Some((t, _)) => { let k = ease_in_out((t * 1.4).min(1.0)); (v3(0.0, lerp(1.9, 2.4, k), lerp(12.0, 11.5, k)), v3(0.0, lerp(1.4, 0.2, k), lerp(0.0, CONSOLE_Z, k))) }
            None if self.row_focus => (v3(0.0, 1.4, 12.5), v3(0.0, 0.3, 1.5)),
            None => (v3(0.0, 1.9, 12.0), v3(0.0, 1.4, 0.0)),
        };
        self.cam = self.cam.lerp(want, approach(dt, 4.0));
        self.cam_look = self.cam_look.lerp(look, approach(dt, 4.0));
    }

    pub fn draw(&self, r: &Renderer, w: i32, h: i32, games: &[Game]) {
        let th = &self.theme;
        r.begin(w, h, th.bg);
        let aspect = w as f32 / h as f32;
        let fov = 34f32.to_radians() * (1.55f32 / aspect).clamp(1.0, 1.3);
        let proj = M4::perspective(fov, aspect, 0.1, 200.0);
        let view = M4::look_at(self.cam, self.cam_look, v3(0.0, 1.0, 0.0));
        let vp = proj.mul(&view);
        let eye = self.cam;
        let lights = &th.lights;
        // the game's artwork, dim, behind everything
        if let Some(Img::Ready(t)) = self.hero_shown.as_ref().and_then(|id| self.heroes.get(id)) {
            let a = self.hero_fade * (1.0 - self.dim * 0.5);
            let ortho = M4::ortho(-1.0, 1.0, -1.0, 1.0);
            r.draw2(&self.backdrop, &ortho, [0.9 * a, 0.9 * a, 0.92 * a, a], Some(t));
            unsafe { (r.g.Clear)(crate::gl::DEPTH_BUFFER_BIT); }
        }
        // room
        // with artwork behind, the room goes see-through: the wall nearly gone, the floor and the plank thin, so the whole picture shows
        let see = self.hero_fade;
        let wall_a = 1.0 - see * 0.92;
        r.draw3(&self.wall, &M4::translate(v3(0.0, 10.0, -16.0)), &vp, [th.wall.x, th.wall.y, th.wall.z, wall_a], None, 0.0, lights, eye);
        r.draw3(&self.floor, &M4::translate(v3(0.0, FLOOR_Y, 6.0)), &vp, [1.0, 1.0, 1.0, 1.0 - see * 0.62], Some(&self.floor_tex), th.floor_gloss, lights, eye);
        let mut plank = self.plank_look.0; plank[3] *= 1.0 - see * 0.45;
        r.draw3(&self.plank, &M4::translate(v3(0.0, SHELF_Y - 0.17, -0.1)), &vp, plank, None, self.plank_look.1, lights, eye);
        // the consoles row (front, below the shelf)
        // the system apps first, then every game, then the consoles
        let (apps, all) = ("__apps".to_string(), "all".to_string());
        for (k, sys) in [&apps, &all].into_iter().chain(self.row_systems.iter()).enumerate() {
            let Some(m) = self.consoles.get(sys) else { continue };
            let o = k as f32 - self.row_pos;
            let anim = self.play_anim.map(|(t, _)| ease_in_out((t * 1.6).min(1.0))).unwrap_or(0.0);
            let focus = if self.row_focus || anim > 0.0 { (1.0 - o.abs()).max(0.0) * anim.max(if self.row_focus { 1.0 } else { 0.0 }) } else { 0.0 };
            let x = o * 3.0 * CONSOLE_SCALE;
            let s = CONSOLE_SCALE * (1.0 + focus * 0.15);
            let base = M4::translate(v3(x, FLOOR_Y, CONSOLE_Z - focus * 0.6)).mul(&M4::rot_y(-o * 0.1)).mul(&M4::scale(v3(s, s, s)));
            let fade = if self.row_focus { 1.0 } else { 0.75 } * (1.0 - anim * (1.0 - (1.0 - o.abs()).max(0.0)) * 0.8);
            if let Some((parts, texs)) = &m.custom {
                for (mesh_, ti, col, gloss) in parts {
                    let c = [col[0] * fade, col[1] * fade, col[2] * fade, 1.0];
                    r.draw3(mesh_, &base, &vp, c, ti.and_then(|i| texs.get(i)).and_then(|t| t.as_ref()), *gloss, lights, eye);
                }
            } else {
            for (mesh_, off, col, gloss) in &m.parts {
                let c = [col[0] * fade, col[1] * fade, col[2] * fade, 1.0];
                r.draw3(mesh_, &base.mul(&M4::translate(*off)), &vp, c, None, *gloss, lights, eye);
            }
            }
        }
        // cases, far to near
        let mut order: Vec<usize> = (0..games.len()).filter(|&i| (i as f32 - self.pos).abs() < 6.5).collect();
        order.sort_by(|a, b| (*b as f32 - self.pos).abs().partial_cmp(&(*a as f32 - self.pos).abs()).unwrap());
        let case_col = [0.10, 0.10, 0.13];
        for i in order {
            let Some(c) = self.cases.get(&games[i].id) else { continue };
            let (mut p, mut ry, mut sc) = self.pose(i);
            let selected = i == self.target && !self.row_focus;
            let mut alpha = 1.0;
            let mut cart_out: Option<M4> = None;
            if let Some((t, pi)) = self.play_anim {
                if pi == i {
                    let k = ease_in_out((t * 1.6).min(1.0));
                    p = p.add(v3(0.0, 0.0, 1.4 * k)); ry = lerp(ry, 0.0, k); sc = lerp(sc, 1.15, k);
                    // the cartridge leaves the case and flies into the console in front
                    if t > 0.35 {
                        let k2 = ease_in_out(((t - 0.35) / 0.5).clamp(0.0, 1.0));
                        let slot = self.consoles.get(&games[i].system).map(|m| m.slot).unwrap_or(v3(0.0, 0.6, 0.0));
                        let from = v3(p.x, p.y + 0.35, p.z + 0.3);
                        let to = v3(slot.x, FLOOR_Y + slot.y + c.cart_h * 0.5, CONSOLE_Z + slot.z);
                        let mid = from.lerp(to, k2).add(v3(0.0, (k2 * std::f32::consts::PI).sin() * 1.3, 0.0));
                        let drop = ((t - 0.85) / 0.15).clamp(0.0, 1.0);   // the last bit slides down into the slot
                        cart_out = Some(M4::translate(mid.add(v3(0.0, -drop * c.cart_h * 0.6, 0.0))));
                    }
                } else { alpha *= 1.0 - ease_in_out((t * 1.6).min(1.0)) * 0.8; }
            } else if selected {
                p.y += 0.06 + (self.time * 2.2).sin() * 0.05;
                ry += (self.time * 0.8).sin() * 0.05;
            }
            if self.dim > 0.0 && !selected { alpha *= 1.0 - self.dim * 0.55; }
            if self.row_focus { alpha *= 0.6; }
            let model = M4::translate(p).mul(&M4::rot_y(ry)).mul(&M4::scale(v3(sc, sc, sc)));
            // tray
            r.draw3(&self.case_body, &model.mul(&M4::translate(v3(0.0, 0.0, -0.03))), &vp, [case_col[0], case_col[1], case_col[2], alpha], None, 0.35, lights, eye);
            // the cartridge inside (drawn when the lid is open at all)
            if c.lid > 0.02 || cart_out.is_some() {
                let cm = match cart_out { Some(m) => m, None => model.mul(&M4::translate(v3(0.0, 0.35, -CASE_D / 2.0 + 0.1 + c.cart_d / 2.0))) };
                let cm = if c.cart_disc { cm.mul(&M4::translate(v3(0.0, c.cart_h / 2.0, 0.0))) } else { cm };
                let col = if c.cart_disc { [0.85, 0.87, 0.92, c.cart_alpha * alpha] } else { [c.cart_color.x, c.cart_color.y, c.cart_color.z, c.cart_alpha * alpha] };
                r.draw3(&c.cart, &cm, &vp, col, None, if c.cart_disc { 1.2 } else { 0.5 }, lights, eye);
                if let Some(l) = &c.cart_label {
                    let tex = match self.covers.get(&games[i].id) { Some(Img::Ready(t)) => Some(t), _ => None };
                    r.draw3(l, &cm.mul(&M4::translate(c.cart_label_pos)), &vp, [1.0, 1.0, 1.0, alpha], tex, 0.25, lights, eye);
                }
                if !c.cart_disc {
                    let pm = cm.mul(&M4::translate(v3(0.0, 0.02, 0.0))).mul(&M4::scale(v3(c.cart_w * 0.7, 0.04, c.cart_d * 0.5)));
                    r.draw3(&self.pin, &pm, &vp, [0.85, 0.68, 0.25, alpha], None, 1.0, lights, eye);
                }
            }
            // lid, hinged on the left edge, with the cover on its front
            let lid_m = model.mul(&M4::translate(v3(-CASE_W / 2.0, 0.0, CASE_D / 2.0 - 0.03))).mul(&M4::rot_y(-c.lid)).mul(&M4::translate(v3(CASE_W / 2.0, 0.0, 0.0)));
            r.draw3(&self.case_lid, &lid_m, &vp, [case_col[0], case_col[1], case_col[2], alpha], None, 0.35, lights, eye);
            let tex = match self.covers.get(&games[i].id) { Some(Img::Ready(t)) => Some(t), _ => None };
            let cover_m = lid_m.mul(&M4::translate(v3(0.0, CASE_H / 2.0, 0.035)));
            r.draw3(&self.case_front, &cover_m, &vp, [1.0, 1.0, 1.0, alpha], tex, 0.6, lights, eye);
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
            y += px_size as usize + 6;
        }
    };
    draw(sys, 14.0, 26, [230, 225, 240]);
    draw(name, 22.0, 96, [255, 255, 255]);
    (w as u32, h as u32, px)
}
fn hsl(h: f32, s: f32, l: f32) -> (u8, u8, u8) {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s; let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs()); let m = l - c / 2.0;
    let (r, g, b) = match (h / 60.0) as u32 { 0 => (c, x, 0.0), 1 => (x, c, 0.0), 2 => (0.0, c, x), 3 => (0.0, x, c), 4 => (x, 0.0, c), _ => (c, 0.0, x) };
    (((r + m) * 255.0) as u8, ((g + m) * 255.0) as u8, ((b + m) * 255.0) as u8)
}
