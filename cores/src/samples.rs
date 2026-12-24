//! Tiny made-up programs for each of our systems: enough to boot the core and keep it busy
//! (a counter, a scrolling background). The state tests and `emu-bench` use them; they are not
//! games, so the speeds they give are worst cases: every CPU runs flat out, nothing waits for
//! vblank the way real games do.

pub fn gb() -> Vec<u8> {
    let mut rom = vec![0u8; 0x8000];
    rom[0x100..0x104].copy_from_slice(&[0x00, 0xC3, 0x50, 0x01]);
    rom[0x134..0x13B].copy_from_slice(b"STATEST");
    rom[0x147] = 0x03; rom[0x149] = 0x02;                       // MBC1 + battery RAM
    // enable RAM, then loop: count in C000, copy to A000, toggle the LCD now and then
    rom[0x150..0x16B].copy_from_slice(&[
        0x3E, 0x0A, 0xEA, 0x00, 0x00,       // ld a,0x0A ; ld (0000),a
        0xFA, 0x00, 0xC0, 0x3C, 0xEA, 0x00, 0xC0,   // loop: ld a,(C000) ; inc a ; ld (C000),a
        0xEA, 0x00, 0xA0,                   // ld (A000),a
        0xE0, 0x47,                         // ldh (47),a  (palette scrolls through values)
        0xE0, 0x42,                         // ldh (42),a  (scroll Y)
        0xC3, 0x55, 0x01,                   // jp loop
        0, 0, 0, 0, 0]);
    rom[0x14D] = (0u8).wrapping_sub(rom[0x134..0x14D].iter().fold(0u8, |a, &b| a.wrapping_add(b))).wrapping_sub(25);
    rom
}

pub fn nes() -> Vec<u8> {
    let mut rom = vec![0u8; 16 + 0x4000 + 0x2000];
    rom[0..4].copy_from_slice(b"NES\x1A"); rom[4] = 1; rom[5] = 1;
    let prg = 16;
    // reset: lda #$80 ; sta $2000 (NMI on) ; lda #$1E ; sta $2001 ; loop: inc $00 ; lda $00 ; sta $2005 ; jmp loop
    rom[prg..prg + 18].copy_from_slice(&[0xA9, 0x80, 0x8D, 0x00, 0x20, 0xA9, 0x1E, 0x8D, 0x01, 0x20,
        0xE6, 0x00, 0xA5, 0x00, 0x8D, 0x05, 0x20, 0x4C]);
    rom[prg + 18] = 0x0A; rom[prg + 19] = 0x80;                // jmp $800A
    // nmi: inc $01 ; rti
    rom[prg + 0x40..prg + 0x43].copy_from_slice(&[0xE6, 0x01, 0x40]);
    rom[prg + 0x3FFA] = 0x40; rom[prg + 0x3FFB] = 0x80;         // NMI  -> $8040
    rom[prg + 0x3FFC] = 0x00; rom[prg + 0x3FFD] = 0x80;         // RESET -> $8000
    for i in 0..0x2000 { rom[16 + 0x4000 + i] = (i * 7) as u8; }   // some tiles
    rom
}

pub fn gba() -> Vec<u8> {
    let mut rom = vec![0u8; 0x1000];
    // mov r0,#0x04000000 ; mov r1,#0x403 ; strh r1,[r0] ; (mode 3, bg2 on)
    // loop: ldr r2,[r0,#6] (vcount) ; add r2,r2,r2 ; str r2,[r0,#0x28] (bg2x) ; b loop
    let code: [u32; 7] = [0xE3A00301, 0xE3A01F01, 0xE3811003, 0xE1C010B0, 0xE1D020B6, 0xE5802028, 0xEAFFFFFC];
    for (i, w) in code.iter().enumerate() { rom[i * 4..i * 4 + 4].copy_from_slice(&w.to_le_bytes()); }
    rom
}

