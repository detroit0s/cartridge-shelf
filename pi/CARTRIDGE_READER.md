# Cartridge reader: playing original Nintendo cartridges

Design v0.1, 2026-12-20. Part of the Cartridge console ([HARDWARE.md](HARDWARE.md)).

Put an original cartridge in the console and it appears on the shelf: the console copies the game from the
cartridge, plays it in the emulator, and writes your save back to the cartridge, so your progress stays on it
and still works in the original console.

## What it reads

| Slot | Cartridges | Voltage | Connector | Notes |
|---|---|---|---|---|
| **Game Boy / GBA** | Game Boy, Game Boy Color, Game Boy Advance | 5 V (GB/GBC), 3.3 V (GBA) | 32-pin edge, 1.5 mm pitch | One slot, like the real GBA: a switch in the slot is pressed by the notch of GB/GBC cartridges and selects 5 V |
| **NES** | NES (PAL and NTSC) | 5 V | 72-pin edge, 2.54 mm pitch | Two buses on the cartridge (program and graphics); mapper chips need the right write sequence before reading |
| **SNES** | SNES / Super Famicom (all regions) | 5 V | 62-pin edge, 2.5 mm pitch | Same connector for all regions; the slot opening takes both the US and the PAL/Japanese shell shapes |
| **N64** | Nintendo 64 (all regions) | 3.3 V | 50-pin edge, 2.5 mm pitch | Open slot without region tabs. Game data on a 16-bit multiplexed bus; EEPROM saves on a separate serial line |

**Not supported, on purpose:** DS, 3DS and Switch cartridges are encrypted and can only be read with
Nintendo's console keys. The reader does not get around copy protection. Famicom (60-pin) could be added
later with a passive adapter.

## How it works

```
cartridge slots ──► level translators ──► RP2350B microcontroller ──USB──► CM5 (Cartridge OS)
 (one powered        (only the active         reads the bus with PIO,       identifies the game,
  at a time)          slot connected)          reads/writes saves            plays it, syncs the save
```

1. **Insert.** A detect switch in each slot tells the reader a cartridge is in. The slot is powered only after
   the cartridge is fully seated (load switch per slot), so cartridges can be inserted while the console is on.
2. **Identify.** The reader reads the cartridge header (title, size, save type) and a checksum. Cartridge OS
   looks the checksum up in a game database to get the exact game, region and revision, and its cover art.
3. **Copy.** First time only: the whole game is read into the console's storage. Rough times: Game Boy
   1–2 s, GBA 5–15 s, NES/SNES 2–10 s, N64 20–60 s. After that, the same cartridge starts instantly.
4. **Play.** The game runs in the emulator from the copy. Pulling the cartridge out during play does not
   stop the game.
5. **Save.** Battery-backed saves (SRAM), EEPROM and flash saves are read at insert and written back after
   you quit, only if the same cartridge is in the slot. The console always keeps a backup of the save
   before writing. The game itself (ROM) is never written.

## Hardware (proposal)

| Part | Choice | Why |
|---|---|---|
| Controller | **RP2350B** (QFN-80, 48 GPIO) + 16 MB QSPI flash | PIO state machines generate exact bus timing for each system; USB device built in; cheap (~€1.50) |
| Bus | 16-bit shared bus (data / multiplexed address) + 8 high address lines + ~14 control lines from the RP2350B | Fits in 48 GPIO with room for detect and power control |
| Level translation | **SN74LVC16T245** dual-supply 16-bit translators per slot (A side 3.3 V, B side the slot's voltage) | Works for 5 V and 3.3 V slots; the GB/GBA slot's B side simply switches between 5 V and 3.3 V; output-enable isolates inactive slots |
| NES graphics bus | Extra 16-bit translator + address latch | The NES cartridge has a second address/data bus for graphics |
| Slot power | One load switch per slot (e.g. TPS22918), 5 V or 3.3 V | Only one slot powered at a time; soft start; no damage on hot insertion |
| SNES / NES clocks | Clock output from the RP2350B | Some special-chip cartridges need a clock to answer |
| N64 saves | Serial EEPROM line handled by PIO | Separate from the main bus |
| Link to the CM5 | USB 2.0 (on the main board, internal) | Simple, and the reader can be updated from Cartridge OS |
| Board | Separate "cartridge board" under the top cover, 2 or 4 layers | Keeps the slots' wiring away from the CM5 board |

**Firmware** (our own, written from the cartridge specifications): slot detect, header read, ROM dump, save
read/write, per-system bus timing in PIO, mapper handling for NES (MMC1, MMC3, …) and SNES (LoROM, HiROM,
ExHiROM, special chips). Open-source projects such as the Open Source Cartridge Reader are good references
for timings and mapper behaviour.

**Software on the CM5:** a small service talks to the reader over USB, keeps the copies and saves in the
shelf's library, picks the right emulator, and shows the cartridge's game on the shelf with a "cartridge
inserted" animation.

## Console layout with four slots

The cartridges are big (NES ~120 × 133 mm, SNES ~120 × 90 mm, N64 ~116 × 75 mm, GBA ~57 × 35 mm), so
the slots shape the console:

- **Top, back row:** NES and SNES slots side by side (both cartridges stand upright).
- **Top, front row:** N64 slot.
- **Front panel:** Game Boy / GBA slot (front-loading, like a disc slot), power button, LED, controller ports.
- Footprint about **272 × 210 mm** (the NES and SNES cartridges are 120 mm wide each and sit side by side), 70 mm tall at the rear deck.

## Rough cost of the reader (estimates)

| Part | Est. |
|---|---|
| RP2350B + flash + crystal | €3 |
| Translators (6–7 × 74LVC16T245) | €8 |
| Load switches, detect switches, passives | €6 |
| Slot connectors (replacement parts: NES 72-pin, SNES, N64, GBA) | €15–30 |
| Board (5 pcs, with assembly) | €20–40 |
| **Total** | **~€50–90** |

## Open points

- Exact slot connectors to buy (replacement parts vary in quality) and their footprints.
- A few SNES games with the SA-1 chip (e.g. Super Mario RPG, Kirby Super Star) only respond after the
  console's start-up handshake; research what is needed before promising them.
- NES mapper coverage: start with the common mappers (NROM, MMC1, UxROM, CNROM, MMC3), add others over time.
- GBA flash-save write protocols differ per flash chip; write back only after the chip is identified.
- Legal: copying cartridges you own for your own use. The reader never decrypts anything.
