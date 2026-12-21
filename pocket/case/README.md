# Prototype (P1) case: printable files

Made by `tools/make_case.py` from the same sizes as the 3D model (prototype version): 80.5 × 127.6 × 21 mm,
two halves joined by 4 screws. The script checks every part against every board, module and part inside
(the list is in the script); the current files have **no overlaps**, and no button rubs on the shell.

| Folder | For |
|---|---|
| `stl/fdm_a1mini/` | Bambu A1 mini (0.4 mm nozzle): 0.3 mm gap round the buttons, 1.7 mm screw pilots |
| `stl/resin/` | A resin printer or a print service: 0.2 mm gaps, 1.6 mm pilots |

Each folder has 11 files, already turned the right way for printing (flat side on the plate):

| File | What | Size (mm) |
|---|---|---|
| `pocket_p1_front_shell.stl` | Front half: screen opening, button holes, speaker holes, panel stops, alignment lip | 80.5 × 127.6 × 12 |
| `pocket_p1_back_shell.stl` | Back half: screw holes, cartridge-type switch pocket and lever slot, USB board posts | 80.5 × 127.6 × 10.5 |
| `pocket_p1_btn_*.stl` (8) | D-pad, A, B, Start, Select, Menu, L, R | small |
| `pocket_p1_lens.stl` | Screen cover, 1 mm (resin: print in clear; FDM: better a 1 mm clear acrylic sheet cut to 77.8 × 67.2 mm) | 77.8 × 67.2 × 1 |

Everything fits the A1 mini's 180 × 180 mm plate as one part each, no splitting.

## Printing

- **A1 mini:** PLA or PETG, 0.2 mm layers, 3 walls, 15–20 % infill, no supports needed (the openings in the side
  walls are short bridges). About 50 g of filament for everything.
- **Resin:** any standard resin. Total volume 39 cm³ without the lens (44 cm³ with it), handy for a print-service
  quote. The parts are solid, so no drain holes are needed.

## Assembly

1. Screws: **4 × M2 × 14** self-tapping (or M2 heat-set inserts: open the 4 pilot holes in the front half to 3.2 mm),
   plus **2 × M2 × 6** to hold the USB-C board on its posts.
2. The buttons drop into the front half from the inside; the wide base of each one stops it falling out.
3. The screen goes face-down onto the lens, between the panel stops; foam tape behind it.
4. The power switch and the cartridge-type switch (both C&K OS102011) sit in their printed holders, lever out through
   the slots; a drop of glue holds them.

## Before printing: check against the real parts

These come from datasheets and the 3D model, not yet from parts in hand. A test print of the two halves is cheap:
check the USB-C opening, the microSD slot, the cartridge opening and both switch slots with the real parts before
printing the final set.