pub fn nds() -> Vec<u8> {
    let mut rom = vec![0u8; 0x1000];
    rom[0..8].copy_from_slice(b"STATEST\0");
    let put32 = |rom: &mut Vec<u8>, at: usize, v: u32| rom[at..at + 4].copy_from_slice(&v.to_le_bytes());
    put32(&mut rom, 0x20, 0x200); put32(&mut rom, 0x24, 0x0200_0000); put32(&mut rom, 0x28, 0x0200_0000); put32(&mut rom, 0x2C, 0x40);
    put32(&mut rom, 0x30, 0x400); put32(&mut rom, 0x34, 0x0380_0000); put32(&mut rom, 0x38, 0x0380_0000); put32(&mut rom, 0x3C, 0x40);
    put32(&mut rom, 0x80, 0x1000);
    // ARM9: mov r0,#0x04000000 ; mov r1,#0x10000 ; orr r1,r1,#3 ; str r1,[r0] (display on, mode 0)
    // loop: ldr r2,[r0,#4] ; add r2,r2,#1 ; str r2,[r0,#0x10] (bg0 scroll) ; b loop
    let a9: [u32; 8] = [0xE3A00301, 0xE3A01801, 0xE3811003, 0xE5801000, 0xE5902004, 0xE2822001, 0xE5802010, 0xEAFFFFFB];
    for (i, w) in a9.iter().enumerate() { put32(&mut rom, 0x200 + i * 4, *w); }
    // ARM7: loop: b .
    put32(&mut rom, 0x400, 0xEAFFFFFE);
    rom
}

/// DS with its 3D engine: every frame a green triangle is drawn on a blue clear colour and the
/// buffers are swapped, so the rasteriser works each frame (the sample above never touches it).
pub fn nds_3d() -> Vec<u8> {
    let mut rom = nds();
    // a few ARM instructions, assembled here; `ldr` takes the literal's index, patched at the end
    struct Asm { code: Vec<u32>, fix: Vec<(usize, usize)> }
    impl Asm {
        fn at(&self) -> usize { self.code.len() }
        fn mov(&mut self, rd: u32, imm: u32, rot: u32) { self.code.push(0xE3A0_0000 | rd << 12 | rot << 8 | imm); }
        fn ldr(&mut self, rd: u32, lit: usize) { self.fix.push((self.code.len(), lit)); self.code.push(0xE59F_0000 | rd << 12); }
        fn str(&mut self, rs: u32, off: u32) { self.code.push(0xE580_0000 | rs << 12 | off); }            // str rs, [r0, #off]
        fn ldrh(&mut self, rd: u32, off: u32) { self.code.push(0xE1D0_00B0 | rd << 12 | ((off >> 4) & 0xF) << 8 | (off & 0xF)); }   // offsets up to 255
        fn cmp(&mut self, rn: u32, imm: u32) { self.code.push(0xE350_0000 | rn << 16 | imm); }
        fn b(&mut self, cond: u32, to: usize) { let from = self.code.len(); self.code.push(cond << 28 | 0x0A00_0000 | ((to as i32 - from as i32 - 2) as u32 & 0xFF_FFFF)); }
        fn finish(mut self, lits: &[u32]) -> Vec<u32> {
            let n = self.code.len();
            for (i, lit) in self.fix { self.code[i] |= ((n + lit - i - 2) * 4) as u32; }
            self.code.extend_from_slice(lits);
            self.code
        }
    }
    let lits: [u32; 10] = [0x0001_0108, 0x800F, 0x001F_7C00, 0xBFFF_0000, 0x001F_00C0, 0x03E0, 0xF800_F800, 0xF800_0800, 0x0800_0000, 0x7FFF];
    let mut a = Asm { code: vec![], fix: vec![] };
    a.mov(0, 1, 3);                                        // r0 = 0x04000000
    a.ldr(1, 0); a.str(1, 0x000);                          // DISPCNT: mode 0, BG0 = 3D, BG0 on, display on
    a.ldr(1, 1); a.str(1, 0x304);                          // POWCNT1: LCDs, 2D engine A, 3D rendering and geometry
    a.ldr(1, 2); a.str(1, 0x350);                          // CLEAR_COLOR: blue, opaque
    a.ldr(1, 9); a.str(1, 0x354);                          // CLEAR_DEPTH: 0x7FFF, the far plane (and no clear-image offset)
    a.ldr(1, 3); a.str(1, 0x580);                          // VIEWPORT: the whole screen
    a.mov(1, 0, 0); a.str(1, 0x440); a.str(1, 0x454);      // projection = identity
    a.mov(1, 2, 0); a.str(1, 0x440); a.str(1, 0x454);      // position + vector = identity
    a.mov(1, 1, 0); a.str(1, 0x440); a.str(1, 0x454);      // position = identity
    let frame = a.at();
    a.ldrh(2, 6); a.cmp(2, 0); a.b(1, frame);              // wait for line 0
    a.ldr(1, 4); a.str(1, 0x4A4);                          // POLYGON_ATTR: opaque, both faces
    a.ldr(1, 5); a.str(1, 0x480);                          // COLOR: green
    a.mov(1, 0, 0); a.str(1, 0x500);                       // BEGIN_VTXS: triangles
    for lit in [6, 7, 8] { a.ldr(1, lit); a.str(1, 0x48C); a.mov(1, 0, 0); a.str(1, 0x48C); }   // (-0.5,-0.5) (0.5,-0.5) (0,0.5), z = 0
    a.str(1, 0x504); a.str(1, 0x540);                      // END_VTXS, SWAP_BUFFERS
    let over = a.at();
    a.ldrh(2, 6); a.cmp(2, 0); a.b(0, over);               // wait until line 0 is over
    a.b(0xE, frame);                                       // again
    let code = a.finish(&lits);
    for (i, w) in code.iter().enumerate() { rom[0x200 + i * 4..0x200 + i * 4 + 4].copy_from_slice(&w.to_le_bytes()); }
    rom[0x2C..0x30].copy_from_slice(&0x100u32.to_le_bytes());   // ARM9 size: code and literals
    rom
}

