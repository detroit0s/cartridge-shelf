# Cartridge Pocket mini: shopping list

Prices and stock as seen on 2026-12-20; check before ordering. Nothing here has been ordered.

## Hand-wired prototype (P1): what to buy

The first Pocket is hand-wired with real parts in a 21 mm case (see the 3D model page, version "Hand-wired prototype").
Only the **core board** is ordered and assembled; everything else below you solder or wire yourself.
**UNVERIFIED** = not confirmed on the shop's page.

| # | Part | Product | Size (mm) | Price | Stock | Where |
|---|---|---|---|---|---|---|
| 1 | Brain | **Waveshare ESP32-P4-Module** (16 MB flash, no IPEX), ESP32-P4NRW32X | 25 × 25 × height UNVERIFIED | US$11.49–12.49 | page shows Add to Cart | [Waveshare](https://www.waveshare.com/esp32-p4-module.htm) |
| 2 | Core board | **Our board**, made and assembled by JLCPCB: the module's pads, screen connector + 3.0 V supply + backlight driver, microSD, 2 × MCP23S17 (cartridge), charger BQ24074 + gauge MAX17048 + 3.3 V TPS63001, 5 V for Game Boy cartridges, battery plug, boot/reset, cartridge 5 V/3.3 V switch | ~66 × 29 | ~€30–50 for 5 (estimate) | — | [JLCPCB](https://jlcpcb.com/), still to design |
| 3 | Screen | **Newhaven NHD-3.5-640480EF-MSXP**, 3.5" 640 × 480 | 76.9 × 63.9 × 3.2 | US$27.05 | 90 in stock | [DigiKey](https://www.digikey.com/en/products/detail/newhaven-display-intl/NHD-3-5-640480EF-MSXP/21705255) |
| 4 | Cartridge slot | **Silent Modding cartridge port for Game Boy Classic (DMG-01)**, 32-pin | UNVERIFIED | €9.99 | in stock | [Silent Modding](https://www.silentmodding.com/en/game-boy-classic-cartridge-reader.html) |
| 5 | Battery | **LiPo 3.7 V 1500 mAh with JST-PH plug** and protection (check polarity before plugging in) | 50 × 35 × 8 | 149 SEK (~€13) | 63 in stock | [Electrokit](https://www.electrokit.com/en/batteri-lipo-3.7v-1500mah) |
| 6 | Speaker amp | **Adafruit MAX98357A I2S amp** (3006) | 19.4 × 17.8 × 3.0 | 89 SEK (~€7.7) | 67 in stock | [Electrokit](https://www.electrokit.com/en/forstarkare-klass-d-3w-mono-i2s) |
| 7 | Speaker | **Same Sky CMS-2003-058SP**, 20 mm, 8 Ω (solder two wires on) | Ø20 × 3.0 | €2.64 incl. VAT | 886 in stock | [DigiKey.de](https://www.digikey.de/en/products/detail/same-sky-formerly-cui-devices/CMS-2003-058SP/21284723) |
| 8 | USB-C | **Pololu usb07b USB-C breakout** (#3411), with CC resistors so C-to-C chargers work | 20.3 × 12.7 × ~4.6 | US$3.95 | backorders allowed | [Pololu](https://www.pololu.com/product/3411) |
| 9 | Buttons | **Push buttons 6 × 6 × 4.3 mm**, ×10 (D-pad, A, B, Start, Select, Menu) | 6 × 6 × 4.3 | 1.25 SEK each | 1934 in stock | [Electrokit](https://www.electrokit.com/en/tryckknapp-pcb-6x6x4.3mm-svart) |
| 10 | Shoulders | **Right-angle push buttons 6 × 6 × 4.3 mm**, ×2 (L, R) | 6 × 6 × 4.3 | 1.25 SEK each | 152 in stock | [Electrokit](https://www.electrokit.com/en/tryckknapp-pcb-6x6x1mm-vinklad-svart) |
| 11 | Button tops | **Game Boy Pocket button set** (D-pad, A/B, Start/Select) | — | US$2.35 UNVERIFIED | UNVERIFIED | [Retromodding](https://retromodding.com/products/game-boy-pocket-buttons) |
| 12 | Switches | **Slide switch SPDT 2.54 mm**, ×1 for power (the cartridge switch is on the core board) | 10 × 6.5 × 2.5 | 11 SEK | 81 in stock | [Electrokit](https://www.electrokit.com/en/skjutomkopplare-1-pol-on-on-pcb-2.54mm-bla) |
| 13 | Perfboard | **FR2 board 100 × 160 mm**, cut to 74 × 34 | 1.6 thick | 69 SEK (~€6) | 89 in stock | [Electrokit](https://www.electrokit.com/en/experimentkort-fr2-1-hal-100x160mm) |
| 14 | Wire | **30 AWG silicone wire, 15 m**, buy 3 colours (black, red + one) | Ø0.8 | 89 SEK per colour | black: 11 rolls | [Electrokit](https://www.electrokit.com/en/kopplingstrad-awg30-silikon-15m-svart) |
| 15 | Slot wiring | **Ribbon cable 40 wires 1.27 mm**, 1 m (peel off 32; fans out to the slot's 1.5 mm pins) | — | 36 SEK/m | 86 m | [Electrokit](https://www.electrokit.com/en/flatkabel-gra-40-ledare-1.27mm-/m) |
| — | Shell | Printed on your Bambu Lab A1 mini (prototype back is 1 mm deeper) | 127.6 × 80.5 × 21 | filament | — | — |
| — | Tools | Your SOLDR.pro Deluxe kit (iron, flux, tweezers, microscope) | — | have it | — | — |

**Rough total: ~€150–175 before shipping**, of which ~€30–50 is the core board (estimate) and €27 the screen.
Most small parts come from one Electrokit order (items 5, 6, 9, 10, 12–15).
**Not needed:** a charger module (the core board charges: no small module was safe for a 1500 mAh cell) or the dev board
(optional, only to develop software before the core board arrives).

## Earlier option: dev board for software tests

## 1. Now: the test board (to measure the emulators' real speed)

| What | Pick | Price | Stock | Link |
|---|---|---|---|---|
| **Dev board** | Waveshare **ESP32-P4-NANO, Basic Kit** (board + small speaker). Waveshare says it now uses the **ESP32-P4NRW32X**, the same chip revision as our board | €18.68 (VAT/shipping not shown) | **In stock** | [ElectroPeak](https://electropeak.com/catalog/product/view/_ignore_category/1/id/6118/s/waveshare-esp32-p4-nano-development-board/) |
| same, from the maker | Basic Kit | from US$19.99 + shipping from China | not shown | [Waveshare](https://www.waveshare.com/esp32-p4-nano.htm) |
| same, EU shop | Basic Kit | €21.31 incl. VAT | **Pre-order** (10–20 days), no shipping 19 Dec–6 Jan | [OpenELAB](https://openelab.io/products/waveshare-esp32-p4-nano-development-board) |
| Cable | USB-C **data** cable (not charge-only), if you don't have one | — | — | any shop |
| Card | Any microSD card you already have | — | — | — |

Not needed yet: the kits with a camera, PoE or the 10.1" screen.

Board documentation: [Waveshare wiki](https://www.waveshare.com/wiki/ESP32-P4-NANO).

## 2. Later: the screen (to bring it up on the test board)

| What | Pick | Price | Link |
|---|---|---|---|
| **Screen** | Newhaven **NHD-3.5-640480EF-MSXP**, 3.5" 640 × 480 IPS, MIPI-DSI | US$27.05, 90 in stock | [DigiKey](https://www.digikey.com/en/products/detail/newhaven-display-intl/NHD-3-5-640480EF-MSXP/21705255) · [datasheet](https://newhavendisplay.com/content/specs/NHD-3.5-640480EF-MSXP.pdf) |
| Adapter | Small board from the dev board's 15-pin DSI connector to the panel's 40-pin FPC, with the backlight driver | to design | — |

## 3. Later: the Pocket's own parts (for the first real board)

| What | Pick | Price | Link |
|---|---|---|---|
| Battery | LiPo 103450, 2000 mAh, PH2.0 plug, with protection | €8.10 excl. VAT | [Ampul](https://www.ampul.eu/en/battery/4599-li-pol-battery-2000mah-37v-103450-ph20-2pin) |
| Battery, thinner option | LiPo 803450, 1500 mAh | €8.12 | [Ampul](https://www.ampul.eu/en/battery/4157-li-pol-battery-1500mah-37v-803450) |
| Cartridge slot | 32-pin GB/GBC/GBA slot (GBA SP replacement part) | US$6.49 | [Hand Held Legend](https://handheldlegend.com/products/game-boy-cartridge-slot) |
| Button pads | Game Boy Pocket-size silicone pads (D-pad, A/B) | US$2.79 | [Hand Held Legend](https://handheldlegend.com/products/game-boy-pocket-silicone-button-pads) |
| Start/Select pad | Game Boy Pocket-size | US$3.14 | [Retromodding](https://retromodding.com/products/game-boy-pocket-start-select-silicone-pad) |
| Buttons | Game Boy Pocket-size button set | US$2.35 | [Retromodding](https://retromodding.com/products/game-boy-pocket-buttons) |
| Board + chips | Main board made and assembled by JLCPCB, chips from LCSC (list in [kicad/](kicad/)) | €25–40 est. for 5 | [JLCPCB](https://jlcpcb.com/) · [LCSC](https://www.lcsc.com/) |
| Shell | 3D-printed on your Bambu Lab A1 mini (fits its 180 mm bed) | filament only | — |

Main chips to look up at LCSC when the board is ordered: ESP32-P4NRW32X ([LCSC C22387510](https://www.lcsc.com/product-detail/C22387510.html), often out of stock),
W25Q128JVSIQ, TLV62569DBVR, BQ24074RGTR, TPS63001DRCR, MAX17048G+T10, TLV75530PDBVR, TPS61165DBVR, SN74LVC8T245PWR (×4),
SN74LVC1T45DBVR, MT3608, PCAL6416APWR, MAX98357AETE+T, USBLC6-2SC6.
