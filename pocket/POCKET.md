# Cartridge Pocket mini: design v0.1 (2026-12-20)

A tiny handheld with the footprint of an original Game Boy Pocket, 20 mm thin, that turns on instantly and plays Game Boy,
Game Boy Color, NES and Game Boy Advance on **our own emulators**, from files or from **your own cartridges in its slot**. It comes before the bigger CM5 handheld
([../pi/handheld/](../pi/handheld/)), which stays the plan for SNES, PS1, N64, DS and PSP.

## Decisions

| | |
|---|---|
| Size | **127.6 × 77.6 × 20 mm**: the Game Boy Pocket's width and height, 5.3 mm thinner (the Pocket is 25.3 mm). Our parts need ~20 mm: front wall 1.6, buttons and pads ~5, board 1, cartridge in its connector ~9 (battery beside it), back wall and clearance ~2. Vertical layout; our own shape details, buttons and logo (no Nintendo branding) |
| Brain | **Espressif ESP32-P4**: dual-core RISC-V up to 400 MHz, 32 MB PSRAM in the package (ESP32-P4NRW32), MIPI-DSI and parallel RGB display interfaces, USB 2.0, SD card, I2S audio. No Linux: our own firmware, so it powers on instantly |
| Wireless | **None (decided 2026-12-20): microSD only.** The P4 has no Wi-Fi, and we leave out the ESP32-C6 companion chip: cheaper, simpler, longer battery. Games, saves and the shelf pictures move between the PC and the Pocket on the microSD card |
| Emulators | **Our own Rust cores** from `cores/` (GB/GBC, NES, GBA), ported to run without an operating system |
| Screen | **3.5" IPS, 640 × 480, MIPI-DSI (decided 2026-12-20)**: a 74.4 × 62.4 × 2.4 mm panel filling the full width between 1.6 mm shell walls, behind one full-front glass lens. Exact integer scaling: Game Boy 160 × 144 × 3 = 480 × 432, GBA 240 × 160 × 2 = 480 × 320. The 2.8" panels below stay the fallback if a 3.5" MIPI panel with a usable datasheet can't be found |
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
| 1 | Make `retro-cores` build without the standard library (`no_std` + `alloc`): it mostly uses `Vec` and `RefCell`, which exist there too | Small change; the PC and web builds keep working |
| 2 | Run Game Boy, Game Boy Color and NES on an ESP32-P4 dev board, measure speed | Full speed expected (to measure) |
| 3 | GBA with the current interpreter, measure speed | Likely **too slow**: another ESP32-P4 project measured about a third of full speed with an interpreter |
| 4 | **A dynamic recompiler** for the GBA's ARM7 CPU: translate ARM/Thumb code into RISC-V code at run time | The big job. The one ESP32-P4 project that reports full-speed GBA does it this way |
| — | DS | Not on this chip |

**Memory:** GBA games are up to 32 MB, as big as the P4's PSRAM. Most are 4–16 MB and fit; the few 32 MB games
will need to stream parts from the microSD card.

## Firmware