/// Master System: every colour of the palette set to red, the display on, then a loop that scrolls
/// the (empty) background and reads the V counter, as the CI test for the player does.
pub fn sms() -> Vec<u8> {
    let mut rom = vec![0u8; 0x8000];
    let mut code: Vec<u8> = vec![
        0xF3, 0xED, 0x56, 0x31, 0xF0, 0xDF,                  // di ; im 1 ; ld sp,0xDFF0
        0x3E, 0x00, 0xD3, 0xBF, 0x3E, 0xC0, 0xD3, 0xBF,      // CRAM address 0
        0x06, 0x20, 0x3E, 0x03, 0xD3, 0xBE, 0x10, 0xFC,      // all 32 colours = 3 (full red)
        0x3E, 0x00, 0xD3, 0xBF, 0x3E, 0x87, 0xD3, 0xBF,      // register 7 = 0: backdrop = sprite palette entry 0
        0x3E, 0x40, 0xD3, 0xBF, 0x3E, 0x81, 0xD3, 0xBF,      // register 1 = 0x40: display on
    ];
    let lp = code.len();
    code.extend_from_slice(&[0xDB, 0x7E, 0x3C, 0xD3, 0xBF, 0x3E, 0x88, 0xD3, 0xBF]);   // loop: in a,(0x7E) ; inc a ; out (0xBF),a ; ld a,0x88 ; out (0xBF),a  (scroll x = vcount + 1)
    code.push(0x18); code.push((lp as i32 - (code.len() as i32 + 2)) as u8);           // jr loop
    rom[..code.len()].copy_from_slice(&code);
    rom[0x7FF0..0x7FF8].copy_from_slice(b"TMR SEGA");
    rom[0x7FFF] = 0x4C;
    rom
}

/// (label, system, sample) for every core.
pub fn all() -> Vec<(&'static str, &'static str, Vec<u8>)> {
    vec![("gb", "gb", gb()), ("nes", "nes", nes()), ("gba", "gba", gba()), ("nds", "nds", nds()), ("nds3d", "nds", nds_3d()), ("sms", "sms", sms()), ("pce", "pce", pce()), ("ngp", "ngp", ngp()), ("ws", "ws", ws()), ("vb", "vb", vb()), ("a26", "a26", a26()), ("a78", "a78", a78()), ("lynx", "lynx", lynx()), ("md", "md", md()), ("snes", "snes", snes()), ("psx", "psx", psx())]
}

/// PC Engine: colour 0 of the palette set to red, the background on, then a loop that scrolls
/// the (empty) background; the whole display must come out red.
pub fn pce() -> Vec<u8> {
    let mut rom = vec![0u8; 0x2000];
    let mut code: Vec<u8> = vec![
        0xD4,                                               // CSH
        0xA9, 0x00, 0x8D, 0x02, 0x04, 0x8D, 0x03, 0x04,     // LDA #0 ; STA $0402 ; STA $0403 (colour address 0)
        0xA9, 0x38, 0x8D, 0x04, 0x04,                       // LDA #$38 ; STA $0404 (red = 7)
        0xA9, 0x00, 0x8D, 0x05, 0x04,                       // LDA #0 ; STA $0405
        0x03, 0x05, 0x13, 0x80, 0x23, 0x00,                 // ST0 #5 ; ST1 #$80 ; ST2 #0 (background on)
    ];
    let lp = code.len();
    code.extend_from_slice(&[0xE6, 0x00, 0xA5, 0x00, 0x03, 0x07, 0x8D, 0x02, 0x00, 0x9C, 0x03, 0x00]);   // loop: INC $00 ; LDA $00 ; ST0 #7 ; STA $0002 ; STZ $0003 (scroll x)
    code.push(0x80); code.push((lp as i32 - (code.len() as i32 + 2)) as u8);                               // BRA loop
    rom[..code.len()].copy_from_slice(&code);
    rom[0x1FFE] = 0x00; rom[0x1FFF] = 0xE0;                 // reset vector: $E000 (bank 0 under MPR7 = 0)
    rom
}

