//! The in-game pause menu (a tap on MENU): resume, save / load state, video settings, quit.
//! Drawn into an RGBA image on the CPU (fontdue), shown as one texture over the paused game.
//! Video settings are kept per game next to the save states (`<prefix>.video`).

use std::path::Path;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Scaling { Pixel, Fit, Stretch }
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Overlay { None, Scanlines, Grid }

#[derive(Clone, Copy, Debug)]
pub struct Video { pub scaling: Scaling, pub smooth: bool, pub overlay: Overlay, pub skip: bool }

impl Video {
    pub fn default_for(system: &str) -> Video {
        // the DS's two stacked screens (256 x 384) only fit a 480-line screen once: "fit" gives 1.25x
        // frame skip (drop drawing, never emulation, when the sound runs late): on for the systems that may not keep up
        Video { scaling: if system == "nds" { Scaling::Fit } else { Scaling::Pixel }, smooth: matches!(system, "gba" | "nds"), overlay: Overlay::None, skip: !matches!(system, "gb" | "gbc" | "nes") }
    }
    pub fn load(prefix: &Path, system: &str) -> Video {
        let mut v = Video::default_for(system);
        let mut p = prefix.as_os_str().to_owned(); p.push(".video");
        if let Ok(t) = std::fs::read_to_string(&p) {
            for line in t.lines() {
                match line.split_once('=') {
                    Some(("scaling", "fit")) => v.scaling = Scaling::Fit, Some(("scaling", "stretch")) => v.scaling = Scaling::Stretch, Some(("scaling", _)) => v.scaling = Scaling::Pixel,
                    Some(("smooth", x)) => v.smooth = x == "1",
                    Some(("overlay", "scanlines")) => v.overlay = Overlay::Scanlines, Some(("overlay", "grid")) => v.overlay = Overlay::Grid, Some(("overlay", _)) => v.overlay = Overlay::None,
                    Some(("skip", x)) => v.skip = x == "1",
                    _ => {}
                }
            }
        }
        v
    }
    pub fn save(&self, prefix: &Path) {
        let mut p = prefix.as_os_str().to_owned(); p.push(".video");
        if let Some(d) = Path::new(&p).parent() { let _ = std::fs::create_dir_all(d); }
        let t = format!("scaling={}\nsmooth={}\noverlay={}\nskip={}\n",
            match self.scaling { Scaling::Pixel => "pixel", Scaling::Fit => "fit", Scaling::Stretch => "stretch" },
            self.smooth as u8,
            match self.overlay { Overlay::None => "none", Overlay::Scanlines => "scanlines", Overlay::Grid => "grid" }, self.skip as u8);
        let _ = std::fs::write(p, t);
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Item { Resume, SaveState, LoadState, Cheats, Buttons, CoreOptions, Screenshot, Scaling, Smooth, Overlay, Skip, Quit }
pub const ITEMS: [Item; 12] = [Item::Resume, Item::SaveState, Item::LoadState, Item::Cheats, Item::Buttons, Item::CoreOptions, Item::Screenshot, Item::Scaling, Item::Smooth, Item::Overlay, Item::Skip, Item::Quit];
/// Where Core options sits in ITEMS (the page returns there).
pub const CORE_OPTIONS_AT: usize = 5;

pub struct Menu { pub sel: usize, pub font: Option<fontdue::Font>, pub pix: Option<fontdue::Font> }

impl Menu {
    pub fn new() -> Menu {
        let find = |names: &[&str]| -> Option<fontdue::Font> {
            let exe = std::env::current_exe().ok()?;
            let mut dirs: Vec<std::path::PathBuf> = vec![];
            let mut d = exe.parent();
            for _ in 0..4 { if let Some(p) = d { dirs.push(p.join("fonts")); dirs.push(p.join("shelf").join("fonts")); d = p.parent(); } }
            dirs.push("/opt/cartridge-shelf/fonts".into());
            for n in names {
                for dir in &dirs { if let Ok(b) = std::fs::read(dir.join(n)) { if let Ok(f) = fontdue::Font::from_bytes(b, fontdue::FontSettings::default()) { return Some(f); } } }
                if let Ok(b) = std::fs::read(n) { if let Ok(f) = fontdue::Font::from_bytes(b, fontdue::FontSettings::default()) { return Some(f); } }
            }
            None
        };
        let font = find(&["VT323-Regular.ttf", "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf", "C:/Windows/Fonts/consola.ttf"]);
        let pix = find(&["PressStart2P-Regular.ttf"]).or_else(|| font.clone());
        Menu { sel: 0, font, pix }
    }

    pub fn labels(&self, v: &Video, has_state: bool, cheats: (usize, usize), remapped: bool, nopts: usize) -> Vec<(String, String)> {
        ITEMS.iter().map(|it| match it {
            Item::Resume => ("Resume".into(), String::new()),
            Item::SaveState => ("Save state".into(), String::new()),
            Item::LoadState => ("Load state".into(), if has_state { String::new() } else { "none yet".into() }),
            Item::Cheats => ("Cheats".into(), match cheats { (0, _) => "none: add them on the shelf".into(), (n, on) => format!("{on} of {n} on") }),
            Item::Buttons => ("Buttons".into(), if remapped { "changed · turbo" } else { "as printed" }.into()),
            Item::CoreOptions => ("Core options".into(), if nopts == 0 { "none for this core".into() } else { format!("{nopts} settings") }),
            Item::Screenshot => ("Screenshot".into(), "also MENU + X".into()),
            Item::Scaling => ("Scaling".into(), match v.scaling { Scaling::Pixel => "pixel-perfect", Scaling::Fit => "fit screen", Scaling::Stretch => "stretch" }.into()),
            Item::Smooth => ("Filter".into(), if v.smooth { "smooth" } else { "sharp" }.into()),
            Item::Overlay => ("Overlay".into(), match v.overlay { Overlay::None => "none", Overlay::Scanlines => "scanlines", Overlay::Grid => "LCD grid" }.into()),
            Item::Skip => ("Frame skip".into(), if v.skip { "auto, when behind" } else { "off" }.into()),
            Item::Quit => ("Quit to the shelf".into(), String::new()),
        }).collect()
    }

    /// Left / right on a setting.
    pub fn cycle(&self, v: &mut Video, d: i32) {
        match ITEMS[self.sel] {
            Item::Scaling => v.scaling = match (v.scaling, d > 0) { (Scaling::Pixel, true) | (Scaling::Stretch, false) => Scaling::Fit, (Scaling::Fit, true) | (Scaling::Pixel, false) => Scaling::Stretch, _ => Scaling::Pixel },
            Item::Smooth => v.smooth = !v.smooth,
            Item::Skip => v.skip = !v.skip,
            Item::Overlay => v.overlay = match (v.overlay, d > 0) { (Overlay::None, true) | (Overlay::Grid, false) => Overlay::Scanlines, (Overlay::Scanlines, true) | (Overlay::None, false) => Overlay::Grid, _ => Overlay::None },
            _ => {}
        }
    }

    /// Renders the menu: an RGBA image of w x h with the panel in the middle.
    pub fn render(&self, w: usize, h: usize, v: &Video, has_state: bool, cheats: (usize, usize), remapped: bool, nopts: usize, title: &str) -> Vec<u8> {
        let labels = self.labels(v, has_state, cheats, remapped, nopts);
        self.render_list(w, h, title, &labels, "A choose · < > change · B / MENU resume")
    }

    /// The core options page: the useful settings first (`all` = false), or every one the core
    /// declares, in a window around the selection (cores declare dozens). `rows` is the list shown:
    /// the settings, then "All settings…" / "Useful settings…", then Back.
    pub fn render_options(&self, w: usize, h: usize, rows: &[crate::libretro::OptRow], all: bool, total: usize) -> Vec<u8> {
        let mut labels: Vec<(String, String)> = rows.iter().map(|r| (r.desc.chars().take(30).collect(), format!("{} ({}/{})", r.label.chars().take(16).collect::<String>(), r.index + 1, r.count))).collect();
        labels.push(if all { ("Useful settings…".into(), String::new()) } else { ("All settings…".into(), format!("{total}")) });
        labels.push(("Back".into(), String::new()));
        let show = 11usize;
        let first = self.sel.saturating_sub(show / 2).min(labels.len().saturating_sub(show));
        let last = (first + show).min(labels.len());
        let window = Menu { sel: self.sel - first, font: self.font.clone(), pix: self.pix.clone() };
        let name = if all { "ALL CORE OPTIONS" } else { "CORE OPTIONS" };
        let title = if labels.len() > show { format!("{name}  {}-{} OF {}", first + 1, last, rows.len()) } else { name.into() };
        window.render_list(w, h, &title, &labels[first..last], "< > change (used at once, kept for this core) · B back")
    }

    /// The buttons page: what each button plays, and turbo.
    pub fn render_buttons(&self, w: usize, h: usize, b: &crate::buttons::Buttons) -> Vec<u8> {
        self.render_list(w, h, "BUTTONS", &b.labels(), "< > what it plays · Y turbo on / off · B back")
    }

    /// The cheats page: one line per cheat, A toggles.
    pub fn render_cheats(&self, w: usize, h: usize, cheats: &retro_cores::cheat::Cheats, title: &str) -> Vec<u8> {
        let mut labels: Vec<(String, String)> = cheats.list.iter().map(|c| (c.name.chars().take(28).collect(), if c.on { "ON".into() } else { "off".into() })).collect();
        if labels.is_empty() { labels.push(("No cheats for this game yet".into(), "add codes on the shelf".into())); }
        labels.push(("Back".into(), String::new()));
        self.render_list(w, h, title, &labels, "A on / off · B back · cheats pause achievements")
    }

    fn render_list(&self, w: usize, h: usize, title: &str, labels: &[(String, String)], footer: &str) -> Vec<u8> {
        let mut px = vec![0u8; w * h * 4];
        let (pw, lh) = ((w as f32 * 0.72) as usize, 30usize);
        let ph = 70 + labels.len() * lh;
        let (x0, y0) = ((w - pw) / 2, (h - ph) / 2);
        fill(&mut px, w, 0, 0, w, h, [5, 4, 12, 150]);
        fill(&mut px, w, x0 + 6, y0 + 6, pw, ph, [0, 0, 0, 200]);
        fill(&mut px, w, x0, y0, pw, ph, [21, 19, 42, 250]);
        for (x, y, ww, hh) in [(x0, y0, pw, 3), (x0, y0 + ph - 3, pw, 3), (x0, y0, 3, ph), (x0 + pw - 3, y0, 3, ph)] { fill(&mut px, w, x, y, ww, hh, [59, 53, 102, 255]); }
        if let Some(f) = &self.pix { draw_text(&mut px, w, h, f, title, x0 + 16, y0 + 14, 10.0, [255, 204, 51]); }
        let Some(f) = &self.font else { return px };
        let mut y = y0 + 44;
        for (i, (label, note)) in labels.iter().enumerate() {
            if i == self.sel { fill(&mut px, w, x0 + 8, y - 4, pw - 16, lh, [255, 204, 51, 30]); fill(&mut px, w, x0 + 16, y + 6, 8, 10, [255, 204, 51, 255]); }
            let col = if i == self.sel { [255, 204, 51] } else { [243, 241, 255] };
            draw_text(&mut px, w, h, f, label, x0 + 32, y - 2, 24.0, col);
            if !note.is_empty() {
                let tw = text_width(f, note, 18.0);
                draw_text(&mut px, w, h, f, note, x0 + pw - 16 - tw as usize, y + 2, 18.0, [154, 149, 184]);
            }
            y += lh;
        }
        if let Some(f) = &self.font { draw_text(&mut px, w, h, f, footer, x0 + 16, y0 + ph - 22, 15.0, [154, 149, 184]); }
        px
    }
}

fn fill(px: &mut [u8], w: usize, x: usize, y: usize, ww: usize, hh: usize, c: [u8; 4]) {
    let h = px.len() / 4 / w;
    for yy in y..(y + hh).min(h) { for xx in x..(x + ww).min(w) {
        let i = (yy * w + xx) * 4;
        let a = c[3] as u32;
        for k in 0..3 { px[i + k] = ((px[i + k] as u32 * (255 - a) + c[k] as u32 * a) / 255) as u8; }
        px[i + 3] = (px[i + 3] as u32 + a - px[i + 3] as u32 * a / 255) as u8;
    } }
}

fn text_width(f: &fontdue::Font, s: &str, size: f32) -> f32 { s.chars().map(|c| f.metrics(c, size).advance_width).sum() }

fn draw_text(px: &mut [u8], w: usize, h: usize, f: &fontdue::Font, s: &str, x: usize, y: usize, size: f32, col: [u8; 3]) {
    let mut cx = x as f32;
    for c in s.chars() {
        let (m, bm) = f.rasterize(c, size);
        for yy in 0..m.height { for xx in 0..m.width {
            let (sx, sy) = (cx as i32 + m.xmin + xx as i32, y as i32 + (size as i32 - m.height as i32 - m.ymin) + yy as i32);
            if sx < 0 || sy < 0 || sx >= w as i32 || sy >= h as i32 { continue; }
            let a = bm[yy * m.width + xx] as u32; if a == 0 { continue; }
            let i = (sy as usize * w + sx as usize) * 4;
            for k in 0..3 { px[i + k] = ((px[i + k] as u32 * (255 - a) + col[k] as u32 * a) / 255) as u8; }
            px[i + 3] = (px[i + 3] as u32 + a - px[i + 3] as u32 * a / 255) as u8;
        } }
        cx += m.advance_width;
    }
}

/// A one-line banner across the top (online play: waiting for the other side).
pub fn banner(w: usize, h: usize, m: &Menu, text: &str) -> Vec<u8> {
    let mut px = vec![0u8; w * h * 4];
    fill(&mut px, w, 0, 0, w, h, [21, 19, 42, 220]);
    fill(&mut px, w, 0, h - 3, w, 3, [255, 204, 51, 255]);
    if let Some(f) = &m.font { let tw = text_width(f, text, 22.0) as usize; draw_text(&mut px, w, h, f, text, (w.saturating_sub(tw)) / 2, 6, 22.0, [243, 241, 255]); }
    px
}

/// Overlay images at the game's resolution scaled up `s` times: dark lines over the picture.
pub fn overlay_image(kind: Overlay, w: usize, h: usize, s: usize) -> Vec<u8> {
    let (ow, oh) = (w * s, h * s);
    let mut px = vec![0u8; ow * oh * 4];
    for y in 0..oh { for x in 0..ow {
        let a = match kind {
            Overlay::Scanlines => if y % s == s - 1 { 110 } else if y % s == 0 { 30 } else { 0 },
            Overlay::Grid => if x % s == s - 1 || y % s == s - 1 { 90 } else { 0 },
            Overlay::None => 0,
        };
        let i = (y * ow + x) * 4; px[i] = 0; px[i + 1] = 0; px[i + 2] = 0; px[i + 3] = a;
    } }
    px
}
