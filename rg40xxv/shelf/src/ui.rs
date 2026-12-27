//! The 2D layer: menus (title, text, a list of items with notes), the on-screen keyboard, toasts
//! and the info strip, drawn in pixels over the 3D room. Looks like the web shelf's panels.

use crate::math::{v3, M4};
use crate::render::{rgba, Mesh, MeshData, Renderer};
use crate::text::Font;

/// The two fonts of the shelf: `pix` (Press Start 2P) for titles, `term` (VT323) for everything else.
pub struct Fonts { pub pix: Font, pub term: Font }

pub const ACCENT: u32 = 0xffcc33; pub const INK: u32 = 0xf3f1ff; pub const DIM: u32 = 0x9a95b8;
pub const PANEL: u32 = 0x15132a; pub const EDGE: u32 = 0x3b3566;

#[derive(Clone, Debug)]
pub enum Act {
    Close, Nop, MainMenu(usize), CartMenu, Play { fresh: bool }, Rescan, Setting(&'static str), Theme, Sort, Filter, Favorite, SearchKey, SearchDone(Option<String>),
    Media, MediaList(&'static str, usize), MediaPlay(String, &'static str), MediaPic(usize), MediaRead(String, usize),
    Files(String, usize), FileMenu(String, bool), FileMoveList(String), FileMoveTo(String, String), FileDelete(String), FileMkdir(String), FileMkdirDone(String, Option<String>),
    Wifi, WifiPick(usize), WifiConnect(String, Option<String>), WifiDisconnect, WifiForget(String),
    Brightness, Sleep, Power(&'static str), Update, UpdateApply(String), Back(Box<Act>), Remove, Ask(String, String, Box<Act>),
    Sgdb, SgdbKey(String), ArtAll,
    Bluetooth, BtPick(usize), BtConnect(String), BtDisconnect(String), BtForget(String), Upload, UploadStop, ScreenView, ScreenSet(bool), ScreenBack, Stats,
    Host, LanHosts, LanJoin(String),
    Ra, RaUser(String), RaPassword(String, String), RaLogout,
    Ports(String, bool, usize), PortsSearch, PortPick(usize), PortInstall(String),
    Led(usize), LedSet(&'static str, String, usize),
    Cheats(usize), CheatPick(usize), CheatToggle(usize), CheatRemove(usize), CheatCode, CheatName(String), CheatAddDone(String, String, usize),
    CheatsFind, CheatAddFound(usize), CheatAddAllFound,
    Manual(usize), Shots(usize), ShotPick(usize), ShotCover(String), ShotDelete(String),
    Art(&'static str), Books, BookOpen(usize), BookOpenAt(usize, usize), BookMenu, BookGoto, BookPage(usize), BookToggle(&'static str), BookClose, Music, MusicQuery(Option<String>), MusicMenu, MusicCmd(&'static str), MusicFilter(Option<(&'static str, String)>), MusicBrowse(Option<&'static str>), MusicCreatePlaylist(Option<String>), MusicSong, MusicAddMenu, MusicAddTo(String), MusicNewPlaylist(Option<String>), MusicRemoveFrom, MusicDeletePlaylist(String),
    Sync, SyncHost, SyncStop, SyncAddr, SyncCode(String), SyncRun(String, String),
    UpdateOnline, UpdateOnlineApply,
    LinkHost, LinkHosts, LinkJoin(String),
}

#[derive(Clone)]
pub struct Item { pub label: String, pub note: String, pub disabled: bool, pub act: Act }
pub fn item(label: &str, act: Act) -> Item { Item { label: label.into(), note: String::new(), disabled: false, act } }
pub fn noted(label: &str, note: &str, act: Act) -> Item { Item { label: label.into(), note: note.into(), disabled: false, act } }

pub struct Menu { pub title: String, pub text: String, pub items: Vec<Item>, pub sel: usize, pub on_cancel: Act, pub side: bool }

impl Menu {
    pub fn new(title: &str, items: Vec<Item>) -> Menu { Menu { title: title.into(), text: String::new(), items, sel: 0, on_cancel: Act::Close, side: false } }
    pub fn text(mut self, t: &str) -> Menu { self.text = t.into(); self }
    pub fn cancel(mut self, a: Act) -> Menu { self.on_cancel = a; self }
    pub fn at(mut self, label: &str) -> Menu { if let Some(i) = self.items.iter().position(|x| x.label == label) { self.sel = i; } self }
    pub fn sel_at(mut self, i: usize) -> Menu { self.sel = i.min(self.items.len().saturating_sub(1)); self }
    pub fn side(mut self) -> Menu { self.side = true; self }
    pub fn step(&mut self, d: i32) {
        let n = self.items.len() as i32; if n == 0 { return; }
        let mut i = self.sel as i32;
        for _ in 0..n { i = (i + d + n) % n; if !self.items[i as usize].disabled { break; } }
        self.sel = i as usize;
    }
}

pub struct Keyboard { pub title: String, pub value: String, pub x: usize, pub y: usize, pub sym: bool, pub shift: bool, pub min: usize, pub then: Box<dyn Fn(Option<String>) -> Act> }
const ROWS_ABC: [&str; 4] = ["1234567890", "qwertyuiop", "asdfghjkl@", "zxcvbnm-_."];
const ROWS_SYM: [&str; 4] = ["!?#$%&*()/", "~`|\\{}[]<>", "=+;:'\",^@ ", "€£°§¿¡«» "];
const ACTIONS: [&str; 5] = ["Aa", "#+=", "space", "⌫", "OK"];
impl Keyboard {
    pub fn rows(&self) -> Vec<Vec<String>> {
        let rows = if self.sym { ROWS_SYM } else { ROWS_ABC };
        let mut out: Vec<Vec<String>> = rows.iter().map(|r| r.chars().map(|c| if self.shift { c.to_uppercase().to_string() } else { c.to_string() }).collect()).collect();
        out.push(ACTIONS.iter().map(|s| s.to_string()).collect());
        out
    }
    /// Returns Some(result) when the keyboard is done (Some(text) or None for cancel).
    pub fn press(&mut self) -> Option<Option<String>> {
        let rows = self.rows();
        if self.y < 4 { self.type_str(&rows[self.y][self.x].clone()); return None; }
        match self.x { 0 => self.shift = !self.shift, 1 => self.sym = !self.sym, 2 => self.type_str(" "), 3 => { self.value.pop(); }, _ => return self.ok() }
        None
    }
    pub fn ok(&self) -> Option<Option<String>> { if self.value.chars().count() < self.min { None } else { Some(Some(self.value.clone())) } }
    pub fn type_str(&mut self, s: &str) { if self.value.chars().count() < 63 { self.value.push_str(s); } }
    pub fn mv(&mut self, dx: i32, dy: i32) {
        let rows = self.rows();
        if dy != 0 {
            let frac = (self.x as f32 + 0.5) / rows[self.y].len() as f32;
            self.y = ((self.y as i32 + dy + 5) % 5) as usize;
            self.x = ((frac * rows[self.y].len() as f32) as usize).min(rows[self.y].len() - 1);
        } else {
            let n = rows[self.y].len() as i32;
            self.x = ((self.x as i32 + dx + n) % n) as usize;
        }
    }
}

pub struct Toast { pub text: String, pub err: bool, pub until: f32 }

pub struct Ui { pub proj: M4, pub w: f32, pub h: f32, quad: Mesh, pub disc: Option<crate::render::Texture>, pub disc_open: Option<crate::render::Texture> }

impl Ui {
    pub fn new(r: &Renderer) -> Ui {
        let mut md = MeshData::new();
        md.quad(v3(0.0, 1.0, 0.0), v3(1.0, 1.0, 0.0), v3(1.0, 0.0, 0.0), v3(0.0, 0.0, 0.0), v3(0.0, 0.0, 1.0), [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]]);
        Ui { proj: M4::IDENT, w: 640.0, h: 480.0, quad: Mesh::upload(&r.g, &md), disc: None, disc_open: None }
    }
    /// The drawable is `w` x `h` pixels. On the console's own screen that is 640 x 480 and the UI
    /// is drawn 1:1; on a TV (HDMI) the UI keeps a 480-line layout and is scaled up to fill it.
    pub fn resize(&mut self, w: i32, h: i32) {
        let (w, h) = (w.max(1) as f32, h.max(1) as f32);
        let scale = if h > 600.0 { h / 480.0 } else { 1.0 };
        self.w = w / scale; self.h = h / scale;
        self.proj = M4::ortho(0.0, self.w, self.h, 0.0);
    }
    pub fn rect(&self, r: &Renderer, x: f32, y: f32, w: f32, h: f32, color: [f32; 4]) {
        let m = self.proj.mul(&M4::translate(v3(x, y, 0.0))).mul(&M4::scale(v3(w, h, 1.0)));
        r.draw2(&self.quad, &m, color, None);
    }
    pub fn frame(&self, r: &Renderer, x: f32, y: f32, w: f32, h: f32, t: f32, color: [f32; 4]) {
        self.rect(r, x, y, w, t, color); self.rect(r, x, y + h - t, w, t, color); self.rect(r, x, y, t, h, color); self.rect(r, x + w - t, y, t, h, color);
    }
    /// A panel like the web shelf's: dark, thick edge, hard shadow.
    pub fn panel(&self, r: &Renderer, x: f32, y: f32, w: f32, h: f32) {
        self.rect(r, x + 6.0, y + 6.0, w, h, [0.0, 0.0, 0.0, 0.8]);
        self.rect(r, x, y, w, h, rgba(PANEL, 0.97));
        self.frame(r, x, y, w, h, 3.0, rgba(EDGE, 1.0));
    }

    pub fn draw_menu(&self, r: &Renderer, fonts: &mut Fonts, m: &Menu) {
        let Fonts { pix, term: f } = fonts;
        let (sw, sh) = (self.w, self.h);
        self.rect(r, 0.0, 0.0, sw, sh, [0.02, 0.015, 0.05, 0.6]);
        let pw = if m.side { (sw * 0.52).min(360.0) } else { (sw * 0.78).min(520.0) };
        let (px, lh, item_h) = (14.0, 24.0, 28.0);
        let text_lines = if m.text.is_empty() { vec![] } else { f.wrap(&crate::lang::tr(&m.text), 22, pw - 2.0 * px) };
        let max_items = (((sh * 0.84) - 60.0 - text_lines.len() as f32 * lh) / item_h).floor().max(3.0) as usize;
        let shown = m.items.len().min(max_items);
        let ph = 44.0 + text_lines.len() as f32 * lh + shown as f32 * item_h + 10.0;
        let x = if m.side { sw - pw - 18.0 } else { (sw - pw) / 2.0 };
        let y = (sh - ph) / 2.0;
        self.panel(r, x, y, pw, ph);
        pix.draw(r, &self.proj, &crate::lang::tr(&m.title), x + px, y + 12.0, 10, rgba(ACCENT, 1.0));
        let mut cy = y + 34.0;
        for l in &text_lines { f.draw(r, &self.proj, l, x + px, cy, 22, rgba(INK, 1.0)); cy += lh; }
        cy += 4.0;
        // scroll so the selection is in view
        let first = if m.sel >= shown { m.sel + 1 - shown } else { 0 };
        for (k, it) in m.items.iter().enumerate().skip(first).take(shown) {
            let sel = k == m.sel;
            if sel { self.rect(r, x + 6.0, cy, pw - 12.0, item_h, rgba(ACCENT, 0.12)); self.rect(r, x + 14.0, cy + 9.0, 8.0, 10.0, rgba(ACCENT, 1.0)); }
            let col = if it.disabled { rgba(DIM, 0.5) } else if sel { rgba(ACCENT, 1.0) } else { rgba(INK, 1.0) };
            let note = crate::lang::tr(&it.note);
            let nw = if note.is_empty() { 0.0 } else { f.width(&note, 16) + 10.0 };
            let label = f.fit(&crate::lang::tr(&it.label), 24, pw - 44.0 - nw);
            f.draw(r, &self.proj, &label, x + 30.0, cy + 1.0, 24, col);
            if !note.is_empty() { let w = f.width(&note, 16); f.draw(r, &self.proj, &note, x + pw - px - w, cy + 6.0, 16, rgba(DIM, 1.0)); }
            cy += item_h;
        }
        if m.items.len() > shown {
            let frac = (first as f32) / (m.items.len() - shown) as f32;
            self.rect(r, x + pw - 8.0, y + 40.0, 3.0, ph - 50.0, rgba(EDGE, 1.0));
            self.rect(r, x + pw - 8.0, y + 40.0 + frac * (ph - 50.0 - 30.0), 3.0, 30.0, rgba(ACCENT, 1.0));
        }
    }

    pub fn draw_keyboard(&self, r: &Renderer, fonts: &mut Fonts, k: &Keyboard) {
        let Fonts { pix, term: f } = fonts;
        let (sw, sh) = (self.w, self.h);
        self.rect(r, 0.0, 0.0, sw, sh, [0.02, 0.015, 0.05, 0.6]);
        let pw = (sw * 0.94).min(600.0); let ph = 290.0;
        let (x, y) = ((sw - pw) / 2.0, (sh - ph) / 2.0);
        self.panel(r, x, y, pw, ph);
        pix.draw(r, &self.proj, &crate::lang::tr(&k.title), x + 14.0, y + 12.0, 10, rgba(ACCENT, 1.0));
        // field
        self.rect(r, x + 14.0, y + 34.0, pw - 28.0, 34.0, [0.0, 0.0, 0.0, 1.0]);
        self.frame(r, x + 14.0, y + 34.0, pw - 28.0, 34.0, 2.0, rgba(ACCENT, 1.0));
        let shown = f.fit(&k.value, 26, pw - 60.0);
        let tw = f.draw(r, &self.proj, &shown, x + 22.0, y + 37.0, 26, rgba(INK, 1.0));
        self.rect(r, x + 24.0 + tw, y + 41.0, 9.0, 20.0, rgba(ACCENT, 1.0));
        let rows = k.rows();
        let key_w = (pw - 28.0 - 9.0 * 4.0) / 10.0; let key_h = 30.0;
        let mut ky = y + 78.0;
        for (ry, row) in rows.iter().enumerate() {
            let action_row = ry == 4;
            let widths: Vec<f32> = if action_row { [1.2, 1.2, 3.2, 1.2, 1.6].iter().map(|m| m * key_w + (m - 1.0) * 4.0).collect() } else { vec![key_w; 10] };
            let total: f32 = widths.iter().sum::<f32>() + 4.0 * (widths.len() as f32 - 1.0);
            let mut kx = x + 14.0 + ((pw - 28.0) - total) / 2.0;
            for (rx, key) in row.iter().enumerate() {
                let sel = rx == k.x && ry == k.y;
                let on = action_row && ((rx == 0 && k.shift) || (rx == 1 && k.sym));
                let w = widths[rx];
                self.rect(r, kx, ky, w, key_h, if sel { rgba(ACCENT, 1.0) } else { [1.0, 1.0, 1.0, 0.07] });
                self.frame(r, kx, ky, w, key_h, 1.0, rgba(EDGE, 1.0));
                let label = if key == " " { "␣".to_string() } else { key.clone() };
                let tw = f.width(&label, 22);
                f.draw(r, &self.proj, &label, kx + (w - tw) / 2.0, ky + 3.0, 22, if sel { [0.0, 0.0, 0.0, 1.0] } else if on { rgba(ACCENT, 1.0) } else { rgba(INK, 1.0) });
                kx += w + 4.0;
            }
            ky += key_h + 4.0;
        }
        f.draw(r, &self.proj, &format!("A type · B delete · X capitals · Y space · START done · SELECT cancel · {} characters", k.value.chars().count()), x + 14.0, y + ph - 24.0, 15, rgba(DIM, 1.0));
    }

    /// A key cap like the web shelf's <kbd>: a small bordered box with a pixel-font label. Returns its width.
    pub fn kbd(&self, r: &Renderer, pix: &mut Font, label: &str, x: f32, y: f32) -> f32 {
        let w = pix.width(label, 7) + 12.0;
        self.rect(r, x + 2.0, y + 2.0, w, 18.0, [0.0, 0.0, 0.0, 0.9]);
        self.rect(r, x, y, w, 18.0, rgba(PANEL, 1.0));
        self.frame(r, x, y, w, 18.0, 2.0, rgba(EDGE, 1.0));
        pix.draw(r, &self.proj, label, x + 6.0, y + 5.0, 7, rgba(INK, 1.0));
        w
    }

    /// The volume / brightness bar: a small panel at the top with the text and a filled bar.
    pub fn draw_osd(&self, r: &Renderer, fonts: &mut Fonts, text: &str, frac: f32) {
        let Fonts { pix, term: _ } = fonts;
        let text = crate::lang::tr(text);
        let w = (pix.width(&text, 10) + 36.0).max(220.0);
        let (x, y) = ((self.w - w) / 2.0, 56.0);
        self.rect(r, x + 4.0, y + 4.0, w, 54.0, [0.0, 0.0, 0.0, 0.8]);
        self.rect(r, x, y, w, 54.0, rgba(PANEL, 0.98));
        self.frame(r, x, y, w, 54.0, 3.0, rgba(ACCENT, 1.0));
        pix.draw(r, &self.proj, &text, x + 18.0, y + 12.0, 10, rgba(INK, 1.0));
        let (bx, by, bw, bh) = (x + 18.0, y + 34.0, w - 36.0, 8.0);
        self.rect(r, bx, by, bw, bh, rgba(DIM, 0.35));
        self.rect(r, bx, by, bw * frac.clamp(0.0, 1.0), bh, rgba(ACCENT, 1.0));
    }

    pub fn draw_toast(&self, r: &Renderer, fonts: &mut Fonts, t: &Toast) {
        let Fonts { pix, term: f } = fonts;
        let _ = &f;
        let text = crate::lang::tr(&t.text);
        let w = pix.width(&text, 10) + 36.0;
        let (x, y) = ((self.w - w) / 2.0, self.h - 92.0);
        self.rect(r, x + 4.0, y + 4.0, w, 38.0, [0.0, 0.0, 0.0, 0.8]);
        self.rect(r, x, y, w, 38.0, rgba(PANEL, 0.98));
        self.frame(r, x, y, w, 38.0, 3.0, if t.err { rgba(0xff4f7b, 1.0) } else { rgba(ACCENT, 1.0) });
        pix.draw(r, &self.proj, &text, x + 18.0, y + 13.0, 10, rgba(INK, 1.0));
    }
}

// ---------------------------------------------------------------- the art gallery
// SteamGridDB covers or backgrounds for one game as a grid of thumbnails, like the web shelf's gallery:
// the d-pad moves, A takes the selected image, B goes back. Thumbnails load a few at a time, for the
// rows on screen first.
pub struct ArtItem { pub url: String, pub thumb: String, pub w: u64, pub h: u64, pub author: String }
pub enum Thumb { Pending, Loading(std::sync::mpsc::Receiver<Option<(u32, u32, Vec<u8>)>>), Ready(crate::render::Texture), Failed }
pub struct Gallery { pub kind: &'static str, pub game: String, pub items: Vec<ArtItem>, pub thumbs: Vec<Thumb>, pub sel: usize, pub loading: bool, pub message: String }

impl Gallery {
    pub fn new(kind: &'static str, game: &str) -> Gallery { Gallery { kind, game: game.to_string(), items: vec![], thumbs: vec![], sel: 0, loading: true, message: String::new() } }
    pub fn cols(&self) -> usize { if self.kind == "heroes" { 3 } else { 4 } }
    pub fn fill(&mut self, items: Vec<ArtItem>) { self.thumbs = items.iter().map(|_| Thumb::Pending).collect(); self.items = items; self.loading = false; self.sel = 0; }
    /// Move the selection by d-pad: columns left/right, rows up/down.
    pub fn mv(&mut self, dx: i32, dy: i32) -> bool {
        let n = self.items.len(); if n == 0 { return false; }
        let cols = self.cols() as i32;
        let want = self.sel as i32 + dx + dy * cols;
        if dx != 0 && (want < 0 || want >= n as i32) { return false; }
        let want = want.clamp(0, n as i32 - 1);
        if dy > 0 && want / cols == self.sel as i32 / cols { return false; }
        if want as usize == self.sel { return false; }
        self.sel = want as usize; true
    }
    /// The textures still on the GPU; the caller frees them where it has the GL context.
    pub fn take_textures(&mut self) -> Vec<crate::render::Texture> {
        let mut out = vec![];
        for t in self.thumbs.iter_mut() { if matches!(t, Thumb::Ready(_)) { if let Thumb::Ready(tex) = std::mem::replace(t, Thumb::Failed) { out.push(tex); } } }
        out
    }
}

fn fetch_thumb(url: String) -> std::sync::mpsc::Receiver<Option<(u32, u32, Vec<u8>)>> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let img = (|| {
            let agent = ureq::AgentBuilder::new().timeout(std::time::Duration::from_secs(20)).build();
            let res = agent.get(&url).call().ok()?;
            let mut b = Vec::new(); std::io::Read::read_to_end(&mut res.into_reader(), &mut b).ok()?;
            let im = image::load_from_memory(&b).ok()?;
            let im = im.resize(320, 320, image::imageops::FilterType::Triangle).to_rgba8();
            Some((im.width(), im.height(), im.into_raw()))
        })();
        let _ = tx.send(img);
    });
    rx
}

impl Ui {
    pub fn image(&self, r: &Renderer, tex: &crate::render::Texture, x: f32, y: f32, w: f32, h: f32) {
        let m = self.proj.mul(&M4::translate(v3(x, y, 0.0))).mul(&M4::scale(v3(w, h, 1.0)));
        r.draw2(&self.quad, &m, [1.0, 1.0, 1.0, 1.0], Some(tex));
    }

