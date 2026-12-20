# Cartridge Pocket mini: design v0.1 (2026-12-20)

A tiny handheld about the size of an original Game Boy Pocket (same height, 2.9 mm wider), 20 mm thin, that turns on instantly and plays Game Boy,
Game Boy Color, NES and Game Boy Advance on **our own emulators**, from files or from **your own cartridges in its slot**. It comes before the bigger CM5 handheld
([../pi/handheld/](../pi/handheld/)), which stays the plan for SNES, PS1, N64, DS and PSP.

## Decisions

| | |
|---|---|
| Size | **127.6 × 80.5 × 20 mm (widened 2026-12-20)**: the Game Boy Pocket's height, 2.9 mm wider so a real 3.5" panel fits (every 3.5" 640 × 480 panel found is 76.7–76.9 mm wide), 5.3 mm thinner (the Pocket is 25.3 mm). Our parts need ~20 mm: front wall 1.6, screen 3.2 + foam 2.4 over the board, board 1, cartridge in its connector ~9 (battery beside it), back wall and clearance ~2. Vertical layout; our own shape details, buttons and logo (no Nintendo branding) |
| Brain | **Espressif ESP32-P4**: dual-core RISC-V up to 400 MHz, 32 MB PSRAM in the package (**ESP32-P4NRW32X**, chip revision v3.x), MIPI-DSI and parallel RGB display interfaces, USB 2.0, SD card, I2S audio. No Linux: our own firmware, so it powers on instantly |
| Wireless | **None (decided 2026-12-20): microSD only.** The P4 has no Wi-Fi, and we leave out the ESP32-C6 companion chip: cheaper, simpler, longer battery. Games, saves and the shelf pictures move between the PC and the Pocket on the microSD card |
| Emulators | **Our own Rust cores** from `cores/` (GB/GBC, NES, GBA), ported to run without an operating system |
| Screen | **Newhaven NHD-3.5-640480EF-MSXP (chosen 2026-12-20)**: 3.5" IPS, 640 × 480, 950 nits, MIPI-DSI (used with 2 lanes), 76.9 × 63.9 × 3.2 mm, filling the width between 1.6 mm shell walls behind one full-front glass lens. Driver FL7703NI (close to the ST7703, which Espressif's `esp_lcd_st7703` supports; init sequence from the datasheet, not yet tested). Exact integer scaling: Game Boy 160 × 144 × 3 = 480 × 432, GBA 240 × 160 × 2 = 480 × 320 |
| Controls | D-pad, A, B, Start, Select, **L and R shoulders** (GBA needs them), a Menu button, power button |
| Battery | Flat 1-cell LiPo, ~1500–2000 mAh; estimated **8–10 h** of play (the P4 and screen use under 1 W, est.) |
| Audio | Small speaker with a MAX98357A amp (same as the other handheld); headphone jack optional |
| Storage | microSD for games, saves and the shelf pictures; the only way to move them to and from the PC |
| Cartridge slot | **Yes (decided 2026-12-20):** on the back at the top, reads Game Boy, Game Boy Color and GBA cartridges; see below |
| Power on | Deep sleep instead of off: press power and the game is back where you left it in under a second |

## Our own emulators on the ESP32-P4

`cores/` already holds Cartridge Shelf's own cores, written in Rust: Game Boy / Color (`gb.rs`, `gb_apu.rs`),
NES (`nes.rs`, `nes_apu.rs`), GBA (`arm.rs`, `gba/`) and DS (`nds/`), about 9,800 lines, all behind one `Core`
trait (run a frame, read the picture, set buttons, take audio).

