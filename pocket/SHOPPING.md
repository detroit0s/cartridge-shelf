# Cartridge Pocket mini: shopping list

Prices and stock as seen on 2026-12-20; check before ordering. Nothing here has been ordered.

## Hand-wired prototype (P1): what to buy

For the current design (core board v0.1, 3D model page "Hand-wired prototype"). Nothing here has been ordered.
**UNVERIFIED** = not confirmed on the shop's page; "est." = my estimate.

### 1. Ordered and machine-assembled (JLCPCB)

| Item | What | Price | Where |
|---|---|---|---|
| **Core board** | Our board, 77.1 × 57 mm, 4 layers: 5 boards made, 2 assembled with all 122 machine parts (screen connector + supplies, charger, gauge, 3.3 V, 5 V, translators, expander, microSD, boot/reset). Files still to make (tracks are being routed) | ~$70–105 incl. shipping (est.) | [JLCPCB](https://jlcpcb.com/) |

### 2. Parts you solder or wire yourself

| # | Part | Product | Size (mm) | Qty | Price | Where |
|---|---|---|---|---|---|---|
| 1 | Brain | **Waveshare ESP32-P4-Module** (16 MB, no IPEX) | 25 × 25 | 1 | US$11.49–12.49 | [Waveshare](https://www.waveshare.com/esp32-p4-module.htm) |
| 2 | Screen | **Newhaven NHD-3.5-640480EF-MSXP**, 3.5" 640 × 480 | 76.9 × 63.9 × 3.2 | 1 | US$27.05 | [DigiKey](https://www.digikey.com/en/products/detail/newhaven-display-intl/NHD-3-5-640480EF-MSXP/21705255) |
| 3 | Cartridge slot | **Silent Modding cartridge port, Game Boy Classic (DMG-01)** | UNVERIFIED | 1 | €9.99 | [Silent Modding](https://www.silentmodding.com/en/game-boy-classic-cartridge-reader.html) |
| 4 | Battery | **LiPo 3.7 V 1500 mAh, JST-PH plug**, protection (check wire order before plugging in) | 50 × 35 × 8 | 1 | 149 SEK (~€13) | [Electrokit](https://www.electrokit.com/en/batteri-lipo-3.7v-1500mah) |
| 5 | Battery socket | **JST B2B-PH-K-S**, 2-pin PH through-hole header (on the back of the core board) | — | 1 | ~€0.20 (est.) | LCSC / DigiKey (not checked) |
| 6 | Speaker amp | **Adafruit MAX98357A** (3006) | 19.4 × 17.8 × 3 | 1 | 89 SEK (~€7.7) | [Electrokit](https://www.electrokit.com/en/forstarkare-klass-d-3w-mono-i2s) |
| 7 | Speaker | **Same Sky CMS-2003-058SP**, 20 mm, 8 Ω | Ø20 × 3 | 1 | €2.64 | [DigiKey.de](https://www.digikey.de/en/products/detail/same-sky-formerly-cui-devices/CMS-2003-058SP/21284723) |
| 8 | USB-C | **Pololu usb07b** breakout (#3411) | 20.3 × 12.7 | 1 | US$3.95 | [Pololu](https://www.pololu.com/product/3411) |
| 9 | Face buttons | **Push button 6 × 6 × 4.3** (D-pad ×4, A, B, Start, Select, Menu) | 6 × 6 × 4.3 | 9 (buy 10) | 1.25 SEK each | [Electrokit](https://www.electrokit.com/en/tryckknapp-pcb-6x6x4.3mm-svart) |
| 10 | Shoulders | **Right-angle push button 6 × 6 × 4.3** (L, R) | 6 × 6 × 4.3 | 2 | 1.25 SEK each | [Electrokit](https://www.electrokit.com/en/tryckknapp-pcb-6x6x1mm-vinklad-svart) |
| 11 | Button tops | **Game Boy Pocket button set** | — | 1 | US$2.35 UNVERIFIED | [Retromodding](https://retromodding.com/products/game-boy-pocket-buttons) |
| 12 | Switches | **Slide switch SPDT 2.54 mm**: power + cartridge type (GB / GBA, mounted in the back shell and wired) | 10 × 6.5 × 2.5 | 2 | 11 SEK each | [Electrokit](https://www.electrokit.com/en/skjutomkopplare-1-pol-on-on-pcb-2.54mm-bla) |
| 13 | Perfboard | **FR2 100 × 160 mm**, cut to 74 × 34 for the buttons | 1.6 thick | 1 | 69 SEK (~€6) | [Electrokit](https://www.electrokit.com/en/experimentkort-fr2-1-hal-100x160mm) |
| 14 | Wire | **30 AWG silicone, 15 m**: black, red + one colour | Ø0.8 | 3 | 89 SEK each | [Electrokit](https://www.electrokit.com/en/kopplingstrad-awg30-silikon-15m-svart) |
| — | Shell | Printed on your A1 mini (prototype back 21 mm) | 127.6 × 80.5 × 21 | — | filament | — |
| — | Tools | Your SOLDR.pro Deluxe kit | — | — | have it | — |

### 3. Euro shops for the small parts (instead of Electrokit, checked 2026-12-20)

Same parts in euros, from two German shops. Prices incl. 19 % VAT; shipping is the rate to Germany (check yours at checkout).

| Item | Shop | Product | Qty | Price | Link |
|---|---|---|---|---|---|
| Face buttons | Reichelt | DIPTRONICS DTS-61K, 6 × 6 × 4.3 mm | 10 | €2.50 | [Reichelt](https://www.reichelt.de/de/de/shop/produkt/kurzhubtaster_printmontage_1_schliesser_6_x_6_x_4_3_mm-360041) |
| Shoulders | Reichelt | DIPTRONICS DTSA-62K, 6 × 6 (angled series; the page says "stehend", **check the datasheet tab** that it is right-angle) | 2 | €0.50 | [Reichelt](https://www.reichelt.de/de/de/shop/produkt/kurzhubtaster_printmontage_1_schliesser_6_x_6_x_5_mm-360051) |
| Switches | Reichelt | EXCEL CELL ESP1010 SPDT, 2.54 mm, 10 × 2.5 × 6.5 mm | 2 | €1.40 | [Reichelt](https://www.reichelt.de/de/de/shop/produkt/schiebeschalter_1x_um_stehend_print_rm_2_54-112178) |
| Perfboard | Reichelt | H25PR050, 50 × 100 mm, single-sided (cut to 74 × 34) | 1 | €1.32 | [Reichelt](https://www.reichelt.de/de/de/shop/produkt/lochrasterplatine_hartpapier_50x100mm-8268) |
| Battery socket | Reichelt | JST B2B-PH-K-S, 2-pin (take 2–3 spares) | 1–3 | €0.14 each | [Reichelt](https://www.reichelt.de/de/de/shop/produkt/jst_-_stiftleiste_gerade_1x2-polig_-_ph-185049) |
| Speaker amp | Eckstein | Adafruit MAX98357A (3006), in stock (the page said "not available in your country" to our checker abroad; check in the cart) | 1 | €7.95 | [Eckstein](https://eckstein-shop.de/AdafruitI2S3WClassDAmplifierBreakout-MAX98357AEN) |
| Wire | BerryBase | AWG 30 stranded, 8 colours, 280 m (insulation type not stated) | 1 | €6.20 | [BerryBase](https://www.berrybase.de/kupferlitze-isoliert-awg-30-8-farbig-280m-rolle) |

**Basket:** Reichelt €5.86 + €5.95 shipping, Eckstein €7.95 + €5.20 shipping, BerryBase €6.20 + €4.95 shipping (€9.90 to other EU
countries) = **about €36** (vs about €53 + shipping at Electrokit).

**Battery: no euro shop had a fitting one.** No eurozone shop checked (BerryBase, Eckstein, Tinytronics, Kiwi, Reichelt, EXP-Tech) had a
1500 mAh JST-PH cell within 50 × 35 × 8 mm in stock. Two options:
- **Ampul (Czech Republic)**, 803450 1500 mAh with protection, about €9.18 (charged in CZK): [Ampul](https://www.ampul.eu/en/battery/4157-li-pol-battery-1500mah-37v-803450).
  It has bare wires, which is fine here: solder them straight into the battery-socket holes on the core board instead of using a plug.
- **Electrokit (Sweden)**, the 1500 mAh cell with JST-PH plug above, 149 SEK (about €13).

**Totals (rough):** core board order ~€65–95 + parts ~€90–100 (screen €26, module €11, slot €10, battery €13, amp €8, wire €23, rest ~€10)
= **about €155–195 before the parts' shipping**. Most small parts come in one Electrokit order (items 4, 6, 9, 10, 12–14).
Reused later in the final Pocket: screen, slot, battery, speaker, button tops.

**Not needed any more:** the ribbon cable (the slot solders onto the core board), a charger module (on the core board),
the dev board (optional, only for software before the core board arrives).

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
