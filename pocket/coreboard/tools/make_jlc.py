"""Write JLCPCB assembly files for the core board: fab/pocket_coreboard_bom.csv and fab/pocket_coreboard_cpl.csv.

Only the parts JLCPCB solders are listed (all on the front). Hand-soldered parts (module, slot, microSD,
switches, battery socket) and plain pads are left out. LCSC numbers were checked on JLCPCB's parts library
on 2026-12-20/21 (stock changes: JLCPCB's order page shows current stock).
Run with KiCad's Python from pocket/coreboard.
"""
import csv, math, os
from collections import defaultdict
import pcbnew

HERE = os.path.dirname(os.path.abspath(__file__))
PRJ = os.path.dirname(HERE)
FAB = os.path.join(PRJ, "fab")

# (value, footprint) -> LCSC part; footprint key is a substring of the KiCad footprint name
LCSC = {
    ("100n", "C_0402"): "C1525", ("220n", "C_0402"): "C16772", ("4.7u", "C_0603"): "C19666", ("1u", "C_0603"): "C15849",
    ("10u", "C_0603"): "C19702", ("22u", "C_0805"): "C45783",
    ("B5819WS", "SOD-323"): "C64886", ("Newhaven NHD-3.5-640480EF-MSXP panel", "FH12-40S"): "C202114",
    ("Charge (red)", "LED_0603"): "C2286",
    ("10u", "NR-30xx"): "C111942", ("1.5u", "NR-30xx"): "C7497056", ("4.7u", "NR-30xx"): "C7427089",
    ("1k", "R_0402"): "C11702", ("10k", "R_0402"): "C25744", ("100k", "R_0402"): "C25741", 
    ("22", "R_0402"): "C25092", ("1.2k", "R_0402"): "C25862", ("0", "R_0402"): "C17168", 
    ("75k", "R_0402"): "C25798", ("4.7k", "R_0402"): "C25900", ("47k", "R_0402"): "C25792", ("100", "R_0402"): "C25076",
    ("2N7002", "SOT-23"): "C8545", ("Si2301", "SOT-23"): "C10487",
    ("TLV75530PDBVR", "SOT-23-5"): "C507268", ("MT3608", "SOT-23-6"): "C84817", ("TPS61165DBVR", "SOT-23-6"): "C58756",
    ("SRV05-4", "SOT-23-6"): "C7420376", ("SN74LVC1T45DBVR", "SOT-23-6"): "C7843",
    ("Boot", "TS-1187A"): "C318884", ("Reset", "TS-1187A"): "C318884",
    ("1.8k", "R_0603"): "C4177", ("5.1", "R_0603"): "C25197", ("MAX98357AETE+T", "TQFN-16"): "C910544",
    ("MAX17048G+T10", "TDFN-8"): "C2682616", ("PCAL6416APWR", "TSSOP-24"): "C2652299",
    ("SN74LVC8T245PWR", "TSSOP-24"): "C27643", ("BQ24074RGTR", "VQFN-16"): "C54313", ("TPS63001DRCR", "DRC0010J"): "C28060",
}
# JLCPCB places each part with its own (EasyEDA) footprint, whose zero rotation can differ from KiCad's.
# Correction in degrees, added to the KiCad rotation, per LCSC part; worked out on 2026-12-21 by comparing
# pin 1 and pin 2 of the KiCad footprint with the part's EasyEDA footprint (TSSOP 270 also seen in JLCPCB's preview).
ROT_FIX = {
    "C27643": 270, "C2652299": 270,                 # TSSOP-24 translators, button expander
    "C2682616": 270, "C910544": 270,                # TDFN-8 gauge, TQFN-16 amp
    "C7420376": 270, "C84817": 270,                 # SOT-23-6 drawn sideways by EasyEDA: SRV05-4, MT3608
    "C58756": 180, "C7843": 180, "C507268": 180,    # SOT-23-6 / SOT-23-5: TPS61165, SN74LVC1T45, TLV75530
    "C8545": 180, "C10487": 180,                    # SOT-23: 2N7002, Si2301
    "C202114": 180,                                 # FH12 screen connector
    "C2286": 180,                                   # 0603 LED (EasyEDA pad 1 on the other side)
}
# centre offset (mm, footprint coordinates, y down) where JLCPCB's footprint origin is not KiCad's
POS_FIX = {"C202114": (0.0, -0.225)}             # FH12: KiCad origin is not halfway between the rows
HAND = ("PinHeader", "TestPoint", "Waveshare", "Cartridge_Slot", "microSD", "SW_Slide", "B2B-PH-K", "SpeakerPads")

b = pcbnew.LoadBoard(os.path.join(PRJ, "pocket_coreboard.kicad_pcb"))
origin = b.GetDesignSettings().GetAuxOrigin()
groups, cpl, missing = defaultdict(list), [], []
for fp in b.GetFootprints():
    name = fp.GetFPIDAsString().split(":")[-1]
    if fp.IsFlipped() or any(h in name for h in HAND):
        continue
    key = next((k for k in LCSC if k[0] == fp.GetValue() and k[1] in name), None)
    if key is None:
        missing.append((fp.GetReference(), fp.GetValue(), name)); continue
    groups[(fp.GetValue(), name, LCSC[key])].append(fp.GetReference())
    pos = fp.GetPosition()
    part = LCSC[key]
    if part in POS_FIX:
        ox, oy = POS_FIX[part]; r = math.radians(fp.GetOrientationDegrees())
        pos = pcbnew.VECTOR2I(pos.x + pcbnew.FromMM(ox * math.cos(r) + oy * math.sin(r)),
                              pos.y + pcbnew.FromMM(-ox * math.sin(r) + oy * math.cos(r)))
    rot = (fp.GetOrientationDegrees() + ROT_FIX.get(part, 0)) % 360
    cpl.append([fp.GetReference(), f"{pcbnew.ToMM(pos.x - origin.x):.3f}mm", f"{-pcbnew.ToMM(pos.y - origin.y):.3f}mm",
                "Top", f"{rot:.0f}"])
assert not missing, f"no LCSC part for {missing}"
os.makedirs(FAB, exist_ok=True)
nat = lambda r: (r.rstrip("0123456789"), int(r[len(r.rstrip("0123456789")):] or 0))
with open(os.path.join(FAB, "pocket_coreboard_bom.csv"), "w", newline="", encoding="utf-8") as f:
    w = csv.writer(f); w.writerow(["Comment", "Designator", "Footprint", "LCSC Part #"])
    for (val, name, part), refs in sorted(groups.items(), key=lambda g: nat(sorted(g[1], key=nat)[0])):
        w.writerow([val, ",".join(sorted(refs, key=nat)), name, part])
with open(os.path.join(FAB, "pocket_coreboard_cpl.csv"), "w", newline="", encoding="utf-8") as f:
    w = csv.writer(f); w.writerow(["Designator", "Mid X", "Mid Y", "Layer", "Rotation"])
    for row in sorted(cpl, key=lambda r: nat(r[0])):
        w.writerow(row)
print(f"BOM: {len(groups)} lines, CPL: {len(cpl)} parts -> {FAB}")
