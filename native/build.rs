fn main() {
    // embed the app icon into the .exe (shows in Explorer and the taskbar)
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("icon.ico");
        res.set("ProductName", "Cartridge Shelf");
        res.set("FileDescription", "Cartridge Shelf game launcher");
        if let Err(e) = res.compile() {
            println!("cargo:warning=could not embed icon: {e}");
        }
    }
    println!("cargo:rerun-if-changed=icon.ico");
    pack_app();
}

/// SHELF_PACK=<folder>: pack that copy of the shelf (pages, scripts, styles, ...) into the
/// program, scrambled, so a copy given to someone has no readable "app" folder. Without it,
/// the program reads the app folder next to itself as usual.
fn pack_app() {
    println!("cargo:rustc-check-cfg=cfg(shelf_pack)");
    println!("cargo:rerun-if-env-changed=SHELF_PACK");
    let Ok(dir) = std::env::var("SHELF_PACK") else { return };
    let dir = std::path::PathBuf::from(dir);
    let mut files = vec![];
    collect(&dir, &dir, &mut files);
    files.sort();
    assert!(files.iter().any(|(n, _)| n == "index.html"), "SHELF_PACK has no index.html");
    // [name length u16][name][size u32][bytes] ..., then scrambled with a key stream
    let mut out = Vec::new();
    for (name, data) in &files {
        out.extend_from_slice(&(name.len() as u16).to_le_bytes());
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(data);
    }
    scramble(&mut out);
    let dest = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("app.pak");
    std::fs::write(&dest, out).unwrap();
    println!("cargo:rustc-cfg=shelf_pack");
    println!("cargo:warning=packed {} shelf files into the program", files.len());
}

fn collect(base: &std::path::Path, dir: &std::path::Path, out: &mut Vec<(String, Vec<u8>)>) {
    println!("cargo:rerun-if-changed={}", dir.display());
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            collect(base, &p, out);
        } else {
            println!("cargo:rerun-if-changed={}", p.display());
            let rel = p.strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/");
            out.push((rel, std::fs::read(&p).unwrap()));
        }
    }
}

// the same function is in src/pack.rs (it undoes itself)
fn scramble(b: &mut [u8]) {
    let mut x: u64 = 0x9E37_79B9_7F4A_7C15;
    for v in b.iter_mut() {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        *v ^= (x >> 24) as u8;
    }
}
