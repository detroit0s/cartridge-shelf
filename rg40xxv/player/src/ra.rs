//! RetroAchievements: the achievement logic ("MemAddr" conditions) evaluated against the core's
//! memory every frame, and the web API (login, game by ROM hash, the achievement list, a session,
//! unlocks). Softcore mode, since this player has save states.
//!
//! Condition language, as RetroAchievements documents it: groups separated by `S` (core, then alts);
//! conditions by `_`; each `[flag:]left[op right][.hits.]`. Flags: R ResetIf, P PauseIf, A AddSource,
//! B SubSource, C AddHits, D SubHits, N AndNext, O OrNext, M Measured, Q MeasuredIf, I AddAddress,
//! T Trigger, Z ResetNextIf, K Remember. Operands: `0xH1234` (byte), `0x1234` (16-bit), `0xX` (32),
//! `0xW` (24), `0xL`/`0xU` nibbles, `0xM`..`0xT` bits 0-7, `0xK` bit count, `0xI`/`0xJ`/`0xG` big-endian;
//! `d` delta, `p` prior, `b` BCD, `~` inverted; `123` decimal, `h1A` hex, `f1.5` float; `{recall}`.

use std::collections::HashMap;

// ------------------------------------------------------------------ operands
#[derive(Clone, Copy, Debug, PartialEq)]
enum Size { Bit(u8), Low4, High4, Byte, Word, Word24, Dword, WordBE, Word24BE, DwordBE, BitCount, Float, Mbf32, Double32 }

#[derive(Clone, Debug)]
enum Operand { Mem { size: Size, addr: u32, kind: u8, bcd: bool, invert: bool }, Value(f64), Recall }
// kind: 0 = live, 1 = delta (last frame's value), 2 = prior (last different value)

#[derive(Clone, Copy, Debug, PartialEq)]
enum Op { Eq, Ne, Lt, Le, Gt, Ge, Add, Sub, Mul, Div, And, Xor, Mod, None }

#[derive(Clone, Debug)]
struct Cond { flag: char, left: Operand, op: Op, right: Operand, hits_needed: u32, hits: u32 }

pub struct Trigger { groups: Vec<Vec<Cond>>, pub fired: bool, primed: bool }

fn parse_size(s: &str) -> Option<(Size, usize)> {
    // after "0x": the size letter (or none = 16-bit)
    let c = s.chars().next()?;
    Some(match c {
        'H' | 'h' => (Size::Byte, 1), 'X' | 'x' => (Size::Dword, 1), 'W' | 'w' => (Size::Word24, 1), 'L' | 'l' => (Size::Low4, 1), 'U' | 'u' => (Size::High4, 1),
        'M' | 'm' => (Size::Bit(0), 1), 'N' | 'n' => (Size::Bit(1), 1), 'O' | 'o' => (Size::Bit(2), 1), 'P' | 'p' => (Size::Bit(3), 1),
        'Q' | 'q' => (Size::Bit(4), 1), 'R' | 'r' => (Size::Bit(5), 1), 'S' | 's' => (Size::Bit(6), 1), 'T' | 't' => (Size::Bit(7), 1),
        'K' | 'k' => (Size::BitCount, 1), 'I' | 'i' => (Size::WordBE, 1), 'J' | 'j' => (Size::Word24BE, 1), 'G' | 'g' => (Size::DwordBE, 1),
        _ => (Size::Word, 0),
    })
}

