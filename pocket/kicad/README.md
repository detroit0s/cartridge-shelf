# Pocket mini main board schematic (KiCad 10), v0.1

Open `pocket_mainboard.kicad_pro` in KiCad 10. `pocket_mainboard.pdf` is the same schematic as a PDF.

Status: **draft, generated.** 203 parts, every chip has all its pins assigned, and KiCad's electrical rules check
(ERC) reports **0 errors** (4 harmless warnings: unused translator inputs tied to ground, the amp's ground pad).
It is not ready for layout. See [../POCKET.md](../POCKET.md#main-board-schematic-v01) for what each sheet does.

| Sheet | What |
|---|---|
| ESP32-P4 | ESP32-P4NRW32**X**, 16 MB flash, 40 MHz crystal, 1.1 V core converter (TLV62569), reset/boot, USB |
| Power | USB-C, BQ24074 charger with power path, TPS63001 3.3 V buck-boost, MAX17048 fuel gauge, power slider |
| Display | Newhaven NHD-3.5-640480EF-MSXP 40-pin FPC (real pinout), TLV75530 3.0 V panel supply, TPS61165 backlight |
| Cartridge slot | 32-pin GB/GBC/GBA slot, 4 × SN74LVC8T245 + 1 × SN74LVC1T45 translators, 5 V / 3.3 V slot power with interlock |
| Audio and controls | MAX98357A speaker amp, PCAL6416A button expander, buttons, shoulder connectors, microSD |

- **Connections use net labels**, one per pin, instead of drawn wires: complete but not pretty.
- **Values were checked against the datasheets** on 2026-12-20 (charger, gauge, translators, converters, amp, crystal).
  Two `CHECK` notes remain, both needing the real parts: the screen FPC's contact side and the notch switch position.
- **Screen pinout** comes from the Newhaven datasheet's mechanical drawing (Rev 4); check the FPC contact side at layout.
- **Footprints** (`Pocket.pretty`): ESP32-P4 QFN104 from [espressif/kicad-libraries](https://github.com/espressif/kicad-libraries)
  (CC-BY-SA 4.0); the 32-pin Game Boy slot from [Gekkio/gb-hardware](https://github.com/Gekkio/gb-hardware) GB-BRK-SLOT-A
  (CC BY 4.0, Joonas Javanainen), pin order checked against his design; our own round and oval button contacts.
- Library warnings in ERC go away once KiCad has been opened once (it sets up its global library tables).

## Board (not routed yet)

`pocket_mainboard.kicad_pcb`: 4 layers, 77.1 × 124.2 mm, all 203 parts placed by `tools/place_pcb.py` from the netlist,
positions taken from the 3D model. Front: processor, flash, crystal and core regulator under the screen, screen
connector, button contacts, Menu, speaker and shoulder pads. Back: cartridge slot (its two outer pegs notch the board
edges), level translators, power, USB-C and microSD. Design rules: JLCPCB 4-layer (0.09 mm track and gap, 0.2 mm vias).
DRC shows only the USB-C, microSD and power slider at the board edge, as intended.

To check with real parts: the slot's body height and outer pegs against the case, the boot/reset buttons' height
under the screen (2.4 mm of room).

## Regenerating

Edit the scripts, not the sheets:

```
"%LOCALAPPDATA%\Programs\KiCad\10.0\bin\python.exe" tools\gen_schematic.py
"%LOCALAPPDATA%\Programs\KiCad\10.0\bin\kicad-cli.exe" sch erc pocket_mainboard.kicad_sch
"%LOCALAPPDATA%\Programs\KiCad\10.0\bin\kicad-cli.exe" sch export pdf -o pocket_mainboard.pdf pocket_mainboard.kicad_sch
"%LOCALAPPDATA%\Programs\KiCad\10.0\bin\kicad-cli.exe" sch export netlist --format kicadsexpr -o pocket.net pocket_mainboard.kicad_sch
"%LOCALAPPDATA%\Programs\KiCad\10.0\bin\python.exe" tools\place_pcb.py pocket.net
```

Re-running `place_pcb.py` rebuilds the board from scratch: once tracks are drawn, edit the board in KiCad instead.

- `tools/gen_schematic.py`: every sheet. It reuses the writer from the CM5 handheld (`pi/handheld/kicad/tools/kicad_writer.py`).
- `tools/p4.py`: the ESP32-P4 symbol, its supply wiring and the GPIO map.
- `tools/esp32p4_pins.csv`: the chip's 105 pads, from Espressif's ESP32-P4 datasheet (pre-release v0.7) and schematic checklist.
- `Pocket.kicad_sym`: our own symbols (ESP32-P4, cartridge slot, MAX17048, SN74LVC1T45, TLV62569).