| Step | What | Expectation |
|---|---|---|
| 1 | ✅ **Done 2026-12-20.** `retro-cores` builds without the standard library: `cargo build --release --lib --no-default-features --target riscv32imafc-unknown-none-elf` (the ESP32-P4's RISC-V). GB/GBC, NES and GBA are in; the DS core stays PC/web only. The GBA BIOS maths (`sqrt`, `atan2`, `sin/cos`, `powf`) now uses integer BIOS formulas or our own functions in `cores/src/fmath.rs`, tested against the standard ones | PC, web and test-runner builds unchanged |
| 2 | Run Game Boy, Game Boy Color and NES on an ESP32-P4 dev board, measure speed | **Game Boy: probably full speed. NES: now borderline, was too slow.** The NES core was sped up **1.84×** on 2026-12-20 (best of 5 on this PC: 1,074 → 1,974 frames/s), with picture and sound bit-for-bit identical over 3,000 frames: the PPU skips idle dots, the APU runs per instruction and mixes only when a channel changes, line drawing decodes whole tiles, opcode modes come from a table, code is fetched straight from ROM, and the sound resampler uses integers instead of `f64` (the P4 has no double-precision FPU, so `f64` is slow there). If the P4 is 30–50× slower per core (rough guess, to measure), that is ~40–65 fps for NES, ~60–100 fps for GB |
| 3 | GBA with the current interpreter, measure speed | Likely **too slow**: another ESP32-P4 project measured about a third of full speed with an interpreter |
| 4 | **A dynamic recompiler** for the GBA's ARM7 CPU: translate ARM/Thumb code into RISC-V code at run time | The big job. The one ESP32-P4 project that reports full-speed GBA does it this way |
| — | DS | Not on this chip |

**Memory:** GBA games are up to 32 MB, as big as the P4's PSRAM. Most are 4–16 MB and fit; the few 32 MB games
will need to stream parts from the microSD card.

## Firmware

- **ESP-IDF** (Espressif's SDK) with Rust on top. Check first: Rust support for the ESP32-P4 (`esp-idf` std target or `esp-hal`). The cores don't care: they build with or without the standard library.
- **Screen format:** the cores give RGBA8888 frames; the P4's 2D engine (PPA) can convert to the panel's format and scale ×3 / ×2 in hardware.
- Drivers: display, audio (I2S), buttons, microSD, battery gauge, deep sleep and wake.
- **Menu: the 2.5D shelf.** The PC Cartridge app renders each game case in 3D once (9 turning and 6 opening pictures, 240 × 300 RGB565, ~2 MB a game) and writes them to the microSD card; the P4 only copies, scales and fades them with its PPA 2D engine. Simulation: [shelf-sim/](shelf-sim/).
- **Sync (microSD only):** put the card in the PC, the Cartridge app copies new games and pictures to it and backs up the saves from it.
- Saves on the microSD card; quick save/load from the Menu button.

## Cartridge slot (decided)

A top-loading slot on the back, at the top, reads **Game Boy, Game Boy Color and GBA** cartridges. Same
approach as the home console's Game Boy/GBA slot ([../pi/CARTRIDGE_READER.md](../pi/CARTRIDGE_READER.md)),
but without a separate microcontroller: the ESP32-P4 has enough pins (55 GPIO) to read the cartridge itself.

- **Connector:** 32-pin edge connector, 1.5 mm pitch (replacement GBA slot part).
- **Voltage:** a switch in the slot feels the notch that Game Boy / Color cartridges have and selects **5 V**
  (small boost converter from the battery); GBA cartridges get **3.3 V**. The firmware double-checks the
  cartridge type from its header before reading.
- **Level translation:** four SN74LVC8T245 translators plus one SN74LVC1T45 (P4 side 3.3 V, cartridge side 5 V or
  3.3 V), so a 5 V Game Boy cartridge never drives the P4's pins. With the slot unpowered the cartridge side is
  high-impedance, so cartridges can be swapped with the Pocket on.
- **Interlock:** 5 V only reaches the slot when the firmware asks for it *and* the notch switch says a Game Boy
  cartridge is in, so a GBA cartridge can never get 5 V by a software bug.
- **Use:** insert, the game shows up in the menu; the first play copies it to the microSD card, saves go back
  to the cartridge after you quit (with a backup kept on the card). The game itself is never written.
- **Not supported:** DS cartridges (encrypted).
- **Space:** Game Boy cartridges stick out of the top like on the original Pocket; GBA cartridges sit almost flush.
- Adds ~€5–8 (est.): connector, translators, 5 V boost, power switch.

## Main board schematic (v0.1)

KiCad 10 schematic in [kicad/](kicad/) (PDF: [kicad/pocket_mainboard.pdf](kicad/pocket_mainboard.pdf)), generated by
`kicad/tools/gen_schematic.py`. 203 parts on five sheets; KiCad's electrical check: **0 errors**. Draft: values
marked CHECK and the screen connector still need confirming before layout.

- **ESP32-P4:** needs an outside 1.1 V converter for its core, and Espressif allows only five parts for it; we use
  the **TLV62569DBVR**, switched and trimmed by the P4 itself (EN_DCDC, FB_DCDC). Its own regulators make the
  flash supply (3.3 V), the PSRAM supply (1.9 V) and the **2.5 V the screen link needs**. 16 MB QSPI flash,
  40 MHz crystal. USB-C data goes to the P4's built-in USB serial/JTAG port: flashing and debugging need no extra chip.
- **Power:** USB-C (5 V sink) → **BQ24074** charger with power path (plays while charging, ~800 mA charge) →
  **TPS63001** buck-boost to 3.3 V over the whole battery range. A side slider cuts the 3.3 V for storage; day to
  day the Menu button sleeps and wakes the P4 (deep sleep, under a second back). MAX17048 battery gauge.
- **Screen:** the Newhaven panel's 40-pin FPC with its real pinout (lanes 2/3 grounded, straps for MIPI and straight
  lanes), its own **3.0 V regulator** (TLV75530: the panel's absolute maximum is 3.3 V, so not the 3.3 V rail), reset
  pulled to 3.0 V and driven open-drain, and a **TPS61165** backlight driver set to the panel's 40 mA, dimmed by PWM.
- **Cartridge slot:** 30 signals on P4 pins through 5 translators, slot power 5 V (MT3608 boost) or 3.3 V with the
  interlock above, a notch switch that tells GB/GBC from GBA.
- **Audio and controls:** MAX98357A amp straight from the battery to a 20 mm speaker. The D-pad, A/B, Start/Select
  and L/R go through a **PCAL6416A** I2C expander (with charge state, cartridge type, slot power, amp and card
  detect), because the cartridge bus takes 34 of the P4's 55 pins. Menu is on its own P4 pin so it can wake the chip.
- **microSD** on the P4's SD-card pins (4-bit, 3.3 V).

**GPIO map:** GPIO16–23 and 26–33 cartridge AD0–15, GPIO0–7 A16–23, GPIO8–13 cartridge control, GPIO45–48
translator enable/direction, GPIO14 Menu, GPIO15 expander interrupt, GPIO24/25 USB, GPIO35 boot, GPIO37/38 UART log,
GPIO39–44 microSD, GPIO49–51 I2S, GPIO52/53 I2C, GPIO54 backlight, GPIO34/36 screen reset/TE.

## Parts (looked up 2026-12-20)

"Price" = a shop or distributor price found today; "est." = my estimate. Prices change; check before ordering.

| Part | Pick | Size | Price | Where |
|---|---|---|---|---|
| **Brain** | Espressif **ESP32-P4NRW32X** (32 MB PSRAM inside; the X = chip revision v3.x) | 10 × 10 mm chip | ~$4.70 | [LCSC](https://www.lcsc.com/product-detail/C22387510.html) (often out of stock; also at Mouser/DigiKey) |
| **Screen (chosen)** | **Newhaven NHD-3.5-640480EF-MSXP**, 3.5" 640 × 480 IPS, MIPI-DSI, FL7703NI driver, 40-pin 0.5 mm FPC | 76.9 × 63.9 × 3.2 mm | US$27.05 (90 in stock, 2026-12-20) | [DigiKey](https://www.digikey.com/en/products/detail/newhaven-display-intl/NHD-3-5-640480EF-MSXP/21705255), [datasheet](https://newhavendisplay.com/content/specs/NHD-3.5-640480EF-MSXP.pdf) |
| Program flash | 16 MB QSPI flash (W25Q128 class) | 5 × 6 mm | ~€0.60 est. | LCSC |
| **Battery** | LiPo **103450, 2000 mAh**, 3.7 V, with protection | 50 × 34 × 10 mm | €8.10 excl. VAT | [Ampul](https://www.ampul.eu/en/battery/4599-li-pol-battery-2000mah-37v-103450-ph20-2pin) |
| Battery, thinner | LiPo 803450, 1500 mAh | 50 × 34 × 8 mm | €8.12 | [Ampul](https://www.ampul.eu/en/battery/4157-li-pol-battery-1500mah-37v-803450) |
| Charging + power | BQ24074 charger with power path, TPS63001 3.3 V buck-boost, TLV62569 1.1 V core converter, MAX17048 fuel gauge, USB-C socket | — | ~€6 est. | LCSC |
| **Cartridge slot** | 32-pin GB/GBC/GBA slot (GBA SP replacement part) | ~57 mm wide | $6.49 | [Hand Held Legend](https://handheldlegend.com/products/game-boy-cartridge-slot) |
| Slot electronics | 4 × SN74LVC8T245 + SN74LVC1T45 translators, MT3608 5 V boost (for GB cartridges), slot power switches | — | ~€4 est. | LCSC |
| Buttons expander | PCAL6416A (16 inputs over I2C) | TSSOP-24 | ~€1 est. | LCSC |
| **Buttons** | Aftermarket Game Boy Pocket-size silicone pads (D-pad, A/B) + Start/Select pad + button set | — | $2.79 + $3.14 + $2.35 | [Hand Held Legend](https://handheldlegend.com/products/game-boy-pocket-silicone-button-pads), [Retromodding pad](https://retromodding.com/products/game-boy-pocket-start-select-silicone-pad), [Retromodding buttons](https://retromodding.com/products/game-boy-pocket-buttons) |
| Shoulders, power, Menu | Right-angle tact switches (L, R), power switch, small Menu button | — | ~€0.50 est. | LCSC |
| Audio | MAX98357A amplifier + 20 mm speaker | 3 × 3 mm chip, 20 mm speaker | ~€4 est. | LCSC |
| Storage | microSD socket | — | ~€0.30 est. | LCSC |
| Board | 5 sets with assembly, JLCPCB | ~74 × 120 mm | €25–40 est. | JLCPCB |
| Shell | 3D-printed resin or PLA, both halves | 127.6 × 80.5 × 20 mm | €10–20 est. | JLC3DP or a local printer |
| Shipping | One JLCPCB/LCSC order + screen + battery | — | €15–20 est. | — |

**Total (estimate):** **~€115–135** with the Newhaven panel (~€26) and no Wi-Fi chip.

The screen's open risk is software, not hardware: the FL7703NI init sequence from the datasheet has to be brought up on
the ESP32-P4 (ideally on the dev board with the panel on an adapter before the main board is made). Other 3.5" panels
found (BuyDisplay ER-TFT035-9, Yousee YX35002A) are the same width; a 3.2" panel would fit 77.6 mm but none with a
datasheet was found.

**Before the board:** a **Waveshare ESP32-P4-Nano** dev board (see [SHOPPING.md](SHOPPING.md) for shops and links; ESP32-P4 + ESP32-C6, from **€18.68**,
[openelab](https://openelab.io/products/waveshare-esp32-p4-nano-development-board)) to port and speed-test the emulators.

**Using Game Boy Pocket-size aftermarket button pads** keeps the button feel proven and cheap. Our board puts the
contact pads where those silicone pads expect them; the shell, button tops and logo stay our own design.

## Order of work

1. Buy an ESP32-P4 dev board; port `retro-cores` (`no_std`), get Game Boy running on it with a screen.
2. Measure GB/GBC/NES and GBA speed; start the GBA recompiler.
3. Pick the screen, battery and buttons; KiCad schematic and board; shell design and 3D model.
4. Menu, saves, sleep/wake, then the cartridge slot reader firmware.

## Open points

- Which exact 2.8" screen (interface: MIPI-DSI or parallel RGB, connector, availability).
- Rust toolchain status for the ESP32-P4.
- Cartridge slot: pick the connector part and check its fit against the battery and screen stack in the 20 mm depth.
