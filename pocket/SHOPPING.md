# Cartridge Pocket mini: shopping list

Prices and stock as seen on 2026-12-20; check before ordering. Nothing here has been ordered.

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
