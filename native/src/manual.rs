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
fn pages(text: &str) -> Vec<String> { pages_of(text, LINES, COLS) }
/// The same, for a reader of `lines` lines of about `cols` characters (the Books app's full screen).
fn pages_of(text: &str, lines: usize, cols: usize) -> Vec<String> {
    let (lines, cols) = (lines.max(3), cols.max(16));
    let mut out = vec![];
    let (mut page, mut used) = (String::new(), 0usize);
    for raw in text.lines() {
        let l = raw.replace('\t', "    ").trim_end().to_string();
        if l.trim().is_empty() { if page.is_empty() || page.ends_with("\n\n") { continue; } page.push('\n'); used += 1; continue; }
        let needs = (l.chars().count() + cols - 1) / cols;
        if used > 0 && used + needs > lines { out.push(page.trim().to_string()); page = String::new(); used = 0; }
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
/// A book with text is paged as text; one without (a manga or comic: a .cbz, an EPUB of pictures, a
/// scanned PDF) comes page by page as pictures: `{ pictures: true, pages, page, image, file }`, the
/// picture served under /covers/pages/.
pub fn page_file(file: &Path, cache_dir: &Path, n: usize, lines: usize, cols: usize) -> Result<Value, String> {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    file.hash(&mut h);
    let hash = format!("{:016x}", h.finish());
    let name = file.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default();
    let ext = file.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    // a book once found to be pictures (its page list exists) is not read for text again: that pass opens
    // every chapter of an EPUB, 130 unzip runs for a manga, and it ran on every page turn
    let dir = cache_dir.join("pages").join(&hash);
    let text = if ext == "cbz" || ext == "zip" || dir.join("list.txt").is_file() { None } else { text_of(file, &cache_dir.join(format!("f{hash}.txt"))).ok() };
    if let Some(text) = text.filter(|t| ext == "txt" || t.trim().chars().count() >= 200) {
        let ps = pages_of(&text.replace('\u{c}', "\n"), lines, cols);
        let n = n.min(ps.len().saturating_sub(1));
        return Ok(json!({ "pages": ps.len(), "page": n, "text": ps.get(n).cloned().unwrap_or_default(), "file": name }));
    }
    let entries = picture_pages(file, &dir, &ext)?;
    let n = n.min(entries.len() - 1);
    render_page(file, &dir, &entries, n)?;
    prefetch(file, &dir, &entries, n);
    Ok(json!({ "pictures": true, "pages": entries.len(), "page": n, "book": hash, "image": format!("pages/{hash}/{n}.jpg"), "file": name }))
}

// ---------------------------------------------------------------- picture books
/// A sort key where runs of digits count by value: page2 before page10.
fn natural(s: &str) -> Vec<(u64, String)> {
    let mut out = vec![]; let mut num = String::new(); let mut txt = String::new();
    for c in s.to_lowercase().chars() {
        if c.is_ascii_digit() { if !txt.is_empty() { out.push((u64::MAX, std::mem::take(&mut txt))); } num.push(c); }
        else { if !num.is_empty() { out.push((num.parse().unwrap_or(u64::MAX), String::new())); num.clear(); } txt.push(c); }
    }
    if !num.is_empty() { out.push((num.parse().unwrap_or(u64::MAX), String::new())); }
    if !txt.is_empty() { out.push((u64::MAX, txt)); }
    out
}
fn is_image(name: &str) -> bool {
    let l = name.to_lowercase();
    ["jpg", "jpeg", "png", "webp", "gif"].iter().any(|e| l.ends_with(&format!(".{e}"))) && !l.rsplit('/').next().unwrap_or("").starts_with('.')
}
/// The members of a zip, one per line.
fn zip_list(file: &Path) -> Result<Vec<String>, String> {
    let out = std::process::Command::new("unzip").arg("-Z1").arg(file).output().map_err(|_| "needs unzip".to_string())?;
    if !out.status.success() { return Err("Could not read that archive".into()); }
    Ok(String::from_utf8_lossy(&out.stdout).lines().map(|l| l.trim_end().to_string()).filter(|l| !l.is_empty()).collect())
}
/// The pictures an EPUB shows, in reading order: the images its chapters reference, else every
/// image in its manifest.
fn epub_images(file: &Path) -> Result<Vec<String>, String> {
    let container = String::from_utf8_lossy(&zip_member(file, "META-INF/container.xml")?).to_string();
    let rootfile = container.find("<rootfile ").and_then(|i| attr(&container[i..container[i..].find('>').map(|j| i + j + 1).unwrap_or(container.len())], "full-path")).ok_or("no package file named")?;
    let opf = String::from_utf8_lossy(&zip_member(file, &rootfile)?).to_string();
    let base = match rootfile.rfind('/') { Some(i) => rootfile[..=i].to_string(), None => String::new() };
    let mut items: Vec<(String, String, String)> = vec![];   // id, href, type, in manifest order
    let mut rest = opf.as_str();
    while let Some(i) = rest.find("<item ") {
        let end = rest[i..].find('>').map(|j| i + j + 1).unwrap_or(rest.len());
        let tag = &rest[i..end];
        if let (Some(id), Some(href)) = (attr(tag, "id"), attr(tag, "href")) { items.push((id, href, attr(tag, "media-type").unwrap_or_default())); }
        rest = &rest[end..];
    }
    let mut order = vec![];
    let mut rest = opf.as_str();
    while let Some(i) = rest.find("<itemref ") {
        let end = rest[i..].find('>').map(|j| i + j + 1).unwrap_or(rest.len());
        if let Some(id) = attr(&rest[i..end], "idref") { order.push(id); }
        rest = &rest[end..];
    }
    let mut pages: Vec<String> = vec![];
    for id in &order {
        let Some((_, href, kind)) = items.iter().find(|(i, ..)| i == id) else { continue };
        if !(kind.contains("html") || href.ends_with(".xhtml") || href.ends_with(".html")) { continue; }
        let member = href_decode(&format!("{base}{href}"));
        let Ok(bytes) = zip_member(file, &member) else { continue };
        let html = String::from_utf8_lossy(&bytes).to_string();
        let dir = match member.rfind('/') { Some(i) => member[..=i].to_string(), None => String::new() };
        let lower = html.to_lowercase();
        let mut at = 0;
        while let Some(i) = lower[at..].find("<im").map(|i| at + i) {   // <img …> and <image …>
            let end = lower[i..].find('>').map(|j| i + j + 1).unwrap_or(lower.len());
            let tag = &html[i..end];
            if let Some(src) = attr(tag, "src").or_else(|| attr(tag, "xlink:href")).or_else(|| attr(tag, "href")) {
                let p = normalize(&format!("{dir}{}", href_decode(&src)));
                if is_image(&p) && !pages.contains(&p) { pages.push(p); }
            }
            at = end;
        }
    }
    if pages.is_empty() { pages = items.iter().filter(|(_, h, k)| k.starts_with("image/") || is_image(h)).map(|(_, h, _)| normalize(&format!("{base}{}", href_decode(h)))).collect(); }
    if pages.is_empty() { return Err("No text and no pictures in this book".into()); }
    Ok(pages)
}
/// "a/b/../c" -> "a/c"
fn normalize(p: &str) -> String {
    let mut parts: Vec<&str> = vec![];
    for s in p.split('/') { match s { "" | "." => {}, ".." => { parts.pop(); }, x => parts.push(x) } }
    parts.join("/")
}
/// The pages of a picture book, worked out once and kept in <dir>/list.txt: zip members, or "pdf:<n>".
fn picture_pages(file: &Path, dir: &Path, ext: &str) -> Result<Vec<String>, String> {
    let list = dir.join("list.txt");
    if let Ok(t) = std::fs::read_to_string(&list) {
        let v: Vec<String> = t.lines().map(String::from).filter(|l| !l.is_empty()).collect();
        if !v.is_empty() { if !dir.join("source.txt").is_file() { let _ = std::fs::write(dir.join("source.txt"), file.to_string_lossy().as_bytes()); } return Ok(v); }
    }
    let entries: Vec<String> = match ext {
        "cbz" | "zip" => { let mut v: Vec<String> = zip_list(file)?.into_iter().filter(|n| is_image(n)).collect(); v.sort_by_key(|n| natural(n)); v }
        "epub" => epub_images(file)?,
        "pdf" => {
            let out = std::process::Command::new("pdfinfo").arg(file).output().map_err(|_| "PDF books are read on the console".to_string())?;
            let n: usize = String::from_utf8_lossy(&out.stdout).lines().find_map(|l| l.strip_prefix("Pages:")).and_then(|v| v.trim().parse().ok()).ok_or("Could not read that PDF")?;
            (1..=n).map(|i| format!("pdf:{i}")).collect()
        }
        _ => return Err("No text in this book".into()),
    };
    if entries.is_empty() { return Err("No pictures in this book".into()); }
    let _ = std::fs::create_dir_all(dir);
    let _ = std::fs::write(&list, entries.join("\n"));
    let _ = std::fs::write(dir.join("source.txt"), file.to_string_lossy().as_bytes());   // for pages asked by URL alone
    Ok(entries)
}
/// Pages are shown on a 640x480 panel, fit to the width at most: a scan of 1600x2400 is decoded and
/// shrunk once here, to a JPEG of this size, so the shelf decodes a small file on every turn.
const PAGE_W: u32 = 720;
const PAGE_H: u32 = 1080;
/// The pages being drawn right now (the API, the URL route and the read-ahead may ask for the same one).
static BUSY: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());
static AHEAD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Page `n` of a picture book as `<dir>/<n>.jpg`, made on first sight (a page another thread is
/// making is waited for).
fn render_page(file: &Path, dir: &Path, entries: &[String], n: usize) -> Result<(), String> {
    let out = dir.join(format!("{n}.jpg"));
    let Some(entry) = entries.get(n) else { return Err("No such page".into()) };
    loop {
        if out.is_file() { return Ok(()); }
        {
            let mut busy = BUSY.lock().unwrap();
            if !busy.contains(&out) { busy.push(out.clone()); break; }
        }
        std::thread::sleep(std::time::Duration::from_millis(15));
    }
    let _ = std::fs::create_dir_all(dir);
    let res = draw_page(file, dir, entry, n, &out);
    BUSY.lock().unwrap().retain(|p| p != &out);
    res
}
fn draw_page(file: &Path, dir: &Path, entry: &str, n: usize, out: &Path) -> Result<(), String> {
    if let Some(p) = entry.strip_prefix("pdf:") {
        // pdftoppm names the file itself: <n>.jpg, already at the size wanted
        let st = std::process::Command::new("pdftoppm").args(["-f", p, "-l", p, "-singlefile", "-jpeg", "-r", "100", "-scale-to", &PAGE_H.to_string()]).arg(file).arg(dir.join(n.to_string())).status().map_err(|_| "PDF books are read on the console".to_string())?;
        if !st.success() || !out.is_file() { return Err("Could not draw that page".into()); }
        return Ok(());
    }
    let bytes = zip_member(file, entry)?;
    let shrunk = (|| {
        let im = image::load_from_memory(&bytes).ok()?;
        let im = if im.width() > PAGE_W || im.height() > PAGE_H { im.resize(PAGE_W, PAGE_H, image::imageops::FilterType::Triangle) } else { im };
        let mut jpg = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpg, 86).encode_image(&im.to_rgb8()).ok()?;
        Some(jpg)
    })();
    // a picture this build cannot decode (an animated gif, say) goes to the shelf as it is: it sniffs the format
    let tmp = dir.join(format!("{n}.part"));
    std::fs::write(&tmp, shrunk.as_deref().unwrap_or(&bytes)).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, out).map_err(|e| e.to_string())
}
/// The pages after `n` (and the one before) drawn in the background, one book at a time, so the
/// next turn finds its file ready.
fn prefetch(file: &Path, dir: &Path, entries: &[String], n: usize) {
    use std::sync::atomic::Ordering;
    let want: Vec<usize> = [n + 1, n + 2, n.wrapping_sub(1), n + 3].into_iter().filter(|&i| i < entries.len() && !dir.join(format!("{i}.jpg")).is_file()).collect();
    if want.is_empty() || AHEAD.swap(true, Ordering::SeqCst) { return; }
    let (file, dir, entries) = (file.to_path_buf(), dir.to_path_buf(), entries.to_vec());
    std::thread::spawn(move || {
        for i in want { let _ = render_page(&file, &dir, &entries, i); }
        AHEAD.store(false, Ordering::SeqCst);
    });
}
/// `pages/<hash>/<n>.jpg` asked by URL before the API made it (the shelf fetches the next pages ahead):
/// drawn now from the book named in the cache folder.
pub fn page_image(cache_dir: &Path, rel: &str) -> Option<PathBuf> {
    let (hash, name) = rel.split_once('/')?;
    if hash.is_empty() || !hash.chars().all(|c| c.is_ascii_hexdigit()) { return None; }   // the folder is named by a hash, nothing else
    let dir = cache_dir.join("pages").join(hash);
    let out = dir.join(name);
    if out.is_file() { return Some(out); }
    let n: usize = name.strip_suffix(".jpg")?.parse().ok()?;
    let file = PathBuf::from(std::fs::read_to_string(dir.join("source.txt")).ok()?.trim());
    let entries: Vec<String> = std::fs::read_to_string(dir.join("list.txt")).ok()?.lines().map(String::from).filter(|l| !l.is_empty()).collect();
    render_page(&file, &dir, &entries, n).ok()?;
    prefetch(&file, &dir, &entries, n);
    Some(out)
}

