//! Your own console models, the same files as the PC app: `models/<system>.glb` (binary glTF) on
//! the games card or next to the games. Loaded on a thread: the JSON and binary chunks are read,
//! every triangle primitive is flattened with its node transform, the base colour texture is
//! decoded and shrunk to 512 px at most (downloaded models carry 4K textures), the model is turned
//! the way the PC app turns it (handhelds: thinnest side to the front; home consoles: flattest side
//! down), scaled to the built-in console's width, centred and stood on the floor. Everything else
//! in glTF (skins, animations, other materials, KHR extensions) is ignored.

use crate::render::{MeshData, Vertex};
use serde_json::Value;

pub struct Part { pub chunks: Vec<MeshData>, pub color: [f32; 4], pub tex: Option<usize>, pub gloss: f32 }
pub struct Loaded { pub parts: Vec<Part>, pub images: Vec<Option<(u32, u32, Vec<u8>)>>, pub slot: [f32; 3], pub top: f32 }

/// How wide the built-in console of each system is (world units); custom models get the same.
pub fn width_for(sys: &str) -> f32 {
    match sys { "nes" | "snes" | "md" => 2.4, "n64" => 2.2, "gb" | "gbc" => 1.0, "gba" => 1.9, "nds" | "3ds" => 1.6, "gc" => 1.5, "wii" | "wiiu" => 0.5, _ => 1.2 }
}
fn handheld(sys: &str) -> bool { matches!(sys, "gb" | "gbc" | "gba" | "nds" | "3ds") }

type Mat = [f32; 16]; // column-major
const IDENT: Mat = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];
fn mul(a: &Mat, b: &Mat) -> Mat { let mut o = [0.0; 16]; for c in 0..4 { for r in 0..4 { o[c * 4 + r] = (0..4).map(|k| a[k * 4 + r] * b[c * 4 + k]).sum(); } } o }
fn apply(m: &Mat, p: [f32; 3], w: f32) -> [f32; 3] { [m[0] * p[0] + m[4] * p[1] + m[8] * p[2] + m[12] * w, m[1] * p[0] + m[5] * p[1] + m[9] * p[2] + m[13] * w, m[2] * p[0] + m[6] * p[1] + m[10] * p[2] + m[14] * w] }
fn trs(t: [f32; 3], q: [f32; 4], s: [f32; 3]) -> Mat {
    let (x, y, z, w) = (q[0], q[1], q[2], q[3]);
    let r = [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y + z * w), 2.0 * (x * z - y * w), 0.0,
             2.0 * (x * y - z * w), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z + x * w), 0.0,
             2.0 * (x * z + y * w), 2.0 * (y * z - x * w), 1.0 - 2.0 * (x * x + y * y), 0.0,
             t[0], t[1], t[2], 1.0];
    let mut sc = IDENT; sc[0] = s[0]; sc[5] = s[1]; sc[10] = s[2];
    mul(&r, &sc)
}
fn node_matrix(n: &Value) -> Mat {
    if let Some(m) = n["matrix"].as_array() { if m.len() == 16 { let mut o = [0.0; 16]; for (i, v) in m.iter().enumerate() { o[i] = v.as_f64().unwrap_or(0.0) as f32; } return o; } }
    let f3 = |k: &str, d: [f32; 3]| n[k].as_array().map(|a| [a[0].as_f64().unwrap_or(0.0) as f32, a[1].as_f64().unwrap_or(0.0) as f32, a[2].as_f64().unwrap_or(0.0) as f32]).unwrap_or(d);
    let q = n["rotation"].as_array().map(|a| [a[0].as_f64().unwrap_or(0.0) as f32, a[1].as_f64().unwrap_or(0.0) as f32, a[2].as_f64().unwrap_or(0.0) as f32, a[3].as_f64().unwrap_or(1.0) as f32]).unwrap_or([0.0, 0.0, 0.0, 1.0]);
    trs(f3("translation", [0.0; 3]), q, f3("scale", [1.0; 3]))
}

struct Glb<'a> { json: Value, bin: &'a [u8] }

