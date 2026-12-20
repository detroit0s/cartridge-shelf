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
- **Values marked `CHECK`** in a part's Description field still need confirming against datasheets.
- **Screen pinout** comes from the Newhaven datasheet's mechanical drawing (Rev 4); check the FPC contact side at layout.
- **Footprints still to draw** (our own parts): `Pocket:Cartridge_Slot_32P_P1.5mm`, `Pocket:Cartridge_Notch_Switch`,
  `Pocket:MembraneButton_D8mm`, `Pocket:MembraneButton_Oval_8x4mm`. The ESP32-P4 footprint name is a guess.
- Library warnings in ERC go away once KiCad has been opened once (it sets up its global library tables).

## Regenerating

Edit the scripts, not the sheets:

```
"%LOCALAPPDATA%\Programs\KiCad\10.0\bin\python.exe" tools\gen_schematic.py
"%LOCALAPPDATA%\Programs\KiCad\10.0\bin\kicad-cli.exe" sch erc pocket_mainboard.kicad_sch
"%LOCALAPPDATA%\Programs\KiCad\10.0\bin\kicad-cli.exe" sch export pdf -o pocket_mainboard.pdf pocket_mainboard.kicad_sch
```

- `tools/gen_schematic.py`: every sheet. It reuses the writer from the CM5 handheld (`pi/handheld/kicad/tools/kicad_writer.py`).
- `tools/p4.py`: the ESP32-P4 symbol, its supply wiring and the GPIO map.
- `tools/esp32p4_pins.csv`: the chip's 105 pads, from Espressif's ESP32-P4 datasheet (pre-release v0.7) and schematic checklist.
- `Pocket.kicad_sym`: our own symbols (ESP32-P4, cartridge slot, MAX17048, SN74LVC1T45, TLV62569).