/// Neo Geo Pocket Color: a cartridge whose program paints the background colour red and then
/// copies the raster line into a scroll register for ever.
pub fn ngp() -> Vec<u8> {
    let mut rom = vec![0u8; 0x8000];
    rom[..28].copy_from_slice(b"COPYRIGHT BY SNK CORPORATION");
    rom[0x1C..0x20].copy_from_slice(&0x200040u32.to_le_bytes());   // start
    rom[0x23] = 0x10;                                               // colour
    rom[0x24..0x30].copy_from_slice(b"RED SCREEN  ");
    let code: [u8; 18] = [
        0xF1, 0xE0, 0x83, 0x00, 0x0F,       // LD ($83E0),#$0F   background colour 0 = red
        0xF1, 0xE1, 0x83, 0x00, 0x00,       // LD ($83E1),#$00
        0xC1, 0x09, 0x80, 0x21,             // loop: LD A,($8009)   the raster line
        0xF1, 0x32, 0x80, 0x41,             // LD ($8032),A         scroll plane 1
    ];
    rom[0x40..0x40 + code.len()].copy_from_slice(&code);
    rom[0x52] = 0x68; rom[0x53] = 0xF6;                             // JR loop
    rom
}

/// WonderSwan Color: a cartridge whose program sets the background colour to red (both layers
/// off) and then copies the line counter into a scroll register for ever.
pub fn ws() -> Vec<u8> {
    let mut rom = vec![0xFFu8; 0x10000];
    let code: [u8; 24] = [
        0xB0, 0xE0, 0xE6, 0x60,             // MOV AL,0E0h ; OUT 60h,AL     colour mode (4bpp packed)
        0xB0, 0x00, 0xE6, 0x00,             // MOV AL,0 ; OUT 0,AL          both layers and sprites off
        0xB0, 0x00, 0xE6, 0x01,             // MOV AL,0 ; OUT 1,AL          background = palette 0 colour 0
        0x31, 0xC0, 0x8E, 0xD8,             // XOR AX,AX ; MOV DS,AX
        0xC7, 0x06, 0x00, 0xFE, 0x00, 0x0F, // MOV WORD [0FE00h],0F00h       red
        0xE4, 0x02,                         // loop: IN AL,2
    ];
    rom[0x0000..0x0018].copy_from_slice(&code);
    rom[0x0018..0x001C].copy_from_slice(&[0xE6, 0x10, 0xEB, 0xFA]);      // OUT 10h,AL ; JMP loop
    // the reset vector: JMP FAR 2000:0000 (bank 2 of the window = this ROM at linear 0x20000)
    rom[0xFFF0..0xFFF5].copy_from_slice(&[0xEA, 0x00, 0x00, 0x00, 0x20]);
    // footer: save type none, flags horizontal
    rom[0xFFF6..0x10000].copy_from_slice(&[0x00, 0x01, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]);
    rom
}

