# Cartridge Pocket mini: shopping list

Prices and stock as seen on 2026-12-20/21; check before ordering. Nothing here has been ordered.

## Hand-wired prototype (P1): the order plan (cheaper version, 2026-12-21)

Nothing has been ordered: you check out each order yourself. Prices are from the product pages on 2026-12-20/21;
the JLCPCB assembly price is an estimate until the files are uploaded.

What changed from the 5-shop plan, with the same features and performance:
- the speaker amp chip (MAX98357A) is now **on the core board**, so no amp module to buy or wire;
- 4 parts on the core board swapped for no-fee JLCPCB parts (Reset/Boot buttons, the 1.8k charge resistor,
  the 5.1 ohm backlight resistor, the USB protection chip): 14 "Extended" part types instead of 17;
- the **USB-C board and the button perfboard are our own boards**, made in the same JLCPCB order
  (bare, you solder them: no extra assembly fee);
- all loose parts come from **LCSC**, shipped in the **same parcel** as the boards.

| Order | Shop | What | Price | Shipping |
|---|---|---|---|---|
| 1 | [JLCPCB](https://jlcpcb.com/) | Core board (5 made, 2 assembled) + USB-C board (5) + perfboard (5). Follow `coreboard/ORDERING.md` | boards US$13.10 + ~US$2 + ~US$2, assembly ~US$75–90 (est.) | one parcel with order 2 |
| 2 | [LCSC](https://www.lcsc.com/) | Loose parts: upload `orders/lcsc_cart.csv` (below) | ~US$16 | combined with order 1 |
| 3 | [Waveshare](https://www.waveshare.com/esp32-p4-module.htm) | ESP32-P4-Module, 16 MB, no IPEX | US$11.49 | at checkout |
| 4 | [Silent Modding](https://www.silentmodding.com/en/game-boy-classic-cartridge-reader.html) | Cartridge port, Game Boy Classic (DMG-01) | €9.99 | €6.95 |
| 5 | [Ampul](https://www.ampul.eu/en/battery/4157-li-pol-battery-1500mah-37v-803450) | LiPo 803450 1500 mAh, bare wires | €9.22 | from €5.02 |
| (screen) | [DigiKey](https://www.digikey.de/) or RS | Newhaven NHD-3.5-640480EF-MSXP | €29.58 | ~€54 delivered either way (2026-12-20) |

**Total without the screen: about €155–175** (estimate; the JLCPCB assembly quote and the combined shipping decide).

### Real quotes in the carts (2026-12-21, delivered to Belgium, nothing ordered yet)

| Order | Items | Shipping | VAT / customs | Total |
|---|---|---|---|---|
| JLCPCB | core board 5 + assembly 2 ($93.90), USB-C board ($2.20), perfboard ($4.00) = $100.10 | Global Standard Direct Line $14.66 (10–12 days) | $40.37 (prepaid) | $155.13, about $145 with the $10 new-user coupon |
| JLCPCB, alternative | same | DHL Express $26.55 (2–4 days) | $26.60 VAT; duty, EU handling fee and DHL fee paid on delivery | $153.25 + fees at the door |
| LCSC | 7 lines, $16.28 (−$0.43) | Global Direct Standard $18.17 | VAT added at checkout | ~$34 + VAT |

Only one JLCPCB coupon applies per order ($10 shipping or $10 assembly). The JLCPCB order uses 0.3 mm via holes
(no extra charge) and the rotation-corrected placement file.

### Combining the JLCPCB and LCSC parcels (LCSC's own rule)

From [LCSC's help page](https://www.lcsc.com/faqs/notice/combine-lcsc-jlcpcb-orders):
1. On JLCPCB, use **LCSC's Hong Kong warehouse as the delivery address** (with your own name). It can't be changed
   after checkout. Use the same account and currency on both sites.
2. Then check out the LCSC cart and choose **combine with the JLCPCB order**.
3. LCSC ships everything together and recalculates the shipping for the total weight; any difference is billed after.
   Import VAT is paid on delivery.

### LCSC order (`orders/lcsc_cart.csv`)

| Qty | LCSC | What | Price (2026-12-21) |
|---|---|---|---|
| 10 | C93157 | Omron B3F-1000 push button, 6 × 6 × 4.3 mm (9 + 1 spare) | US$0.98 |
| 20 | C2837541 | Kinghelm right-angle push button, 6 × 6 mm (shoulders; sold in 20s) | US$0.58 |
| 4 | C221829 | C&K OS102011MS2QN1 slide switch (power + cartridge type, + 2 spare) | ~US$4.22 |
| 2 | C28642279 | Speaker 20 mm, 8 Ω, 1 W (+1 spare): solder 2 wires to its contacts | ~US$1.62 |
| 1 | C6544414 | 30 AWG wire-wrap wire, mixed colours | US$6.58 |
| 2 | C2919653 | Kinghelm USB-C, all through-hole (+1 spare) | ~US$1.60 |
| 100 | C27834 | 5.1k resistor 0805 (2 needed; sold in 100s) | US$0.27 |

The spares bring the order over US$15, which avoids LCSC's US$3 small-order fee for about the same money.
In LCSC's cart use **"BOM tool / Upload BOM"** with the CSV, or add the parts by number.

**The battery:** LCSC has no ready-made JST-PH cable, so the Ampul battery's bare wires are soldered straight to the
core board's battery pads (J4: + and −). Tape the bare ends while you work: a LiPo must never be shorted.

**No longer needed:** DigiKey (except for the screen), Reichelt, Eckstein, BerryBase, Adafruit amp and USB-C boards,
Pololu, Retromodding (print the button tops on the A1 mini), Electrokit (doesn't deliver to Germany).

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
