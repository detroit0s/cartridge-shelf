//! Save states round-trip: run a game, save, run on, load, run the same stretch again; the picture,
//! the sound and the whole state must come out identical.
use retro_cores::{create, Core};

fn gb_rom() -> Vec<u8> {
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

fn nes_rom() -> Vec<u8> {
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

fn gba_rom() -> Vec<u8> {
    let mut rom = vec![0u8; 0x1000];
    // mov r0,#0x04000000 ; mov r1,#0x403 ; strh r1,[r0] ; (mode 3, bg2 on)
    // loop: ldr r2,[r0,#6] (vcount) ; add r2,r2,r2 ; str r2,[r0,#0x28] (bg2x) ; b loop
    let code: [u32; 7] = [0xE3A00301, 0xE3A01F01, 0xE3811003, 0xE1C010B0, 0xE1D020B6, 0xE5802028, 0xEAFFFFFC];
    for (i, w) in code.iter().enumerate() { rom[i * 4..i * 4 + 4].copy_from_slice(&w.to_le_bytes()); }
    rom
}

fn round_trip(system: &str, rom: Vec<u8>) {
    let mut core = create(system, rom).expect("core");
    let mut audio = Vec::new();
    for _ in 0..30 { core.run_frame(); audio.clear(); core.take_audio(&mut audio); }
    core.set_buttons(0x11);
    let state = core.save_state();
    assert!(state.len() > 1000, "{system}: state is only {} bytes", state.len());

    let run = |c: &mut Box<dyn Core>| {
        let mut sound = Vec::new();
        for i in 0..20 { c.set_buttons(if i % 2 == 0 { 0x05 } else { 0x0A }); c.run_frame(); c.take_audio(&mut sound); }
        (c.framebuffer().to_vec(), sound, c.save_state())
    };
    let first = run(&mut core);
    assert!(core.load_state(&state), "{system}: load_state refused its own state");
    assert_eq!(core.save_state(), state, "{system}: state differs right after loading it");
    let second = run(&mut core);
    assert_eq!(first.0, second.0, "{system}: the picture differs after a load");
    assert_eq!(first.1.len(), second.1.len(), "{system}: sound length differs after a load");
    assert_eq!(first.1, second.1, "{system}: the sound differs after a load");
    assert_eq!(first.2, second.2, "{system}: the state differs after a load");

    // wrong states are refused and change nothing
    let before = core.save_state();
    assert!(!core.load_state(&state[..state.len() / 2]), "{system}: a cut state loaded");
    assert!(!core.load_state(b"CSS1\x02XX\x01\x00"), "{system}: a foreign state loaded");
    assert_eq!(core.save_state(), before, "{system}: a refused state changed something");
}

#[test] fn gb() { round_trip("gb", gb_rom()); }
#[test] fn nes() { round_trip("nes", nes_rom()); }
#[test] fn gba() { round_trip("gba", gba_rom()); }

fn nds_rom() -> Vec<u8> {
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
#[test] fn nds() { round_trip("nds", nds_rom()); }