fn accessor_f32(g: &Glb, idx: usize, comps: usize) -> Option<Vec<f32>> {
    let a = &g.json["accessors"][idx];
    let count = a["count"].as_u64()? as usize;
    let ctype = a["componentType"].as_u64()?;
    let norm = a["normalized"].as_bool().unwrap_or(false);
    let bv = &g.json["bufferViews"][a["bufferView"].as_u64()? as usize];
    let base = bv["byteOffset"].as_u64().unwrap_or(0) as usize + a["byteOffset"].as_u64().unwrap_or(0) as usize;
    let csize = match ctype { 5120 | 5121 => 1, 5122 | 5123 => 2, 5125 | 5126 => 4, _ => return None };
    let stride = bv["byteStride"].as_u64().map(|s| s as usize).unwrap_or(csize * comps);
    let mut out = Vec::with_capacity(count * comps);
    for i in 0..count {
        for c in 0..comps {
            let o = base + i * stride + c * csize;
            let b = g.bin.get(o..o + csize)?;
            out.push(match ctype {
                5126 => f32::from_le_bytes([b[0], b[1], b[2], b[3]]),
                5121 => if norm { b[0] as f32 / 255.0 } else { b[0] as f32 },
                5120 => if norm { (b[0] as i8 as f32 / 127.0).max(-1.0) } else { b[0] as i8 as f32 },
                5123 => { let v = u16::from_le_bytes([b[0], b[1]]); if norm { v as f32 / 65535.0 } else { v as f32 } }
                5122 => { let v = i16::from_le_bytes([b[0], b[1]]); if norm { (v as f32 / 32767.0).max(-1.0) } else { v as f32 } }
                _ => u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f32,
            });
        }
    }
    Some(out)
}
fn accessor_idx(g: &Glb, idx: usize) -> Option<Vec<u32>> {
    let a = &g.json["accessors"][idx];
    let count = a["count"].as_u64()? as usize;
    let ctype = a["componentType"].as_u64()?;
    let bv = &g.json["bufferViews"][a["bufferView"].as_u64()? as usize];
    let base = bv["byteOffset"].as_u64().unwrap_or(0) as usize + a["byteOffset"].as_u64().unwrap_or(0) as usize;
    let csize = match ctype { 5121 => 1, 5123 => 2, 5125 => 4, _ => return None };
    let stride = bv["byteStride"].as_u64().map(|s| s as usize).unwrap_or(csize);
    (0..count).map(|i| { let o = base + i * stride; let b = g.bin.get(o..o + csize)?; Some(match csize { 1 => b[0] as u32, 2 => u16::from_le_bytes([b[0], b[1]]) as u32, _ => u32::from_le_bytes([b[0], b[1], b[2], b[3]]) }) }).collect()
}

/// Decodes an embedded image and shrinks it to `max` px on its long side (box filter).
fn load_image(g: &Glb, idx: usize, max: u32) -> Option<(u32, u32, Vec<u8>)> {
    let im = &g.json["images"][idx];
    let bv = &g.json["bufferViews"][im["bufferView"].as_u64()? as usize];
    let o = bv["byteOffset"].as_u64().unwrap_or(0) as usize;
    let n = bv["byteLength"].as_u64()? as usize;
    let bytes = g.bin.get(o..o + n)?;
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    let f = ((w.max(h) + max - 1) / max).max(1);
    if f == 1 { return Some((w, h, img.into_raw())); }
    let (ow, oh) = ((w / f).max(1), (h / f).max(1));
    let src = img.as_raw();
    let mut out = vec![0u8; (ow * oh * 4) as usize];
    for y in 0..oh { for x in 0..ow {
        let mut acc = [0u32; 4]; let mut cnt = 0;
        for yy in y * f..((y + 1) * f).min(h) { for xx in x * f..((x + 1) * f).min(w) {
            let i = ((yy * w + xx) * 4) as usize; for k in 0..4 { acc[k] += src[i + k] as u32; } cnt += 1;
        } }
        let o = ((y * ow + x) * 4) as usize; for k in 0..4 { out[o + k] = (acc[k] / cnt.max(1)) as u8; }
    } }
    Some((ow, oh, out))
}

