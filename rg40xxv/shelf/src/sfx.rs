//! Little synthesised sounds, like the web shelf's: a tick when sliding, a chirp for select,
//! a low note for back, a rising jingle when a game starts. Queued to SDL's audio device.

use crate::sdl::{self, Sdl};

pub struct Sfx { dev: u32, pub on: bool }

const RATE: f32 = 44100.0;

impl Sfx {
    pub fn open(s: &Sdl) -> Sfx {
        let want = sdl::AudioSpec { freq: RATE as i32, format: 0x8120, channels: 1, silence: 0, samples: 512, padding: 0, size: 0, callback: std::ptr::null_mut(), userdata: std::ptr::null_mut() };
        let mut got = unsafe { std::mem::zeroed::<sdl::AudioSpec>() };
        let dev = unsafe { if (s.Init)(sdl::INIT_AUDIO) == 0 { (s.OpenAudioDevice)(std::ptr::null(), 0, &want, &mut got, 0) } else { 0 } };
        if dev != 0 { unsafe { (s.PauseAudioDevice)(dev, 0); } }
        Sfx { dev, on: true }
    }

    fn play(&self, s: &Sdl, notes: &[(f32, f32, f32)]) {   // (frequency, seconds, volume)
        if self.dev == 0 || !self.on { return; }
        let mut buf: Vec<f32> = Vec::new();
        for &(f, secs, vol) in notes {
            let n = (secs * RATE) as usize;
            for i in 0..n {
                let t = i as f32 / RATE;
                let env = (1.0 - i as f32 / n as f32).powf(1.5);
                let sq = if (t * f) % 1.0 < 0.5 { 1.0 } else { -1.0 };   // square wave, chip-like
                buf.push(sq * env * vol * 0.18);
            }
        }
        unsafe { (s.QueueAudio)(self.dev, buf.as_ptr() as *const _, (buf.len() * 4) as u32); }
    }
    pub fn moved(&self, s: &Sdl) { self.play(s, &[(1400.0, 0.025, 0.5)]); }
    pub fn select(&self, s: &Sdl) { self.play(s, &[(880.0, 0.05, 0.7), (1320.0, 0.07, 0.7)]); }
    pub fn back(&self, s: &Sdl) { self.play(s, &[(660.0, 0.05, 0.6), (440.0, 0.07, 0.6)]); }
    pub fn bump(&self, s: &Sdl) { self.play(s, &[(220.0, 0.06, 0.5)]); }
    pub fn launch(&self, s: &Sdl) { self.play(s, &[(523.0, 0.08, 0.7), (659.0, 0.08, 0.7), (784.0, 0.08, 0.7), (1047.0, 0.22, 0.8)]); }
    pub fn error(&self, s: &Sdl) { self.play(s, &[(300.0, 0.1, 0.6), (200.0, 0.16, 0.6)]); }
}