// ---------------------------------------------------------------- what a book says about itself
/// (title, author) from the book's own metadata: an EPUB's dc:title and dc:creator, a PDF's Title and
/// Author; blanks where it says nothing.
pub fn info(file: &Path) -> (String, String) {
    let ext = file.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let clean = |s: &str| html_text(s).split_whitespace().collect::<Vec<_>>().join(" ");
    if ext == "epub" {
        let Ok(c) = zip_member(file, "META-INF/container.xml") else { return (String::new(), String::new()) };
        let container = String::from_utf8_lossy(&c).to_string();
        let Some(rootfile) = container.find("<rootfile ").and_then(|i| attr(&container[i..container[i..].find('>').map(|j| i + j + 1).unwrap_or(container.len())], "full-path")) else { return (String::new(), String::new()) };
        let Ok(o) = zip_member(file, &rootfile) else { return (String::new(), String::new()) };
        let opf = String::from_utf8_lossy(&o).to_string();
        let tag = |name: &str| -> String {
            let open = format!("<dc:{name}");
            let Some(i) = opf.find(&open) else { return String::new() };
            let Some(j) = opf[i..].find('>').map(|j| i + j + 1) else { return String::new() };
            let close = format!("</dc:{name}>");
            match opf[j..].find(&close) { Some(k) => clean(&opf[j..j + k]), None => String::new() }
        };
        return (tag("title"), tag("creator"));
    }
    if ext == "pdf" {
        let Ok(out) = std::process::Command::new("pdfinfo").arg(file).output() else { return (String::new(), String::new()) };
        let text = String::from_utf8_lossy(&out.stdout).to_string();
        let field = |k: &str| text.lines().find_map(|l| l.strip_prefix(k)).map(|v| v.trim().to_string()).unwrap_or_default();
        return (field("Title:"), field("Author:"));
    }
    (String::new(), String::new())
}

