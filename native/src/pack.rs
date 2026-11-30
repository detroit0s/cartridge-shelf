//! The shelf's own files (pages, scripts, styles) packed into the program by build.rs when
//! SHELF_PACK is set (the installer build). Without a pack, they're read from the app folder.

use std::collections::HashMap;
use std::sync::OnceLock;

#[cfg(shelf_pack)]
static PACK: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/app.pak"));
#[cfg(not(shelf_pack))]
static PACK: &[u8] = &[];

/// true when this program carries its own copy of the shelf
pub fn packed() -> bool {
    !PACK.is_empty()
}

/// a file of the shelf by its path ("index.html", "vendor/three.module.min.js", ...)
pub fn get(name: &str) -> Option<&'static [u8]> {
    static FILES: OnceLock<HashMap<String, Vec<u8>>> = OnceLock::new();
    let files = FILES.get_or_init(|| {
        let mut b = PACK.to_vec();
        scramble(&mut b);
        let mut map = HashMap::new();
        let mut i = 0;
        while i + 2 <= b.len() {
            let n = u16::from_le_bytes([b[i], b[i + 1]]) as usize;
            let name = String::from_utf8_lossy(&b[i + 2..i + 2 + n]).into_owned();
            i += 2 + n;
            let len = u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]) as usize;
            i += 4;
            map.insert(name, b[i..i + len].to_vec());
            i += len;
        }
        map
    });
    files.get(name.trim_start_matches('/')).map(|v| v.as_slice())
}

// same as in build.rs: applying it twice gives the original back
fn scramble(b: &mut [u8]) {
    let mut x: u64 = 0x9E37_79B9_7F4A_7C15;
    for v in b.iter_mut() {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        *v ^= (x >> 24) as u8;
    }
}
