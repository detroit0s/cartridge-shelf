//! Development-only sampling profiler: the emulator records which stage it is in, a background
//! thread counts samples. Compiled in only with `--features prof`; otherwise everything here is
//! a no-op.

pub const NAMES: [&str; 16] = [
    "other", "cpu", "rsp scalar", "rsp vector", "rsp load/store", "rdp triangle loop", "rdp sample",
    "rdp combine", "rdp blend/z/write", "rdp fill", "rdp texrect", "rdp loads", "vi output", "ai/tick", "rdp setup", "rsp dma",
];

#[cfg(feature = "prof")]
mod imp {
    use std::sync::atomic::{AtomicU64, AtomicU8, Ordering::Relaxed};
    pub static PHASE: AtomicU8 = AtomicU8::new(0);
    pub static COUNTS: [AtomicU64; 16] = [const { AtomicU64::new(0) }; 16];
    pub fn start() {
        std::thread::spawn(|| loop {
            std::thread::sleep(std::time::Duration::from_micros(50));
            COUNTS[PHASE.load(Relaxed) as usize & 15].fetch_add(1, Relaxed);
        });
    }
}

#[inline(always)]
pub fn set(_p: u8) {
    #[cfg(feature = "prof")]
    imp::PHASE.store(_p, std::sync::atomic::Ordering::Relaxed);
}
#[inline(always)]
pub fn get() -> u8 {
    #[cfg(feature = "prof")]
    return imp::PHASE.load(std::sync::atomic::Ordering::Relaxed);
    #[cfg(not(feature = "prof"))]
    0
}
pub fn start() {
    #[cfg(feature = "prof")]
    imp::start();
}
pub fn report() -> String {
    #[cfg(feature = "prof")]
    {
        let c: Vec<u64> = imp::COUNTS.iter().map(|a| a.load(std::sync::atomic::Ordering::Relaxed)).collect();
        let total: u64 = c.iter().sum::<u64>().max(1);
        let mut v: Vec<(usize, u64)> = c.iter().copied().enumerate().filter(|x| x.1 > 0).collect();
        v.sort_by(|a, b| b.1.cmp(&a.1));
        return v.iter().map(|(i, n)| format!("{}: {:.1}%", NAMES[*i], *n as f64 * 100.0 / total as f64)).collect::<Vec<_>>().join(", ");
    }
    #[cfg(not(feature = "prof"))]
    String::new()
}
