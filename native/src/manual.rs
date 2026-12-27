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
    let t = if ext == "epub" { epub_text(file)? } else {
        let out = std::process::Command::new("pdftotext").arg("-layout").arg(file).arg("-").output()
            .map_err(|_| "PDF manuals are read on the console (pdftotext); a .txt next to the game works everywhere".to_string())?;
        if !out.status.success() { return Err("Could not read that PDF".into()); }
        String::from_utf8_lossy(&out.stdout).to_string()
    };
    if let Some(d) = cache.parent() { let _ = std::fs::create_dir_all(d); }
    let _ = std::fs::write(cache, &t);
    Ok(t)
}

// ---------------------------------------------------------------- EPUB
// An EPUB is a zip of XHTML chapters: META-INF/container.xml names the package file (OPF), whose
// manifest lists the files and whose spine gives the reading order. The chapters become plain text
// (block tags as line breaks, entities decoded), once, kept in data/manuals like a PDF's text.

/// One member of the zip, through unzip (in the console's image; Git's on a PC).
fn zip_member(file: &Path, name: &str) -> Result<Vec<u8>, String> {
    let out = std::process::Command::new("unzip").arg("-p").arg(file).arg(name).output().map_err(|_| "EPUB books need unzip".to_string())?;
    if !out.status.success() || out.stdout.is_empty() { return Err(format!("{name}: not in the book")); }
    Ok(out.stdout)
}

/// The value of an attribute in a tag's text (`key="value"` or `key='value'`).
fn attr(tag: &str, key: &str) -> Option<String> {
    let i = tag.find(&format!("{key}=")).map(|i| i + key.len() + 1)?;
    let q = tag[i..].chars().next()?;
    if q != '"' && q != '\'' { return None; }
    let rest = &tag[i + 1..];
    Some(rest[..rest.find(q)?].to_string())
}

/// The "%20" and friends of a path inside the package.
fn href_decode(s: &str) -> String {
    let b = s.as_bytes(); let mut out = Vec::with_capacity(b.len()); let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() { if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) { out.push(v); i += 3; continue; } }
        out.push(b[i]); i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn epub_text(file: &Path) -> Result<String, String> {
    let container = String::from_utf8_lossy(&zip_member(file, "META-INF/container.xml")?).to_string();
    let rootfile = container.find("<rootfile ").and_then(|i| attr(&container[i..container[i..].find('>').map(|j| i + j + 1).unwrap_or(container.len())], "full-path")).ok_or("no package file named")?;
    let opf = String::from_utf8_lossy(&zip_member(file, &rootfile)?).to_string();
    let base = match rootfile.rfind('/') { Some(i) => rootfile[..=i].to_string(), None => String::new() };
    // manifest: id -> (href, media type)
    let mut items: std::collections::HashMap<String, (String, String)> = Default::default();
    let mut rest = opf.as_str();
    while let Some(i) = rest.find("<item ") {
        let end = rest[i..].find('>').map(|j| i + j + 1).unwrap_or(rest.len());
        let tag = &rest[i..end];
        if let (Some(id), Some(href)) = (attr(tag, "id"), attr(tag, "href")) { items.insert(id, (href, attr(tag, "media-type").unwrap_or_default())); }
        rest = &rest[end..];
    }
    let mut order = vec![];
    let mut rest = opf.as_str();
    while let Some(i) = rest.find("<itemref ") {
        let end = rest[i..].find('>').map(|j| i + j + 1).unwrap_or(rest.len());
        if let Some(id) = attr(&rest[i..end], "idref") { order.push(id); }
        rest = &rest[end..];
    }
    let mut text = String::new();
    for id in order {
        let Some((href, kind)) = items.get(&id) else { continue };
        if !(kind.contains("xhtml") || kind.contains("html") || href.ends_with(".xhtml") || href.ends_with(".html") || href.ends_with(".htm")) { continue; }
        let Ok(bytes) = zip_member(file, &href_decode(&format!("{base}{href}"))) else { continue };
        let chapter = html_text(&String::from_utf8_lossy(&bytes));
        if chapter.trim().is_empty() { continue; }
        if !text.is_empty() { text.push_str("\n\n"); }
        text.push_str(chapter.trim());
    }
    if text.trim().is_empty() { return Err("No text in this book".into()); }
    Ok(text)
}

