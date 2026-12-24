# retro-cores

Cartridge Shelf's own emulators, written from scratch in Rust:

| file | system |
|---|---|
| `src/gb.rs`, `src/gb_apu.rs` | Game Boy / Game Boy Color (SM83 CPU, MBC1/2/3/5, CGB colour, HDMA, double speed, sound) |
| `src/nes.rs`, `src/nes_apu.rs` | NES (6502, PPU, mappers 0/1/2/3/4/7, all 5 sound channels) |
| `src/arm.rs`, `src/nds/` | Nintendo DS (ARM9 + ARM7, direct boot + built-in BIOS, both 2D engines, 3D engine, display capture, 16-channel sound, touch / mic / lid, RTC, firmware, save chip auto-detect) |
| `src/gba/` | Game Boy Advance (ARM7TDMI, modes 0-5, sprites, windows, blending, DMA, timers, Direct Sound, EEPROM/Flash/SRAM, built-in BIOS replacement) |
| `src/pce/` | PC Engine (HuC6280 with mapping registers and block transfers, HuC6270 VDC with 64 sprites and raster interrupts, HuC6260 colours, six wavetable voices, timer, HuCards to 1 MB, cartridge RAM, Street Fighter II mapper) |
| `src/ngp/` | Neo Geo Pocket / Color (TLCS-900/H with its register banks and block moves, K1GE/K2GE graphics with two planes and chained sprites, T6W28 stereo sound with two DACs, Z80 sound CPU, timers, DMA, RTC, flash saves, the BIOS as high-level stubs) |
| `src/ws/` | WonderSwan / Color (V30MZ with the 80186 additions, two tile layers and 128 sprites with windows in 2bpp / 4bpp planar / packed, four wave channels with voice, sweep and noise, sound and general DMA, timers, keypad, RTC, internal EEPROM, SRAM or EEPROM saves from the footer, vertical games turned) |
| `src/vb/` | Virtual Boy (V810 with bit strings and floats, the VIP with its 32 worlds in normal / H-bias / affine / object modes and the frame timing, the VSU's five waves and noise with envelopes and sweep, timer, pad serial read, 64 KB save RAM; the left eye shown in red) |
| `src/a26/` | Atari 2600 (6507 with exact cycles and the undocumented opcodes, the TIA drawn clock by clock: playfield, players, missiles, ball, collisions, HMOVE, the two sound channels; the RIOT timer and switches; F8 / F6 / F4 / FA / E0 / 3F bank switching and Superchip RAM) |
| `src/a78/` | Atari 7800 (the 2600's 6502 and TIA sound, MARIA with its display list lists, display lists, write and indirect modes, holey DMA, the four read modes and cycle stealing, the display list interrupt; the RIOT; .a78 header cartridge types: SuperGame and its RAM / ROM / large variants, Absolute, Activision; a POKEY) |
| `src/lynx/` | Atari Lynx (65C02, Mikey's timers with their chain, four audio channels, interrupts, display DMA and palette, Suzy's sprite engine with scaling, stretch, tilt, packed and literal data, eight types and collisions, the multiplier and divider, the cartridge shifter and counter, the loader decryption in place of the boot ROM, BS93 homebrew) |
| `src/md/` | Sega Mega Drive / Genesis (68000 with every instruction and the exceptions, the Z80 sound CPU with its bank window, the VDP's two planes with every scroll mode, window, 80 sprites, shadow / highlight, DMA and interrupts, the YM2612 with its generated tables, the SN76489, 3- and 6-button pads, header save RAM and the 512 KB bank mapper) |
| `src/snes/` | Super NES / Super Famicom (65C816 with every instruction, the 8/16-bit modes, decimal arithmetic, block moves and the interrupt vectors; the SPC700 sound CPU with its timers and ports and a high-level stand-in for the boot ROM's upload handshake; the S-DSP with BRR samples, Gaussian interpolation, ADSR/GAIN envelopes, pitch modulation, noise and the FIR echo; the S-PPU with the eight modes, offset-per-tile, 512-pixel modes blended down, mosaic, 128 sprites with the per-line limits, windows, colour math, direct colour; DMA and HDMA, H/V IRQ, auto joypad, multiplier and divider; LoROM, HiROM, ExHiROM with battery RAM) |
| `src/psx/` | Sony PlayStation (R3000A with the load and branch delay slots, COP0 exceptions and the GTE with the chip's division and flags; the GPU rasterizer with textured, shaded and semi-transparent polygons, lines, rectangles, fills and copies, texture window, mask bits, dithering, 15/24-bit display; the SPU with 24 ADPCM voices, Gaussian interpolation, ADSR, pitch modulation, noise, reverb and CD audio; the CD-ROM controller with its commands, timings, data and XA-ADPCM sectors and CD-DA from .cue/.bin, .bin or .iso images; the MDEC; DMA with linked lists and the ordering table; timers; the digital pad and a memory card; the BIOS from the games card, or a PS-X EXE without it; a recompiler to x86-64 and AArch64 for the CPU with the interpreter behind it) |

## Build for the launcher

```
cargo build --release --target wasm32-unknown-unknown --lib
copy target\wasm32-unknown-unknown\release\retro_cores.wasm ..\app\vendor\retro-cores\
```

`app/play.html` loads the `.wasm`, draws the screen, plays sound and writes battery saves to `data/saves/<game id>.sav`.

## Without the standard library (ESP32-P4 handheld)

The cores build as `no_std` + `alloc` for the Pocket mini's ESP32-P4 (RISC-V, no operating system):

```
rustup target add riscv32imafc-unknown-none-elf
cargo build --release --lib --no-default-features --target riscv32imafc-unknown-none-elf
```

Game Boy / Color, NES and GBA are included; the DS core needs the `std` feature (on by default). Developer
switches (`EMU_TRACE`, `EMU_TRAP`) are off without `std`. `src/fmath.rs` holds the few float and GBA BIOS
functions the standard library would otherwise provide; `cargo test` checks them against the standard ones.

## Test harness

```
cargo build --release
target\release\emu-run.exe <gb|gbc|nes|gba> <rom> <out-prefix> <frames,to,capture> [frame:BUTTONS,...]
```

Example: `emu-run gba minish.gba shots\mc 300,900 "1100:START,1106:"` saves PNG screenshots.
Environment variables: `EMU_DEBUG` (print CPU state), `EMU_TRACE` (GBA instruction trail), `EMU_HASH` (per-frame hash, to compare native vs WebAssembly).

Known gap: the GBA "Classic NES Series" ports boot but show a black screen, so the launcher hands them to EmulatorJS automatically.
