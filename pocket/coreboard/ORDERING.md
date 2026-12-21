# Ordering the boards from JLCPCB (core board + USB-C board + perfboard)

Files (in `fab/`):

| File | What | Upload where |
|---|---|---|
| `pocket_coreboard_gerbers.zip` | Board drawings: 4 copper layers, masks, paste, silkscreen, outline, drill files | "Add gerber file" |
| `pocket_coreboard_bom.csv` | Parts list: 39 lines, 110 parts, each with its LCSC number | PCB Assembly step, "BOM" |
| `pocket_coreboard_cpl.csv` | Placement: position and rotation of each part (front side) | PCB Assembly step, "CPL" |
| `../handboards/fab/pocket_usbc_gerbers.zip` | The small USB-C board, 2 layers, 20.4 × 14.2 mm (bare: you solder it) | a second "Add gerber file" |
| `../handboards/fab/pocket_perfboard_gerbers.zip` | The button perfboard, 2 layers, 74 × 34 mm (bare) | a third "Add gerber file" |

## Steps

1. Go to [jlcpcb.com](https://jlcpcb.com/), sign in, click **Order now** and upload `pocket_coreboard_gerbers.zip`.
   The site reads the size (77.1 × 57 mm) and 4 layers by itself. Check the preview shows the board outline and holes.
2. **Board options** (leave the rest at their defaults):
   - Layers **4**, quantity **5**, thickness **1.6 mm**. Min via hole: leave the default **0.3mm/(0.4/0.45mm)** (no extra cost).
   - Surface finish: **HASL (with lead)**, the default: easy to hand-solder and the cheapest (lead-free added
     US$11 on 2026-12-21; ENIG more).
   - Layer stack-up: the default one is fine for a prototype.
   - Remove order number: "Specify a location" is free on most orders; leave it otherwise.
3. **PCB Assembly:** switch it on.
   - Type **Economic**, side **Top**, quantity **2**.
   - "Confirm parts placement": **Yes**. JLCPCB's engineers check the rotations before soldering.
4. Upload `pocket_coreboard_bom.csv` and `pocket_coreboard_cpl.csv`, then **Process BOM & CPL**.
   - Every line should find its part. If one is shown out of stock, tell me and I'll pick a replacement.
   - Check the **placement preview**: each part should sit on its pads. Rotation is the usual thing to fix: KiCad and
     JLCPCB sometimes turn ICs differently. Look closely at the chips (U2 to U14, the TSSOP translators and the small
     power chips): the pin-1 dot of the part must match the dot on the board. You can rotate a part in the preview.
5. Add the core board to the cart. Then **Order now** again for each small board: upload its zip, 2 layers, quantity 5,
   1.6 mm, HASL lead-free, **no assembly**, and add it to the cart too.
6. At checkout, to get the LCSC loose parts in the same parcel: use **LCSC's Hong Kong warehouse as the delivery
   address** (see `../SHOPPING.md`), then combine at LCSC's checkout. Otherwise use your own address and order LCSC
   separately.
7. Review the price, then pay. Production is about 3 to 7 days; then shipping.

## What JLCPCB solders and what you solder

- **JLCPCB (front side):** all 110 small parts: screen connector, charger, gauge, 3.3 V and 5 V supplies, backlight,
  speaker amp, level translators, button expander, resistors, capacitors, boot and reset buttons.
- **You (back side):** the Waveshare ESP32-P4-Module, the cartridge slot, the microSD socket, the battery socket;
  the cartridge-type switch goes in the back shell, wired to its three holes (SW3); then the wires to the button perfboard,
  the USB-C board, the speaker (J8, two pads on the front, + and −) and the power switch.
- **The USB-C board:** the connector (16 small pins: use flux and a fine tip) and the two 5.1k resistors, R1 on the top
  and R2 on the bottom, under the connector. Wire its 4 pads (5V, D+, D−, G) to the core board's USB pads (J3).

## Notes

- **Extended parts:** 14 part types are JLCPCB "Extended" parts (~$3 each); the rest are no-fee Basic/Preferred parts.
- **Charge LED is red** (a no-fee part); charging current 494 mA, end at ~78 mA.
- **Speaker amp** runs in left-channel mode (SD_MODE through 100k): the firmware sends the same sound on both channels.
- The screen's fast signal pairs are routed without impedance control; fine for a prototype at this speed.
- Checked before export: ERC 0 errors, DRC 0 unconnected (only the microSD shell at the edge, intended), board and
  schematic match.
