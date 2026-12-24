//! The S-DSP: eight voices of BRR-compressed samples with Gaussian interpolation, ADSR or GAIN
//! envelopes stepped by the chip's rate counter, pitch modulation, noise, the echo buffer in the
//! sound RAM with its 8-tap FIR filter and feedback, and the main and echo volumes, at 32 kHz.
//! The tables are the chip's (checked against the public Genesis-era documentation of the part).


/// Gaussian interpolation kernel, 512 entries.
static GAUSS: [i16; 512] = [
    0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,1,1,1,1,1,1,1,1,1,1,1,2,2,2,2,2,2,2,3,3,3,3,3,4,4,4,4,4,5,5,5,5,6,6,6,6,7,7,7,8,8,8,9,9,9,10,10,10,11,11,11,12,12,13,13,14,14,15
    ,15,15,16,16,17,17,18,19,19,20,20,21,21,22,23,23,24,24,25,26,27,27,28,29,29,30,31,32,32,33,34,35,36,36,37,38,39,40,41,42,43,44,45,46,47,48,49,50,51,52,53,54,55,
    56,58,59,60,61,62,64,65,66,67,69,70,71,73,74,76,77,78,80,81,83,84,86,87,89,90,92,94,95,97,99,100,102,104,106,107,109,111,113,115,117,118,120,122,124,126,128,130
    ,132,134,137,139,141,143,145,147,150,152,154,156,159,161,163,166,168,171,173,175,178,180,183,186,188,191,193,196,199,201,204,207,210,212,215,218,221,224,227,230
    ,233,236,239,242,245,248,251,254,257,260,263,267,270,273,276,280,283,286,290,293,297,300,304,307,311,314,318,321,325,328,332,336,339,343,347,351,354,358,362,366
    ,370,374,378,381,385,389,393,397,401,405,410,414,418,422,426,430,434,439,443,447,451,456,460,464,469,473,477,482,486,491,495,499,504,508,513,517,522,527,531,536
    ,540,545,550,554,559,563,568,573,577,582,587,592,596,601,606,611,615,620,625,630,635,640,644,649,654,659,664,669,674,678,683,688,693,698,703,708,713,718,723,728
    ,732,737,742,747,752,757,762,767,772,777,782,787,792,797,802,806,811,816,821,826,831,836,841,846,851,855,860,865,870,875,880,884,889,894,899,904,908,913,918,923
    ,927,932,937,941,946,951,955,960,965,969,974,978,983,988,992,997,1001,1005,1010,1014,1019,1023,1027,1032,1036,1040,1045,1049,1053,1057,1061,1066,1070,1074,1078,
    1082,1086,1090,1094,1098,1102,1106,1109,1113,1117,1121,1125,1128,1132,1136,1139,1143,1146,1150,1153,1157,1160,1164,1167,1170,1174,1177,1180,1183,1186,1190,1193,
    1196,1199,1202,1205,1207,1210,1213,1216,1219,1221,1224,1227,1229,1232,1234,1237,1239,1241,1244,1246,1248,1251,1253,1255,1257,1259,1261,1263,1265,1267,1269,1270,
    1272,1274,1275,1277,1279,1280,1282,1283,1284,1286,1287,1288,1290,1291,1292,1293,1294,1295,1296,1297,1297,1298,1299,1300,1300,1301,1302,1302,1303,1303,1303,1304,
    1304,1304,1304,1304,1305,1305,
];
static RATES: [u16; 32] = [0, 2048, 1536, 1280, 1024, 768, 640, 512, 384, 320, 256, 192, 160, 128, 96, 80, 64, 48, 40, 32, 24, 20, 16, 12, 10, 8, 6, 5, 4, 3, 2, 1];
static OFFSETS: [u16; 32] = [1, 0, 1040, 536, 0, 1040, 536, 0, 1040, 536, 0, 1040, 536, 0, 1040, 536, 0, 1040, 536, 0, 1040, 536, 0, 1040, 536, 0, 1040, 536, 0, 1040, 0, 0];
const COUNTER_RANGE: i32 = 2048 * 5 * 3;