    pub fn draw_gallery(&self, r: &Renderer, fonts: &mut Fonts, g: &mut Gallery) {
        let Fonts { pix, term: f } = fonts;
        let (sw, sh) = (self.w, self.h);
        self.rect(r, 0.0, 0.0, sw, sh, [0.02, 0.015, 0.05, 0.6]);
        let (x, y, pw, ph) = (18.0, 18.0, sw - 36.0, sh - 36.0);
        self.panel(r, x, y, pw, ph);
        let kind = crate::lang::tr(if g.kind == "heroes" { "BACKGROUNDS" } else { "COVERS" }).to_string();
        let title = pix.fit(&format!("{kind} · {}", g.game.to_uppercase()), 10, pw - 120.0);
        pix.draw(r, &self.proj, &title, x + 14.0, y + 12.0, 10, rgba(ACCENT, 1.0));
        if !g.loading && !g.items.is_empty() {
            let c = format!("{} / {}", g.sel + 1, g.items.len());
            let cw = f.width(&c, 16); f.draw(r, &self.proj, &c, x + pw - 14.0 - cw, y + 10.0, 16, rgba(DIM, 1.0));
        }
        let top = y + 36.0; let bottom = y + ph - 34.0;
        if g.loading || !g.message.is_empty() || g.items.is_empty() {
            let msg = if g.loading { "Asking SteamGridDB".to_string() } else if !g.message.is_empty() { g.message.clone() } else { "SteamGridDB has nothing here. Try renaming the game.".to_string() };
            for (k, l) in f.wrap(&crate::lang::tr(&msg), 22, pw - 60.0).iter().enumerate() { f.draw(r, &self.proj, l, x + 30.0, top + 20.0 + k as f32 * 24.0, 22, rgba(INK, 1.0)); }
            return;
        }
        let cols = g.cols(); let gap = 10.0;
        let tw = (pw - 28.0 - gap * (cols as f32 - 1.0)) / cols as f32;
        let th = if g.kind == "heroes" { tw / 1.9 } else { tw * 1.5 };
        let rows_vis = (((bottom - top) + gap) / (th + gap)).floor().max(1.0) as usize;
        let sel_row = g.sel / cols;
        let first_row = if sel_row + 1 > rows_vis { sel_row + 1 - rows_vis } else { 0 };
        let first = first_row * cols; let last = ((first_row + rows_vis) * cols).min(g.items.len());
        // thumbnails for the tiles on screen, a few at a time; finished ones become textures
        let mut loading = g.thumbs.iter().filter(|t| matches!(t, Thumb::Loading(_))).count();
        for i in first..last {
            let next = match &g.thumbs[i] {
                Thumb::Pending if loading < 6 => { loading += 1; Some(Thumb::Loading(fetch_thumb(g.items[i].thumb.clone()))) }
                Thumb::Loading(rx) => match rx.try_recv() {
                    Ok(Some((w, h, px))) => Some(Thumb::Ready(crate::render::Texture::rgba(&r.g, w, h, &px, false))),
                    Ok(None) | Err(std::sync::mpsc::TryRecvError::Disconnected) => Some(Thumb::Failed),
                    Err(std::sync::mpsc::TryRecvError::Empty) => None,
                },
                _ => None,
            };
            if let Some(t) = next { g.thumbs[i] = t; }
        }
        for i in first..last {
            let (c, rw) = (i % cols, i / cols - first_row);
            let (tx, ty) = (x + 14.0 + c as f32 * (tw + gap), top + rw as f32 * (th + gap));
            self.rect(r, tx, ty, tw, th, [0.0, 0.0, 0.0, 0.45]);
            match &g.thumbs[i] {
                Thumb::Ready(t) => {
                    let s = (tw / t.w as f32).min(th / t.h as f32);
                    let (iw, ih) = (t.w as f32 * s, t.h as f32 * s);
                    self.image(r, t, tx + (tw - iw) / 2.0, ty + (th - ih) / 2.0, iw, ih);
                }
                Thumb::Failed => { let mw = f.width("×", 22); f.draw(r, &self.proj, "×", tx + (tw - mw) / 2.0, ty + th / 2.0 - 12.0, 22, rgba(DIM, 1.0)); }
                _ => { let mw = f.width("…", 22); f.draw(r, &self.proj, "…", tx + (tw - mw) / 2.0, ty + th / 2.0 - 12.0, 22, rgba(DIM, 1.0)); }
            }
            if i == g.sel { self.frame(r, tx - 3.0, ty - 3.0, tw + 6.0, th + 6.0, 3.0, rgba(ACCENT, 1.0)); }
        }
        if let Some(it) = g.items.get(g.sel) {
            let cap = format!("{}×{}{}", it.w, it.h, if it.author.is_empty() { String::new() } else { format!(" · {}", it.author) });
            let cap = f.fit(&cap, 16, pw - 28.0);
            f.draw(r, &self.proj, &cap, x + 14.0, y + ph - 28.0, 16, rgba(DIM, 1.0));
        }
    }
}

// ---------------------------------------------------------------- the music player
// The songs on the cards on the left (a folder filter, a search), the playing one on a spinning record on
// the right with its time and a bar. mpv plays in the background, driven by the backend; the music goes
// on while the shelf is browsed and stops when a game starts.
pub struct Song { pub name: String, pub path: String, pub dir: String, pub art_url: String, pub title: String, pub artist: String, pub album: String, pub genre: String, pub seconds: u32 }
impl Song {
    /// The title the file carries, else its name.
    pub fn label(&self) -> &str { if self.title.is_empty() { &self.name } else { &self.title } }
    /// "artist · album", what there is of it; the folder when the file says nothing.
    pub fn by(&self) -> String {
        match (self.artist.is_empty(), self.album.is_empty()) { (false, false) => format!("{} · {}", self.artist, self.album), (false, true) => self.artist.clone(), (true, false) => self.album.clone(), _ => self.dir.clone() }
    }
}
pub struct Music { pub songs: Vec<Song>, pub art: Vec<Thumb>, pub playlists: Vec<(String, Vec<String>)>, pub history: Vec<String>, pub loading: bool, pub filter: Option<(&'static str, String)>, pub query: String, pub sel: usize,
    pub status: serde_json::Value, pub last_poll: f32, pub angle: f32, pub last_time: f32 }

impl Music {
    pub fn new() -> Music { Music { songs: vec![], art: vec![], playlists: vec![], history: vec![], loading: true, filter: None, query: String::new(), sel: 0, status: serde_json::json!({}), last_poll: -10.0, angle: 0.0, last_time: 0.0 } }
    /// The songs the list shows: the folder filter, then the search, in the cards' order.
    pub fn shown(&self) -> Vec<usize> {
        let q = self.query.to_lowercase();
        if matches!(&self.filter, Some((k, _)) if *k == "history") {
            return self.history.iter().filter_map(|p| self.songs.iter().position(|s| &s.path == p))
                .filter(|&i| { let s = &self.songs[i]; q.is_empty() || s.name.to_lowercase().contains(&q) || s.title.to_lowercase().contains(&q) || s.artist.to_lowercase().contains(&q) }).collect();
        }
        (0..self.songs.len()).filter(|&i| {
            let s = &self.songs[i];
            self.filter.as_ref().map(|(k, v)| match *k { "artist" => &s.artist == v, "album" => &s.album == v, "genre" => &s.genre == v, "playlist" => self.playlists.iter().find(|(n, _)| n == v).map(|(_, ps)| ps.contains(&s.path)).unwrap_or(false), _ => &s.dir == v }).unwrap_or(true) && (q.is_empty() || s.name.to_lowercase().contains(&q) || s.dir.to_lowercase().contains(&q) || s.title.to_lowercase().contains(&q) || s.artist.to_lowercase().contains(&q) || s.album.to_lowercase().contains(&q))
        }).collect()
    }
    /// The distinct artists, albums, genres or folders of the songs, sorted, each with its number of songs
    /// (playlists in the cards' order, with theirs).
    pub fn counts(&self, kind: &str) -> Vec<(String, usize)> {
        if kind == "playlist" { return self.playlists.iter().map(|(n, ps)| (n.clone(), ps.len())).collect(); }
        if kind == "history" { return if self.history.is_empty() { vec![] } else { vec![(crate::lang::tr("History").to_string(), self.history.len())] }; }
        let mut v: Vec<String> = self.songs.iter().map(|s| match kind { "artist" => s.artist.clone(), "album" => s.album.clone(), "genre" => s.genre.clone(), _ => s.dir.clone() }).filter(|x| !x.is_empty()).collect();
        v.sort_by_key(|x| x.to_lowercase()); v.dedup();
        v.into_iter().map(|x| { let n = self.songs.iter().filter(|s| match kind { "artist" => s.artist == x, "album" => s.album == x, "genre" => s.genre == x, _ => s.dir == x }).count(); (x, n) }).collect()
    }
    /// The song playing, as an index into `songs`.
    pub fn playing_index(&self) -> Option<usize> { let p = self.playing_path()?; self.songs.iter().position(|s| s.path == p) }
    pub fn playing_path(&self) -> Option<&str> { self.status["path"].as_str() }
    /// The playlist the list is filtered by, if any.
    pub fn playlist(&self) -> Option<String> { match &self.filter { Some((k, v)) if *k == "playlist" => Some(v.clone()), _ => None } }
    pub fn set_songs(&mut self, songs: Vec<Song>) { self.art = songs.iter().map(|_| Thumb::Pending).collect(); self.songs = songs; self.loading = false; }
    /// The textures still on the GPU; the caller frees them where it has the GL context.
    pub fn take_textures(&mut self) -> Vec<crate::render::Texture> {
        let mut out = vec![];
        for t in self.art.iter_mut() { if matches!(t, Thumb::Ready(_)) { if let Thumb::Ready(tex) = std::mem::replace(t, Thumb::Failed) { out.push(tex); } } }
        out
    }

