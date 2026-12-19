"""List every footprint used by the schematic and whether it exists (KiCad libs or project libs)."""
import glob, os, re

HERE = os.path.dirname(os.path.abspath(__file__))
PRJ = os.path.dirname(HERE)
KFP = os.path.expandvars(r"%LOCALAPPDATA%\Programs\KiCad\10.0\share\kicad\footprints")

fps = set()
for f in glob.glob(os.path.join(PRJ, "*.kicad_sch")):
    fps |= set(re.findall(r'\(property "Footprint" "([^"]+)"', open(f, encoding="utf-8").read()))
missing = 0
for fp in sorted(fps):
    lib, name = fp.split(":", 1)
    local = os.path.join(PRJ, lib + ".pretty", name + ".kicad_mod")
    path = local if os.path.isdir(os.path.join(PRJ, lib + ".pretty")) else os.path.join(KFP, lib + ".pretty", name + ".kicad_mod")
    ok = os.path.exists(path)
    missing += not ok
    print("OK     " if ok else "MISSING", fp)
print(f"{len(fps)} footprints, {missing} missing")
