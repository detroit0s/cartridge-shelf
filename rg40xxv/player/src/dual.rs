//! Two Game Boys joined by a link cable, both running here: the cable is emulated between them,
//! a scanline at a time, so trades and two-player games behave like on real hardware. Over the
//! network, both consoles run this same pair in lockstep (the usual online play), each pressing the
//! buttons of its own Game Boy and seeing its own screen. Buttons: bits 0-15 for console A (the
//! host's), 16-31 for console B (the guest's).

use retro_cores::Core;

pub struct Dual { a: Box<dyn Core>, b: Box<dyn Core>, mine: usize, audio_other: Vec<f32> }

impl Dual {
    pub fn new(a: Box<dyn Core>, b: Box<dyn Core>, mine: usize) -> Dual { Dual { a, b, mine, audio_other: Vec::new() } }
    fn me(&self) -> &dyn Core { if self.mine == 0 { self.a.as_ref() } else { self.b.as_ref() } }
    fn me_mut(&mut self) -> &mut dyn Core { if self.mine == 0 { self.a.as_mut() } else { self.b.as_mut() } }
    fn other_mut(&mut self) -> &mut dyn Core { if self.mine == 0 { self.b.as_mut() } else { self.a.as_mut() } }
    /// The cable: a transfer one side clocks completes as soon as the other side holds a byte ready.
    fn cable(&mut self) {
        if let (Some(x), Some(y)) = (self.a.link_master(), self.b.link_slave()) { self.a.link_complete(y); self.b.link_complete(x); }
        else if let (Some(x), Some(y)) = (self.b.link_master(), self.a.link_slave()) { self.b.link_complete(y); self.a.link_complete(x); }
    }
}

impl Core for Dual {
    fn run_frame(&mut self) {
        let (mut da, mut db) = (false, false);
        for _ in 0..400 {
            if !da { da = self.a.run_slice(); }
            if !db { db = self.b.run_slice(); }
            self.cable();
            if da && db { break; }
        }
        self.audio_other.clear();
        self.other_mut().take_audio(&mut Vec::new());
    }
    fn framebuffer(&self) -> &[u8] { self.me().framebuffer() }
    fn width(&self) -> usize { self.me().width() }
    fn height(&self) -> usize { self.me().height() }
    fn set_buttons(&mut self, b: u32) { self.a.set_buttons(b & 0xFFFF); self.b.set_buttons(b >> 16); }
    fn take_audio(&mut self, out: &mut Vec<f32>) { self.me_mut().take_audio(out); }
    fn save_ram(&self) -> &[u8] { self.me().save_ram() }
    fn load_save_ram(&mut self, data: &[u8]) { self.me_mut().load_save_ram(data); }
    fn fps(&self) -> f64 { self.a.fps() }
    fn set_render(&mut self, on: bool) { self.me_mut().set_render(on); self.other_mut().set_render(false); }
    fn set_time(&mut self, secs: f64) { self.a.set_time(secs); self.b.set_time(secs); }
    fn save_state(&self) -> Vec<u8> {
        let (sa, sb) = (self.a.save_state(), self.b.save_state());
        let mut v = Vec::with_capacity(8 + sa.len() + sb.len());
        v.extend_from_slice(b"DUAL"); v.extend_from_slice(&(sa.len() as u32).to_le_bytes()); v.extend_from_slice(&sa); v.extend_from_slice(&sb);
        v
    }
    fn load_state(&mut self, data: &[u8]) -> bool {
        if data.len() < 8 || &data[..4] != b"DUAL" { return false; }
        let n = u32::from_le_bytes(data[4..8].try_into().unwrap()) as usize;
        if data.len() < 8 + n { return false; }
        self.a.load_state(&data[8..8 + n]) && self.b.load_state(&data[8 + n..])
    }
    fn peek(&self, addr: u32) -> Option<u8> { self.me().peek(addr) }
    fn ra_console(&self) -> u32 { 0 }
}