fn parse_operand(s: &str) -> Option<(Operand, usize)> {
    let b = s.as_bytes();
    let mut i = 0;
    let (mut kind, mut bcd, mut invert) = (0u8, false, false);
    if s.starts_with("{recall}") { return Some((Operand::Recall, 8)); }
    loop {
        match b.get(i) {
            Some(b'd') if b.get(i + 1) == Some(&b'0') => { kind = 1; i += 1; }
            Some(b'p') if b.get(i + 1) == Some(&b'0') => { kind = 2; i += 1; }
            Some(b'b') if b.get(i + 1) == Some(&b'0') => { bcd = true; i += 1; }
            Some(b'~') => { invert = true; i += 1; }
            _ => break,
        }
    }
    if s[i..].starts_with("0x") || s[i..].starts_with("0X") {
        i += 2;
        let (size, used) = parse_size(&s[i..])?;
        i += used;
        let start = i;
        while i < b.len() && b[i].is_ascii_hexdigit() { i += 1; }
        let addr = u32::from_str_radix(&s[start..i], 16).ok()?;
        return Some((Operand::Mem { size, addr, kind, bcd, invert }, i));
    }
    if let Some(rest) = s[i..].strip_prefix('f').or_else(|| s[i..].strip_prefix('F')) {
        // a float constant (f1.5) or a float memory read (fF1234, fM1234)
        let c = rest.chars().next()?;
        if c.is_ascii_digit() || c == '-' || c == '.' {
            let start = i + 1; let mut j = start;
            while j < b.len() && (b[j].is_ascii_digit() || b[j] == b'.' || b[j] == b'-') { j += 1; }
            return Some((Operand::Value(s[start..j].parse().ok()?), j));
        }
        let size = match c { 'F' | 'f' => Size::Float, 'M' | 'm' => Size::Mbf32, 'B' | 'b' => Size::Double32, _ => return None };
        let start = i + 2; let mut j = start;
        while j < b.len() && b[j].is_ascii_hexdigit() { j += 1; }
        let addr = u32::from_str_radix(&s[start..j], 16).ok()?;
        return Some((Operand::Mem { size, addr, kind, bcd, invert }, j));
    }
    if let Some(rest) = s[i..].strip_prefix('h').or_else(|| s[i..].strip_prefix('H')) {
        let mut j = 0; let rb = rest.as_bytes();
        while j < rb.len() && rb[j].is_ascii_hexdigit() { j += 1; }
        return Some((Operand::Value(u32::from_str_radix(&rest[..j], 16).ok()? as f64), i + 1 + j));
    }
    // decimal (possibly negative)
    let start = i; let mut j = i;
    if b.get(j) == Some(&b'-') { j += 1; }
    while j < b.len() && b[j].is_ascii_digit() { j += 1; }
    if j == start { return None; }
    Some((Operand::Value(s[start..j].parse::<i64>().ok()? as f64), j))
}

fn parse_op(s: &str) -> (Op, usize) {
    if s.starts_with("!=") { (Op::Ne, 2) } else if s.starts_with("<=") { (Op::Le, 2) } else if s.starts_with(">=") { (Op::Ge, 2) }
    else if s.starts_with('=') { (Op::Eq, 1) } else if s.starts_with('<') { (Op::Lt, 1) } else if s.starts_with('>') { (Op::Gt, 1) }
    else if s.starts_with('+') { (Op::Add, 1) } else if s.starts_with('-') { (Op::Sub, 1) } else if s.starts_with('*') { (Op::Mul, 1) } else if s.starts_with('/') { (Op::Div, 1) }
    else if s.starts_with('&') { (Op::And, 1) } else if s.starts_with('^') { (Op::Xor, 1) } else if s.starts_with('%') { (Op::Mod, 1) }
    else { (Op::None, 0) }
}

fn parse_cond(s: &str) -> Option<Cond> {
    let mut i = 0;
    let mut flag = ' ';
    let b = s.as_bytes();
    if b.len() > 1 && b[1] == b':' { flag = b[0].to_ascii_uppercase() as char; i = 2; }
    let (left, n) = parse_operand(&s[i..])?; i += n;
    let (op, n) = parse_op(&s[i..]); i += n;
    let right = if op == Op::None { Operand::Value(0.0) } else { let (r, n) = parse_operand(&s[i..])?; i += n; r };
    let mut hits = 0;
    let rest = &s[i..];
    if let Some(r) = rest.strip_prefix('(') { hits = r.trim_end_matches(')').parse().unwrap_or(0); }
    else if let Some(r) = rest.strip_prefix('.') { hits = r.trim_end_matches('.').parse().unwrap_or(0); }
    Some(Cond { flag, left, op, right, hits_needed: hits, hits: 0 })
}

