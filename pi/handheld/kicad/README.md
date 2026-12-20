# Main board schematic (KiCad 10), Compute Module 5 version (v0.5)

Open `cartridge_mainboard.kicad_pro` in KiCad 10. `cartridge_mainboard.pdf` is the same schematic as a PDF.

A **CM5 2GB Lite** (Wi-Fi, no eMMC) plugs into our carrier board, which also holds the microSD slot, the HDMI
link to the Waveshare 5.5" 2K screen, its USB touch link and the fan connector. See [../MAINBOARD.md](../MAINBOARD.md).

Status: **draft, generated.** Every chip is placed with all its pins assigned, and KiCad's electrical rules check
(ERC) reports **0 errors**. It is not ready for layout:

- **Sheets:** CM5 carrier, Power, Audio (with the top board link), and Controls.
- **Connections use net labels**, one per pin, instead of drawn wires. They are electrically complete but not pretty;
  tidy the sheets by hand once the circuits are final.
- **Values marked `CHECK`** in a part's Description field still need to be confirmed against the datasheet:
  the TPS61089 frequency, compensation, current limit and feedback reference; the BQ25895 ILIM and TS values;
  the MAX98357A SD_MODE threshold; the MAX17048 pinout; and on the CM5 sheet the HDMI DDC pull-ups,
  USB_OTG_ID and the HDMI FPC pinout (depends on the flat HDMI cable kit).
- **Two footprints are still missing**, both our own parts: `Cartridge:MembraneButton_D8mm` (gold pad under a
  silicone dome) and `Cartridge:Thumbstick_Hall` (depends on the stick module chosen).
- **Not drawn yet:** the top board (USB-C, 3.5 mm jack, charge LED) and the two rear shoulder boards.
- ERC warnings about libraries go away once KiCad has been opened once (it sets up its global library tables).

## Regenerating

The `.kicad_sch` files are written by `tools/gen_schematic.py`. Edit the script, not the sheets (until we switch to
editing by hand in KiCad):

```
"%LOCALAPPDATA%\Programs\KiCad\10.0\bin\python.exe" tools\gen_schematic.py <path to the CM5 IO board KiCad files>
"%LOCALAPPDATA%\Programs\KiCad\10.0\bin\kicad-cli.exe" sch erc cartridge_mainboard.kicad_sch
"%LOCALAPPDATA%\Programs\KiCad\10.0\bin\python.exe" tools\check_footprints.py
```

`Cartridge.kicad_sym` holds our own MAX17048 and Thumbstick symbols plus the CM5 and RT9742 symbols, and
`CM5IO.pretty` the CM5 and microSD footprints, both copied from Raspberry Pi's CM5 IO board design files.
Everything else comes from KiCad's standard libraries.

The Raspberry Pi 5 version (v0.4) is in git history (commit `59cc0e8`).