#[derive(Clone, Copy, PartialEq, Default)]
enum Env { #[default] Release, Attack, Decay, Sustain }
crate::snap_enum!(Env { Release, Attack, Decay, Sustain });

crate::snap_struct!(Voice { buf, buf_pos, brr_addr, brr_offset, header, interp_pos, env, hidden_env, mode, kon_delay, out });
#[derive(Clone, Copy, Default)]
struct Voice {
    buf: [i32; 12],
    buf_pos: u8,
    brr_addr: u16,
    brr_offset: u8,
    header: u8,
    interp_pos: i32,
    env: i32,
    hidden_env: i32,
    mode: Env,
    kon_delay: u8,
    out: i32,
}

crate::snap_struct!(Dsp { regs, voices, counter, every_other, new_kon, kon, koff, noise, echo_hist, echo_pos, echo_offset, echo_length });
#[derive(Clone)]
pub struct Dsp {
    pub regs: [u8; 128],
    voices: [Voice; 8],
    counter: i32,
    every_other: bool,
    new_kon: u8, kon: u8, koff: u8,
    noise: i32,
    echo_hist: [[i32; 8]; 2],
    echo_pos: u8,
    echo_offset: u32, echo_length: u32,
}

#[inline] fn clamp16(v: i32) -> i32 { v.clamp(-32768, 32767) }

impl Dsp {
    pub fn new() -> Dsp {
        let mut d = Dsp { regs: [0; 128], voices: [Voice::default(); 8], counter: 0, every_other: false, new_kon: 0, kon: 0, koff: 0, noise: 0x4000, echo_hist: [[0; 8]; 2], echo_pos: 0, echo_offset: 0, echo_length: 0 };
        d.regs[0x6C] = 0xE0;
        d
    }
    pub fn read(&self, a: u8) -> u8 { self.regs[(a & 0x7F) as usize] }
    pub fn write(&mut self, a: u8, v: u8) {
        if a >= 0x80 { return; }
        self.regs[a as usize] = v;
        match a {
            0x4C => self.new_kon = v,
            0x7C => self.regs[0x7C] = 0,   // any write clears ENDX
            _ => {}
        }
    }
}
#[inline] fn fires(counter: i32, rate: usize) -> bool { rate != 0 && (counter + OFFSETS[rate] as i32) % RATES[rate] as i32 == 0 }
impl Dsp {

    fn decode_brr(&mut self, v: usize, ram: &[u8]) {
        let vo = &mut self.voices[v];
        let a = vo.brr_addr.wrapping_add(vo.brr_offset as u16) as usize;
        let mut nybbles = (ram[a] as u32) << 8 | ram[(a + 1) & 0xFFFF] as u32;
        let header = vo.header;
        let shift = header >> 4; let filter = header & 0x0C;
        let base = vo.buf_pos as usize;
        for i in 0..4 {
            let mut s = ((nybbles as i16) >> 12) as i32;
            nybbles <<= 4;
            if shift <= 12 { s = (s << shift) >> 1; } else { s &= !0x7FF; }
            let p1 = vo.buf[(base + i + 11) % 12] >> 1;
            let p2 = vo.buf[(base + i + 10) % 12] >> 1;
            match filter {
                0x04 => { s += p1 >> 1; s += (-p1) >> 5; }
                0x08 => { s += p1 - p2; s += p2 >> 4; s += (p1 * -3) >> 6; }
                0x0C => { s += p1 - p2; s += (p1 * -13) >> 7; s += (p2 * 3) >> 4; }
                _ => {}
            }
            vo.buf[(base + i) % 12] = ((clamp16(s) * 2) as i16) as i32;
        }
        vo.buf_pos = ((base + 4) % 12) as u8;
    }

