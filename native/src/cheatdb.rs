//! Cheats by name from the libretro cheat database (github.com/libretro/libretro-database, `cht/`):
//! the folder of the game's console is listed once a week, the file whose name matches the game is
//! fetched, and its `cheatN_desc` / `cheatN_code` pairs become cheats the console's own player
//! understands (GameShark, Game Genie, CodeBreaker); the rest are left out.

use serde_json::{json, Value};
use std::path::Path;

fn folder(system: &str) -> Option<&'static str> {
    Some(match system {
        "gb" => "Nintendo - Game Boy",
        "gbc" => "Nintendo - Game Boy Color",
        "gba" => "Nintendo - Game Boy Advance",
        "nes" => "Nintendo - Nintendo Entertainment System",
        // played by libretro cores, which decode the database's codes themselves
        "snes" => "Nintendo - Super Nintendo Entertainment System",
        "md" => "Sega - Mega Drive - Genesis", "sms" => "Sega - Master System - Mark III", "gg" => "Sega - Game Gear", "32x" => "Sega - 32X",
        "pce" => "NEC - PC Engine - TurboGrafx 16", "psx" => "Sony - PlayStation",
        "ngp" => "SNK - Neo Geo Pocket Color", "ws" => "Bandai - WonderSwan Color", "vb" => "Nintendo - Virtual Boy",
        "a26" => "Atari - 2600", "a78" => "Atari - 7800", "lynx" => "Atari - Lynx", "n64" => "Nintendo - Nintendo 64",
        _ => return None,
    })
}

/// Lower case, no region or version tags, letters and digits only: "Zelda DX (USA) (Rev 1)" -> "zeldadx".
pub fn norm(name: &str) -> String {
    let mut out = String::new();
    let mut depth = 0;
    for c in name.chars() {
        match c { '(' | '[' => depth += 1, ')' | ']' => depth -= 1, _ if depth == 0 && c.is_ascii_alphanumeric() => out.push(c.to_ascii_lowercase()), _ => {} }
    }
    out
}

/// The files of a console's folder: cached in `cache` for seven days.
fn listing(cache: &Path, folder: &str, fake: bool) -> Result<Vec<String>, String> {
    if fake {
        return Ok(vec!["Tetris (World).cht".into(), "Pad Test (Proto).cht".into(), "Pixel Quest (USA).cht".into(), "Castle of Echoes (USA).cht".into(), "Star Runner (Europe).cht".into()]);
    }
    let fresh = cache.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).map(|d| d.as_secs() < 7 * 86400).unwrap_or(false);
    if fresh {
        if let Some(v) = std::fs::read_to_string(cache).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) {
            return Ok(v.as_array().into_iter().flatten().filter_map(|x| x.as_str().map(String::from)).collect());
        }
    }
    let url = format!("https://api.github.com/repos/libretro/libretro-database/contents/cht/{}", url_path(folder));
    let bytes = crate::http_get(&url, None).map_err(|e| format!("GitHub did not answer: {e}"))?;
    let v: Value = serde_json::from_slice(&bytes).map_err(|_| "GitHub sent something unexpected")?;
    let names: Vec<String> = v.as_array().ok_or("GitHub sent something unexpected (rate limit?)")?.iter().filter_map(|e| e["name"].as_str().map(String::from)).filter(|n| n.ends_with(".cht")).collect();
    if let Some(d) = cache.parent() { let _ = std::fs::create_dir_all(d); }
    let _ = std::fs::write(cache, serde_json::to_string(&names).unwrap());
    Ok(names)
}

fn url_path(s: &str) -> String {
    s.bytes().map(|b| match b { b' ' => "%20".to_string(), b'&' => "%26".into(), b'#' => "%23".into(), b'+' => "%2B".into(), b'?' => "%3F".into(), _ => (b as char).to_string() }).collect()
}

/// The cheats of a game: `{ found: [{name, code}], file, candidates }`.
pub fn find(data: &Path, system: &str, game_name: &str, fake: bool, ok: &dyn Fn(&str) -> bool) -> Result<Value, String> {
    let folder = folder(system).ok_or("No cheat database for this console")?;
    let names = listing(&data.join("cheatdb").join(format!("{system}.json")), folder, fake)?;
    let want = norm(game_name);
    if want.is_empty() { return Err("This game has no name to look up".into()); }
    let mut hits: Vec<&String> = names.iter().filter(|n| norm(n.trim_end_matches(".cht")) == want).collect();
    if hits.is_empty() { hits = names.iter().filter(|n| { let k = norm(n.trim_end_matches(".cht")); k.starts_with(&want) || want.starts_with(&k) && k.len() >= 6 }).collect(); }
    let Some(file) = hits.first().cloned() else {
        return Ok(json!({ "found": [], "file": "", "candidates": names.iter().filter(|n| norm(n).contains(&want[..want.len().min(5)])).take(8).collect::<Vec<_>>() }));
    };
    let text = if fake {
        let (c0, c1) = match system { "nes" => ("SXIOPO", "NVXKSVSE"), "gba" => ("32028B52 0063", "82000A00 0001"), _ => ("010A3CDA", "3E0-5EC-E6A") };
        format!("cheats = 3\ncheat0_desc = \"Infinite lives\"\ncheat0_code = \"{c0}\"\ncheat1_desc = \"Max score\"\ncheat1_code = \"{c1}\"\ncheat2_desc = \"Something this player can't do\"\ncheat2_code = \"ZZZZ\"\n")
    } else {
        let url = format!("https://raw.githubusercontent.com/libretro/libretro-database/master/cht/{}/{}", url_path(folder), url_path(file));
        String::from_utf8_lossy(&crate::http_get(&url, None).map_err(|e| format!("Could not fetch {file}: {e}"))?).to_string()
    };
    let mut descs: std::collections::BTreeMap<u32, String> = Default::default();
    let mut codes: std::collections::BTreeMap<u32, String> = Default::default();
    for line in text.lines() {
        let Some((k, v)) = line.split_once('=') else { continue };
        let (k, v) = (k.trim(), v.trim().trim_matches('"').to_string());
        let Some(rest) = k.strip_prefix("cheat") else { continue };
        if let Some(n) = rest.strip_suffix("_desc") { if let Ok(i) = n.parse() { descs.insert(i, v); } }
        else if let Some(n) = rest.strip_suffix("_code") { if let Ok(i) = n.parse() { codes.insert(i, v); } }
    }
    let mut found = vec![];
    let mut skipped = 0;
    for (i, code) in &codes {
        let name = descs.get(i).cloned().unwrap_or_else(|| code.clone());
        // several codes in one cheat come joined by "+"; the player takes the same form
        let code: String = code.split('+').map(|c| c.trim().to_uppercase()).collect::<Vec<_>>().join("+");
        if ok(&code) { found.push(json!({ "name": name, "code": code })); } else { skipped += 1; }
    }
    Ok(json!({ "found": found, "file": file, "skipped": skipped, "candidates": [] }))
}

#[cfg(test)]
mod tests {
    #[test]
    fn norm_strips_tags() {
        assert_eq!(super::norm("Legend of Zelda, The - Link's Awakening DX (USA, Europe) (Rev 2)"), "legendofzeldathelinksawakeningdx");
        assert_eq!(super::norm("Tetris.cht"), "tetrischt");
    }
}