/// Virtual Boy: a cartridge whose program fills the whole left framebuffer 0 with shade 3, sets
/// full brightness, turns the display on without drawing, and then loops reading a VIP register;
/// the picture must come out bright red.
pub fn vb() -> Vec<u8> {
    struct A(Vec<u8>);
    impl A {
        fn op(&mut self, op: u16, reg2: u16, reg1: u16) { self.0.extend_from_slice(&(op << 10 | reg2 << 5 | reg1).to_le_bytes()); }
        fn imm(&mut self, op: u16, reg2: u16, reg1: u16, imm: u16) { self.op(op, reg2, reg1); self.0.extend_from_slice(&imm.to_le_bytes()); }
        fn bcond(&mut self, cond: u16, target: usize) { let d = (target as i32 - self.0.len() as i32) as u16 & 0x1FF; self.0.extend_from_slice(&(0x20u16 << 10 | cond << 9 | d).to_le_bytes()); }
    }
    let mut a = A(Vec::new());
    a.imm(0x2F, 1, 0, 0);            // MOVHI 0,r0,r1        r1 = 0: framebuffer 0 of the left eye
    a.imm(0x28, 2, 0, 0x6000);       // MOVEA 0x6000,r0,r2   r2 = bytes left
    a.op(0x10, 3, 0x1F);             // MOV -1,r3
    let lp = a.0.len();
    a.imm(0x37, 3, 1, 0);            // ST.W r3,0[r1]
    a.op(0x11, 1, 4);                // ADD 4,r1
    a.op(0x11, 2, 0x1C);             // ADD -4,r2
    a.bcond(10, lp);                 // BNE loop
    a.imm(0x2F, 4, 0, 0x0005);       // MOVHI 5,r0,r4        r4 = 0x50000
    a.imm(0x2C, 4, 4, 0xF800);       // ORI 0xF800,r4,r4     r4 = 0x5F800: the VIP registers
    a.op(0x10, 5, 0x10);             // MOV 16,r5
    a.op(0x14, 5, 1);                // SHL 1,r5             32
    a.imm(0x35, 5, 4, 0x24);         // ST.H r5,0x24[r4]     BRTA
    a.imm(0x35, 5, 4, 0x28);         // ST.H r5,0x28[r4]     BRTC
    a.op(0x14, 5, 1);                // SHL 1,r5             64
    a.imm(0x35, 5, 4, 0x26);         // ST.H r5,0x26[r4]     BRTB
    a.op(0x10, 6, 2);                // MOV 2,r6
    a.imm(0x35, 6, 4, 0x22);         // ST.H r6,0x22[r4]     DPCTRL: display on
    let lp2 = a.0.len();
    a.imm(0x31, 7, 4, 0x40);         // LD.H 0x40[r4],r7     read XPSTTS
    a.bcond(5, lp2);                 // BR loop
    let mut rom = vec![0u8; 0x10000];
    rom[..a.0.len()].copy_from_slice(&a.0);
    // the reset vector is the last 16 bytes of the ROM (0xFFFFFFF0): JR back to the start
    let disp = (-(0xFFF0i32)) as u32 & 0x3FF_FFFF;
    rom[0xFFF0..0xFFF2].copy_from_slice(&((0x2Au16 << 10) | ((disp >> 16) as u16 & 0x3FF)).to_le_bytes());
    rom[0xFFF2..0xFFF4].copy_from_slice(&(disp as u16).to_le_bytes());
    rom
}

/// Atari 2600: a 4 KB cartridge that syncs each frame (VSYNC for three lines), sets the background
/// to a red and counts 259 more lines with WSYNC; the whole picture must be that red.
pub fn a26() -> Vec<u8> {
    let mut rom = vec![0u8; 0x1000];
    let code: [u8; 29] = [
        0x78, 0xD8, 0xA2, 0xFF, 0x9A,                    // SEI ; CLD ; LDX #$FF ; TXS
        0xA9, 0x02, 0x85, 0x00,                          // frame: LDA #2 ; STA VSYNC
        0x85, 0x02, 0x85, 0x02, 0x85, 0x02,              // STA WSYNC x3
        0xA9, 0x00, 0x85, 0x00, 0x85, 0x01,              // LDA #0 ; STA VSYNC ; STA VBLANK
        0xA9, 0x44, 0x85, 0x09,                          // LDA #$44 ; STA COLUBK
        0xA2, 0x03,                                      // LDX #3  (259 lines: 256 + 3 through the 8-bit wrap below)
        0x85, 0x02,                                      // lines: STA WSYNC
    ];
    rom[..code.len()].copy_from_slice(&code);
    // DEX ; BNE lines ; JMP frame   (X counts 3, 2, 1 then 0..: use a second counter in RAM instead)
    let tail: [u8; 16] = [0xCA, 0xD0, 0xFB, 0xC6, 0x80, 0xD0, 0xF5, 0xA9, 0x56, 0x85, 0x80, 0x4C, 0x05, 0xF0, 0xEA, 0xEA];
    rom[code.len()..code.len() + tail.len()].copy_from_slice(&tail);
    // the loop above: 3 WSYNC lines per inner pass, $80 counts the passes from $56 = 86: 258 lines, plus the 3 of VSYNC: 261
    rom[0xFFC] = 0x00; rom[0xFFD] = 0xF0; rom[0xFFE] = 0x00; rom[0xFFF] = 0xF0;
    rom
}

