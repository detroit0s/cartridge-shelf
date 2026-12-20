# Cartridge Pocket mini: shopping list

Prices and stock as seen on 2026-12-20; check before ordering. Nothing here has been ordered.

## Hand-wired prototype (P1): shopping list by shop

For the current design: core board v0.1 (routed, order files in `coreboard/fab/`), the cartridge-type switch in the
back shell. Prices checked 2026-12-20 unless marked "est."; nothing has been ordered.

| # | Shop | What to order | Qty | Price | Link |
|---|---|---|---|---|---|
| 1 | **JLCPCB** | Core board: 5 made, 2 assembled (follow `coreboard/ORDERING.md`) | 1 order | ~$70–105 incl. shipping (est.) | [jlcpcb.com](https://jlcpcb.com/) |
| 2 | **Waveshare** | ESP32-P4-Module, 16 MB flash, no IPEX | 1 | US$11.49–12.49 + shipping | [Waveshare](https://www.waveshare.com/esp32-p4-module.htm) |
| 3 | **DigiKey** | Newhaven NHD-3.5-640480EF-MSXP screen | 1 | US$27.05 | [DigiKey](https://www.digikey.com/en/products/detail/newhaven-display-intl/NHD-3-5-640480EF-MSXP/21705255) |
| | | Same Sky CMS-2003-058SP speaker, 20 mm, 8 Ω | 1 | €2.64 | [DigiKey.de](https://www.digikey.de/en/products/detail/same-sky-formerly-cui-devices/CMS-2003-058SP/21284723) |
| 4 | **Silent Modding** | Cartridge port for Game Boy Classic (DMG-01) | 1 | €9.99 | [Silent Modding](https://www.silentmodding.com/en/game-boy-classic-cartridge-reader.html) |
| 5 | **Reichelt** | Push button DTS-61K, 6 × 6 × 4.3 mm | 10 | €2.50 | [Reichelt](https://www.reichelt.de/de/de/shop/produkt/kurzhubtaster_printmontage_1_schliesser_6_x_6_x_4_3_mm-360041) |
| | | Push button DTSA-62K (shoulders; check it is right-angle) | 2 | €0.50 | [Reichelt](https://www.reichelt.de/de/de/shop/produkt/kurzhubtaster_printmontage_1_schliesser_6_x_6_x_5_mm-360051) |
| | | Slide switch ESP1010 SPDT (power + cartridge type) | 2 | €1.40 | [Reichelt](https://www.reichelt.de/de/de/shop/produkt/schiebeschalter_1x_um_stehend_print_rm_2_54-112178) |
| | | Perfboard H25PR050, 50 × 100 mm (cut to 74 × 34) | 1 | €1.32 | [Reichelt](https://www.reichelt.de/de/de/shop/produkt/lochrasterplatine_hartpapier_50x100mm-8268) |
| | | JST B2B-PH-K-S battery socket (take 2–3) | 2–3 | €0.14 each | [Reichelt](https://www.reichelt.de/de/de/shop/produkt/jst_-_stiftleiste_gerade_1x2-polig_-_ph-185049) |
| 6 | **Eckstein** | Adafruit MAX98357A speaker amp (3006) | 1 | €7.95 | [Eckstein](https://eckstein-shop.de/AdafruitI2S3WClassDAmplifierBreakout-MAX98357AEN) |
| 7 | **BerryBase** | AWG 30 wire, 8 colours, 280 m | 1 | €6.20 | [BerryBase](https://www.berrybase.de/kupferlitze-isoliert-awg-30-8-farbig-280m-rolle) |
| 8 | **Ampul** (CZ) | LiPo 803450 1500 mAh with protection, bare wires (solder straight to the board) | 1 | ~€9.18 (in CZK) | [Ampul](https://www.ampul.eu/en/battery/4157-li-pol-battery-1500mah-37v-803450) |
| 9 | **Pololu** | usb07b USB-C breakout (#3411) | 1 | US$3.95 + shipping | [Pololu](https://www.pololu.com/product/3411) |
| 10 | **Retromodding** | Game Boy Pocket button tops (price not confirmed) | 1 | ~US$2.35 | [Retromodding](https://retromodding.com/products/game-boy-pocket-buttons) |
| — | You have | Shell printed on your Bambu Lab A1 mini (21 mm prototype back); SOLDR.pro kit | — | — | — |

**Rough total: about €195–250** = core board order ~€65–95 + parts ~€90 + shipping from the other shops (~€40–65,
est.; Reichelt €5.95, Eckstein €5.20, BerryBase €4.95–9.90 checked, the rest not).
Reused in the final Pocket: screen, slot, speaker, button tops.

**Swaps if you want fewer shops:** the battery from Electrokit (149 SEK, with plug) instead of Ampul; the button
tops can wait (the push buttons work without them).

**Not needed:** ribbon cable (the slot solders onto the core board), a charger module (on the core board), the dev
board (optional, only for software before the core board arrives).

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