/// The book's cover as a small JPEG (256 px), made once under the book's pages folder: an EPUB's
/// cover image (the manifest item marked cover-image, or the one a cover meta names, else its first
/// picture), a comic's first page, a PDF's first page.
pub fn cover(file: &Path, cache_dir: &Path) -> Option<Vec<u8>> {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    file.hash(&mut h);
    let dir = cache_dir.join("pages").join(format!("{:016x}", h.finish()));
    let out = dir.join("cover.jpg");
    if let Ok(b) = std::fs::read(&out) { return Some(b); }
    let _ = std::fs::create_dir_all(&dir);
    let ext = file.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let bytes: Vec<u8> = match ext.as_str() {
        "pdf" => {
            let tmp = dir.join("cover-src");
            let st = std::process::Command::new("pdftoppm").args(["-f", "1", "-l", "1", "-singlefile", "-jpeg", "-scale-to", "256"]).arg(file).arg(&tmp).status().ok()?;
            if !st.success() { return None; }
            let b = std::fs::read(dir.join("cover-src.jpg")).ok()?;
            let _ = std::fs::remove_file(dir.join("cover-src.jpg"));
            b
        }
        "epub" => {
            let member = epub_cover_member(file).or_else(|| epub_images(file).ok().and_then(|v| v.into_iter().next()))?;
            zip_member(file, &member).ok()?
        }
        "cbz" | "zip" => { let mut v: Vec<String> = zip_list(file).ok()?.into_iter().filter(|n| is_image(n)).collect(); v.sort_by_key(|n| natural(n)); zip_member(file, v.first()?).ok()? }
        _ => return None,
    };
    let im = image::load_from_memory(&bytes).ok()?;
    let im = im.resize(256, 256, image::imageops::FilterType::Triangle).to_rgb8();
    let mut jpg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpg, 80).encode_image(&im).ok()?;
    let _ = std::fs::write(&out, &jpg);
    Some(jpg)
}