/// Atari 7800: a plain 16 KB cartridge that builds an empty display list list in RAM, sets the
/// background colour to $44, turns MARIA's DMA on and loops; the picture must be that colour.
pub fn a78() -> Vec<u8> {
    let mut rom = vec![0u8; 0x4000];
    let code: [u8; 55] = [
        0x78, 0xD8, 0xA2, 0xFF, 0x9A,                      // SEI ; CLD ; LDX #$FF ; TXS
        0xA9, 0x44, 0x85, 0x20,                            // LDA #$44 ; STA BACKGRND
        0xA2, 0x00,                                        // LDX #0
        0xA9, 0x0F, 0x9D, 0x00, 0x18,                      // loop: LDA #$0F ; STA $1800,X   (16-line zone, no DLI)
        0xA9, 0x19, 0x9D, 0x01, 0x18,                      // LDA #$19 ; STA $1801,X         (DL at $1900)
        0xA9, 0x00, 0x9D, 0x02, 0x18,                      // LDA #0 ; STA $1802,X
        0xE8, 0xE8, 0xE8, 0xE0, 0x30, 0xD0, 0xEA,          // INX x3 ; CPX #48 ; BNE loop    (16 zones)
        0x8D, 0x00, 0x19, 0x8D, 0x01, 0x19,                // STA $1900 ; STA $1901          (an empty display list)
        0xA9, 0x18, 0x85, 0x2C, 0xA9, 0x00, 0x85, 0x30,    // DPPH = $18 ; DPPL = 0
        0xA9, 0x40, 0x85, 0x3C,                            // CTRL = $40: DMA on, 160 mode
        0x4C, 0x33, 0xC0,                                  // forever: JMP forever
        0x40,                                              // RTI (the NMI / IRQ target)
    ];
    rom[..code.len()].copy_from_slice(&code);
    rom[0x3FFA] = 0x36; rom[0x3FFB] = 0xC0; rom[0x3FFC] = 0x00; rom[0x3FFD] = 0xC0; rom[0x3FFE] = 0x36; rom[0x3FFF] = 0xC0;   // a 16 KB cartridge sits at $C000
    rom
}

/// Atari Lynx: a BLL "BS93" homebrew program loaded at $0200 that sets palette entry 0 to red,
/// points the display at $2000, clears those 8160 bytes to index 0 and loops: a red picture.
pub fn lynx() -> Vec<u8> {
    let code: Vec<u8> = vec![
        0x78, 0xD8, 0xA2, 0xFF, 0x9A,                                  // SEI ; CLD ; LDX #$FF ; TXS
        0xA9, 0x00, 0x8D, 0xA0, 0xFD,                                  // GREEN0 = 0
        0xA9, 0x0F, 0x8D, 0xB0, 0xFD,                                  // BLUERED0 = $0F (red 15, blue 0)
        0xA9, 0x00, 0x8D, 0x94, 0xFD, 0xA9, 0x20, 0x8D, 0x95, 0xFD,    // DISPADR = $2000
        0xA9, 0x20, 0x85, 0x01, 0x64, 0x00,                            // ($00) = $2000
        0xA2, 0x20,                                                    // 32 pages
        0xA0, 0x00, 0xA9, 0x00,                                        // clear: LDY #0 ; LDA #0
        0x91, 0x00, 0xC8, 0xD0, 0xFB,                                  // STA ($00),Y ; INY ; BNE
        0xE6, 0x01, 0xCA, 0xD0, 0xF6,                                  // INC $01 ; DEX ; BNE
        0xA9, 0x9E, 0x8D, 0x00, 0xFD, 0xA9, 0x18, 0x8D, 0x01, 0xFD,    // TIM0BKUP = $9E ; TIM0CTLA = $18
        0xA9, 0x68, 0x8D, 0x08, 0xFD, 0xA9, 0x1F, 0x8D, 0x09, 0xFD,    // TIM2BKUP = $68 ; TIM2CTLA = $1F
        0xA9, 0x09, 0x8D, 0x92, 0xFD,                                  // DISPCTL = DMA on, colour
        0x80, 0xFE,                                                    // BRA *
    ];
    let mut rom = vec![0x80, 0x08, 0x02, 0x00, (code.len() >> 8) as u8, code.len() as u8];
    rom.extend_from_slice(b"BS93");
    rom.extend_from_slice(&code);
    rom
}