    pub fn is_playing(&self) -> bool { self.status["running"].as_bool() == Some(true) && self.status["pause"].as_bool() != Some(true) }
}

// ---------------------------------------------------------------- the Books app
/// The cards' books as a grid of covers, last read first, and the one open: a page of text (three
/// sizes, dark or paper), or a page as a picture (fit the page, or fit the width and scroll; pages
/// left-to-right or, for manga, right-to-left).
pub struct BookItem { pub path: String, pub name: String, pub dir: String, pub size: u64, pub title: String, pub author: String, pub page: usize, pub pages: usize, pub when: u64, pub cover_url: String }
pub struct Books { pub items: Vec<BookItem>, pub thumbs: Vec<Thumb>, pub sel: usize, pub loading: bool, pub open: Option<Open>,
    pub font: u8, pub paper: bool, pub rtl: bool, pub fit_width: bool, pub scroll: f32, pub picker: Option<usize> }
/// The book open: a page of text, or (`pictures`) pages fetched by URL from `book_url` and kept as
/// textures for the page shown and its neighbours, so a turn shows a page that is already there.
pub struct Open { pub path: String, pub name: String, pub page: usize, pub pages: usize, pub text: String,
    pub pictures: bool, pub book_url: String, pub cache: Vec<(usize, Thumb)>, pub shown: Option<usize>, pub loading: bool }
impl Open {
    pub fn new(path: &str, name: &str) -> Open { Open { path: path.to_string(), name: name.to_string(), page: 0, pages: 1, text: String::new(), pictures: false, book_url: String::new(), cache: vec![], shown: None, loading: true } }
    pub fn page_url(&self, n: usize) -> String { format!("{}{n}.jpg", self.book_url) }
    /// Page `i` where it is already a texture.
    pub fn ready(&self, i: usize) -> Option<&crate::render::Texture> { self.cache.iter().find_map(|(k, t)| match t { Thumb::Ready(tex) if *k == i => Some(tex), _ => None }) }
}
pub const BOOK_COLS: usize = 4;
/// The three text sizes, and the page they give on the 640x480 panel: lines of about that many characters.
pub fn book_page_size(font: u8) -> (u32, u32, u32) {
    let size = [16u32, 18, 21][font.min(2) as usize];
    let lh = size as f32 * 1.25;
    let lines = ((480.0 - 36.0 - 40.0 - 48.0) / lh).floor() as u32;
    let cols = (586.0 / (size as f32 * 0.53)).floor() as u32;
    (size, lines, cols)
}

impl Books {
    pub fn new(font: u8, paper: bool, rtl: bool) -> Books { Books { items: vec![], thumbs: vec![], sel: 0, loading: true, open: None, font: font.min(2), paper, rtl, fit_width: false, scroll: 0.0, picker: None } }
    pub fn set_items(&mut self, items: Vec<BookItem>) { self.thumbs = items.iter().map(|_| Thumb::Pending).collect(); self.items = items; self.loading = false; self.sel = self.sel.min(self.items.len().saturating_sub(1)); }
    pub fn take_textures(&mut self) -> Vec<crate::render::Texture> {
        let mut out = vec![];
        for t in self.thumbs.iter_mut() { if matches!(t, Thumb::Ready(_)) { if let Thumb::Ready(tex) = std::mem::replace(t, Thumb::Failed) { out.push(tex); } } }
        out.extend(self.take_open_texture());
        out
    }
    pub fn take_open_texture(&mut self) -> Vec<crate::render::Texture> {
        let mut out = vec![];
        if let Some(o) = &mut self.open { for (_, t) in o.cache.drain(..) { if let Thumb::Ready(tex) = t { out.push(tex); } } }
        out
    }
}

/// A page picture at up to 1024 px, for the reader.
pub fn fetch_page(url: String) -> std::sync::mpsc::Receiver<Option<(u32, u32, Vec<u8>)>> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let img = (|| {
            let agent = ureq::AgentBuilder::new().timeout(std::time::Duration::from_secs(30)).build();
            let res = agent.get(&url).call().ok()?;
            let mut b = Vec::new(); std::io::Read::read_to_end(&mut res.into_reader(), &mut b).ok()?;
            let im = image::load_from_memory(&b).ok()?;
            let im = if im.width() > 1280 || im.height() > 1280 { im.resize(1280, 1280, image::imageops::FilterType::Triangle) } else { im };
            let im = im.to_rgba8();
            Some((im.width(), im.height(), im.into_raw()))
        })();
        let _ = tx.send(img);
    });
    rx
}

