//! The little vector and matrix maths the renderer needs (column-major 4x4, like OpenGL).

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct V3 { pub x: f32, pub y: f32, pub z: f32 }
pub const fn v3(x: f32, y: f32, z: f32) -> V3 { V3 { x, y, z } }
impl V3 {
    pub fn add(self, o: V3) -> V3 { v3(self.x + o.x, self.y + o.y, self.z + o.z) }
    pub fn sub(self, o: V3) -> V3 { v3(self.x - o.x, self.y - o.y, self.z - o.z) }
    pub fn mul(self, k: f32) -> V3 { v3(self.x * k, self.y * k, self.z * k) }
    pub fn dot(self, o: V3) -> f32 { self.x * o.x + self.y * o.y + self.z * o.z }
    pub fn cross(self, o: V3) -> V3 { v3(self.y * o.z - self.z * o.y, self.z * o.x - self.x * o.z, self.x * o.y - self.y * o.x) }
    pub fn len(self) -> f32 { self.dot(self).sqrt() }
    pub fn norm(self) -> V3 { let l = self.len(); if l > 1e-6 { self.mul(1.0 / l) } else { self } }
    pub fn lerp(self, o: V3, k: f32) -> V3 { self.add(o.sub(self).mul(k)) }
}

#[derive(Clone, Copy, Debug)]
pub struct M4(pub [f32; 16]);

impl M4 {
    pub const IDENT: M4 = M4([1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0]);
    pub fn mul(&self, b: &M4) -> M4 {
        let (a, b) = (&self.0, &b.0);
        let mut r = [0.0; 16];
        for c in 0..4 { for rw in 0..4 {
            r[c * 4 + rw] = a[rw] * b[c * 4] + a[4 + rw] * b[c * 4 + 1] + a[8 + rw] * b[c * 4 + 2] + a[12 + rw] * b[c * 4 + 3];
        } }
        M4(r)
    }
    pub fn translate(t: V3) -> M4 { let mut m = M4::IDENT; m.0[12] = t.x; m.0[13] = t.y; m.0[14] = t.z; m }
    pub fn scale(s: V3) -> M4 { let mut m = M4::IDENT; m.0[0] = s.x; m.0[5] = s.y; m.0[10] = s.z; m }
    pub fn rot_y(a: f32) -> M4 { let (s, c) = a.sin_cos(); let mut m = M4::IDENT; m.0[0] = c; m.0[2] = -s; m.0[8] = s; m.0[10] = c; m }
    pub fn rot_x(a: f32) -> M4 { let (s, c) = a.sin_cos(); let mut m = M4::IDENT; m.0[5] = c; m.0[6] = s; m.0[9] = -s; m.0[10] = c; m }
    pub fn rot_z(a: f32) -> M4 { let (s, c) = a.sin_cos(); let mut m = M4::IDENT; m.0[0] = c; m.0[1] = s; m.0[4] = -s; m.0[5] = c; m }
    pub fn perspective(fov_y: f32, aspect: f32, near: f32, far: f32) -> M4 {
        let f = 1.0 / (fov_y / 2.0).tan();
        let mut m = M4([0.0; 16]);
        m.0[0] = f / aspect; m.0[5] = f; m.0[10] = (far + near) / (near - far); m.0[11] = -1.0; m.0[14] = 2.0 * far * near / (near - far);
        m
    }
    pub fn ortho(l: f32, r: f32, b: f32, t: f32) -> M4 {
        let mut m = M4::IDENT;
        m.0[0] = 2.0 / (r - l); m.0[5] = 2.0 / (t - b); m.0[10] = -1.0;
        m.0[12] = -(r + l) / (r - l); m.0[13] = -(t + b) / (t - b);
        m
    }
    pub fn look_at(eye: V3, at: V3, up: V3) -> M4 {
        let f = at.sub(eye).norm(); let s = f.cross(up).norm(); let u = s.cross(f);
        M4([s.x, u.x, -f.x, 0.0, s.y, u.y, -f.y, 0.0, s.z, u.z, -f.z, 0.0, -s.dot(eye), -u.dot(eye), f.dot(eye), 1.0])
    }
    pub fn apply(&self, p: V3) -> V3 {
        let m = &self.0;
        v3(m[0] * p.x + m[4] * p.y + m[8] * p.z + m[12], m[1] * p.x + m[5] * p.y + m[9] * p.z + m[13], m[2] * p.x + m[6] * p.y + m[10] * p.z + m[14])
    }
}

pub fn ease_out(t: f32) -> f32 { 1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3) }
pub fn ease_in_out(t: f32) -> f32 { let t = t.clamp(0.0, 1.0); if t < 0.5 { 4.0 * t * t * t } else { 1.0 - (-2.0 * t + 2.0).powi(3) / 2.0 } }
pub fn lerp(a: f32, b: f32, k: f32) -> f32 { a + (b - a) * k }
/// Exponential approach: how much of the remaining distance to cover this frame.
pub fn approach(dt: f32, speed: f32) -> f32 { 1.0 - (-dt * speed).exp() }
