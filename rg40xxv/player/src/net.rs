//! Online play over the local network (two consoles, or a console and a PC running this player):
//! a TCP link; the host sends the game and its whole state, then both sides run the same core in
//! lockstep, swapping their buttons a few frames ahead (the PC's online play works the same way, over
//! WebRTC). NES: the guest is controller 2; other consoles: both control the game together.
//! Hosts announce themselves by UDP broadcast so a joiner can find them without typing an address.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream, UdpSocket};
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};

pub const PORT: u16 = 47902;
pub const DISCOVERY_PORT: u16 = 47903;
/// Frames of input delay: the buttons pressed now take effect this many frames later, which gives
/// the network time. 3 at 60 fps is 50 ms, fine on a LAN.
pub const DELAY: u64 = 3;

pub enum Msg {
    Hello { system: String, name: String, rom: Vec<u8>, state: Vec<u8>, frame: u64 },
    Input { frame: u64, buttons: u32 },
    Hash { frame: u64, hash: u64 },
    State { frame: u64, state: Vec<u8> },
    Pause(bool),
    Bye,
}

fn put(out: &mut Vec<u8>, kind: u8, payload: &[u8]) { out.push(kind); out.extend_from_slice(&(payload.len() as u32).to_le_bytes()); out.extend_from_slice(payload); }

fn encode(m: &Msg) -> Vec<u8> {
    let mut v = Vec::new();
    match m {
        Msg::Hello { system, name, rom, state, frame } => {
            let mut p = Vec::new();
            p.extend_from_slice(&(system.len() as u32).to_le_bytes()); p.extend_from_slice(system.as_bytes());
            p.extend_from_slice(&(name.len() as u32).to_le_bytes()); p.extend_from_slice(name.as_bytes());
            p.extend_from_slice(&(rom.len() as u32).to_le_bytes()); p.extend_from_slice(rom);
            p.extend_from_slice(&(state.len() as u32).to_le_bytes()); p.extend_from_slice(state);
            p.extend_from_slice(&frame.to_le_bytes());
            put(&mut v, 1, &p);
        }
        Msg::Input { frame, buttons } => { let mut p = frame.to_le_bytes().to_vec(); p.extend_from_slice(&buttons.to_le_bytes()); put(&mut v, 2, &p); }
        Msg::Hash { frame, hash } => { let mut p = frame.to_le_bytes().to_vec(); p.extend_from_slice(&hash.to_le_bytes()); put(&mut v, 3, &p); }
        Msg::State { frame, state } => { let mut p = frame.to_le_bytes().to_vec(); p.extend_from_slice(state); put(&mut v, 4, &p); }
        Msg::Pause(on) => put(&mut v, 5, &[*on as u8]),
        Msg::Bye => put(&mut v, 6, &[]),
    }
    v
}

fn decode(kind: u8, p: &[u8]) -> Option<Msg> {
    let u32at = |o: usize| u32::from_le_bytes(p.get(o..o + 4)?.try_into().ok()?).into();
    let u64at = |o: usize| u64::from_le_bytes(p.get(o..o + 8)?.try_into().ok()?).into();
    let u32at: &dyn Fn(usize) -> Option<u32> = &u32at;
    let u64at: &dyn Fn(usize) -> Option<u64> = &u64at;
    Some(match kind {
        1 => {
            let mut o = 0;
            let mut field = |o: &mut usize| -> Option<Vec<u8>> { let n = u32at(*o)? as usize; let d = p.get(*o + 4..*o + 4 + n)?.to_vec(); *o += 4 + n; Some(d) };
            let system = String::from_utf8(field(&mut o)?).ok()?; let name = String::from_utf8(field(&mut o)?).ok()?;
            let rom = field(&mut o)?; let state = field(&mut o)?; let frame = u64at(o)?;
            Msg::Hello { system, name, rom, state, frame }
        }
        2 => Msg::Input { frame: u64at(0)?, buttons: u32at(8)? },
        3 => Msg::Hash { frame: u64at(0)?, hash: u64at(8)? },
        4 => Msg::State { frame: u64at(0)?, state: p.get(8..)?.to_vec() },
        5 => Msg::Pause(*p.first()? != 0),
        6 => Msg::Bye,
        _ => return None,
    })
}