impl Ui {
    /// A row of key caps with words, from (x, y).
    fn hints(&self, r: &Renderer, fonts: &mut Fonts, x: f32, y: f32, hints: &[(&str, &str)], col: [f32; 4]) {
        let Fonts { pix, term: f } = fonts;
        let mut hx = x;
        for (k, l) in hints { hx += self.kbd(r, pix, k, hx, y) + 5.0; let l = crate::lang::tr(l); f.draw(r, &self.proj, &l, hx, y + 1.0, 14, col); hx += f.width(&l, 14) + 12.0; }
    }

    pub fn draw_books(&mut self, r: &Renderer, fonts: &mut Fonts, b: &mut Books, time: f32) {
        let (sw, sh) = (self.w, self.h);
        if b.open.is_some() { self.draw_book_page(r, fonts, b, time); if let (Some(t), Some(o)) = (b.picker, &b.open) { self.draw_page_picker(r, fonts, o.page, t, o.pages); } return; }
        let Fonts { pix, term: f } = fonts;
        // the grid
        self.rect(r, 0.0, 0.0, sw, sh, [0.02, 0.015, 0.05, 0.6]);
        let (x, y, pw, ph) = (18.0, 18.0, sw - 36.0, sh - 36.0);
        self.panel(r, x, y, pw, ph);
        pix.draw(r, &self.proj, &crate::lang::tr("BOOKS"), x + 14.0, y + 12.0, 10, rgba(ACCENT, 1.0));
        let count = format!("{} {}", b.items.len(), crate::lang::tr("books"));
        let cw = f.width(&count, 16); f.draw(r, &self.proj, &count, x + pw - 14.0 - cw, y + 10.0, 16, rgba(DIM, 1.0));
        let top = y + 40.0; let bottom = y + ph - 34.0;
        if b.loading { f.draw(r, &self.proj, &crate::lang::tr("Looking on the cards"), x + 30.0, top + 10.0, 20, rgba(INK, 1.0)); }
        else if b.items.is_empty() { for (k, l) in f.wrap(&crate::lang::tr("Nothing found. Put the files in a folder named books on the games card."), 18, pw - 60.0).iter().enumerate() { f.draw(r, &self.proj, l, x + 30.0, top + 10.0 + k as f32 * 22.0, 18, rgba(INK, 1.0)); } }
        let gap = 10.0; let cols = BOOK_COLS;
        let tw = (pw - 28.0 - gap * (cols as f32 - 1.0)) / cols as f32;   // a tile: the cover, then two lines
        let (img_h, th) = (138.0, 138.0 + 34.0);
        let rows_shown = ((bottom - top) / (th + gap)).floor().max(1.0) as usize;
        let rows = (b.items.len() + cols - 1) / cols;
        let sel_row = b.sel / cols;
        let first_row = if sel_row + 1 > rows_shown { sel_row + 1 - rows_shown } else { 0 };
        // the covers of the tiles on screen, a few at a time
        let mut loading = b.thumbs.iter().filter(|t| matches!(t, Thumb::Loading(_))).count();
        for i in (first_row * cols)..((first_row + rows_shown) * cols).min(b.items.len()) {
            let next = match b.thumbs.get(i) {
                Some(Thumb::Pending) if loading < 3 => { loading += 1; Some(Thumb::Loading(fetch_thumb(b.items[i].cover_url.clone()))) }
                Some(Thumb::Loading(rx)) => match rx.try_recv() {
                    Ok(Some((w, h, px))) => Some(Thumb::Ready(crate::render::Texture::rgba(&r.g, w, h, &px, false))),
                    Ok(None) | Err(std::sync::mpsc::TryRecvError::Disconnected) => Some(Thumb::Failed),
                    Err(std::sync::mpsc::TryRecvError::Empty) => None,
                },
                _ => None,
            };
            if let Some(t) = next { b.thumbs[i] = t; }
        }
        for i in (first_row * cols)..((first_row + rows_shown) * cols).min(b.items.len()) {
            let it = &b.items[i];
            let (c, rw) = (i % cols, i / cols - first_row);
            let (tx, ty) = (x + 14.0 + c as f32 * (tw + gap), top + rw as f32 * (th + gap));
            let sel = i == b.sel;
            if sel { self.rect(r, tx - 5.0, ty - 5.0, tw + 10.0, th + 10.0, rgba(ACCENT, 0.16)); self.frame(r, tx - 5.0, ty - 5.0, tw + 10.0, th + 10.0, 2.0, rgba(ACCENT, 1.0)); }
            // the cover, fitted, or a plain card with the title on it
            self.rect(r, tx, ty, tw, img_h, [0.0, 0.0, 0.0, 0.35]);
            match b.thumbs.get(i) {
                Some(Thumb::Ready(t)) => {
                    let k = (tw / t.w as f32).min(img_h / t.h as f32);
                    let (w, h) = (t.w as f32 * k, t.h as f32 * k);
                    self.image(r, t, tx + (tw - w) / 2.0, ty + (img_h - h) / 2.0, w, h);
                }
                _ => {
                    self.rect(r, tx + 10.0, ty + 8.0, tw - 20.0, img_h - 16.0, [0.16, 0.14, 0.24, 1.0]);
                    self.frame(r, tx + 10.0, ty + 8.0, tw - 20.0, img_h - 16.0, 2.0, rgba(EDGE, 1.0));
                    let label = if it.title.is_empty() { it.name.as_str() } else { it.title.as_str() };
                    let mut ly = ty + 26.0;
                    for l in f.wrap(label, 14, tw - 36.0).iter().take(5) { let w = f.width(l, 14); f.draw(r, &self.proj, l, tx + (tw - w) / 2.0, ly, 14, rgba(INK, 1.0)); ly += 17.0; }
                }
            }
            let label = if it.title.is_empty() { it.name.as_str() } else { it.title.as_str() };
            let line1 = f.fit(label, 14, tw);
            f.draw(r, &self.proj, &line1, tx, ty + img_h + 4.0, 14, if sel { rgba(ACCENT, 1.0) } else { rgba(INK, 1.0) });
            if it.pages > 0 {
                let frac = ((it.page + 1) as f32 / it.pages as f32).clamp(0.0, 1.0);
                self.rect(r, tx, ty + img_h + 22.0, tw, 3.0, rgba(EDGE, 1.0));
                self.rect(r, tx, ty + img_h + 22.0, tw * frac, 3.0, rgba(ACCENT, 1.0));
                let pct = format!("{} %", (frac * 100.0).round() as u32);
                let w = f.width(&pct, 11); f.draw(r, &self.proj, &pct, tx + tw - w, ty + img_h + 25.0, 11, rgba(DIM, 1.0));
                let kind = it.path.rsplit('.').next().unwrap_or("").to_uppercase();
                f.draw(r, &self.proj, &kind, tx, ty + img_h + 25.0, 11, rgba(DIM, 1.0));
            } else {
                let sub = if it.author.is_empty() { it.path.rsplit('.').next().unwrap_or("").to_uppercase() } else { it.author.clone() };
                let sub = f.fit(&sub, 11, tw); f.draw(r, &self.proj, &sub, tx, ty + img_h + 21.0, 11, rgba(DIM, 1.0));
            }
        }
        if rows > rows_shown {
            let frac = first_row as f32 / (rows - rows_shown) as f32;
            self.rect(r, x + pw - 8.0, top, 3.0, bottom - top, rgba(EDGE, 1.0));
            self.rect(r, x + pw - 8.0, top + frac * (bottom - top - 30.0), 3.0, 30.0, rgba(ACCENT, 1.0));
        }
        self.hints(r, fonts, x + 14.0, y + ph - 27.0, &[("A", "read"), ("B", "back")], rgba(DIM, 1.0));
    }

