# Ordering the core board from JLCPCB

Files (in `fab/`):

| File | What | Upload where |
|---|---|---|
| `pocket_coreboard_gerbers.zip` | Board drawings: 4 copper layers, masks, paste, silkscreen, outline, drill files | "Add gerber file" |
| `pocket_coreboard_bom.csv` | Parts list: 38 lines, 106 parts, each with its LCSC number | PCB Assembly step, "BOM" |
| `pocket_coreboard_cpl.csv` | Placement: position and rotation of each part (front side) | PCB Assembly step, "CPL" |

## Steps

1. Go to [jlcpcb.com](https://jlcpcb.com/), sign in, click **Order now** and upload `pocket_coreboard_gerbers.zip`.
   The site reads the size (77.1 × 57 mm) and 4 layers by itself. Check the preview shows the board outline and holes.
2. **Board options** (leave the rest at their defaults):
   - Layers **4**, quantity **5**, thickness **1.6 mm**.
   - Surface finish: **ENIG** if the price difference is small (flatter pads, easier for soldering the module's edge
     pads by hand), otherwise HASL lead-free.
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
5. Review the price, then pay. Production is about 3 to 7 days; then shipping.

## What JLCPCB solders and what you solder

- **JLCPCB (front side):** all 106 small parts: screen connector, charger, gauge, 3.3 V and 5 V supplies, backlight,
  level translators, button expander, resistors, capacitors, boot and reset buttons.
- **You (back side):** the Waveshare ESP32-P4-Module, the cartridge slot, the microSD socket, the battery socket;
  the cartridge-type switch goes in the back shell, wired to its three holes (SW3); then the wires to the button perfboard, USB-C breakout, amp module and power switch.

## Notes

- **Extended parts:** about 18 part types are JLCPCB "Extended" parts (~$3 setup each). The price page shows it.
- **Charge LED is red** (a no-fee part); charging current 500 mA, end at ~79 mA.
- The screen's fast signal pairs are routed without impedance control; fine for a prototype at this speed.
- Checked before export: ERC 0 errors, DRC 0 unconnected (only the microSD shell at the edge, intended), board and
  schematic match.