/// Reads a .glb and prepares it for the shelf (see the module comment). None when it can't be used.
pub fn load(path: &std::path::Path, sys: &str) -> Option<Loaded> {
    let data = std::fs::read(path).ok()?;
    if data.len() < 20 || &data[0..4] != b"glTF" { return None; }
    let json_len = u32::from_le_bytes([data[12], data[13], data[14], data[15]]) as usize;
    let json: Value = serde_json::from_slice(data.get(20..20 + json_len)?).ok()?;
    let mut bin: &[u8] = &[];
    let mut o = 20 + json_len;
    while o + 8 <= data.len() {
        let len = u32::from_le_bytes([data[o], data[o + 1], data[o + 2], data[o + 3]]) as usize;
        if &data[o + 4..o + 8] == b"BIN\0" { bin = data.get(o + 8..o + 8 + len)?; break; }
        o += 8 + len;
    }
    let g = Glb { json, bin };
    // walk the scene: node matrices down to the meshes
    let scene_i = g.json["scene"].as_u64().unwrap_or(0) as usize;
    let roots: Vec<usize> = g.json["scenes"][scene_i]["nodes"].as_array().map(|a| a.iter().filter_map(|v| v.as_u64().map(|x| x as usize)).collect()).unwrap_or_else(|| (0..g.json["nodes"].as_array().map(|a| a.len()).unwrap_or(0)).collect());
    let mut stack: Vec<(usize, Mat)> = roots.iter().map(|&n| (n, IDENT)).collect();
    let mut raw: Vec<(Vec<[f32; 3]>, Vec<[f32; 3]>, Vec<[f32; 2]>, Vec<u32>, usize)> = vec![]; // positions, normals, uvs, indices, material
    let mut guard = 0;
    while let Some((ni, parent)) = stack.pop() {
        guard += 1; if guard > 20000 { break; }
        let n = &g.json["nodes"][ni];
        let m = mul(&parent, &node_matrix(n));
        for c in n["children"].as_array().into_iter().flatten().filter_map(|v| v.as_u64()) { stack.push((c as usize, m)); }
        let Some(mi) = n["mesh"].as_u64() else { continue };
        for p in g.json["meshes"][mi as usize]["primitives"].as_array().into_iter().flatten() {
            if p["mode"].as_u64().unwrap_or(4) != 4 { continue; }
            let Some(pos) = p["attributes"]["POSITION"].as_u64().and_then(|a| accessor_f32(&g, a as usize, 3)) else { continue };
            let nrm = p["attributes"]["NORMAL"].as_u64().and_then(|a| accessor_f32(&g, a as usize, 3));
            let uv = p["attributes"]["TEXCOORD_0"].as_u64().and_then(|a| accessor_f32(&g, a as usize, 2));
            let vc = pos.len() / 3;
            let idx = match p["indices"].as_u64() { Some(a) => accessor_idx(&g, a as usize).unwrap_or_default(), None => (0..vc as u32).collect() };
            let positions: Vec<[f32; 3]> = (0..vc).map(|i| apply(&m, [pos[i * 3], pos[i * 3 + 1], pos[i * 3 + 2]], 1.0)).collect();
            let normals: Vec<[f32; 3]> = match nrm {
                Some(nr) if nr.len() == vc * 3 => (0..vc).map(|i| { let v = apply(&m, [nr[i * 3], nr[i * 3 + 1], nr[i * 3 + 2]], 0.0); let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-6); [v[0] / l, v[1] / l, v[2] / l] }).collect(),
                _ => {
                    // flat normals from the triangles
                    let mut acc = vec![[0.0f32; 3]; vc];
                    for t in idx.chunks(3) { if t.len() < 3 { break; } let (a, b, c) = (positions[t[0] as usize], positions[t[1] as usize], positions[t[2] as usize]);
                        let e1 = [b[0] - a[0], b[1] - a[1], b[2] - a[2]]; let e2 = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
                        let nn = [e1[1] * e2[2] - e1[2] * e2[1], e1[2] * e2[0] - e1[0] * e2[2], e1[0] * e2[1] - e1[1] * e2[0]];
                        for &i in t { for k in 0..3 { acc[i as usize][k] += nn[k]; } } }
                    acc.into_iter().map(|v| { let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-6); [v[0] / l, v[1] / l, v[2] / l] }).collect()
                }
            };
            let uvs: Vec<[f32; 2]> = match uv { Some(u) if u.len() == vc * 2 => (0..vc).map(|i| [u[i * 2], u[i * 2 + 1]]).collect(), _ => vec![[0.0, 0.0]; vc] };
            raw.push((positions, normals, uvs, idx, p["material"].as_u64().map(|x| x as usize).unwrap_or(usize::MAX)));
        }
    }
    if raw.is_empty() { return None; }
    // bounds, orientation (as the PC app does it), fit and placement: one matrix for everything
    let bounds = |raw: &Vec<(Vec<[f32; 3]>, Vec<[f32; 3]>, Vec<[f32; 2]>, Vec<u32>, usize)>, m: &Mat| {
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        for (p, ..) in raw { for v in p { let q = apply(m, *v, 1.0); for k in 0..3 { lo[k] = lo[k].min(q[k]); hi[k] = hi[k].max(q[k]); } } }
        (lo, hi)
    };
    let rx = |a: f32| { let (s, c) = a.sin_cos(); let mut m = IDENT; m[5] = c; m[6] = s; m[9] = -s; m[10] = c; m };
    let ry = |a: f32| { let (s, c) = a.sin_cos(); let mut m = IDENT; m[0] = c; m[2] = -s; m[8] = s; m[10] = c; m };
    let rz = |a: f32| { let (s, c) = a.sin_cos(); let mut m = IDENT; m[0] = c; m[1] = s; m[4] = -s; m[5] = c; m };
    let (lo, hi) = bounds(&raw, &IDENT);
    let size = [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]];
    let thin = if size[0] <= size[1] && size[0] <= size[2] { 0 } else if size[1] <= size[2] { 1 } else { 2 };
    let mut m = IDENT;
    if handheld(sys) {
        if thin == 0 { m = ry(-std::f32::consts::FRAC_PI_2); } else if thin == 1 { m = rx(std::f32::consts::FRAC_PI_2); }
        let (l2, h2) = bounds(&raw, &m);
        let wide = (h2[0] - l2[0]) > (h2[1] - l2[1]);
        if (sys == "gba") != wide { m = mul(&rz(std::f32::consts::FRAC_PI_2), &m); }
    } else if thin == 2 { m = rx(-std::f32::consts::FRAC_PI_2); } else if thin == 0 { m = rz(std::f32::consts::FRAC_PI_2); }
    let (l2, h2) = bounds(&raw, &m);
    let sc = width_for(sys) / (h2[0] - l2[0]).max(1e-4);
    let mut s = IDENT; s[0] = sc; s[5] = sc; s[10] = sc;
    m = mul(&s, &m);
    let (l3, h3) = bounds(&raw, &m);
    let mut t = IDENT; t[12] = -(l3[0] + h3[0]) / 2.0; t[13] = -l3[1]; t[14] = -(l3[2] + h3[2]) / 2.0;
    m = mul(&t, &m);
    let (l4, h4) = bounds(&raw, &m);
    let (top, depth) = (h4[1], h4[2] - l4[2]);
    let slot = if handheld(sys) { [0.0, top, l4[2] + depth * 0.3] } else if sys == "nes" { [0.0, top * 0.62, h4[2]] } else { [0.0, top, 0.0] };
    // materials and images
    let mut images: Vec<Option<(u32, u32, Vec<u8>)>> = vec![];
    let mut image_of_tex: std::collections::HashMap<usize, usize> = Default::default();
    let mut parts = vec![];
    for (positions, normals, uvs, idx, mat) in raw {
        let mat_v = &g.json["materials"][mat];
        let pbr = &mat_v["pbrMetallicRoughness"];
        let color = pbr["baseColorFactor"].as_array().map(|a| [a[0].as_f64().unwrap_or(1.0) as f32, a[1].as_f64().unwrap_or(1.0) as f32, a[2].as_f64().unwrap_or(1.0) as f32, 1.0]).unwrap_or([1.0, 1.0, 1.0, 1.0]);
        let gloss = 0.15 + 0.5 * (1.0 - pbr["roughnessFactor"].as_f64().unwrap_or(0.7) as f32).clamp(0.0, 1.0);
        let tex = pbr["baseColorTexture"]["index"].as_u64().and_then(|ti| {
            let src = g.json["textures"][ti as usize]["source"].as_u64()? as usize;
            if let Some(&i) = image_of_tex.get(&src) { return Some(i); }
            let img = load_image(&g, src, 512);
            images.push(img); image_of_tex.insert(src, images.len() - 1); Some(images.len() - 1)
        });
        // chunks of at most 65 000 vertices (16-bit indices)
        let mut chunks: Vec<MeshData> = vec![];
        let mut cur = MeshData::new();
        let mut map: std::collections::HashMap<u32, u16> = Default::default();
        for tri in idx.chunks(3) {
            if tri.len() < 3 { break; }
            if cur.v.len() + 3 > 65_000 { chunks.push(std::mem::replace(&mut cur, MeshData::new())); map.clear(); }
            for &i in tri {
                let ii = i as usize; if ii >= positions.len() { continue; }
                let li = *map.entry(i).or_insert_with(|| {
                    let p = apply(&m, positions[ii], 1.0);
                    let n = apply(&m, normals[ii], 0.0); let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-6);
                    cur.v.push(Vertex { p, n: [n[0] / l, n[1] / l, n[2] / l], uv: uvs[ii] });
                    (cur.v.len() - 1) as u16
                });
                cur.i.push(li);
            }
        }
        if !cur.i.is_empty() { chunks.push(cur); }
        if !chunks.is_empty() { parts.push(Part { chunks, color, tex, gloss }); }
    }
    Some(Loaded { parts, images, slot, top })
}