    /// The page picker over an open book: a bar with the place, the page wanted, and the keys that move it.
    fn draw_page_picker(&self, r: &Renderer, fonts: &mut Fonts, cur: usize, target: usize, pages: usize) {
        let (sw, sh) = (self.w, self.h);
        let (pw, ph) = (sw - 60.0, 98.0);
        let (x, y) = (30.0, sh - ph - 44.0);
        self.rect(r, 0.0, 0.0, sw, sh, [0.0, 0.0, 0.0, 0.3]);
        self.panel(r, x, y, pw, ph);
        {
            let Fonts { pix, term: f } = fonts;
            pix.draw(r, &self.proj, &crate::lang::tr("GO TO PAGE"), x + 14.0, y + 12.0, 10, rgba(ACCENT, 1.0));
            let num = format!("{} / {pages}", target + 1);
            let nw = f.width(&num, 24);
            f.draw(r, &self.proj, &num, x + pw - 14.0 - nw, y + 6.0, 24, rgba(INK, 1.0));
        }
        let (bx, by, bw) = (x + 14.0, y + 46.0, pw - 28.0);
        let fr = |i: usize| if pages > 1 { i as f32 / (pages - 1) as f32 } else { 0.0 };
        self.rect(r, bx, by, bw, 6.0, rgba(EDGE, 1.0));
        self.rect(r, bx, by, bw * fr(target), 6.0, rgba(ACCENT, 0.8));
        self.rect(r, bx + bw * fr(cur) - 1.0, by - 5.0, 2.0, 16.0, rgba(DIM, 1.0));   // where the book is open now
        self.rect(r, bx + bw * fr(target) - 4.0, by - 6.0, 8.0, 18.0, rgba(ACCENT, 1.0));
        self.hints(r, fonts, x + 14.0, y + ph - 27.0, &[("< >", "1"), ("^ v", "10"), ("L1 R1", "50"), ("A", "go"), ("B", "back")], rgba(DIM, 1.0));
    }

