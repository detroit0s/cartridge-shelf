# Cartridge Pocket mini: shopping list

Prices and stock as seen on 2026-12-20; check before ordering. Nothing here has been ordered.

## Hand-wired prototype (P1): shopping list by shop (prices confirmed 2026-12-20)

Every price below was read from the product page on 2026-12-20; shipping is the rate to Germany (other EU countries
can differ). Exchange rates: ECB, 18 Dec 2026 (1 € = 1.0704 US$ = 24.5 CZK). Nothing has been ordered.

| # | Shop | What to order | Qty | Price | Shipping to DE |
|---|---|---|---|---|---|
| 1 | [JLCPCB](https://jlcpcb.com/) | Core board, 4 layers, lead-free HASL: 5 made, **2 assembled** (`coreboard/ORDERING.md`) | 1 order | boards **US$13.10** (ENIG US$25.10); assembly **~US$85–100, estimate** (shown only after uploading the files) | US$5.50 EuroPacket (US$22.58 DHL) |
| 2 | [Waveshare](https://www.waveshare.com/esp32-p4-module.htm) | ESP32-P4-Module, 16 MB, no IPEX (limit 1 per order) | 1 | **US$11.49** | shown only at checkout |
| 3 | [DigiKey.de](https://www.digikey.de/en/products/detail/newhaven-display-intl/NHD-3-5-640480EF-MSXP/21705255) | Newhaven NHD-3.5-640480EF-MSXP screen | 1 | **€29.58** incl. VAT | €25 (free from €75) |
| | [DigiKey.de](https://www.digikey.de/en/products/detail/same-sky-formerly-cui-devices/CMS-2003-058SP/21284723) | Same Sky CMS-2003-058SP speaker, 20 mm | 1 | **€2.64** | (same order) |
| 4 | [Silent Modding](https://www.silentmodding.com/en/game-boy-classic-cartridge-reader.html) | Cartridge port, Game Boy Classic (DMG-01) | 1 | **€9.99** | €6.95 |
| 5 | [Reichelt](https://www.reichelt.de/de/de/shop/produkt/kurzhubtaster_printmontage_1_schliesser_6_x_6_x_4_3_mm-360041) | Push button DTS-61K, 6 × 6 × 4.3 mm | 10 | **€2.50** | €5.95 for the Reichelt order |
| | [Reichelt](https://www.reichelt.de/de/de/shop/produkt/kurzhubtaster_printmontage_1_schliesser_6_x_6_x_5_mm-360051) | Push button DTSA-62K, **right-angle** (confirmed in its datasheet) | 2 | **€0.50** | |
| | [Reichelt](https://www.reichelt.de/de/de/shop/produkt/schiebeschalter_1x_um_stehend_print_rm_2_54-112178) | Slide switch ESP1010 (power + cartridge type) | 2 | **€1.40** | |
| | [Reichelt](https://www.reichelt.de/de/de/shop/produkt/lochrasterplatine_hartpapier_50x100mm-8268) | Perfboard 50 × 100 mm | 1 | **€1.32** | |
| | [Reichelt](https://www.reichelt.de/de/de/shop/produkt/jst_-_stiftleiste_gerade_1x2-polig_-_ph-185049) | JST B2B-PH-K-S battery socket | 3 | **€0.42** (€0.14 each) | |
| 6 | [Eckstein](https://eckstein-shop.de/AdafruitI2S3WClassDAmplifierBreakout-MAX98357AEN) | Adafruit MAX98357A speaker amp | 1 | **€7.95** | €7.35 for the Eckstein order |
| | Eckstein | Pololu usb07b USB-C breakout (search "Pololu 3411" on Eckstein) | 1 | **€4.70** | |
| 7 | [BerryBase](https://www.berrybase.de/kupferlitze-isoliert-awg-30-8-farbig-280m-rolle) | AWG 30 wire, 8 colours, 280 m | 1 | **€6.20** | €4.95 (€9.90 other EU) |
| 8 | [Ampul](https://www.ampul.eu/en/battery/4157-li-pol-battery-1500mah-37v-803450) (CZ) | LiPo 803450 1500 mAh, protection, bare wires (solder to the board) | 1 | **€9.22** incl. VAT (225 Kč) | from €5.02 |

**Totals (Germany):**
- Parts: about **€87** + shipping about **€55** + Waveshare shipping = about **€142 + Waveshare shipping**.
- Core board order: about **€90–110** (boards US$13.10 + shipping US$5.50 confirmed; assembly estimated).
- **Overall: about €235–260.**

**Dropped after checking:**
- **Retromodding button tops:** US$2.49, but shipping to Germany is US$50.71 (UPS) plus import VAT. Print your own
  button tops on the A1 mini instead (the push buttons work without them), or buy them later with other parts.
- **Electrokit battery:** it can't be delivered to Germany. Ampul is the battery shop.
- **Pololu direct:** Eckstein sells the same USB-C board, in the same parcel as the amp.

**Screen shops compared (2026-12-20, delivered to Germany):** RS Components DE €53.51 (€35.72 + €17.79 shipping),
DigiKey.de €54.58, Mouser DE ~€65 with VAT, Newhaven's US store ~€60–85 with import VAT (estimate). Farnell, Arrow,
Reichelt and Conrad don't carry it. DigiKey stays the choice: the speaker comes in the same parcel (€57.22 for both).
RS only wins if more parts go there (its shipping drops to €8.95 net from €50 net).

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
