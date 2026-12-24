//! Cheat codes for the cores. A code becomes a list of operations: a RAM write done after every
//! frame (GameShark / CodeBreaker style, "patch memory") or a ROM patch applied once (Game Genie
//! style, "patch the cartridge"). Formats, by system:
//!   gb / gbc: GameShark `01VVLLHH` (value VV at address HHLL), Game Genie `ABC-DEF` / `ABC-DEF-GHI`
//!   nes:      Game Genie 6 or 8 letters (`SXIOPO`, `SLXPLOVS`), raw `AAAA:VV`
//!   gba:      CodeBreaker `3AAAAAAA 00VV` (8-bit), `8AAAAAAA VVVV` (16-bit), raw `AAAAAAAA:VV`
//!   any:      raw `AAAA:VV` / `AAAAAAAA:VVVV` in the console's CPU addresses, several joined by `+`
//! Addresses are the console's CPU addresses; [`Cheat::apply`] turns them into the core's
//! [`Core::peek`] layout for RAM and into ROM offsets for patches.

use crate::prelude::*;
use crate::Core;
use alloc::string::ToString;

#[derive(Clone, Debug, PartialEq)]
pub enum Op {
    /// Write `val` at the CPU address every frame.
    Ram { addr: u32, val: u8 },
    /// Patch the ROM: every place that maps to CPU `addr` and (when given) holds `cmp` gets `val`.
    Rom { addr: u32, val: u8, cmp: Option<u8> },
}

#[derive(Clone, Debug)]
pub struct Cheat { pub name: String, pub code: String, pub on: bool, pub ops: Vec<Op> }

/// Parses one cheat (several codes may be joined by `+` or spaces between full codes).
pub fn parse(system: &str, code: &str) -> Result<Vec<Op>, String> {
    let mut ops = vec![];
    let text = code.trim().to_uppercase();
    if text.is_empty() { return Err("empty code".into()); }
    for part in text.split('+').map(str::trim).filter(|p| !p.is_empty()) {
        if let Some((a, v)) = part.split_once(':') {
            // raw address:value
            let addr = u32::from_str_radix(a.trim(), 16).map_err(|_| format!("bad address in {part}"))?;
            let v = v.trim();
            let val = u32::from_str_radix(v, 16).map_err(|_| format!("bad value in {part}"))?;
            match v.len() { 1 | 2 => ops.push(Op::Ram { addr, val: val as u8 }), 4 => { ops.push(Op::Ram { addr, val: val as u8 }); ops.push(Op::Ram { addr: addr + 1, val: (val >> 8) as u8 }); } _ => return Err(format!("value too long in {part}")) }
            continue;
        }
        match system {
            "gb" | "gbc" => {
                let clean: String = part.chars().filter(|c| *c != '-').collect();
                if clean.len() == 8 && part.chars().all(|c| c.is_ascii_hexdigit()) {
                    // GameShark: 01 VV LL HH
                    let b = u32::from_str_radix(&clean, 16).map_err(|_| format!("bad code {part}"))?;
                    let (ty, val, lo, hi) = ((b >> 24) & 255, (b >> 16) & 255, (b >> 8) & 255, b & 255);
                    if ty != 0x01 && ty != 0x00 && !(0x90..=0x97).contains(&ty) { return Err(format!("unsupported GameShark type {ty:02X} in {part}")); }
                    ops.push(Op::Ram { addr: (hi << 8) | lo, val: val as u8 });
                } else if (clean.len() == 6 || clean.len() == 9) && clean.chars().all(|c| c.is_ascii_hexdigit()) {
                    // Game Genie: ABC-DEF(-GHI): value AB, address FCDE with F inverted, compare from G and I
                    let h: Vec<u32> = clean.chars().map(|c| c.to_digit(16).unwrap()).collect();
                    let val = ((h[0] << 4) | h[1]) as u8;
                    let addr = ((h[5] ^ 0xF) << 12) | (h[2] << 8) | (h[3] << 4) | h[4];
                    let cmp = if clean.len() == 9 { let c = ((h[6] << 4) | h[8]) as u8; Some((c.rotate_right(2)) ^ 0xBA) } else { None };
                    ops.push(Op::Rom { addr, val, cmp });
                } else { return Err(format!("not a GameShark or Game Genie code: {part}")); }
            }
            "nes" => {
                const T: &str = "APZLGITYEOXUKSVN";
                let n: Vec<u32> = part.chars().map(|c| T.find(c).map(|i| i as u32)).collect::<Option<_>>().ok_or_else(|| format!("not a Game Genie code: {part}"))?;
                if n.len() != 6 && n.len() != 8 { return Err(format!("a Game Genie code has 6 or 8 letters: {part}")); }
                let addr = 0x8000 | ((n[3] & 7) << 12) | ((n[5] & 7) << 8) | ((n[4] & 8) << 8) | ((n[2] & 7) << 4) | ((n[1] & 8) << 4) | (n[4] & 7) | (n[3] & 8);
                let (val, cmp) = if n.len() == 6 {
                    (((n[1] & 7) << 4) | ((n[0] & 8) << 4) | (n[0] & 7) | (n[5] & 8), None)
                } else {
                    (((n[1] & 7) << 4) | ((n[0] & 8) << 4) | (n[0] & 7) | (n[7] & 8), Some((((n[7] & 7) << 4) | ((n[6] & 8) << 4) | (n[6] & 7) | (n[5] & 8)) as u8))
                };
                ops.push(Op::Rom { addr, val: val as u8, cmp });
            }
            "gba" => {
                let clean: String = part.chars().filter(|c| !c.is_whitespace()).collect();
                if clean.len() != 12 || !clean.chars().all(|c| c.is_ascii_hexdigit()) { return Err(format!("not a CodeBreaker code (8 + 4 hex digits): {part}")); }
                let a = u32::from_str_radix(&clean[..8], 16).unwrap();
                let v = u32::from_str_radix(&clean[8..], 16).unwrap();
                let (ty, addr) = (a >> 28, a & 0x0FFF_FFFF);
                match ty {
                    3 => ops.push(Op::Ram { addr, val: v as u8 }),
                    8 => { ops.push(Op::Ram { addr, val: v as u8 }); ops.push(Op::Ram { addr: addr + 1, val: (v >> 8) as u8 }); }
                    _ => return Err(format!("unsupported CodeBreaker type {ty:X} in {part} (8-bit `3…` and 16-bit `8…` writes work)")),
                }
            }
            // other systems: the code is kept as typed and handed to the core (libretro cores decode
            // Game Genie, Action Replay, GameShark… themselves); nothing for us to do each frame
            _ => {}
        }
    }
    Ok(ops)
}