/// Mega Drive: a cartridge whose program sets colour 0 to red, turns the display on in the
/// 320-pixel mode and loops; the whole 320 x 224 picture must be red.
pub fn md() -> Vec<u8> {
    let mut rom = vec![0u8; 0x1000];
    rom[0..4].copy_from_slice(&0x00FF_FF00u32.to_be_bytes());   // stack
    rom[4..8].copy_from_slice(&0x0000_0200u32.to_be_bytes());   // entry
    rom[0x100..0x104].copy_from_slice(b"SEGA");
    rom[0x1F0..0x1F3].copy_from_slice(b"JUE");
    let code: Vec<u16> = vec![
        0x4DF9, 0x00C0, 0x0004,          // LEA $C00004,A6        the control port
        0x3CBC, 0x8004,                  // MOVE.W #$8004,(A6)    reg 0: no HInt
        0x3CBC, 0x8174,                  // MOVE.W #$8174,(A6)    reg 1: display on, VInt on, DMA on, mode 5
        0x3CBC, 0x8700,                  // MOVE.W #$8700,(A6)    reg 7: background colour 0
        0x3CBC, 0x8C81,                  // MOVE.W #$8C81,(A6)    reg 12: 320 pixels
        0x3CBC, 0x8F02,                  // MOVE.W #$8F02,(A6)    reg 15: auto-increment 2
        0x2CBC, 0xC000, 0x0000,          // MOVE.L #$C0000000,(A6)  CRAM write at 0
        0x3B7C, 0x000E, 0xFFFC,          // MOVE.W #$000E,-4(A5)? -> use absolute: replaced below
        0x60FE,                          // BRA *
    ];
    // simpler: write the colour through the data port with an absolute address
    let code: Vec<u16> = {
        let mut c = code; c.truncate(c.len() - 4);
        c.extend_from_slice(&[0x33FC, 0x000E, 0x00C0, 0x0000]);   // MOVE.W #$000E,$C00000.L   red (BBB0GGG0RRR0)
        c.extend_from_slice(&[0x60FE]);                            // BRA *
        c
    };
    for (i, w) in code.iter().enumerate() { rom[0x200 + i * 2..0x202 + i * 2].copy_from_slice(&w.to_be_bytes()); }
    // every other vector points at an RTE
    rom[0x300..0x302].copy_from_slice(&0x4E73u16.to_be_bytes());
    for v in 2..64 { if v != 1 { rom[v * 4..v * 4 + 4].copy_from_slice(&0x0000_0300u32.to_be_bytes()); } }
    rom
}

/// Super NES: a LoROM cartridge that sets colour 0 red, turns the screen on and loops.
pub fn snes() -> Vec<u8> {
    let mut rom = vec![0u8; 0x8000];
    let code: [u8; 0x22] = [
        0x78,                   // SEI
        0x18, 0xFB,             // CLC XCE          native mode
        0xE2, 0x20,             // SEP #$20         8-bit A
        0xA9, 0x80, 0x8D, 0x00, 0x21,   // LDA #$80 STA $2100    forced blank
        0x9C, 0x21, 0x21,       // STZ $2121        colour 0
        0xA9, 0x1F, 0x8D, 0x22, 0x21,   // LDA #$1F STA $2122    red, low byte
        0x9C, 0x22, 0x21,       // STZ $2122        high byte
        0xA9, 0x0F, 0x8D, 0x00, 0x21,   // LDA #$0F STA $2100    screen on, full brightness
        0xA9, 0x80, 0x8D, 0x00, 0x42,   // LDA #$80 STA $4200    NMI on
        0x80, 0xFE,             // BRA *
        0x40,                   // RTI   ($8021: every other vector)
    ];
    rom[..code.len()].copy_from_slice(&code);
    rom[0x7FC0..0x7FD5].copy_from_slice(b"CARTRIDGE SHELF TEST ");
    rom[0x7FD5] = 0x20; rom[0x7FD6] = 0x00; rom[0x7FD7] = 0x05; rom[0x7FD8] = 0x00; rom[0x7FDA] = 0x33;
    rom[0x7FDC] = 0xFF; rom[0x7FDD] = 0xFF; rom[0x7FDE] = 0x00; rom[0x7FDF] = 0x00;
    for v in [0x7FE4, 0x7FE6, 0x7FE8, 0x7FEA, 0x7FEE, 0x7FF4, 0x7FF8, 0x7FFA, 0x7FFE] { rom[v] = 0x21; rom[v + 1] = 0x80; }
    rom[0x7FFC] = 0x00; rom[0x7FFD] = 0x80;
    rom
}