/// HTML to plain lines: head, scripts and styles dropped, block ends as line breaks, headings on
/// their own with a blank line, entities decoded, spaces collapsed.
fn html_text(html: &str) -> String {
    let lower = html.to_lowercase();
    // the body only, without scripts and styles
    let mut s = String::new();
    let body = lower.find("<body").and_then(|i| lower[i..].find('>').map(|j| i + j + 1)).unwrap_or(0);
    let mut i = body;
    while i < html.len() {
        let rest = &lower[i..];
        if rest.starts_with("<script") || rest.starts_with("<style") {
            let close = if rest.starts_with("<script") { "</script>" } else { "</style>" };
            i = match rest.find(close) { Some(j) => i + j + close.len(), None => html.len() };
            continue;
        }
        if rest.starts_with("<!--") { i = match rest.find("-->") { Some(j) => i + j + 3, None => html.len() }; continue; }
        if rest.starts_with('<') {
            let end = match rest.find('>') { Some(j) => i + j + 1, None => html.len() };
            let tag = &lower[i..end];
            let name: String = tag.trim_start_matches('<').trim_start_matches('/').chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
            let closing = tag.starts_with("</");
            match name.as_str() {
                "br" => s.push('\n'),
                "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => s.push_str("\n\n"),
                "p" | "div" | "li" | "tr" | "blockquote" | "section" | "article" | "ul" | "ol" | "table" | "hr" | "dd" | "dt" | "pre" => if closing || name == "hr" { s.push('\n'); } else if !s.ends_with('\n') && !s.is_empty() { s.push('\n'); },
                "td" | "th" => if closing { s.push(' '); },
                _ => {}
            }
            i = end;
            continue;
        }
        let next = rest.find('<').map(|j| i + j).unwrap_or(html.len());
        s.push_str(&html[i..next]);
        i = next;
    }
    // entities
    let mut out = String::with_capacity(s.len());
    let mut rest = s.as_str();
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        let tail = &rest[i..];
        let semi = tail.find(';').filter(|&j| j <= 10);
        match semi {
            Some(j) => {
                let ent = &tail[1..j];
                let rep = match ent {
                    "amp" => Some("&".to_string()), "lt" => Some("<".into()), "gt" => Some(">".into()), "quot" => Some("\"".into()), "apos" => Some("'".into()),
                    "nbsp" => Some(" ".into()), "mdash" => Some("—".into()), "ndash" => Some("–".into()), "hellip" => Some("…".into()), "rsquo" => Some("’".into()), "lsquo" => Some("‘".into()), "ldquo" => Some("“".into()), "rdquo" => Some("”".into()), "shy" => Some(String::new()),
                    e if e.starts_with("#x") || e.starts_with("#X") => u32::from_str_radix(&e[2..], 16).ok().and_then(char::from_u32).map(|c| c.to_string()),
                    e if e.starts_with('#') => e[1..].parse::<u32>().ok().and_then(char::from_u32).map(|c| c.to_string()),
                    _ => None,
                };
                match rep { Some(r) => { out.push_str(&r); rest = &tail[j + 1..]; } None => { out.push('&'); rest = &tail[1..]; } }
            }
            None => { out.push('&'); rest = &tail[1..]; }
        }
    }
    out.push_str(rest);
    // lines: inner spaces collapsed, trimmed, at most one blank line in a row
    let mut lines: Vec<String> = vec![];
    for l in out.lines() {
        let l: String = l.split_whitespace().collect::<Vec<_>>().join(" ");
        if l.is_empty() { if lines.last().map(|x| x.is_empty()).unwrap_or(true) { continue; } }
        lines.push(l);
    }
    lines.join("\n")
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