/// A CPU address in the core's `peek` / `poke` layout (None: not RAM the cheats can reach).
pub fn ram_addr(system: &str, addr: u32) -> Option<u32> {
    match system {
        "gb" | "gbc" => match addr { 0x8000..=0xFFFF => Some(addr), 0x10000..=0x15FFF => Some(addr), _ => None },
        "nes" => match addr { 0x0000..=0x1FFF | 0x6000..=0x7FFF => Some(addr), _ => None },
        "sms" | "gg" => match addr { 0xC000..=0xFFFF => Some((addr - 0xC000) & 0x1FFF), _ => None },
        "pce" => match addr { 0x2000..=0x3FFF => Some(addr - 0x2000), 0x0000..=0x1FFF => Some(addr), _ => None },
        "ngp" => match addr { 0x4000..=0x7FFF => Some(addr - 0x4000), 0x0000..=0x3FFF => Some(addr), _ => None },
        "ws" => match addr { 0x0000..=0xFFFF => Some(addr), _ => None },
        "a26" => match addr { 0x80..=0xFF => Some(addr - 0x80), 0x00..=0x7F => Some(addr), _ => None },
        "lynx" => match addr { 0x0000..=0xFFFF => Some(addr), _ => None },
        "md" => match addr { 0xFF0000..=0xFFFFFF => Some(addr & 0xFFFF), 0x200000..=0x20FFFF => Some(0x10000 + (addr & 0xFFFF)), 0x0000..=0x1FFFF => Some(addr), _ => None },
        "snes" => match addr { 0x7E0000..=0x7FFFFF => Some(addr - 0x7E0000), 0x0000..=0x3FFFF => Some(addr), _ => None },
        "psx" => match addr & 0x1FFFFFFF { 0..=0x7FFFFF => Some(addr & 0x1FFFFF), _ => None },
        "a78" => match addr { 0x1800..=0x27FF => Some(addr - 0x1800), 0x40..=0xFF => Some(addr + 0x800), 0x140..=0x1FF => Some(addr + 0x800), 0x0000..=0x0FFF => Some(addr), _ => None },
        "vb" => match addr { 0x0500_0000..=0x05FF_FFFF => Some(addr & 0xFFFF), 0x0600_0000..=0x06FF_FFFF => Some(0x10000 + (addr & 0xFFFF)), 0x0000..=0x1FFFF => Some(addr), _ => None },
        "gba" => match addr {
            0x0300_0000..=0x0300_7FFF => Some(addr - 0x0300_0000),
            0x0200_0000..=0x0203_FFFF => Some(addr - 0x0200_0000 + 0x8000),
            0x0E00_0000..=0x0E00_FFFF => Some(addr - 0x0E00_0000 + 0x48000),
            _ => None,
        },
        _ => None,
    }
}

/// ROM patch targets: offsets in the ROM data that map to CPU `addr` (every bank).
pub fn rom_offsets(system: &str, addr: u32, rom_len: usize) -> Vec<usize> {
    let mut out = vec![];
    match system {
        "gb" | "gbc" => {
            let a = addr as usize;
            if a < 0x4000 { if a < rom_len { out.push(a); } }
            else if a < 0x8000 { let mut o = a - 0x4000; while o < rom_len { out.push(o); o += 0x4000; } }
        }
        "nes" => { let mut o = (addr as usize) & 0x1FFF; let step = 0x2000; while o < rom_len { out.push(o); o += step; } }
        _ => {}
    }
    out
}