    fn draw_book_page(&mut self, r: &Renderer, fonts: &mut Fonts, b: &mut Books, time: f32) {
        let (sw, sh) = (self.w, self.h);
        let Some(o) = &mut b.open else { return };
        // a picture page on black: the page shown stays up until the next one is ready
        if o.pictures {
            self.rect(r, 0.0, 0.0, sw, sh, [0.0, 0.0, 0.0, 1.0]);
            let n = o.page;
            // pages far from this one are let go
            let mut i = 0;
            while i < o.cache.len() {
                let k = o.cache[i].0;
                if k + 1 < n || k > n + 2 { if let (_, Thumb::Ready(tex)) = o.cache.remove(i) { tex.delete(&r.g); } } else { i += 1; }
            }
            // the ones on their way
            for (_, t) in o.cache.iter_mut() {
                if let Thumb::Loading(rx) = t {
                    match rx.try_recv() {
                        Ok(Some((w, h, px))) => *t = Thumb::Ready(crate::render::Texture::rgba(&r.g, w, h, &px, false)),
                        Ok(None) | Err(std::sync::mpsc::TryRecvError::Disconnected) => *t = Thumb::Failed,
                        Err(std::sync::mpsc::TryRecvError::Empty) => {}
                    }
                }
            }
            // this page first, then the next, the one before, the one after that: a few at a time
            let mut slots = 2usize.saturating_sub(o.cache.iter().filter(|(_, t)| matches!(t, Thumb::Loading(_))).count());
            for want in [n, n + 1, n.wrapping_sub(1), n + 2] {
                if want >= o.pages || o.cache.iter().any(|(i, _)| *i == want) { continue; }
                if want != n && slots == 0 { continue; }
                let url = o.page_url(want);
                o.cache.push((want, Thumb::Loading(fetch_page(url))));
                slots = slots.saturating_sub(1);
            }
            let failed = o.cache.iter().any(|(k, t)| *k == n && matches!(t, Thumb::Failed));
            let stale = o.ready(n).is_none();
            if !stale { o.shown = Some(n); }
            let tex = if stale { o.shown.and_then(|s| o.ready(s)) } else { o.ready(n) };
            let f = &mut fonts.term;
            if let Some(tex) = tex {
                if b.fit_width {
                    // the width filled, the rest scrolled with up and down
                    let k = sw / tex.w as f32;
                    let h = tex.h as f32 * k;
                    let max = (h - sh).max(0.0);
                    b.scroll = b.scroll.clamp(0.0, max);
                    self.image(r, tex, 0.0, -b.scroll, sw, h);
                    if max > 0.0 { self.rect(r, sw - 4.0, 0.0, 3.0, sh, [1.0, 1.0, 1.0, 0.12]); self.rect(r, sw - 4.0, (b.scroll / max) * (sh - sh * (sh / h)), 3.0, sh * (sh / h), rgba(ACCENT, 0.7)); }
                } else {
                    let k = (sw / tex.w as f32).min(sh / tex.h as f32);
                    let (w, h) = (tex.w as f32 * k, tex.h as f32 * k);
                    self.image(r, tex, (sw - w) / 2.0, (sh - h) / 2.0, w, h);
                }
                if stale { self.rect(r, 0.0, 0.0, sw, sh, [0.0, 0.0, 0.0, 0.35]); }
            } else if failed {
                let t = crate::lang::tr("This page could not be shown"); let w = f.width(&t, 20); f.draw(r, &self.proj, &t, (sw - w) / 2.0, sh / 2.0 - 10.0, 20, rgba(DIM, 1.0));
            }
            if stale && !failed {
                // a small sign that the page asked for is on its way
                let dots = ".".repeat(((time * 3.0) as usize % 3) + 1); let w = f.width(&dots, 24);
                self.rect(r, (sw - 44.0) / 2.0, sh / 2.0 - 22.0, 44.0, 36.0, [0.0, 0.0, 0.0, 0.55]);
                f.draw(r, &self.proj, &dots, (sw - w) / 2.0, sh / 2.0 - 12.0, 24, rgba(INK, 1.0));
            }
            let cap = format!("{} / {}{}", o.page + 1, o.pages, if b.rtl { " ◀" } else { "" });
            let cw = f.width(&cap, 14);
            self.rect(r, sw - cw - 18.0, sh - 24.0, cw + 18.0, 24.0, [0.0, 0.0, 0.0, 0.55]);
            f.draw(r, &self.proj, &cap, sw - cw - 9.0, sh - 20.0, 14, rgba(DIM, 1.0));
            let (fit, rtl) = (b.fit_width, b.rtl);
            self.rect(r, 0.0, sh - 24.0, 420.0, 24.0, [0.0, 0.0, 0.0, 0.55]);
            self.hints(r, fonts, 8.0, sh - 21.0, &[("< >", "page"), ("X", if fit { "whole page" } else { "fit width" }), ("Y", if rtl { "left to right" } else { "right to left" }), ("START", "menu"), ("B", "back")], rgba(DIM, 1.0));
            return;
        }
        // a text page: dark, or paper
        let (paper, font) = (b.paper, b.font);
        let (bg, ink, dim) = if paper { ([0.94, 0.91, 0.84, 1.0], [0.16, 0.13, 0.11, 1.0], [0.48, 0.43, 0.38, 1.0]) } else { (rgba(PANEL, 1.0), rgba(INK, 1.0), rgba(DIM, 1.0)) };
        let line_col = if paper { [0.78, 0.72, 0.62, 1.0] } else { rgba(EDGE, 1.0) };
        let accent = if paper { [0.55, 0.3, 0.1, 1.0] } else { rgba(ACCENT, 1.0) };
        self.rect(r, 0.0, 0.0, sw, sh, [0.02, 0.015, 0.05, 0.6]);
        let (x, y, pw, ph) = (18.0, 18.0, sw - 36.0, sh - 36.0);
        self.rect(r, x + 6.0, y + 6.0, pw, ph, [0.0, 0.0, 0.0, 0.8]);
        self.rect(r, x, y, pw, ph, bg);
        self.frame(r, x, y, pw, ph, 3.0, line_col);
        let (size, _, _) = book_page_size(font);
        {
            let Fonts { pix, term: f } = fonts;
            let title = pix.fit(&o.name.to_uppercase(), 10, pw - 160.0);
            pix.draw(r, &self.proj, &title, x + 14.0, y + 12.0, 10, accent);
            let cap = format!("{} {} / {}", crate::lang::tr("page"), o.page + 1, o.pages);
            let cw = f.width(&cap, 16); f.draw(r, &self.proj, &cap, x + pw - 14.0 - cw, y + 10.0, 16, dim);
            self.rect(r, x + 14.0, y + 30.0, pw - 28.0, 1.0, line_col);
            let lh = size as f32 * 1.25;
            let mut ty = y + 40.0;
            for line in o.text.lines() {
                for l in f.wrap(line, size, pw - 40.0) { if ty > y + ph - 44.0 - lh { break; } f.draw(r, &self.proj, &l, x + 20.0, ty, size, ink); ty += lh; }
                if line.trim().is_empty() { ty += lh * 0.4; }
            }
            if o.loading { let dots = ".".repeat(((time * 3.0) as usize % 3) + 1); f.draw(r, &self.proj, &dots, x + pw / 2.0, y + ph - 44.0, 20, dim); }
        }
        // how far into the book, as a thin line above the hints
        let frac = if o.pages > 1 { o.page as f32 / (o.pages - 1) as f32 } else { 1.0 };
        self.rect(r, x + 14.0, y + ph - 33.0, pw - 28.0, 2.0, line_col);
        self.rect(r, x + 14.0, y + ph - 33.0, (pw - 28.0) * frac, 2.0, accent);
        self.hints(r, fonts, x + 14.0, y + ph - 27.0, &[("< >", "page"), ("X", "size"), ("Y", if paper { "dark" } else { "paper" }), ("START", "menu"), ("B", "back")], dim);
    }
}

/// A record, drawn once: grooves, a label, the hole; transparent outside. Without `label` the label
/// is a window (transparent, with its rim and a dark spindle) for the playing song's cover beneath.
fn make_disc(g: &crate::gl::Gl, label: bool) -> crate::render::Texture {
    let n = 256usize; let mut px = vec![0u8; n * n * 4];
    let (lr, lg, lb) = (0.98f32, 0.31f32, 0.48f32);   // the label, the shelf's pink
    for y in 0..n { for x in 0..n {
        let (dx, dy) = (x as f32 + 0.5 - n as f32 / 2.0, y as f32 + 0.5 - n as f32 / 2.0);
        let r = (dx * dx + dy * dy).sqrt() / (n as f32 / 2.0);
        let ang = dy.atan2(dx);
        let (mut c, mut a) = ([0.0f32; 3], 0.0f32);
        if r < 1.0 {
            a = ((1.0 - r) * (n as f32 / 2.0)).clamp(0.0, 1.0);
            if r < 0.05 { a = ((0.05 - r) * (n as f32 / 2.0)).clamp(0.0, 1.0); a = 1.0 - a; }
            if r < 0.36 && !label {
                // the window: see-through but for a soft rim and the spindle
                let rim = ((r - 0.33) * (n as f32 / 2.0) * 0.5).clamp(0.0, 1.0);
                let spindle = ((0.07 - r) * (n as f32 / 2.0) * 0.5).clamp(0.0, 1.0);
                a = rim.max(spindle) * 0.9;
                c = [0.06, 0.05, 0.08];
            } else if r < 0.36 {
                let k = if (0.33..0.36).contains(&r) { 0.85 } else { 1.0 };
                c = [lr * k, lg * k, lb * k];
                if (0.12..0.14).contains(&r) { c = [0.95, 0.85, 0.9]; }
            } else {
                let groove = 0.07 + 0.035 * ((r * 160.0).sin() * 0.5 + 0.5);
                let sheen = 0.05 * ((ang * 2.0 + 0.6).cos()).max(0.0);
                let v = groove + sheen;
                c = [v, v, v + 0.02];
            }
        }
        let i = (y * n + x) * 4;
        px[i] = (c[0] * 255.0) as u8; px[i + 1] = (c[1] * 255.0) as u8; px[i + 2] = (c[2] * 255.0) as u8; px[i + 3] = (a * 255.0) as u8;
    } }
    crate::render::Texture::rgba(g, n as u32, n as u32, &px, false)
}

