//! The little floating-point and BIOS maths the cores need, written without the standard library
//! (which is what provides `sin`, `powf` and friends) so the cores also run on the ESP32-P4.

use core::f64::consts::{LN_2, PI};

/// Sine and cosine (Taylor series after reducing the angle to [-pi, pi]; error below 1e-10).
pub fn sin_cos(t: f64) -> (f64, f64) {
    let tau = 2.0 * PI;
    let mut x = t - tau * trunc(t / tau);
    if x > PI { x -= tau } else if x < -PI { x += tau }
    let (x2, mut term_s, mut term_c) = (x * x, x, 1.0);
    let (mut s, mut c) = (x, 1.0);
    for n in 1..14 {
        let k = (2 * n) as f64;
        term_s *= -x2 / (k * (k + 1.0));
        term_c *= -x2 / ((k - 1.0) * k);
        s += term_s;
        c += term_c;
    }
    (s, c)
}

/// 2^x.
pub fn exp2(x: f64) -> f64 {
    let n = floor(x);
    let f = (x - n) * LN_2;               // 2^frac = e^(frac * ln 2), frac in [0, 1)
    let (mut term, mut sum) = (1.0, 1.0);
    for k in 1..20 {
        term *= f / k as f64;
        sum += term;
    }
    let (mut scale, mut e) = (1.0, n as i32);
    while e > 0 { scale *= 2.0; e -= 1; }
    while e < 0 { scale *= 0.5; e += 1; }
    sum * scale
}

/// Round half away from zero, like `f64::round`.
pub fn round_i32(v: f64) -> i32 {
    if v >= 0.0 { (v + 0.5) as i32 } else { -((-v + 0.5) as i32) }
}

pub fn trunc(v: f64) -> f64 { v as i64 as f64 }

pub fn floor(v: f64) -> f64 {
    let t = trunc(v);
    if t > v { t - 1.0 } else { t }
}

/// The GBA BIOS ArcTan (SWI 0x09): input and output are 1.14 fixed point, angle units of 0x10000 per turn / 4.
pub fn bios_arctan(i: i32) -> i32 {
    let a = -((i * i) >> 14);
    let mut b = ((0xA9 * a) >> 14) + 0x390;
    for k in [0x91C, 0xFB6, 0x16AA, 0x2081, 0x3651, 0xA2F9] {
        b = ((b * a) >> 14) + k;
    }
    (i * b) >> 16
}

/// The GBA BIOS ArcTan2 (SWI 0x0A): angle of (x, y), 0x0000-0xFFFF for a full turn.
pub fn bios_arctan2(x: i32, y: i32) -> u32 {
    let r = if y == 0 {
        if x >= 0 { 0 } else { 0x8000 }
    } else if x == 0 {
        if y >= 0 { 0x4000 } else { 0xC000 }
    } else if y >= 0 {
        if x >= 0 && x >= y { bios_arctan((y << 14) / x) }
        else if x < 0 && -x >= y { bios_arctan((y << 14) / x) + 0x8000 }
        else { 0x4000 - bios_arctan((x << 14) / y) }
    } else if x <= 0 && -x > -y {
        bios_arctan((y << 14) / x) + 0x8000
    } else if x > 0 && x >= -y {
        bios_arctan((y << 14) / x) + 0x10000
    } else {
        0xC000 - bios_arctan((x << 14) / y)
    };
    (r as u32) & 0xFFFF
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sin_cos_matches_std() {
        for i in -2000..2000 {
            let t = i as f64 * 0.01;
            let (s, c) = sin_cos(t);
            assert!((s - t.sin()).abs() < 1e-9 && (c - t.cos()).abs() < 1e-9, "t={t}");
        }
    }

    #[test]
    fn exp2_matches_std() {
        for i in -400..2400 {
            let x = i as f64 / 100.0;
            let (a, b) = (exp2(x), 2f64.powf(x));
            assert!(((a - b) / b).abs() < 1e-12, "x={x} {a} {b}");
        }
    }

    #[test]
    fn round_matches_std() {
        for i in -5000..5000 {
            let v = i as f64 * 0.137;
            assert_eq!(round_i32(v), v.round() as i32, "v={v}");
        }
    }

    #[test]
    fn arctan2_close_to_std() {
        // The BIOS uses a polynomial, so allow a few units out of 65536.
        let mut worst = 0;
        for x in (-32768..32768).step_by(509) {
            for y in (-32768..32768).step_by(487) {
                let mut a = (y as f64).atan2(x as f64);
                if a < 0.0 { a += 2.0 * PI; }
                let want = ((a / (2.0 * PI) * 65536.0) as i64) & 0xFFFF;
                let got = bios_arctan2(x, y) as i64;
                let d = (got - want).rem_euclid(65536).min((want - got).rem_euclid(65536));
                worst = worst.max(d);
            }
        }
        assert!(worst <= 8, "worst difference {worst}");
    }
}