impl Cheat {
    pub fn new(system: &str, name: &str, code: &str, on: bool) -> Result<Cheat, String> {
        let ops = parse(system, code)?;
        Ok(Cheat { name: if name.trim().is_empty() { code.trim().to_string() } else { name.trim().to_string() }, code: code.trim().to_string(), on, ops })
    }
}

/// Keeps the ROM's original bytes so a patch can be undone when the cheat is switched off.
pub struct Cheats { pub system: String, pub list: Vec<Cheat>, originals: Vec<(usize, u8)>, patched: bool }

impl Cheats {
    pub fn new(system: &str) -> Cheats { Cheats { system: system.into(), list: vec![], originals: vec![], patched: false } }
    pub fn any_on(&self) -> bool { self.list.iter().any(|c| c.on) }

    /// The on/off set changed: re-patch the ROM (NES PRG patches need the core's PRG; GB its ROM).
    pub fn sync(&mut self, core: &mut dyn Core) {
        let rom = core.rom_mut();
        for (o, b) in self.originals.drain(..) { if o < rom.len() { rom[o] = b; } }
        self.patched = false;
        for c in self.list.iter().filter(|c| c.on) {
            for op in &c.ops {
                if let Op::Rom { addr, val, cmp } = op {
                    for o in rom_offsets(&self.system, *addr, rom.len()) {
                        if cmp.is_some_and(|x| rom[o] != x) { continue; }
                        self.originals.push((o, rom[o]));
                        rom[o] = *val;
                        self.patched = true;
                    }
                }
            }
        }
    }

    /// After every frame: the RAM writes.
    pub fn frame(&self, core: &mut dyn Core) {
        for c in self.list.iter().filter(|c| c.on) {
            for op in &c.ops {
                if let Op::Ram { addr, val } = op { if let Some(a) = ram_addr(&self.system, *addr) { core.poke(a, *val); } }
            }
        }
    }

    /// The cheats file: one per line, `on|name|code` or `off|name|code`. Bad lines are skipped.
    pub fn parse_file(system: &str, text: &str) -> Cheats {
        let mut out = Cheats::new(system);
        for line in text.lines() {
            let mut it = line.splitn(3, '|');
            let (Some(state), Some(name), Some(code)) = (it.next(), it.next(), it.next()) else { continue };
            if let Ok(c) = Cheat::new(system, name, code, state.trim() == "on") { out.list.push(c); }
        }
        out
    }
    pub fn to_file(&self) -> String {
        self.list.iter().map(|c| format!("{}|{}|{}\n", if c.on { "on" } else { "off" }, c.name.replace('|', "/"), c.code)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn gameshark_gb() {
        assert_eq!(parse("gb", "01FF16D0").unwrap(), vec![Op::Ram { addr: 0xD016, val: 0xFF }]);
    }
    #[test]
    fn game_genie_gb() {
        // a known code: 00A-17B-C49 -> value 00 at 0x4711? we check the documented formula instead
        let ops = parse("gb", "3EA-A4E-F7A").unwrap();
        assert_eq!(ops, vec![Op::Rom { addr: 0x1AA4, val: 0x3E, cmp: Some(0x04) }]);
    }
    #[test]
    fn game_genie_nes() {
        // Super Mario Bros. infinite lives: SXIOPO = value 0xAD at 0x91D9 (6 letters, no compare)
        assert_eq!(parse("nes", "SXIOPO").unwrap(), vec![Op::Rom { addr: 0x91D9, val: 0xAD, cmp: None }]);
        // 8 letters carry a compare byte
        assert!(matches!(parse("nes", "SLXPLOVS").unwrap()[0], Op::Rom { cmp: Some(_), .. }));
    }
    #[test]
    fn codebreaker_gba() {
        assert_eq!(parse("gba", "32001234 0063").unwrap(), vec![Op::Ram { addr: 0x2001234, val: 0x63 }]);
        assert_eq!(parse("gba", "82001234 1234").unwrap().len(), 2);
        assert_eq!(ram_addr("gba", 0x0300_0010), Some(0x10));
        assert_eq!(ram_addr("gba", 0x0200_0010), Some(0x8010));
    }
    #[test]
    fn raw_and_file() {
        assert_eq!(parse("nes", "0075:09").unwrap(), vec![Op::Ram { addr: 0x75, val: 9 }]);
        let c = Cheats::parse_file("nes", "on|Lives|0075:09\noff|Bad|ZZZZ\noff|Genie|SXIOPO\n");
        assert_eq!(c.list.len(), 2);
        assert!(c.any_on());
        assert_eq!(c.to_file(), "on|Lives|0075:09\noff|Genie|SXIOPO\n");
    }
}
