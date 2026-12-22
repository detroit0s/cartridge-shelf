//! Shapes: rounded boxes (cartridges, the shelf), flat quads, discs.

use crate::math::{v3, V3};
use crate::render::MeshData;

/// A box from -w/2..w/2, 0..h, -d/2..d/2 with rounded vertical edges and a small bevel on the front.
/// Built from slices so the corners read as rounded; `r` = corner radius.
pub fn rounded_box(w: f32, h: f32, d: f32, r: f32) -> MeshData {
    let mut m = MeshData::new();
    let r = r.min(w / 2.0 - 0.001).min(d / 2.0 - 0.001).max(0.0);
    let seg = 4;
    // outline of the cross-section (x, z), counter-clockwise seen from above, starting at front-left
    let mut ring: Vec<(f32, f32, f32, f32)> = vec![]; // x, z, nx, nz
    let corners = [(w / 2.0 - r, d / 2.0 - r, 0.0f32), (-w / 2.0 + r, d / 2.0 - r, 90.0), (-w / 2.0 + r, -d / 2.0 + r, 180.0), (w / 2.0 - r, -d / 2.0 + r, 270.0)];
    for (cx, cz, a0) in corners {
        for s in 0..=seg {
            let a = (a0 + 90.0 * s as f32 / seg as f32).to_radians();
            ring.push((cx + r * a.cos(), cz + r * a.sin(), a.cos(), a.sin()));
        }
    }
    // sides
    let n = ring.len();
    for i in 0..n {
        let (x0, z0, nx0, nz0) = ring[i];
        let (x1, z1, nx1, nz1) = ring[(i + 1) % n];
        let s = m.v.len() as u16;
        for (x, z, nx, nz, y, v) in [(x0, z0, nx0, nz0, 0.0, 0.0), (x1, z1, nx1, nz1, 0.0, 0.0), (x1, z1, nx1, nz1, h, 1.0), (x0, z0, nx0, nz0, h, 1.0)] {
            m.v.push(crate::render::Vertex { p: [x, y, z], n: [nx, 0.0, nz], uv: [i as f32 / n as f32, v] });
        }
        m.i.extend_from_slice(&[s, s + 1, s + 2, s, s + 2, s + 3]);
    }
    // top and bottom caps (fan)
    for (y, ny) in [(h, 1.0f32), (0.0, -1.0)] {
        let c = m.v.len() as u16;
        m.v.push(crate::render::Vertex { p: [0.0, y, 0.0], n: [0.0, ny, 0.0], uv: [0.5, 0.5] });
        for &(x, z, _, _) in &ring { m.v.push(crate::render::Vertex { p: [x, y, z], n: [0.0, ny, 0.0], uv: [x / w + 0.5, z / d + 0.5] }); }
        for i in 0..n as u16 {
            let (a, b) = (c + 1 + i, c + 1 + (i + 1) % n as u16);
            if ny > 0.0 { m.i.extend_from_slice(&[c, a, b]); } else { m.i.extend_from_slice(&[c, b, a]); }
        }
    }
    m
}

/// A plain box (used for small details).
pub fn boxm(w: f32, h: f32, d: f32) -> MeshData {
    let mut m = MeshData::new();
    let (x, y, z) = (w / 2.0, h / 2.0, d / 2.0);
    let f = |a, b, c, d2, n: V3| (a, b, c, d2, n);
    let faces = [
        f(v3(-x, -y, z), v3(x, -y, z), v3(x, y, z), v3(-x, y, z), v3(0.0, 0.0, 1.0)),
        f(v3(x, -y, -z), v3(-x, -y, -z), v3(-x, y, -z), v3(x, y, -z), v3(0.0, 0.0, -1.0)),
        f(v3(x, -y, z), v3(x, -y, -z), v3(x, y, -z), v3(x, y, z), v3(1.0, 0.0, 0.0)),
        f(v3(-x, -y, -z), v3(-x, -y, z), v3(-x, y, z), v3(-x, y, -z), v3(-1.0, 0.0, 0.0)),
        f(v3(-x, y, z), v3(x, y, z), v3(x, y, -z), v3(-x, y, -z), v3(0.0, 1.0, 0.0)),
        f(v3(-x, -y, -z), v3(x, -y, -z), v3(x, -y, z), v3(-x, -y, z), v3(0.0, -1.0, 0.0)),
    ];
    for (a, b, c, d2, n) in faces { m.quad(a, b, c, d2, n, [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]]); }
    m
}

/// A quad in the XY plane facing +Z, w x h centred, uv so the texture's top is at the top.
pub fn front_quad(w: f32, h: f32) -> MeshData {
    let mut m = MeshData::new();
    let (x, y) = (w / 2.0, h / 2.0);
    m.quad(v3(-x, -y, 0.0), v3(x, -y, 0.0), v3(x, y, 0.0), v3(-x, y, 0.0), v3(0.0, 0.0, 1.0), [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]]);
    m
}

/// A quad in the XZ plane facing +Y (floor), w x d centred at the origin, uv repeats `rep` times.
pub fn floor_quad(w: f32, d: f32, rep: f32) -> MeshData {
    let mut m = MeshData::new();
    let (x, z) = (w / 2.0, d / 2.0);
    m.quad(v3(-x, 0.0, z), v3(x, 0.0, z), v3(x, 0.0, -z), v3(-x, 0.0, -z), v3(0.0, 1.0, 0.0), [[0.0, rep], [rep, rep], [rep, 0.0], [0.0, 0.0]]);
    m
}

/// A thin disc standing up (XY plane), radius r, thickness t, with a hole.
pub fn disc(r: f32, t: f32) -> MeshData {
    let mut m = MeshData::new();
    let seg = 40;
    let hole = r * 0.18;
    for (z, nz, flip) in [(t / 2.0, 1.0f32, false), (-t / 2.0, -1.0, true)] {
        let s = m.v.len() as u16;
        for i in 0..=seg {
            let a = i as f32 / seg as f32 * std::f32::consts::TAU;
            let (c, sn) = (a.cos(), a.sin());
            m.v.push(crate::render::Vertex { p: [hole * c, hole * sn, z], n: [0.0, 0.0, nz], uv: [0.5 + 0.09 * c, 0.5 - 0.09 * sn] });
            m.v.push(crate::render::Vertex { p: [r * c, r * sn, z], n: [0.0, 0.0, nz], uv: [0.5 + 0.5 * c, 0.5 - 0.5 * sn] });
        }
        for i in 0..seg as u16 {
            let (a, b, c, d) = (s + i * 2, s + i * 2 + 1, s + i * 2 + 3, s + i * 2 + 2);
            if flip { m.i.extend_from_slice(&[a, c, b, a, d, c]); } else { m.i.extend_from_slice(&[a, b, c, a, c, d]); }
        }
    }
    m
}