    /// One 32 kHz stereo sample; `ram` is the 64 KB sound RAM (the echo buffer lives in it).
    pub fn sample(&mut self, ram: &mut [u8]) -> (i16, i16) {
        let flg = self.regs[0x6C];
        // key on / off are latched every other sample
        self.every_other = !self.every_other;
        if self.every_other {
            self.new_kon &= !self.kon;
            self.kon = self.new_kon;
            self.koff = self.regs[0x5C];
        }
        // rate counter
        self.counter -= 1;
        if self.counter < 0 { self.counter = COUNTER_RANGE - 1; }
        // noise
        let counter = self.counter;
        if fires(counter, (flg & 0x1F) as usize) {
            let feedback = (self.noise << 13) ^ (self.noise << 14);
            self.noise = (feedback & 0x4000) ^ (self.noise >> 1);
        }
        let dir = self.regs[0x5D] as usize;
        let (pmon, non, eon) = (self.regs[0x2D], self.regs[0x3D], self.regs[0x4D]);
        let (mut main_l, mut main_r, mut echo_l, mut echo_r) = (0i32, 0i32, 0i32, 0i32);
        let mut prev_out = 0i32;
        for v in 0..8 {
            let vbit = 1u8 << v;
            let r = v * 0x10;
            let entry = (dir * 0x100 + self.regs[r + 4] as usize * 4) & 0xFFFF;
            let start = ram[entry] as u16 | (ram[(entry + 1) & 0xFFFF] as u16) << 8;
            let looped = ram[(entry + 2) & 0xFFFF] as u16 | (ram[(entry + 3) & 0xFFFF] as u16) << 8;
            if flg & 0x80 != 0 { let vo = &mut self.voices[v]; vo.mode = Env::Release; vo.env = 0; }
            if self.every_other {
                if self.kon & vbit != 0 { let vo = &mut self.voices[v]; vo.kon_delay = 5; vo.mode = Env::Attack; self.regs[0x7C] &= !vbit; }
                if self.koff & vbit != 0 { self.voices[v].mode = Env::Release; }
            }
            // pitch
            let mut pitch = (self.regs[r + 2] as i32 | ((self.regs[r + 3] & 0x3F) as i32) << 8) & 0x3FFF;
            if v > 0 && pmon & vbit != 0 { pitch += ((prev_out >> 5) * pitch) >> 10; }
            let vo = &mut self.voices[v];
            if vo.kon_delay > 0 {
                if vo.kon_delay == 5 { vo.brr_addr = start; vo.brr_offset = 1; vo.buf_pos = 0; vo.header = 0; }
                vo.env = 0; vo.hidden_env = 0;
                vo.kon_delay -= 1;
                vo.interp_pos = if vo.kon_delay & 3 != 0 { 0x4000 } else { 0 };
                pitch = 0;
            }
            // the interpolated sample
            let off = ((vo.interp_pos >> 4) & 0xFF) as usize;
            let base = vo.buf_pos as usize + (vo.interp_pos >> 12) as usize;
            let inp = |k: usize| vo.buf[(base + k) % 12];
            let mut out = (GAUSS[255 - off] as i32 * inp(0)) >> 11;
            out += (GAUSS[511 - off] as i32 * inp(1)) >> 11;
            out += (GAUSS[256 + off] as i32 * inp(2)) >> 11;
            out = out as i16 as i32;
            out += (GAUSS[off] as i32 * inp(3)) >> 11;
            let mut sample = clamp16(out) & !1;
            if non & vbit != 0 { sample = ((self.noise * 2) as i16) as i32; }
            let output = ((sample * vo.env) >> 11) & !1;
            vo.out = output;
            prev_out = output;
            // the envelope
            if vo.kon_delay == 0 {
                let adsr0 = self.regs[r + 5];
                let mut env = vo.env;
                if vo.mode == Env::Release {
                    env -= 8; if env < 0 { env = 0; }
                    vo.env = env;
                } else {
                    let rate: usize; let mut env_data = self.regs[r + 6];
                    if adsr0 & 0x80 != 0 {
                        if vo.mode != Env::Attack {
                            env -= 1; env -= env >> 8;
                            rate = if vo.mode == Env::Decay { ((adsr0 >> 3) & 0x0E) as usize + 0x10 } else { (env_data & 0x1F) as usize };
                        } else {
                            rate = (adsr0 & 0x0F) as usize * 2 + 1;
                            env += if rate < 31 { 0x20 } else { 0x400 };
                        }
                    } else {
                        env_data = self.regs[r + 7];
                        let mode = env_data >> 5;
                        if mode < 4 { env = env_data as i32 * 0x10; rate = 31; }
                        else {
                            rate = (env_data & 0x1F) as usize;
                            match mode { 4 => env -= 0x20, 5 => { env -= 1; env -= env >> 8; } _ => { env += 0x20; if mode == 7 && vo.hidden_env >= 0x600 { env += 0x8 - 0x20; } } }
                        }
                    }
                    if (env >> 8) == (env_data >> 5) as i32 && vo.mode == Env::Decay { vo.mode = Env::Sustain; }
                    vo.hidden_env = env;
                    if env as u32 > 0x7FF { env = if env < 0 { 0 } else { 0x7FF }; if vo.mode == Env::Attack { vo.mode = Env::Decay; } }
                    if fires(counter, rate) { vo.env = env; }
                }
            }
            self.regs[r + 8] = (vo.env >> 4) as u8;
            self.regs[r + 9] = (output >> 8) as u8;
            // mix
            let (vl, vr) = (self.regs[r] as i8 as i32, self.regs[r + 1] as i8 as i32);
            main_l = clamp16(main_l + ((output * vl) >> 7));
            main_r = clamp16(main_r + ((output * vr) >> 7));
            if eon & vbit != 0 { echo_l = clamp16(echo_l + ((output * vl) >> 7)); echo_r = clamp16(echo_r + ((output * vr) >> 7)); }
            // advance the sample position, decoding the next BRR chunk when needed
            if vo.interp_pos >= 0x4000 {
                if vo.brr_offset == 1 && vo.kon_delay == 0 { vo.header = ram[vo.brr_addr as usize]; }
                self.decode_brr(v, ram);
                let vo = &mut self.voices[v];
                vo.brr_offset += 2;
                if vo.brr_offset >= 9 {
                    vo.brr_addr = vo.brr_addr.wrapping_add(9);
                    if vo.header & 1 != 0 {
                        vo.brr_addr = looped;
                        self.regs[0x7C] |= vbit;
                        if vo.header & 2 == 0 { vo.mode = Env::Release; vo.env = 0; }
                    }
                    vo.brr_offset = 1;
                    vo.header = ram[vo.brr_addr as usize];
                }
            }
            let vo = &mut self.voices[v];
            vo.interp_pos = (vo.interp_pos & 0x3FFF) + pitch;
            if vo.interp_pos > 0x7FFF { vo.interp_pos = 0x7FFF; }
        }
        // echo
        let esa = self.regs[0x6D] as u32;
        let ptr = ((esa << 8) + self.echo_offset) as usize & 0xFFFF;
        let mut echo_in = [0i32; 2];
        for ch in 0..2 {
            let a = (ptr + ch * 2) & 0xFFFF;
            let s = (ram[a] as u16 | (ram[(a + 1) & 0xFFFF] as u16) << 8) as i16 as i32;
            let pos = self.echo_pos as usize;
            self.echo_hist[ch][pos] = s >> 1;
            let mut acc = 0i32;
            for i in 0..7 { acc += (self.echo_hist[ch][(pos + i + 1) % 8] * self.regs[i * 0x10 + 0x0F] as i8 as i32) >> 6; }
            acc = acc as i16 as i32;
            acc += (self.echo_hist[ch][pos] * self.regs[0x7F] as i8 as i32) >> 6;
            echo_in[ch] = clamp16(acc) & !1;
        }
        self.echo_pos = ((self.echo_pos as usize + 1) % 8) as u8;
        let (mvl, mvr, evl, evr, efb) = (self.regs[0x0C] as i8 as i32, self.regs[0x1C] as i8 as i32, self.regs[0x2C] as i8 as i32, self.regs[0x3C] as i8 as i32, self.regs[0x0D] as i8 as i32);
        let out_l = clamp16(((main_l * mvl) >> 7) + ((echo_in[0] * evl) >> 7));
        let out_r = clamp16(((main_r * mvr) >> 7) + ((echo_in[1] * evr) >> 7));
        if flg & 0x20 == 0 {
            let wl = clamp16(echo_l + ((echo_in[0] * efb) >> 7)) & !1;
            let wr = clamp16(echo_r + ((echo_in[1] * efb) >> 7)) & !1;
            ram[ptr] = wl as u8; ram[(ptr + 1) & 0xFFFF] = (wl >> 8) as u8;
            ram[(ptr + 2) & 0xFFFF] = wr as u8; ram[(ptr + 3) & 0xFFFF] = (wr >> 8) as u8;
        }
        self.echo_offset += 4;
        if self.echo_offset >= self.echo_length { self.echo_offset = 0; self.echo_length = (self.regs[0x7D] as u32 & 0x0F) * 0x800; }
        if flg & 0x40 != 0 { (0, 0) } else { (out_l as i16, out_r as i16) }
    }
}