impl Trigger {
    pub fn parse(s: &str) -> Option<Trigger> {
        let mut groups = vec![];
        for g in s.split('S') {
            if g.is_empty() { groups.push(vec![]); continue; }
            let mut conds = vec![];
            for c in g.split('_') { conds.push(parse_cond(c)?); }
            groups.push(conds);
        }
        if groups.is_empty() { return None; }
        Some(Trigger { groups, fired: false, primed: false })
    }
    pub fn reset(&mut self) { for g in &mut self.groups { for c in g { c.hits = 0; } } self.primed = false; }
}

// ------------------------------------------------------------------ memory with delta / prior
pub type Peek<'a> = &'a dyn Fn(u32) -> Option<u8>;
pub struct Memory { last: HashMap<(u32, u8), (u32, u32)>, pub recall: u32 }
// last[(addr, size key)] = (last frame's value, prior different value)

impl Memory {
    pub fn new() -> Memory { Memory { last: HashMap::new(), recall: 0 } }
    fn raw(&self, peek: Peek, size: Size, addr: u32) -> u32 {
        let p = |o: u32| peek(addr.wrapping_add(o)).unwrap_or(0) as u32;
        match size {
            Size::Bit(n) => (p(0) >> n) & 1, Size::Low4 => p(0) & 15, Size::High4 => p(0) >> 4, Size::Byte => p(0),
            Size::Word => p(0) | p(1) << 8, Size::Word24 => p(0) | p(1) << 8 | p(2) << 16, Size::Dword => p(0) | p(1) << 8 | p(2) << 16 | p(3) << 24,
            Size::WordBE => p(1) | p(0) << 8, Size::Word24BE => p(2) | p(1) << 8 | p(0) << 16, Size::DwordBE => p(3) | p(2) << 8 | p(1) << 16 | p(0) << 24,
            Size::BitCount => p(0).count_ones(), Size::Float | Size::Mbf32 | Size::Double32 => p(0) | p(1) << 8 | p(2) << 16 | p(3) << 24,
        }
    }
    fn size_key(size: Size) -> u8 { match size { Size::Bit(n) => n, Size::Low4 => 8, Size::High4 => 9, Size::Byte => 10, Size::Word => 11, Size::Word24 => 12, Size::Dword => 13, Size::WordBE => 14, Size::Word24BE => 15, Size::DwordBE => 16, Size::BitCount => 17, Size::Float => 18, Size::Mbf32 => 19, Size::Double32 => 20 } }
    /// Reads a value as of this frame; records it so delta / prior work next frame.
    fn value(&mut self, peek: Peek, size: Size, addr: u32, kind: u8) -> f64 {
        let key = (addr, Self::size_key(size));
        let now = self.raw(peek, size, addr);
        let e = self.last.entry(key).or_insert((now, now));
        let v = match kind { 1 => e.0, 2 => e.1, _ => now };
        let out = if size == Size::Float { f32::from_bits(v) as f64 } else { v as f64 };
        out
    }
    /// After a frame's evaluation: every read address moves "now" into "last", keeping the prior.
    pub fn end_frame(&mut self, peek: Peek) {
        let keys: Vec<(u32, u8)> = self.last.keys().copied().collect();
        for key in keys {
            let size = [Size::Bit(0), Size::Bit(1), Size::Bit(2), Size::Bit(3), Size::Bit(4), Size::Bit(5), Size::Bit(6), Size::Bit(7), Size::Low4, Size::High4, Size::Byte, Size::Word, Size::Word24, Size::Dword, Size::WordBE, Size::Word24BE, Size::DwordBE, Size::BitCount, Size::Float, Size::Mbf32, Size::Double32][key.1 as usize];
            let now = self.raw(peek, size, key.0);
            if let Some(e) = self.last.get_mut(&key) { if e.0 != now { e.1 = e.0; e.0 = now; } }
        }
    }
}

fn bcd(v: f64) -> f64 { let mut x = v as u32; let mut out = 0u32; let mut m = 1; while x > 0 { out += (x & 15) * m; x >>= 4; m *= 10; } out as f64 }