/// The manifest member an EPUB marks as its cover, if any.
fn epub_cover_member(file: &Path) -> Option<String> {
    let container = String::from_utf8_lossy(&zip_member(file, "META-INF/container.xml").ok()?).to_string();
    let rootfile = container.find("<rootfile ").and_then(|i| attr(&container[i..container[i..].find('>').map(|j| i + j + 1).unwrap_or(container.len())], "full-path"))?;
    let opf = String::from_utf8_lossy(&zip_member(file, &rootfile).ok()?).to_string();
    let base = match rootfile.rfind('/') { Some(i) => rootfile[..=i].to_string(), None => String::new() };
    let meta_id = opf.find("name=\"cover\"").and_then(|i| { let s = opf[..i].rfind('<')?; let e = opf[i..].find('>').map(|j| i + j + 1)?; attr(&opf[s..e], "content") });
    let mut rest = opf.as_str();
    let mut first_image: Option<String> = None;
    while let Some(i) = rest.find("<item ") {
        let end = rest[i..].find('>').map(|j| i + j + 1).unwrap_or(rest.len());
        let tag = &rest[i..end];
        let href = attr(tag, "href").map(|h| normalize(&format!("{base}{}", href_decode(&h))));
        let is_img = attr(tag, "media-type").map(|t| t.starts_with("image/")).unwrap_or(false);
        if let Some(h) = &href {
            if attr(tag, "properties").map(|p| p.split_whitespace().any(|x| x == "cover-image")).unwrap_or(false) { return Some(h.clone()); }
            if meta_id.is_some() && attr(tag, "id") == meta_id { return Some(h.clone()); }
            if is_img && first_image.is_none() && attr(tag, "id").map(|id| id.to_lowercase().contains("cover")).unwrap_or(false) { first_image = Some(h.clone()); }
        }
        rest = &rest[end..];
    }
    first_image
}