pub struct Link { tx: TcpStream, pub rx: Receiver<Msg>, pub host: bool, pub peer: String }

impl Link {
    fn from_stream(s: TcpStream, host: bool) -> Link {
        let _ = s.set_nonblocking(false);   // an accepted socket can inherit the listener's non-blocking mode
        let _ = s.set_nodelay(true);
        let peer = s.peer_addr().map(|a| a.ip().to_string()).unwrap_or_default();
        let mut reader = s.try_clone().expect("clone");
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let mut head = [0u8; 5];
            loop {
                if reader.read_exact(&mut head).is_err() { let _ = tx.send(Msg::Bye); return; }
                let n = u32::from_le_bytes(head[1..5].try_into().unwrap()) as usize;
                if n > 64 << 20 { let _ = tx.send(Msg::Bye); return; }
                let mut p = vec![0u8; n];
                if reader.read_exact(&mut p).is_err() { let _ = tx.send(Msg::Bye); return; }
                match decode(head[0], &p) { Some(m) => { if tx.send(m).is_err() { return; } } None => {} }
            }
        });
        Link { tx: s, rx, host, peer }
    }
    pub fn send(&mut self, m: &Msg) { let _ = self.tx.write_all(&encode(m)); }

    /// Hosts: listens, and says "here I am" on the network until someone joins (or `until` passes).
    pub fn host(game_name: &str, system: &str, until: Duration) -> Result<Link, String> {
        let listener = TcpListener::bind(("0.0.0.0", PORT)).map_err(|e| format!("could not listen on {PORT}: {e}"))?;
        listener.set_nonblocking(true).map_err(|e| e.to_string())?;
        let udp = UdpSocket::bind("0.0.0.0:0").ok();
        if let Some(u) = &udp { let _ = u.set_broadcast(true); }
        let host_name = std::env::var("HOSTNAME").ok().or_else(|| std::fs::read_to_string("/etc/hostname").ok()).map(|h| h.trim().to_string()).filter(|h| !h.is_empty()).unwrap_or_else(|| "console".into());
        let hello = format!("CSHELF-HOST\t{host_name}\t{game_name}\t{system}\t{PORT}");
        let t = Instant::now();
        loop {
            if let Ok((s, _)) = listener.accept() { return Ok(Link::from_stream(s, true)); }
            if let Some(u) = &udp { let _ = u.send_to(hello.as_bytes(), ("255.255.255.255", DISCOVERY_PORT)); }
            if t.elapsed() > until { return Err("nobody joined".into()); }
            std::thread::sleep(Duration::from_millis(500));
        }
    }

    pub fn join(addr: &str) -> Result<Link, String> {
        let a = if addr.contains(':') { addr.to_string() } else { format!("{addr}:{PORT}") };
        let s = TcpStream::connect_timeout(&a.parse().map_err(|_| "bad address")?, Duration::from_secs(8)).map_err(|e| format!("could not reach {addr}: {e}"))?;
        Ok(Link::from_stream(s, false))
    }
}

/// Hosts announcing themselves right now: (name, game, system, address).
pub fn discover(wait: Duration) -> Vec<(String, String, String, String)> {
    let mut out: Vec<(String, String, String, String)> = vec![];
    let Ok(u) = UdpSocket::bind(("0.0.0.0", DISCOVERY_PORT)) else { return out };
    let _ = u.set_read_timeout(Some(Duration::from_millis(300)));
    let t = Instant::now();
    let mut buf = [0u8; 512];
    while t.elapsed() < wait {
        if let Ok((n, from)) = u.recv_from(&mut buf) {
            let s = String::from_utf8_lossy(&buf[..n]).to_string();
            let f: Vec<&str> = s.split('\t').collect();
            if f.len() >= 5 && f[0] == "CSHELF-HOST" {
                let addr = format!("{}:{}", from.ip(), f[4]);
                if !out.iter().any(|o| o.3 == addr) { out.push((f[1].into(), f[2].into(), f[3].into(), addr)); }
            }
        }
    }
    out
}

/// A cheap checksum of a state, to notice the two sides drifting apart.
pub fn hash(data: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for chunk in data.chunks(8) { let mut w = [0u8; 8]; w[..chunk.len()].copy_from_slice(chunk); h ^= u64::from_le_bytes(w); h = h.wrapping_mul(0x100000001b3); }
    h
}
