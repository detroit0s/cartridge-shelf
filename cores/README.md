# retro-cores

Cartridge Shelf's own emulators, written from scratch in Rust:

| file | system |
|---|---|
| `src/gb.rs`, `src/gb_apu.rs` | Game Boy / Game Boy Color (SM83 CPU, MBC1/2/3/5, CGB colour, HDMA, double speed, sound) |
| `src/nes.rs`, `src/nes_apu.rs` | NES (6502, PPU, mappers 0/1/2/3/4/7, all 5 sound channels) |
| `src/arm.rs`, `src/nds/` | Nintendo DS (ARM9 + ARM7, direct boot + built-in BIOS, both 2D engines, 3D engine, display capture, 16-channel sound, touch / mic / lid, RTC, firmware, save chip auto-detect) |
| `src/gba/` | Game Boy Advance (ARM7TDMI, modes 0-5, sprites, windows, blending, DMA, timers, Direct Sound, EEPROM/Flash/SRAM, built-in BIOS replacement) |

## Build for the launcher

```
cargo build --release --target wasm32-unknown-unknown --lib
copy target\wasm32-unknown-unknown\release\retro_cores.wasm ..\app\vendor\retro-cores\
```

`app/play.html` loads the `.wasm`, draws the screen, plays sound and writes battery saves to `data/saves/<game id>.sav`.

## Test harness

```
cargo build --release
target\release\emu-run.exe <gb|gbc|nes|gba> <rom> <out-prefix> <frames,to,capture> [frame:BUTTONS,...]
```

Example: `emu-run gba minish.gba shots\mc 300,900 "1100:START,1106:"` saves PNG screenshots.
Environment variables: `EMU_DEBUG` (print CPU state), `EMU_TRACE` (GBA instruction trail), `EMU_HASH` (per-frame hash, to compare native vs WebAssembly).

Known gap: the GBA "Classic NES Series" ports boot but show a black screen, so the launcher hands them to EmulatorJS automatically.