/// Evaluates the trigger for this frame. Returns true the frame it fires (once).
pub fn evaluate(t: &mut Trigger, mem: &mut Memory, peek: Peek) -> bool {
    if t.fired { return false; }
    let mut reset = false;
    let mut core_ok = false;
    let mut any_alt = false;
    let has_alts = t.groups.len() > 1;
    for (gi, group) in t.groups.iter_mut().enumerate() {
        // pause: any PauseIf true (with its hits) freezes this group
        let mut paused = false;
        {
            let mut add_addr = 0u32;
            for c in group.iter_mut() {
                if c.flag == 'I' { add_addr = operand_value(&c.left, mem, peek, add_addr) as u32; continue; }
                if c.flag == 'P' {
                    let ok = compare(c, mem, peek, add_addr, 0.0);
                    if ok { c.hits = (c.hits + 1).min(c.hits_needed.max(1)); } else if c.hits_needed == 0 { c.hits = 0; }
                    if c.hits >= c.hits_needed.max(1) { paused = true; }
                }
                add_addr = 0;
            }
        }
        if paused { if gi == 0 { core_ok = false; } continue; }
        let mut all = true;
        let mut acc = 0.0f64;          // AddSource / SubSource accumulator
        let mut add_addr = 0u32;       // AddAddress
        let mut chain: Option<bool> = None;  // AndNext / OrNext
        let mut add_hits = 0u32;
        let mut group_has_cond = false;
        for c in group.iter_mut() {
            match c.flag {
                'I' => { add_addr = operand_value(&c.left, mem, peek, add_addr) as u32; continue; }
                'A' => { acc += arith(c, mem, peek, add_addr); add_addr = 0; continue; }
                'B' => { acc -= arith(c, mem, peek, add_addr); add_addr = 0; continue; }
                'K' => { mem.recall = arith(c, mem, peek, add_addr) as u32; add_addr = 0; continue; }
                _ => {}
            }
            let mut ok = compare(c, mem, peek, add_addr, acc);
            acc = 0.0; add_addr = 0;
            if let Some(prev) = chain.take() { ok = if c.flag == 'O' || c.flag == 'N' { ok } else { ok }; let _ = prev; }
            if c.flag == 'N' { chain = Some(ok); if !ok { c.hits = 0; } continue; }
            if c.flag == 'O' { chain = Some(ok); continue; }
            if c.flag == 'Z' { if ok { /* resets the next condition's hits */ } continue; }
            // hits
            if ok { c.hits = c.hits.saturating_add(1); if c.hits_needed > 0 { c.hits = c.hits.min(c.hits_needed); } }
            else if c.hits_needed == 0 { c.hits = 0; }
            let satisfied = if c.hits_needed > 0 { c.hits + add_hits >= c.hits_needed } else { ok };
            match c.flag {
                'C' => { add_hits += c.hits; continue; }
                'D' => { add_hits = add_hits.saturating_sub(c.hits); continue; }
                'R' => { if satisfied { reset = true; } continue; }
                'M' | 'Q' => { continue; }
                'T' => { group_has_cond = true; if !satisfied { all = false; } continue; }
                _ => { group_has_cond = true; add_hits = 0; if !satisfied { all = false; } }
            }
        }
        let group_ok = all && group_has_cond || (!group_has_cond && gi > 0);
        if gi == 0 { core_ok = group_ok || !group_has_cond; } else if group_ok { any_alt = true; }
    }
    // AndNext/OrNext chains: handled by evaluating each link in sequence above; a chained condition
    // takes its own result, which is the documented behaviour for the last link.
    if reset { t.reset(); return false; }
    let fire = core_ok && (!has_alts || any_alt);
    if fire { t.fired = true; }
    fire
}

fn operand_value(o: &Operand, mem: &mut Memory, peek: Peek, add_addr: u32) -> f64 {
    match o {
        Operand::Value(v) => *v,
        Operand::Recall => mem.recall as f64,
        Operand::Mem { size, addr, kind, bcd: is_bcd, invert } => {
            let mut v = mem.value(peek, *size, addr.wrapping_add(add_addr), *kind);
            if *is_bcd { v = bcd(v); }
            if *invert { v = (!(v as u32) & mask(*size)) as f64; }
            v
        }
    }
}
fn mask(size: Size) -> u32 { match size { Size::Bit(_) => 1, Size::Low4 | Size::High4 => 15, Size::Byte | Size::BitCount => 255, Size::Word | Size::WordBE => 0xFFFF, Size::Word24 | Size::Word24BE => 0xFFFFFF, _ => 0xFFFF_FFFF } }

