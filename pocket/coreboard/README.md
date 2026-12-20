# Pocket prototype core board (KiCad 10), v0.1

The one ordered board of the hand-wired prototype. Open `pocket_coreboard.kicad_pro` in KiCad 10;
`pocket_coreboard.pdf` is the schematic as a PDF. The 3D model page ("Hand-wired prototype") shows this board part
by part (`../model/core_layout.js`).

Status: **routed.** 122 parts, 77.1 × 57 mm, 4 layers. ERC 0 errors; DRC 0 unconnected, and the only 2 errors are
the microSD socket's shell pads at the board edge, where the card slot has to open (intended).

| Layer | Use |
|---|---|
| Front (F.Cu) | Every machine-assembled part, in the 2.4 mm between the board and the screen; tracks |
| Inner 1 | Solid ground plane, no tracks |
| Inner 2 | Tracks, with the 3.3 V supply filled into the space left |
| Back (B.Cu) | Hand-soldered parts: Waveshare ESP32-P4-Module, cartridge slot, microSD socket, cartridge-type switch, battery socket; tracks |

- **Circuits:** the same datasheet-checked ones as the final Pocket (`../kicad`), with the bare ESP32-P4 replaced by
  the Waveshare module. Charging is set to 500 mA for the 1500 mAh battery.
- **Module pin table** from Waveshare's schematic V1.1 (`tools/module_pins.json`); **footprint** from their
  land-pattern drawing (88 pads, 1.0 mm). **CHECK** the pin-1 corner on the real module before soldering.
- **Slot footprint** from [Gekkio/gb-hardware](https://github.com/Gekkio/gb-hardware) (CC BY 4.0, Joonas Javanainen).
- **Still to check with real parts:** the screen FPC's contact side, the module's height (3 mm assumed), and the
  slot's body against the case.
- **Cartridge-type switch (SW3):** on the prototype it is not soldered onto the board: it sits in a pocket on the back
  shell with its lever through a slot ("GB 5V | GBA 3.3V"), wired to SW3's three holes (left, middle, right to the
  switch's left, middle, right pins). It still drives the hardware 5 V lock.
- Routed with Freerouting 2.6.0 (autorouter), then a few edge fixes by script.

## Files and regenerating

- `tools/gen_core.py`: the schematic. `tools/place_core.py`: builds an **unrouted** board from the netlist.
  Re-running it **throws away the routing**: after changing the schematic, update the routed board in KiCad
  (Tools → Update PCB from Schematic) instead.
- `tools/export_layout.py`: writes the part positions for the 3D model.
- `tools/check_footprints.py`: lists any missing footprint.
