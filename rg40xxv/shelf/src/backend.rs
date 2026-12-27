//! Talks to the Cartridge Shelf backend (cartridge-shelf, http://127.0.0.1:47900): the same API the
//! web shelf uses. Slow calls (Wi-Fi, updates, launching) run on a thread so the screen keeps moving.

use serde_json::{json, Value};
use std::sync::mpsc::{channel, Receiver};

pub struct Backend { pub base: String, token: std::sync::Arc<std::sync::RwLock<String>>, agent: ureq::Agent }

#[derive(Clone, Debug, Default)]
pub struct Game {
    pub id: String, pub name: String, pub system: String, pub path: String,
    pub cover: Option<String>, pub hero: Option<String>, pub color: Option<String>,
    pub last_played: Option<String>, pub plays: i64, pub playtime: i64,
    pub favorite: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Library { pub games: Vec<Game>, pub settings: Value, pub native: Vec<String>, pub console: bool, pub sgdb: bool, pub github: bool, pub art_missing: usize, pub model_dirs: Vec<String> }

impl Backend {
    pub fn connect(base: &str) -> Result<Backend, String> {
        let agent = ureq::AgentBuilder::new().timeout(std::time::Duration::from_secs(60)).build();
        let token = fetch_token(&agent, base)?;
        Ok(Backend { base: base.to_string(), token: std::sync::Arc::new(std::sync::RwLock::new(token)), agent })
    }

    pub fn api(&self, name: &str, body: Value) -> Result<Value, String> {
        // the backend makes a new session token each time it starts: on "forbidden", read it again and retry once
        for attempt in 0..2 {
            let token = self.token.read().unwrap().clone();
            let r = self.agent.post(&format!("{}/api/{name}", self.base)).set("X-Launcher-Token", &token).set("Host", self.base.trim_start_matches("http://")).send_string(&body.to_string());
            match r {
                Ok(res) => return res.into_json::<Value>().map_err(|e| e.to_string()),
                Err(ureq::Error::Status(403, _)) if attempt == 0 => {
                    if let Ok(t) = fetch_token(&self.agent, &self.base) { *self.token.write().unwrap() = t; }
                }
                Err(ureq::Error::Status(_, res)) => {
                    let v: Value = res.into_json().unwrap_or(json!({}));
                    return Err(v["error"].as_str().unwrap_or("backend error").to_string());
                }
                Err(e) => return Err(format!("backend: {e}")),
            }
        }
        Err("The shelf lost its session with the backend.".into())
    }

    /// The same call on a thread; poll the receiver each frame.
    pub fn api_async(&self, name: &str, body: Value) -> Receiver<Result<Value, String>> {
        let (tx, rx) = channel();
        let b = Backend { base: self.base.clone(), token: self.token.clone(), agent: self.agent.clone() };
        let name = name.to_string();
        std::thread::spawn(move || { let _ = tx.send(b.api(&name, body)); });
        rx
    }

    pub fn get_bytes(&self, path: &str) -> Option<Vec<u8>> {
        let res = self.agent.get(&format!("{}{path}", self.base)).call().ok()?;
        let mut out = Vec::new();
        std::io::Read::read_to_end(&mut res.into_reader(), &mut out).ok()?;
        Some(out)
    }

    pub fn library(&self) -> Result<Library, String> { Ok(parse_library(&self.api("library", json!({}))?)) }

