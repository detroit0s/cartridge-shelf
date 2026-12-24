//! Game manuals read on the shelf: a `.txt` or `.pdf` next to the game (same name), or in a
//! `manuals` folder beside it. PDFs are turned into text once with pdftotext (poppler-utils, in the
//! console's image) and kept in data/manuals/<game id>.txt. Pages are short enough for the 640x480
//! menu panel.

use serde_json::{json, Value};
use std::path::{Path, PathBuf};

const LINES: usize = 10;
const COLS: usize = 52;

/// The manual file for a game, if there is one.
pub fn find(rom: &Path) -> Option<PathBuf> {
    let dir = rom.parent()?;
    let stem = rom.file_stem()?.to_string_lossy().to_string();
    for d in [dir.to_path_buf(), dir.join("manuals"), dir.parent().map(|p| p.join("manuals")).unwrap_or_default()] {
        for ext in ["txt", "pdf", "TXT", "PDF"] {
            let p = d.join(format!("{stem}.{ext}"));
            if p.is_file() { return Some(p); }
        }
    }
    None
}

fn text_of(file: &Path, cache: &Path) -> Result<String, String> {
    let ext = file.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if ext == "txt" { return std::fs::read_to_string(file).map_err(|e| e.to_string()); }
    if cache.is_file() { return std::fs::read_to_string(cache).map_err(|e| e.to_string()); }
    let out = std::process::Command::new("pdftotext").arg("-layout").arg(file).arg("-").output()
        .map_err(|_| "PDF manuals are read on the console (pdftotext); a .txt next to the game works everywhere".to_string())?;
    if !out.status.success() { return Err("Could not read that PDF".into()); }
    let t = String::from_utf8_lossy(&out.stdout).to_string();
    if let Some(d) = cache.parent() { let _ = std::fs::create_dir_all(d); }
    let _ = std::fs::write(cache, &t);
    Ok(t)
}

/// Cuts the manual into pages that fit the menu panel (about LINES lines once the shelf wraps them
/// at about COLS characters). Lines are kept as written; the shelf does the wrapping.
fn pages(text: &str) -> Vec<String> {
    let mut out = vec![];
    let (mut page, mut used) = (String::new(), 0usize);
    for raw in text.lines() {
        let l = raw.replace('\t', "    ").trim_end().to_string();
        if l.trim().is_empty() { if page.is_empty() || page.ends_with("\n\n") { continue; } page.push('\n'); used += 1; continue; }
        let needs = (l.chars().count() + COLS - 1) / COLS;
        if used > 0 && used + needs > LINES { out.push(page.trim().to_string()); page = String::new(); used = 0; }
        if !page.is_empty() && !page.ends_with('\n') { page.push('\n'); }
        page.push_str(&l); page.push('\n');
        used += needs.max(1);
    }
    if !page.trim().is_empty() { out.push(page.trim().to_string()); }
    if out.is_empty() { out.push("(empty)".into()); }
    out
}

/// `{ pages, page, text, file }` for page `n` (0-based) of the game's manual.
pub fn page(rom: &Path, cache_dir: &Path, id: &str, n: usize) -> Result<Value, String> {
    let file = find(rom).ok_or("No manual for this game. Put a .txt or .pdf with the game's name next to it, or in a \"manuals\" folder.")?;
    let text = text_of(&file, &cache_dir.join(format!("{id}.txt")))?;
    let ps = pages(&text.replace('\u{c}', "\n"));
    let n = n.min(ps.len() - 1);
    Ok(json!({ "pages": ps.len(), "page": n, "text": ps[n], "file": file.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default() }))
}

/// A page of any text or PDF file (the books folder of the games card): the same reader as the manuals.
pub fn page_file(file: &Path, cache_dir: &Path, n: usize) -> Result<Value, String> {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    file.hash(&mut h);
    let text = text_of(file, &cache_dir.join(format!("f{:016x}.txt", h.finish())))?;
    let ps = pages(&text.replace('\u{c}', "\n"));
    let n = n.min(ps.len().saturating_sub(1));
    Ok(json!({ "pages": ps.len(), "page": n, "text": ps.get(n).cloned().unwrap_or_default(), "file": file.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default() }))
}
