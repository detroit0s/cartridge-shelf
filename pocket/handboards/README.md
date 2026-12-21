# Prototype hand-soldered boards (ordered bare with the core board)

| Board | Size | What | Files |
|---|---|---|---|
| `pocket_usbc.kicad_pcb` | 20.4 × 14.2 mm, 2 layers | USB-C socket (Kinghelm KH-TYPE-C-W-16P-T, all through-hole) + two 5.1k CC resistors (R1 top, R2 bottom). Pads: 5V, D+, D−, G (2.54 mm), wired to the core board's J3. Same size and pad row as the Adafruit 4090 it replaces | `fab/pocket_usbc_gerbers.zip` |
| `pocket_perfboard.kicad_pcb` | 74 × 34 mm, 2 layers | 2.54 mm grid of 352 separate plated holes + 4 M2 holes: the button board, already the right size | `fab/pocket_perfboard_gerbers.zip` |

Both are made by scripts (KiCad's Python, from this folder): `tools/make_usbc.py`, `tools/make_perfboard.py`.
Checked with KiCad's DRC: 0 errors, all connected. The USB-C land pattern comes from the maker's EasyEDA footprint
(holes 0.4 mm on 0.85 mm, rows 1.35 mm apart; shell legs in plated 0.7 mm slots).

ESD protection for the USB data lines is on the core board (SRV05-4), next to its USB pads.