    /// A SteamGridDB thumbnail through the backend: the shelf has no TLS of its own.
    pub fn thumb_url(&self, url: &str) -> String { format!("{}/thumb/{}?u={}", self.base, self.token.read().unwrap(), url_encode(url)) }
    /// The picture inside a song on the cards, through the backend.
    pub fn music_art_url(&self, path: &str) -> String { format!("{}/music-art/{}?p={}", self.base, self.token.read().unwrap(), url_encode(path)) }
    /// A book's cover, made by the backend from the book itself.
    pub fn book_cover_url(&self, path: &str) -> String { format!("{}/book-cover/{}?p={}", self.base, self.token.read().unwrap(), url_encode(path)) }
}

/// The session token the backend writes into its page (a new one each time it starts).
fn fetch_token(agent: &ureq::Agent, base: &str) -> Result<String, String> {
    let html = agent.get(&format!("{base}/")).call().map_err(|e| format!("backend: {e}"))?.into_string().map_err(|e| e.to_string())?;
    let i = html.find("LAUNCHER_TOKEN = \"").ok_or("no token in the page")? + 18;
    let token = html[i..].split('"').next().unwrap_or("").to_string();
    if token.len() != 32 { return Err("bad token".into()); }
    Ok(token)
}

pub fn parse_library(v: &Value) -> Library {
    let s = |g: &Value, k: &str| g[k].as_str().map(String::from);
    let mut games: Vec<Game> = v["library"]["games"].as_array().into_iter().flatten().map(|g| Game {
        id: s(g, "id").unwrap_or_default(), name: s(g, "name").unwrap_or_default(), system: s(g, "system").unwrap_or_else(|| "pc".into()),
        path: s(g, "path").unwrap_or_default(), cover: s(g, "cover").filter(|c| !c.is_empty()), hero: s(g, "hero").filter(|c| !c.is_empty()), color: s(g, "color").filter(|c| !c.is_empty()),
        last_played: s(g, "lastPlayed"), plays: g["plays"].as_i64().unwrap_or(0), playtime: g["playtime"].as_i64().unwrap_or(0),
        favorite: g["favorite"].as_bool().unwrap_or(false),
    }).collect();
    let settings = v["library"]["settings"].clone();
    match settings["sort"].as_str().unwrap_or("az") {
        "recent" => games.sort_by(|a, b| b.last_played.cmp(&a.last_played)),
        "played" => games.sort_by(|a, b| b.playtime.cmp(&a.playtime)),
        "system" => games.sort_by(|a, b| a.system.cmp(&b.system).then(a.name.to_lowercase().cmp(&b.name.to_lowercase()))),
        _ => games.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase())),
    }
    Library {
        games, settings,
        native: v["nativePlayer"].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(String::from)).collect(),
        console: v["console"].as_bool().unwrap_or(false),
        sgdb: v["sgdb"].as_bool().unwrap_or(false),
        github: v["githubToken"].as_bool().unwrap_or(false),
        art_missing: v["artMissing"].as_u64().unwrap_or(0) as usize,
        model_dirs: v["modelsDirs"].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(String::from)).collect(),
    }
}

pub fn system_name(k: &str) -> &'static str {
    match k {
        "__apps" => "System", "gb" => "Game Boy", "gbc" => "Game Boy Color", "gba" => "Game Boy Advance", "nes" => "NES", "snes" => "Super NES",
        "md" => "Mega Drive", "n64" => "Nintendo 64", "nds" => "Nintendo DS", "3ds" => "Nintendo 3DS", "gc" => "GameCube",
        "wii" => "Wii", "wiiu" => "Wii U", "psx" => "PlayStation", "ps2" => "PlayStation 2", "psp" => "PSP", "pc" => "PC", "ports" => "PC port",
        "sms" => "Master System", "gg" => "Game Gear", "segacd" => "Sega CD", "32x" => "Sega 32X", "pce" => "PC Engine", "pcecd" => "PC Engine CD",
        "neogeo" => "Neo Geo", "arcade" => "Arcade", "ngp" => "Neo Geo Pocket", "ws" => "WonderSwan", "vb" => "Virtual Boy",
        "a26" => "Atari 2600", "a78" => "Atari 7800", "lynx" => "Atari Lynx", "dc" => "Dreamcast",
        "msx" => "MSX", "amiga" => "Amiga", "c64" => "Commodore 64", "zx" => "ZX Spectrum", "dos" => "DOS", "saturn" => "Sega Saturn",
        "coleco" => "ColecoVision", "intv" => "Intellivision", "vectrex" => "Vectrex", "pokemini" => "Pokémon Mini", "gw" => "Game & Watch", "o2" => "Odyssey²",
        "a5200" => "Atari 5200", "a800" => "Atari 8-bit", "channelf" => "Channel F", "supervision" => "Supervision", "__fav" => "Favourites", _ => "Game",
    }
}

pub fn ago(iso: &str) -> String {
    // "2026-12-21T20:04:25Z"-ish: a rough "x days ago" without a date library
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let Some(t) = parse_iso(iso) else { return "some time ago".into() };
    let d = now.saturating_sub(t);
    match d { 0..=59 => "just now".into(), 60..=3599 => format!("{} min ago", d / 60), 3600..=86399 => format!("{} h ago", d / 3600), _ => format!("{} days ago", d / 86400) }
}
fn parse_iso(s: &str) -> Option<u64> {
    let b = s.as_bytes(); if b.len() < 19 { return None; }
    let n = |a: usize, l: usize| s.get(a..a + l)?.parse::<u64>().ok();
    let (y, mo, d, h, mi, se) = (n(0, 4)?, n(5, 2)?, n(8, 2)?, n(11, 2)?, n(14, 2)?, n(17, 2)?);
    // days from civil (Howard Hinnant)
    let (y2, m2) = if mo <= 2 { (y as i64 - 1, mo as i64 + 9) } else { (y as i64, mo as i64 - 3) };
    let era = y2.div_euclid(400); let yoe = y2 - era * 400;
    let doy = (153 * m2 + 2) / 5 + d as i64 - 1; let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    Some((days as u64) * 86400 + h * 3600 + mi * 60 + se)
}

fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { out.push(b as char); } else { out.push_str(&format!("%{b:02X}")); }
    }
    out
}