fn fmt_secs(s: f64) -> String { let s = s.max(0.0) as u64; format!("{}:{:02}", s / 60, s % 60) }

impl Ui {
    /// An image turned about its centre.
    pub fn image_rot(&self, r: &Renderer, tex: &crate::render::Texture, cx: f32, cy: f32, w: f32, h: f32, angle: f32) {
        let m = self.proj.mul(&M4::translate(v3(cx, cy, 0.0))).mul(&M4::rot_z(angle)).mul(&M4::scale(v3(w, h, 1.0))).mul(&M4::translate(v3(-0.5, -0.5, 0.0)));
        r.draw2(&self.quad, &m, [1.0, 1.0, 1.0, 1.0], Some(tex));
    }

    /// A filled rectangle turned about its own centre (the tonearm).
    pub fn rect_rot(&self, r: &Renderer, cx: f32, cy: f32, w: f32, h: f32, angle: f32, color: [f32; 4]) {
        let m = self.proj.mul(&M4::translate(v3(cx, cy, 0.0))).mul(&M4::rot_z(angle)).mul(&M4::scale(v3(w, h, 1.0))).mul(&M4::translate(v3(-0.5, -0.5, 0.0)));
        r.draw2(&self.quad, &m, color, None);
    }
    /// A small framed label, the look of a button.
    fn pill(&self, r: &Renderer, f: &mut Font, x: f32, y: f32, key: &str, label: &str, on: bool) -> f32 {
        let (kw, lw) = (f.width(key, 14), f.width(label, 14));
        let w = kw + lw + 26.0;
        self.rect(r, x, y, w, 22.0, if on { rgba(ACCENT, 0.18) } else { [1.0, 1.0, 1.0, 0.05] });
        self.frame(r, x, y, w, 22.0, 2.0, if on { rgba(ACCENT, 1.0) } else { rgba(EDGE, 1.0) });
        f.draw(r, &self.proj, key, x + 8.0, y + 3.0, 14, rgba(ACCENT, 1.0));
        f.draw(r, &self.proj, label, x + 8.0 + kw + 8.0, y + 3.0, 14, rgba(INK, 1.0));
        w
    }