- **ESP-IDF** (Espressif's SDK) with Rust on top. Check first: Rust support for the ESP32-P4 (`esp-idf` std target or `esp-hal`).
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
- **Level translation:** two SN74LVC16T245 translators (P4 side 3.3 V, cartridge side 5 V or 3.3 V), so a 5 V
  Game Boy cartridge never drives the P4's pins.
- **Use:** insert, the game shows up in the menu; the first play copies it to the microSD card, saves go back
  to the cartridge after you quit (with a backup kept on the card). The game itself is never written.
- **Not supported:** DS cartridges (encrypted).
- **Space:** Game Boy cartridges stick out of the top like on the original Pocket; GBA cartridges sit almost flush.
- Adds ~€5–8 (est.): connector, translators, 5 V boost, power switch.

## Parts (looked up 2026-12-20)

"Price" = a shop or distributor price found today; "est." = my estimate. Prices change; check before ordering.

| Part | Pick | Size | Price | Where |
|---|---|---|---|---|
| **Brain** | Espressif **ESP32-P4NRW32** (32 MB PSRAM inside) | 10 × 10 mm chip | ~$4.70 | [LCSC](https://www.lcsc.com/product-detail/C22387510.html) (often out of stock; also at Mouser/DigiKey) |
| **Screen (chosen)** | 3.5" 640 × 480 IPS panel, MIPI-DSI, ~74.4 × 62.4 × 2.4 mm | 74.4 × 62.4 mm | ~€15–30 est. (supplier to find) | panel makers on AliExpress/LCSC; needs a datasheet with the DSI init sequence |
| Program flash | 16 MB QSPI flash (W25Q128 class) | 5 × 6 mm | ~€0.60 est. | LCSC |
| Screen, fallback A | **Waveshare 2.8" DSI LCD, 480 × 640 IPS**, capacitive touch, MIPI-DSI | 71.3 × 52.9 mm board | £40.30 (~€47) | [The Pi Hut](https://thepihut.com/collections/raspberry-pi-screens/products/2-8-ips-capacitive-touch-dsi-display-for-raspberry-pi-480x640) (sold out), [Waveshare](https://waveshare.com/2.8inch-DSI-LCD.htm) |
| Screen, fallback B | Bare 2.8" 640 × 480 IPS panel (the kind used in Miyoo Mini-class handhelds) | ~62 × 50 mm est. | $17–34 as a spare part; bare panels from LCD makers ~€10–15 est. | [Banggood](https://usa.banggood.com/Replacement-2_8-inch-IPS-Ultra-narrow-Frame-Ratio-Screen-for-MIYOO-Mini-V2-Retro-Handheld-Game-Console-p-1958721.html), [Lomiyoo](https://lomiyoo.com/products/miyoo-screen-replacement) (interface and pinout to confirm) |
| **Battery** | LiPo **103450, 2000 mAh**, 3.7 V, with protection | 50 × 34 × 10 mm | €8.10 excl. VAT | [Ampul](https://www.ampul.eu/en/battery/4599-li-pol-battery-2000mah-37v-103450-ph20-2pin) |
| Battery, thinner | LiPo 803450, 1500 mAh | 50 × 34 × 8 mm | €8.12 | [Ampul](https://www.ampul.eu/en/battery/4157-li-pol-battery-1500mah-37v-803450) |
| Charging + power | 1-cell charger with power path, 3.3 V buck, MAX17048 fuel gauge, USB-C socket | — | ~€5 est. | LCSC |
| **Cartridge slot** | 32-pin GB/GBC/GBA slot (GBA SP replacement part) | ~57 mm wide | $6.49 | [Hand Held Legend](https://handheldlegend.com/products/game-boy-cartridge-slot) |
| Slot electronics | 2 × SN74LVC16T245 translators, 5 V boost (for GB cartridges), slot power switch | — | ~€3 est. | LCSC |
| **Buttons** | Aftermarket Game Boy Pocket-size silicone pads (D-pad, A/B) + Start/Select pad + button set | — | $2.79 + $3.14 + $2.35 | [Hand Held Legend](https://handheldlegend.com/products/game-boy-pocket-silicone-button-pads), [Retromodding pad](https://retromodding.com/products/game-boy-pocket-start-select-silicone-pad), [Retromodding buttons](https://retromodding.com/products/game-boy-pocket-buttons) |
| Shoulders, power, Menu | Right-angle tact switches (L, R), power switch, small Menu button | — | ~€0.50 est. | LCSC |
| Audio | MAX98357A amplifier + 20 mm speaker | 3 × 3 mm chip, 20 mm speaker | ~€4 est. | LCSC |
| Storage | microSD socket | — | ~€0.30 est. | LCSC |
| Board | 5 sets with assembly, JLCPCB | ~74 × 120 mm | €25–40 est. | JLCPCB |
| Shell | 3D-printed resin or PLA, both halves | 127.6 × 77.6 × 20 mm | €10–20 est. | JLC3DP or a local printer |
| Shipping | One JLCPCB/LCSC order + screen + battery | — | €15–20 est. | — |

**Total (estimate):** **~€105–135** with the chosen bare 3.5" panel and no Wi-Fi chip; ~€145–165 if we fall back to the
Waveshare 2.8" DSI module (fallback A).

The screen is still the biggest unknown: a bare panel is cheap but its interface and DSI init sequence must be found and
tested, so pick a panel that comes with a datasheet.

**Before the board:** a **Waveshare ESP32-P4-Nano** dev board (ESP32-P4 + ESP32-C6, from **€20.95**,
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