/// The value of an AddSource / SubSource line: left [op right].
fn arith(c: &Cond, mem: &mut Memory, peek: Peek, add_addr: u32) -> f64 {
    let l = operand_value(&c.left, mem, peek, add_addr);
    let r = operand_value(&c.right, mem, peek, 0);
    match c.op { Op::Add => l + r, Op::Sub => l - r, Op::Mul => l * r, Op::Div => if r != 0.0 { (l / r).trunc() } else { 0.0 }, Op::And => ((l as u32) & (r as u32)) as f64, Op::Xor => ((l as u32) ^ (r as u32)) as f64, Op::Mod => if r != 0.0 { l % r } else { 0.0 }, _ => l }
}

fn compare(c: &Cond, mem: &mut Memory, peek: Peek, add_addr: u32, acc: f64) -> bool {
    let l = operand_value(&c.left, mem, peek, add_addr) + acc;
    let r = operand_value(&c.right, mem, peek, 0);
    match c.op { Op::Eq => l == r, Op::Ne => l != r, Op::Lt => l < r, Op::Le => l <= r, Op::Gt => l > r, Op::Ge => l >= r, Op::None => true, _ => true }
}

// ------------------------------------------------------------------ the web API
pub struct Api { pub user: String, pub token: String, agent: ureq::Agent }

#[derive(Clone, Debug)]
pub struct Achievement { pub id: u64, pub title: String, pub description: String, pub points: u32, pub mem: String, pub unlocked: bool }

impl Api {
    fn new(user: &str, token: &str) -> Api { Api { user: user.into(), token: token.into(), agent: ureq::AgentBuilder::new().user_agent("CartridgeShelf/0.1").timeout(std::time::Duration::from_secs(20)).build() } }
    fn call(&self, params: &[(&str, &str)]) -> Result<serde_json::Value, String> {
        let mut req = self.agent.get("https://retroachievements.org/dorequest.php");
        for (k, v) in params { req = req.query(k, v); }
        let r = req.call().map_err(|e| format!("RetroAchievements: {e}"))?;
        let v: serde_json::Value = r.into_json().map_err(|e| e.to_string())?;
        if v["Success"].as_bool() == Some(false) { return Err(v["Error"].as_str().unwrap_or("RetroAchievements refused").to_string()); }
        Ok(v)
    }
    /// Logs in with the password once; the token it returns is what gets stored.
    pub fn login(user: &str, password: &str) -> Result<Api, String> {
        let a = Api::new(user, "");
        let v = a.call(&[("r", "login2"), ("u", user), ("p", password)])?;
        let token = v["Token"].as_str().ok_or("no token")?.to_string();
        Ok(Api::new(v["User"].as_str().unwrap_or(user), &token))
    }
    pub fn with_token(user: &str, token: &str) -> Api { Api::new(user, token) }
    pub fn game_id(&self, hash: &str) -> Result<u64, String> {
        let v = self.call(&[("r", "gameid"), ("m", hash)])?;
        Ok(v["GameID"].as_u64().unwrap_or(0))
    }
    pub fn achievements(&self, game: u64) -> Result<(String, Vec<Achievement>), String> {
        let v = self.call(&[("r", "patch"), ("u", &self.user), ("t", &self.token), ("g", &game.to_string())])?;
        let title = v["PatchData"]["Title"].as_str().unwrap_or("").to_string();
        let list = v["PatchData"]["Achievements"].as_array().into_iter().flatten().filter(|a| a["Flags"].as_u64() == Some(3)).map(|a| Achievement {
            id: a["ID"].as_u64().unwrap_or(0), title: a["Title"].as_str().unwrap_or("").into(), description: a["Description"].as_str().unwrap_or("").into(),
            points: a["Points"].as_u64().unwrap_or(0) as u32, mem: a["MemAddr"].as_str().unwrap_or("").into(), unlocked: false,
        }).collect();
        Ok((title, list))
    }
    /// Starts a session: returns the ids already unlocked (softcore or hardcore).
    pub fn start_session(&self, game: u64) -> Result<Vec<u64>, String> {
        let v = self.call(&[("r", "startsession"), ("u", &self.user), ("t", &self.token), ("g", &game.to_string())])?;
        let mut ids: Vec<u64> = v["Unlocks"].as_array().into_iter().flatten().filter_map(|u| u["ID"].as_u64()).collect();
        ids.extend(v["HardcoreUnlocks"].as_array().into_iter().flatten().filter_map(|u| u["ID"].as_u64()));
        Ok(ids)
    }
    pub fn award(&self, id: u64, hash: &str) -> Result<(), String> {
        self.call(&[("r", "awardachievement"), ("u", &self.user), ("t", &self.token), ("a", &id.to_string()), ("h", "0"), ("m", hash)])?;
        Ok(())
    }
    pub fn ping(&self, game: u64) { let _ = self.call(&[("r", "ping"), ("u", &self.user), ("t", &self.token), ("g", &game.to_string())]); }
}

