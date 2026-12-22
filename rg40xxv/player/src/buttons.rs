//! Per-game button map and turbo, kept next to the save states (`<prefix>.buttons`):
//! each console button (A, B, X, Y, L, R, Select, Start) can be played by any physical one, and
//! any of them can be turbo (pressed and released every other frame while held).

use retro_cores::btn;
use std::path::Path;

/// The remappable buttons, in menu order: (name, core bit).
pub const ROLES: [(&str, u32); 8] = [("A", btn::A), ("B", btn::B), ("X", btn::X), ("Y", btn::Y), ("L1", btn::L), ("R1", btn::R), ("SELECT", btn::SELECT), ("START", btn::START)];

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Buttons {
    /// `to[i]` = the core bit the physical ROLES[i] button sends.
    pub to: [u32; 8],
    /// turbo on the core bit (a mask)
    pub turbo: u32,
}

impl Default for Buttons {
    fn default() -> Buttons { Buttons { to: ROLES.map(|r| r.1), turbo: 0 } }
}

impl Buttons {
    pub fn is_default(&self) -> bool { *self == Buttons::default() }
    fn file(prefix: &Path) -> std::path::PathBuf { let mut p = prefix.as_os_str().to_owned(); p.push(".buttons"); p.into() }
    pub fn load(prefix: &Path) -> Buttons {
        let mut b = Buttons::default();
        if let Ok(t) = std::fs::read_to_string(Self::file(prefix)) {
            for line in t.lines() {
                let Some((k, v)) = line.split_once('=') else { continue };
                if k == "turbo" { b.turbo = v.split(',').filter_map(|n| ROLES.iter().find(|r| r.0 == n.trim()).map(|r| r.1)).fold(0, |m, x| m | x); }
                else if let (Some(i), Some(t)) = (ROLES.iter().position(|r| r.0 == k.trim()), ROLES.iter().find(|r| r.0 == v.trim())) { b.to[i] = t.1; }
            }
        }
        b
    }
    pub fn save(&self, prefix: &Path) {
        let p = Self::file(prefix);
        if self.is_default() { let _ = std::fs::remove_file(p); return; }
        if let Some(d) = p.parent() { let _ = std::fs::create_dir_all(d); }
        let mut t = String::new();
        for (i, r) in ROLES.iter().enumerate() { t += &format!("{}={}\n", r.0, ROLES.iter().find(|x| x.1 == self.to[i]).map(|x| x.0).unwrap_or(r.0)); }
        let turbo: Vec<&str> = ROLES.iter().filter(|r| self.turbo & r.1 != 0).map(|r| r.0).collect();
        t += &format!("turbo={}\n", turbo.join(","));
        let _ = std::fs::write(p, t);
    }
    /// The physical buttons `b` (core bits as the pad sends them) as the game sees them.
    pub fn apply(&self, b: u32, frame: u64) -> u32 {
        let mut out = b & !(ROLES.iter().fold(0, |m, r| m | r.1));
        for (i, r) in ROLES.iter().enumerate() { if b & r.1 != 0 { out |= self.to[i]; } }
        if self.turbo != 0 && frame % 2 == 1 { out &= !self.turbo; }
        out
    }
    /// Next target for physical button i (left / right in the menu).
    pub fn cycle(&mut self, i: usize, d: i32) {
        let cur = ROLES.iter().position(|r| r.1 == self.to[i]).unwrap_or(i) as i32;
        let n = ROLES.len() as i32;
        self.to[i] = ROLES[((cur + d + n) % n) as usize].1;
    }
    pub fn labels(&self) -> Vec<(String, String)> {
        let mut v: Vec<(String, String)> = ROLES.iter().enumerate().map(|(i, r)| {
            let target = ROLES.iter().find(|x| x.1 == self.to[i]).map(|x| x.0).unwrap_or("?");
            let turbo = if self.turbo & self.to[i] != 0 { " · turbo" } else { "" };
            (format!("{} button", r.0), format!("plays {target}{turbo}"))
        }).collect();
        v.push(("Reset to normal".into(), String::new()));
        v.push(("Back".into(), String::new()));
        v
    }
}