    pub fn draw_music(&mut self, r: &Renderer, fonts: &mut Fonts, m: &mut Music, time: f32) {
        let Fonts { pix, term: f } = fonts;
        let (sw, sh) = (self.w, self.h);
        self.rect(r, 0.0, 0.0, sw, sh, [0.02, 0.015, 0.05, 0.6]);
        let (x, y, pw, ph) = (18.0, 18.0, sw - 36.0, sh - 36.0);
        self.panel(r, x, y, pw, ph);
        let shown = m.shown();
        let playing = m.playing_path().map(String::from);
        let is_playing = m.is_playing();
        // the title line
        pix.draw(r, &self.proj, &crate::lang::tr("MUSIC"), x + 14.0, y + 12.0, 10, rgba(ACCENT, 1.0));
        let count = if shown.len() == m.songs.len() { format!("{} {}", shown.len(), crate::lang::tr("songs")) } else { format!("{} / {} {}", shown.len(), m.songs.len(), crate::lang::tr("songs")) };
        let cw = f.width(&count, 16); f.draw(r, &self.proj, &count, x + pw - 14.0 - cw, y + 10.0, 16, rgba(DIM, 1.0));
        let lw = pw * 0.52;
        // the chips: ALL and HISTORY, then the artist, album, genre, playlist or folder the list is narrowed
        // to and the words searched for, the one in force lit (X browses, Y searches)
        let mut cx0 = x + 14.0; let cy0 = y + 32.0;
        let mut chips: Vec<(String, bool)> = vec![(crate::lang::tr("ALL").to_string(), m.filter.is_none() && m.query.is_empty())];
        chips.push((crate::lang::tr("HISTORY").to_string(), matches!(&m.filter, Some((k, _)) if *k == "history")));
        if let Some((k, v)) = &m.filter { if *k != "history" { chips.push((format!("{} · {}", crate::lang::tr(k).to_uppercase(), v.to_uppercase()), true)); } }
        if !m.query.is_empty() { chips.push((format!("\"{}\"", m.query), true)); }
        for (label, on) in &chips {
            let label = f.fit(label, 12, x + lw - 10.0 - cx0 - 14.0);
            let w = f.width(&label, 12) + 14.0;
            if cx0 + w > x + lw - 10.0 { break; }
            self.rect(r, cx0, cy0, w, 18.0, if *on { rgba(ACCENT, 1.0) } else { [1.0, 1.0, 1.0, 0.07] });
            f.draw(r, &self.proj, &label, cx0 + 7.0, cy0 + 2.0, 12, if *on { [0.08, 0.05, 0.1, 1.0] } else { rgba(DIM, 1.0) });
            cx0 += w + 6.0;
        }
        // the list
        let top = y + 58.0; let bottom = y + ph - 34.0; let row = 32.0;
        let rows = (((bottom - top) / row).floor().max(1.0)) as usize;
        if m.loading { f.draw(r, &self.proj, &crate::lang::tr("Looking on the cards"), x + 30.0, top + 10.0, 20, rgba(INK, 1.0)); }
        else if shown.is_empty() { for (k, l) in f.wrap(&crate::lang::tr(if m.songs.is_empty() { "Nothing found. Put the files in a folder named music on the games card." } else { "No song matches." }), 18, lw - 40.0).iter().enumerate() { f.draw(r, &self.proj, l, x + 30.0, top + 10.0 + k as f32 * 22.0, 18, rgba(INK, 1.0)); } }
        let first = if m.sel + 1 > rows { m.sel + 1 - rows } else { 0 };
        // the pictures inside the songs on screen (and the playing one, for the record), a few at a time
        let mut want: Vec<usize> = shown.iter().skip(first).take(rows).copied().collect();
        if let Some(i) = m.playing_index() { if !want.contains(&i) { want.push(i); } }
        let mut loading = m.art.iter().filter(|t| matches!(t, Thumb::Loading(_))).count();
        for i in want {
            let next = match m.art.get(i) {
                Some(Thumb::Pending) if loading < 4 => { loading += 1; Some(Thumb::Loading(fetch_thumb(m.songs[i].art_url.clone()))) }
                Some(Thumb::Loading(rx)) => match rx.try_recv() {
                    Ok(Some((w, h, px))) => Some(Thumb::Ready(crate::render::Texture::rgba(&r.g, w, h, &px, false))),
                    Ok(None) | Err(std::sync::mpsc::TryRecvError::Disconnected) => Some(Thumb::Failed),
                    Err(std::sync::mpsc::TryRecvError::Empty) => None,
                },
                _ => None,
            };
            if let Some(t) = next { m.art[i] = t; }
        }
        for (k, &i) in shown.iter().enumerate().skip(first).take(rows) {
            let s = &m.songs[i];
            let ry = top + (k - first) as f32 * row;
            // the picture, or a plain square
            let (px0, ps) = (x + 14.0, row - 6.0);
            match m.art.get(i) { Some(Thumb::Ready(t)) => self.image(r, t, px0, ry + 3.0, ps, ps), _ => self.rect(r, px0, ry + 3.0, ps, ps, [1.0, 1.0, 1.0, 0.07]) }
            let sel = k == m.sel;
            let now = playing.as_deref() == Some(s.path.as_str());
            if sel { self.rect(r, x + 8.0, ry, lw - 12.0, row, rgba(ACCENT, 0.14)); }
            self.rect(r, x + 14.0, ry + row - 1.0, lw - 24.0, 1.0, rgba(EDGE, 0.5));
            if now {
                // three bars that dance while it plays
                for b in 0..3 { let hgt = if is_playing { 4.0 + 8.0 * ((time * (5.0 + b as f32 * 1.7) + b as f32).sin() * 0.5 + 0.5) } else { 4.0 }; self.rect(r, x + 42.0 + b as f32 * 5.0, ry + row / 2.0 + 6.0 - hgt, 3.0, hgt, rgba(0xffd166, 1.0)); }
            } else if sel { self.rect(r, x + 44.0, ry + 8.0, 8.0, 10.0, rgba(ACCENT, 1.0)); }
            let col = if sel { rgba(ACCENT, 1.0) } else if now { rgba(0xffd166, 1.0) } else { rgba(INK, 1.0) };
            let right = if s.seconds > 0 { fmt_secs(s.seconds as f64) } else if m.filter.is_none() { s.dir.clone() } else { String::new() };
            let rw0 = if right.is_empty() { 0.0 } else { f.width(&right, 12) + 10.0 };
            let label = f.fit(s.label(), 17, lw - 72.0 - rw0);
            f.draw(r, &self.proj, &label, x + 62.0, ry + 2.0, 17, col);
            let by = f.fit(&s.by(), 11, lw - 72.0 - rw0);
            f.draw(r, &self.proj, &by, x + 62.0, ry + 19.0, 11, rgba(DIM, 1.0));
            if !right.is_empty() { f.draw(r, &self.proj, &right, x + lw - 10.0 - rw0 + 10.0, ry + 10.0, 12, rgba(DIM, 1.0)); }
        }
        if shown.len() > rows {
            let frac = first as f32 / (shown.len() - rows) as f32;
            self.rect(r, x + lw - 4.0, top, 3.0, bottom - top, rgba(EDGE, 1.0));
            self.rect(r, x + lw - 4.0, top + frac * (bottom - top - 30.0), 3.0, 30.0, rgba(ACCENT, 1.0));
        }
        // the stage: the record under a soft light, the playing song's cover on its label, the tonearm
        // on it while it plays
        if self.disc.is_none() { self.disc = Some(make_disc(&r.g, true)); }
        if self.disc_open.is_none() { self.disc_open = Some(make_disc(&r.g, false)); }
        if is_playing { m.angle += (time - m.last_time).clamp(0.0, 0.1) * 2.4; }
        m.last_time = time;
        let rx = x + lw + 8.0; let rw = pw - lw - 22.0;
        let stage_h = (bottom - top) * 0.56 + 26.0;
        self.rect(r, rx, y + 32.0, rw, stage_h, [0.0, 0.0, 0.0, 0.28]);
        let d = (rw * 0.74).min(stage_h - 24.0);
        let cx = rx + rw * 0.46; let cy = y + 32.0 + stage_h / 2.0;
        let cover = m.playing_index().and_then(|i| match m.art.get(i) { Some(Thumb::Ready(t)) => Some(t), _ => None });
        if let Some(t) = &self.disc { let mm = self.proj.mul(&M4::translate(v3(cx + 4.0, cy + 6.0, 0.0))).mul(&M4::rot_z(m.angle)).mul(&M4::scale(v3(d, d, 1.0))).mul(&M4::translate(v3(-0.5, -0.5, 0.0))); r.draw2(&self.quad, &mm, [0.0, 0.0, 0.0, 0.45], Some(t)); }   // its shadow: the same picture, dark, offset
        match (cover, &self.disc_open, &self.disc) {
            // the cover turns under the record's window: the label is 0.36 of the record across, so a square
            // that size covers it and its corners hide under the grooves
            (Some(c), Some(open), _) => { self.image_rot(r, c, cx, cy, d * 0.37, d * 0.37, m.angle); self.image_rot(r, open, cx, cy, d, d, m.angle); }
            (_, _, Some(t)) => self.image_rot(r, t, cx, cy, d, d, m.angle),
            _ => {}
        }
        let (ax, ay) = (rx + rw - 22.0, y + 32.0 + 22.0);   // the arm's pivot, top right of the stage
        let arm: f32 = if is_playing { 0.62 } else { 0.38 };
        let len = d * 0.62;
        self.rect(r, ax - 7.0, ay - 7.0, 14.0, 14.0, rgba(0xd9d4e3, 1.0));
        self.rect_rot(r, ax - (len / 2.0) * arm.cos(), ay + (len / 2.0) * arm.sin(), len, 5.0, -arm, rgba(0xd9d4e3, 1.0));
        self.rect_rot(r, ax - len * arm.cos(), ay + len * arm.sin(), 14.0, 9.0, -arm, rgba(0xb8b2c4, 1.0));
        // the song, the time, the bar, the controls
        let st = &m.status;
        let (name, dir) = match (st["running"].as_bool(), st["path"].as_str()) {
            (Some(true), Some(p)) => { let song = m.songs.iter().find(|s| s.path == p); (song.map(|s| s.label().to_string()).or_else(|| st["title"].as_str().map(String::from)).unwrap_or_default(), song.map(|s| s.by()).unwrap_or_default()) }
            _ => (crate::lang::tr("Nothing playing").to_string(), String::new()),
        };
        let mut ty = y + 32.0 + stage_h + 10.0;
        for l in f.wrap(&name, 20, rw - 8.0).iter().take(2) { let w = f.width(l, 20); f.draw(r, &self.proj, l, rx + (rw - w) / 2.0, ty, 20, rgba(INK, 1.0)); ty += 22.0; }
        let dir = if st["running"].as_bool() == Some(true) { dir } else if shown.is_empty() { String::new() } else { crate::lang::tr("A plays the song under the cursor").to_string() };
        if !dir.is_empty() { let dir = f.fit(&dir, 14, rw - 8.0); let w = f.width(&dir, 14); f.draw(r, &self.proj, &dir, rx + (rw - w) / 2.0, ty, 14, rgba(DIM, 1.0)); }
        ty += 20.0;
        let (pos, dur) = (st["pos"].as_f64().unwrap_or(0.0), st["duration"].as_f64().unwrap_or(0.0));
        let (bx, bw) = (rx + 8.0, rw - 16.0);
        self.rect(r, bx, ty + 6.0, bw, 5.0, rgba(EDGE, 1.0));
        if st["running"].as_bool() == Some(true) && dur > 0.0 {
            let k = (pos / dur).clamp(0.0, 1.0) as f32;
            self.rect(r, bx, ty + 6.0, bw * k, 5.0, rgba(ACCENT, 1.0));
            self.rect(r, bx + bw * k - 3.0, ty + 3.0, 6.0, 11.0, rgba(INK, 1.0));
        }
        let (tl, tr_) = (fmt_secs(pos), fmt_secs(dur));
        f.draw(r, &self.proj, &tl, bx, ty + 16.0, 13, rgba(DIM, 1.0));
        let trw = f.width(&tr_, 13); f.draw(r, &self.proj, &tr_, bx + bw - trw, ty + 16.0, 13, rgba(DIM, 1.0));
        let by = y + ph - 62.0;
        let paused = st["pause"].as_bool() == Some(true);
        let play_label = crate::lang::tr(if is_playing { "PAUSE" } else { "PLAY" }).to_string();
        let total = f.width("L1", 14) + f.width("PREV", 14) + 26.0 + 8.0 + f.width("A", 14) + f.width(&play_label, 14) + 26.0 + 8.0 + f.width("R1", 14) + f.width("NEXT", 14) + 26.0;
        let mut px0 = rx + (rw - total) / 2.0;
        px0 += self.pill(r, f, px0, by, "L1", "PREV", false) + 8.0;
        px0 += self.pill(r, f, px0, by, "A", &play_label, is_playing || paused) + 8.0;
        self.pill(r, f, px0, by, "R1", "NEXT", false);
        // the keys, as caps
        let hints = [("A", "play"), ("< >", "seek"), ("X", "browse"), ("Y", "search"), ("START", "song"), ("SELECT", "shuffle"), ("B", "back")];
        let width = |f: &mut Font, pix: &mut Font, size: u32| hints.iter().map(|(k, l)| pix.width(k, 7) + 12.0 + 5.0 + f.width(&crate::lang::tr(l), size) + 12.0).sum::<f32>();
        let size: u32 = if width(f, pix, 14) <= pw - 28.0 { 14 } else { 12 };
        let (mut hx, hy) = (x + 14.0, y + ph - 27.0);
        for (k, l) in hints {
            hx += self.kbd(r, pix, k, hx, hy) + 5.0;
            let l = crate::lang::tr(l);
            f.draw(r, &self.proj, &l, hx, hy + 1.0, size, rgba(DIM, 1.0));
            hx += f.width(&l, size) + 12.0;
        }
    }
}

impl Ui {
    /// The song playing while the shelf is browsed: a strip under the header with a small turning record,
    /// the name, the time and a bar. Y opens the little music menu.
    pub fn draw_now_playing(&mut self, r: &Renderer, fonts: &mut Fonts, st: &serde_json::Value, name: &str, angle: f32) {
        let Fonts { term: f, .. } = fonts;
        if self.disc.is_none() { self.disc = Some(make_disc(&r.g, true)); }
        let (sw, h) = (self.w, 26.0);
        let w = (sw * 0.56).min(360.0);
        let (x, y) = ((sw - w) / 2.0, 32.0);
        self.rect(r, x + 3.0, y + 3.0, w, h, [0.0, 0.0, 0.0, 0.6]);
        self.rect(r, x, y, w, h, rgba(PANEL, 0.94));
        self.frame(r, x, y, w, h, 2.0, rgba(EDGE, 1.0));
        if let Some(t) = &self.disc { self.image_rot(r, t, x + 15.0, y + h / 2.0, 20.0, 20.0, angle); }
        let (pos, dur) = (st["pos"].as_f64().unwrap_or(0.0), st["duration"].as_f64().unwrap_or(0.0));
        let paused = st["pause"].as_bool() == Some(true);
        let time = format!("{}{} / {}", if paused { "II " } else { "" }, fmt_secs(pos), fmt_secs(dur));
        let hint = "Y";
        let tw = f.width(&time, 14); let hw = f.width(hint, 14);
        let label = f.fit(name, 14, w - 30.0 - tw - hw - 30.0);
        f.draw(r, &self.proj, &label, x + 30.0, y + 4.0, 14, rgba(INK, 1.0));
        f.draw(r, &self.proj, &time, x + w - 14.0 - hw - 10.0 - tw, y + 4.0, 14, rgba(DIM, 1.0));
        f.draw(r, &self.proj, hint, x + w - 10.0 - hw, y + 4.0, 14, rgba(ACCENT, 1.0));
        self.rect(r, x + 30.0, y + h - 5.0, w - 44.0, 2.0, rgba(EDGE, 1.0));
        if dur > 0.0 { self.rect(r, x + 30.0, y + h - 5.0, (w - 44.0) * (pos / dur).clamp(0.0, 1.0) as f32, 2.0, rgba(ACCENT, 1.0)); }
    }
}