/// PlayStation: a PS-X EXE that sets the display up and fills VRAM red through the GPU.
pub fn psx() -> Vec<u8> {
    let lui = |rt: u32, imm: u32| 0x3C00_0000 | rt << 16 | imm;
    let ori = |rt: u32, rs: u32, imm: u32| 0x3400_0000 | rs << 21 | rt << 16 | imm;
    let sw = |rt: u32, base: u32, off: u32| 0xAC00_0000 | base << 21 | rt << 16 | off;
    let li = |rt: u32, v: u32| [lui(rt, v >> 16), ori(rt, rt, v & 0xFFFF)];
    let mut code: Vec<u32> = vec![lui(8, 0x1F80), ori(8, 8, 0x1810)];   // t0 = GP0; GP1 = t0 + 4
    let gp1 = |code: &mut Vec<u32>, v: u32| { code.extend_from_slice(&li(9, v)); code.push(sw(9, 8, 4)); };
    let gp0 = |code: &mut Vec<u32>, v: u32| { code.extend_from_slice(&li(9, v)); code.push(sw(9, 8, 0)); };
    gp1(&mut code, 0x0000_0000);            // reset
    gp1(&mut code, 0x0800_0001);            // 320 x 240, NTSC, 15-bit
    gp1(&mut code, 0x0500_0000);            // display from 0,0
    gp1(&mut code, 0x06C6_0260);            // horizontal range
    gp1(&mut code, 0x0704_0010);            // vertical range 16..256
    gp1(&mut code, 0x0300_0000);            // display on
    gp0(&mut code, 0xE300_0000);            // drawing area 0,0
    gp0(&mut code, 0xE403_BD3F);            // to 319,239
    gp0(&mut code, 0xE500_0000);            // offset 0
    gp0(&mut code, 0x0200_00FF);            // fill red
    gp0(&mut code, 0x0000_0000);            // at 0,0
    gp0(&mut code, 0x00F0_0140);            // 320 x 240
    gp0(&mut code, 0x2000_FF00);            // a flat green triangle in the lower left
    gp0(&mut code, 0x00F0_0000);            //   (0, 240)
    gp0(&mut code, 0x0078_0000);            //   (0, 120)
    gp0(&mut code, 0x00F0_00A0);            //   (160, 240)
    // then a loop of ordinary work, the kind a game does: a running sum over a table
    let loop_start = 0x8001_0000 + code.len() as u32 * 4;
    code.extend_from_slice(&[
        lui(2, 0x8010), ori(2, 2, 0),            // t = table at 0x80100000
        0x2403_0100,                             // addiu v1, zero, 0x100     (count)
        0x2404_0000,                             // addiu a0, zero, 0         (sum)
        // loop:
        0x8C45_0000,                             // lw a1, 0(v0)
        0x2442_0004,                             // addiu v0, v0, 4
        0x0085_2021,                             // addu a0, a0, a1
        0x0004_2840,                             // sll a1, a0, 1
        0x00A4_2826,                             // xor a1, a1, a0
        0xAC45_0000,                             // sw a1, 0(v0)
        0x2463_FFFF,                             // addiu v1, v1, -1
        0x0083_302A,                             // slt a2, a0, v1
        0x00C4_3025,                             // or a2, a2, a0
        0x1460_FFF6,                             // bne v1, zero, loop
        0x0000_0000,                             // nop
    ]);
    code.push(0x0800_0000 | ((loop_start >> 2) & 0x3FF_FFFF));   // j back to the table loop
    code.push(0);
    let mut exe = vec![0u8; 0x800];
    exe[..8].copy_from_slice(b"PS-X EXE");
    exe[0x10..0x14].copy_from_slice(&0x8001_0000u32.to_le_bytes());
    exe[0x18..0x1C].copy_from_slice(&0x8001_0000u32.to_le_bytes());
    exe[0x1C..0x20].copy_from_slice(&0x800u32.to_le_bytes());
    exe[0x30..0x34].copy_from_slice(&0x801F_FF00u32.to_le_bytes());
    for w in &code { exe.extend_from_slice(&w.to_le_bytes()); }
    exe.resize(0x800 + 0x800, 0);
    exe
}
