# Main board schematic (KiCad 10)

Open `cartridge_mainboard.kicad_pro` in KiCad 10. `cartridge_mainboard.pdf` is the same schematic as a PDF.

Status: **first draft, generated.** Every chip from [../MAINBOARD.md](../MAINBOARD.md) is placed with all its
pins assigned, and KiCad's electrical rules check (ERC) reports **0 errors**. It is not ready for layout:

- **Sheets:** CM5 module, Power, Audio, Controls, and Display/microSD/top board/debug.
- **Connections use net labels**, one per pin, instead of drawn wires. They are electrically complete but not pretty;
  tidy the sheets by hand once the circuits are final.
- **Values marked `CHECK`** in a part's Description field still need to be confirmed against the datasheet:
  the TPS61089 frequency, compensation, current limit and feedback reference; the BQ25895 ILIM and TS values;
  the MAX98357A SD_MODE threshold; and the MAX17048 pinout.
- **Two footprints are still missing**, both our own parts: `Cartridge:MembraneButton_D8mm` (gold pad under a
  silicone dome) and `Cartridge:Thumbstick_Hall` (depends on the stick module chosen).
- **Not drawn yet:** the top board (USB-C, 3.5 mm jack, LEDs) and the two rear shoulder boards.

## Regenerating

The `.kicad_sch` files are written by `tools/gen_schematic.py`. Edit the script, not the sheets (until we switch to
editing by hand in KiCad). It needs Raspberry Pi's "CM5 IO Board, revision 2, KiCAD files" unpacked somewhere:

```
"%LOCALAPPDATA%\Programs\KiCad\10.0\bin\python.exe" tools\gen_schematic.py <path-to-unpacked-cm5io-files>
"%LOCALAPPDATA%\Programs\KiCad\10.0\bin\kicad-cli.exe" sch erc cartridge_mainboard.kicad_sch
"%LOCALAPPDATA%\Programs\KiCad\10.0\bin\python.exe" tools\check_footprints.py
```

## Sources

- `Cartridge.kicad_sym` contains the **ComputeModule5-CM5** and **RT9742GGJ5** symbols copied from Raspberry Pi's
  CM5 IO board design files, plus our own MAX17048 and Thumbstick symbols.
- `CM5IO.pretty` is Raspberry Pi's footprint library from the same files (CM5 sockets, 22-pin display FPC, microSD).
- The CM5 display, microSD and USB wiring follows the CM5 IO board (rev 2).