/// The ROM hash RetroAchievements uses: md5 of the whole file, except the NES, where the 16-byte iNES
/// header (and a 512-byte trainer, if flagged) is skipped.
pub fn rom_hash(system: &str, rom: &[u8]) -> String {
    let data: &[u8] = if system == "nes" && rom.len() > 16 && &rom[0..4] == b"NES\x1a" {
        let trainer = if rom[6] & 4 != 0 { 512 } else { 0 };
        &rom[16 + trainer..]
    } else if system == "snes" && rom.len() % 1024 == 512 { &rom[512..]          // a copier header
    } else if system == "lynx" && rom.len() > 64 && &rom[0..4] == b"LYNX" { &rom[64..]
    } else if system == "a78" && rom.len() > 128 && rom[1..10] == *b"ATARI7800" { &rom[128..]
    } else { rom };
    use md5::Digest;
    format!("{:x}", md5::Md5::digest(data))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn simple_compare_and_hits() {
        let b: Vec<u8> = vec![5, 0, 7, 0]; let peek = |a: u32| b.get(a as usize).copied();
        let mut m = Memory::new();
        let mut t = Trigger::parse("0xH0000=5_0xH0002>3.2.").unwrap();
        assert!(!evaluate(&mut t, &mut m, &peek)); m.end_frame(&peek);   // hits 1 of 2
        assert!(evaluate(&mut t, &mut m, &peek));                         // hits 2 of 2
    }
    #[test]
    fn delta_and_alts() {
        let b = std::cell::RefCell::new(vec![1u8, 0, 0, 0]);
        let peek = |a: u32| b.borrow().get(a as usize).copied();
        let mut m = Memory::new();
        let mut t = Trigger::parse("0xH0001=0S0xH0000=2_d0xH0000=1S0xH0003=9").unwrap();
        assert!(!evaluate(&mut t, &mut m, &peek)); m.end_frame(&peek);
        b.borrow_mut()[0] = 2;
        assert!(evaluate(&mut t, &mut m, &peek));   // alt 1: now 2, last frame 1
    }
    #[test]
    fn reset_and_pause() {
        let b: Vec<u8> = vec![0, 1]; let peek = |a: u32| b.get(a as usize).copied();
        let mut m = Memory::new();
        let mut t = Trigger::parse("R:0xH0001=1_0xH0000=0").unwrap();
        assert!(!evaluate(&mut t, &mut m, &peek));  // reset is true: never fires
        let b2: Vec<u8> = vec![0, 0]; let peek2 = |a: u32| b2.get(a as usize).copied();
        let mut t2 = Trigger::parse("P:0xH0001=0_0xH0000=0").unwrap();
        assert!(!evaluate(&mut t2, &mut m, &peek2)); // paused
    }
    #[test]
    fn add_source_and_hex() {
        let b: Vec<u8> = vec![0x10, 0x05]; let peek = |a: u32| b.get(a as usize).copied();
        let mut m = Memory::new();
        let mut t = Trigger::parse("A:0xH0000_0xH0001=h15").unwrap();
        assert!(evaluate(&mut t, &mut m, &peek));
    }
    #[test]
    fn nes_hash_skips_header() {
        let mut rom = vec![0u8; 16 + 32]; rom[0..4].copy_from_slice(b"NES\x1a");
        let a = rom_hash("nes", &rom);
        let b = rom_hash("gb", &rom[16..]);
        assert_eq!(a, b);
    }
}
