"""Create the Pocket mini main board (KiCad 10) from the schematic's netlist and place every part.

Run with KiCad's Python from pocket/kicad:
  "%LOCALAPPDATA%\\Programs\\KiCad\\10.0\\bin\\kicad-cli.exe" sch export netlist --format kicadsexpr -o pocket.net pocket_mainboard.kicad_sch
  "%LOCALAPPDATA%\\Programs\\KiCad\\10.0\\bin\\python.exe" tools\\place_pcb.py pocket.net

Coordinates below are the 3D model's (pocket/model/model.js): millimetres, origin at the centre of the
Pocket, x to the right, y up, seen from the FRONT. The board is 77.1 x 124.2 mm, 1 mm thick, 7.6 mm behind
the front of the case:
  front side (F, towards the screen and buttons): button contacts, Menu, speaker pads, screen FPC.
  back side (B): every chip. The battery covers x -25..25, y -50..-16 on the back; the cartridge lies 1 mm
  behind the back from y 18 upwards, so only flat parts (<= 1 mm) go there.
Mechanical parts get fixed places; small parts are packed next to the chip they connect to. Tracks are
not routed here.
"""
import math, os, re, sys
from collections import defaultdict
import pcbnew

HERE = os.path.dirname(os.path.abspath(__file__))
PRJ = os.path.dirname(HERE)
KFP = os.path.expandvars(r"%LOCALAPPDATA%\Programs\KiCad\10.0\share\kicad\footprints")
NET = sys.argv[1] if len(sys.argv) > 1 else os.path.join(PRJ, "pocket.net")
OUT = os.path.join(PRJ, "pocket_mainboard.kicad_pcb")

BW, BH, BR = 77.1, 124.2, 5.3            # board outline (inside the 1.6 mm shell walls)
CX, CY = 100.0, 100.0                    # where the board's centre sits on the KiCad page
mm = pcbnew.FromMM

def kpos(x, y):                          # model (front view, y up) -> KiCad (y down)
    return pcbnew.VECTOR2I(mm(CX + x), mm(CY - y))

# ------------------------------------------------------------------ netlist
sys.path.insert(0, os.path.join(PRJ, "..", "..", "pi", "handheld", "kicad", "tools"))
from kicad_writer import parse, unq                     # small S-expression reader

def parse_netlist(path):
    tree = parse(open(path, encoding="utf-8").read())[0]
    def kids(node, tag):
        return [c for c in node if isinstance(c, list) and c and c[0] == tag]
    def val(node, tag):
        k = kids(node, tag)
        return unq(k[0][1]) if k else ""
    comps, pads = {}, defaultdict(dict)
    for c in kids(kids(tree, "components")[0], "comp"):
        comps[val(c, "ref")] = (val(c, "value"), val(c, "footprint"))
    for n in kids(kids(tree, "nets")[0], "net"):
        name = val(n, "name")
        for node in kids(n, "node"):
            pads[val(node, "ref")][val(node, "pin")] = name
    return comps, pads

comps, pads = parse_netlist(NET)
assert comps, "no components found in the netlist"

board = pcbnew.BOARD()
ds = board.GetDesignSettings()
ds.SetCopperLayerCount(4)                        # signal / GND / power / signal
board.SetCopperLayerCount(4)
netinfo = {}
def net(name):
    if name not in netinfo:
        ni = pcbnew.NETINFO_ITEM(board, name)
        board.Add(ni)
        netinfo[name] = ni
    return netinfo[name]

# ------------------------------------------------------------------ outline + mounting holes
def edge_line(x0, y0, x1, y1):
    seg = pcbnew.PCB_SHAPE(board); seg.SetShape(pcbnew.SHAPE_T_SEGMENT)
    seg.SetStart(kpos(x0, y0)); seg.SetEnd(kpos(x1, y1)); seg.SetLayer(pcbnew.Edge_Cuts); seg.SetWidth(mm(0.1))
    board.Add(seg)
def edge_arc(cx, cy, sx, sy, deg):
    a = pcbnew.PCB_SHAPE(board); a.SetShape(pcbnew.SHAPE_T_ARC)
    a.SetCenter(kpos(cx, cy)); a.SetStart(kpos(sx, sy)); a.SetArcAngleAndEnd(pcbnew.EDA_ANGLE(deg, pcbnew.DEGREES_T), True)
    a.SetLayer(pcbnew.Edge_Cuts); a.SetWidth(mm(0.1)); board.Add(a)
hw, hh, r = BW / 2, BH / 2, BR
edge_line(-hw + r, hh, hw - r, hh); edge_line(hw, hh - r, hw, -hh + r)
edge_line(hw - r, -hh, -hw + r, -hh); edge_line(-hw, -hh + r, -hw, hh - r)
for cx, cy, sx, sy in ((hw - r, hh - r, hw - r, hh), (hw - r, -hh + r, hw, -hh + r),
                       (-hw + r, -hh + r, -hw + r, -hh), (-hw + r, hh - r, -hw, hh - r)):
    edge_arc(cx, cy, sx, sy, 90)

placed = []                                      # (side, x0, y0, x1, y1) in model coords, courtyard boxes
KEEPOUT = {                                      # areas no part may use
    "B": [(-25.5, -50.5, 25.5, -15.5)],          # battery
    "F": [(12, -58, 32, -36),                    # speaker body (20 x 20 at 22, -46)
          (-6.5, -16, 6.5, -4.5)],               # screen flex comes down here to J3
}
def free(side, box):
    x0, y0, x1, y1 = box
    if x0 < -hw + 0.4 or x1 > hw - 0.4 or y0 < -hh + 0.4 or y1 > hh - 0.4:
        return False
    for k in KEEPOUT.get(side, []) + [p[1:] for p in placed if p[0] == side]:
        if x0 < k[2] and x1 > k[0] and y0 < k[3] and y1 > k[1]:
            return False
    return True

def load(fpid):
    lib, name = fpid.split(":", 1)
    path = os.path.join(PRJ, lib + ".pretty") if lib == "Pocket" else os.path.join(KFP, lib + ".pretty")
    fp = pcbnew.FootprintLoad(path, name)
    assert fp is not None, fpid
    fp.SetFPID(pcbnew.LIB_ID(lib, name))
    return fp

def court(fp):
    """Courtyard box of a placed footprint, in model coordinates (falls back to the pads' box)."""
    bb = None
    for layer in (pcbnew.F_CrtYd, pcbnew.B_CrtYd):
        poly = fp.GetCourtyard(layer)
        if poly.OutlineCount():
            bb = poly.BBox(); break
    if bb is None:
        bb = fp.GetBoundingBox(False)
    x0, x1 = pcbnew.ToMM(bb.GetX()) - CX, pcbnew.ToMM(bb.GetX() + bb.GetWidth()) - CX
    y1, y0 = CY - pcbnew.ToMM(bb.GetY()), CY - pcbnew.ToMM(bb.GetY() + bb.GetHeight())
    return (x0, y0, x1, y1)

fps = {}
for ref, (value, fpid) in comps.items():
    if ref.startswith("#"):
        continue
    fp = load(fpid)
    fp.SetReference(ref); fp.SetValue(value)
    for pad in fp.Pads():
        n = pads.get(ref, {}).get(pad.GetNumber())
        if n:
            pad.SetNet(net(n))
    board.Add(fp)
    fps[ref] = fp

def put(ref, x, y, side="B", rot=0, check=True):
    fp = fps[ref]
    if side == "B" and not fp.IsFlipped():
        fp.Flip(fp.GetPosition(), pcbnew.FLIP_DIRECTION_LEFT_RIGHT)
    fp.SetOrientationDegrees(rot)
    fp.SetPosition(kpos(x, y))
    box = court(fp)
    if check and not free(side, box):
        return False
    placed.append((side,) + box)
    return True

def by_value(v):
    return [r for r, (val, _) in comps.items() if val == v]

# ------------------------------------------------------------------ fixed: what the case decides
DP, AB, SS, MENU, SPK = (-19.5, -27), [(23, -21.5), (10.5, -28.5)], [(-8, -46), (8, -46)], (0, -36), (22, -48)
fixed = []
dpad = {"Up": (0, 8), "Down": (0, -8), "Left": (-8, 0), "Right": (8, 0)}
for label, (dx, dy) in dpad.items():
    fixed.append((by_value(label)[0], DP[0] + dx, DP[1] + dy, "F", 0))
fixed += [(by_value("A")[0], *AB[0], "F", 0), (by_value("B")[0], *AB[1], "F", 0),
          (by_value("Select")[0], *SS[0], "F", 0), (by_value("Start")[0], *SS[1], "F", 0),
          (by_value("Menu / sleep-wake")[0], *MENU, "F", 0),
          (by_value("20 mm speaker, 8 ohm")[0], 35, SPK[1], "F", 90)]
ESP = by_value("ESP32-P4NRW32X")[0]
fixed += [
    # the slot's body takes the back from y 21 to 43, so the processor sits on the FRONT, under the
    # screen (2.4 mm of room behind the panel), next to the screen connector
    (ESP, 0, 32, "F", 0),
    (by_value("W25Q128JVSIQ")[0], 14, 32, "F", 90),
    (by_value("40 MHz")[0], -10, 38, "F", 0),
    (by_value("Newhaven NHD-3.5-640480EF-MSXP panel")[0], 0, -10, "F", 180),
    (by_value("GB/GBC/GBA cartridge slot")[0], 0, 21.5, "B", 180),
    (by_value("USB-C (bottom edge)")[0], 0, -hh + 3.6, "B", 0),   # moved flush below
    (by_value("microSD (games, saves, shelf pictures)")[0], -17, -hh + 8, "B", 180),
    (by_value("LiPo 103450 2000 mAh (with protection)")[0], 22, -12, "B", 0),
    (by_value("Power slider (side)")[0], -hw + 2.0, 47, "B", 90),
    (by_value("Left shoulder switch (flex)")[0], -22, 60, "F", 0),
    (by_value("Right shoulder switch (flex)")[0], 22, 60, "F", 0),
    (by_value("Notch switch (in the slot)")[0], 27, 45, "B", 0),
]
SLOT = by_value("GB/GBC/GBA cartridge slot")[0]
for ref, x, y, side, rot in fixed:
    if ref == SLOT:
        put(ref, 0, y, side, rot, check=False); placed.pop()
        xs = [pcbnew.ToMM(p.GetPosition().x) - CX for p in fps[ref].Pads() if p.GetNumber() in ("1", "32")]
        put(ref, -(xs[0] + xs[1]) / 2, y, side, rot, check=False)   # centre the 32 contacts on x = 0
        ys = [CY - pcbnew.ToMM(p.GetPosition().y) for p in fps[ref].Pads() if p.GetNumber()]
        KEEPOUT["F"].append((-25, min(ys) - 1.6, 25, max(ys) + 1.6))   # its pins come through to the front
        continue
    put(ref, x, y, side, rot, check=False)
    if ref in (by_value("USB-C (bottom edge)")[0], by_value("microSD (games, saves, shelf pictures)")[0]):
        placed.pop()
        x0, y0, x1, y1 = court(fps[ref])
        put(ref, x, y + (-hh - 0.6) - y0, side, rot, check=False)   # mouth flush with the bottom edge
# mounting holes, as in the model's shell screws
for i, (x, y) in enumerate(((-31, 54), (31, 54), (-31, -56), (31, -56))):
    mh = load("MountingHole:MountingHole_2.2mm_M2_Pad")
    mh.SetReference(f"H{i + 1}"); mh.SetValue("M2")
    mh.SetPosition(kpos(x, y)); board.Add(mh)
    placed.append(("F",) + court(mh)); placed.append(("B",) + court(mh))

# ------------------------------------------------------------------ chips near where they belong
CHIP_SPOTS = {   # value -> (x, y) target on the back
    "TLV62569DBVR": (-13, 26), "BQ24074RGTR": (30, -8), "TPS63001DRCR": (30, 2), "MAX17048G+T10": (17, -11),
    "USBLC6-2SC6": (6, -54), "TLV75530PDBVR": (-6, -10), "TPS61165DBVR": (-14, -10),
    "SN74LVC8T245PWR": (0, 8), "SN74LVC1T45DBVR": (30, 12), "MT3608": (-30, 10),
    "MAX98357AETE+T": (32, -40), "PCAL6416APWR": (-31, -30),
}
FRONT_CHIPS = {"TLV62569DBVR"}                  # the core converter sits by the processor
def spiral(x, y, step=0.5, rmax=40):
    yield x, y
    r = step
    while r < rmax:
        n = max(8, int(2 * math.pi * r / step))
        for k in range(n):
            a = 2 * math.pi * k / n
            yield x + r * math.cos(a), y + r * math.sin(a)
        r += step

def place_near(ref, x, y, side="B", rots=(0, 90)):
    for px, py in spiral(x, y):
        for rot in rots:
            fps[ref].SetOrientationDegrees(rot)
            if put(ref, round(px * 4) / 4, round(py * 4) / 4, side, rot):
                return True
    raise RuntimeError(f"no room for {ref}")

lvc = sorted(by_value("SN74LVC8T245PWR"), key=lambda r: int(r[1:]))
for i, ref in enumerate(lvc):
    place_near(ref, -27 + i * 18, 7, rots=(90,))
for value, (x, y) in CHIP_SPOTS.items():
    if value == "SN74LVC8T245PWR":
        continue
    for ref in by_value(value):
        place_near(ref, x, y, "F" if value in FRONT_CHIPS else "B")

# ------------------------------------------------------------------ everything else next to what it connects to
done = {p for p, *_ in fixed} | {r for v in CHIP_SPOTS for r in by_value(v)}
anchor_refs = [r for r in fps if r.startswith(("U", "J", "Y"))]
def anchor_for(ref):
    nets = {n for n in pads.get(ref, {}).values() if n not in ("GND",)}
    best, score = None, 0
    for a in anchor_refs:
        common = len(nets & set(pads.get(a, {}).values()))
        if common > score:
            best, score = a, common
    return best
rest = sorted((r for r in fps if r not in done), key=lambda r: (r[0] != "L", r))
for ref in rest:
    if ref.startswith("TP"):
        continue
    a = anchor_for(ref)
    if a:
        p = fps[a].GetPosition()
        x, y = pcbnew.ToMM(p.x) - CX, CY - pcbnew.ToMM(p.y)
        side = "F" if not fps[a].IsFlipped() and a.startswith(("U", "Y")) else "B"
    else:
        x, y, side = 0, 0, "B"
    place_near(ref, x, y, side)
for ref in sorted((r for r in fps if r.startswith("TP")), key=lambda r: int(r[2:])):
    place_near(ref, -20 + (int(ref[2:]) % 8) * 5, -60 + 4, "B")

# ------------------------------------------------------------------ text, zones, save
ds.m_TrackMinWidth = mm(0.09); ds.m_CopperEdgeClearance = mm(0.3)
nc = ds.m_NetSettings.GetDefaultNetclass()              # JLCPCB 4-layer: 0.09 mm track and gap
nc.SetClearance(mm(0.1)); nc.SetTrackWidth(mm(0.15)); nc.SetViaDiameter(mm(0.45)); nc.SetViaDrill(mm(0.2))
ds.m_MinThroughDrill = mm(0.2); ds.m_HoleClearance = mm(0.2)
for ref, fp in fps.items():
    fp.Reference().SetVisible(not ref.startswith(("C", "R", "TP")))
# design rules live in the project file: JLCPCB 4-layer capabilities
import json
pro = os.path.join(PRJ, "pocket_mainboard.kicad_pro")
cfg = json.load(open(pro)) if os.path.exists(pro) else {}
cfg.setdefault("meta", {"filename": "pocket_mainboard.kicad_pro", "version": 3})
cfg["board"] = {"design_settings": {"rules": {
    "min_clearance": 0.09, "min_track_width": 0.09, "min_via_diameter": 0.45, "min_via_annular_width": 0.1,
    "min_through_hole_diameter": 0.2, "min_hole_clearance": 0.2, "min_hole_to_hole": 0.25,
    "min_copper_edge_clearance": 0.3, "min_microvia_diameter": 0.2, "min_microvia_drill": 0.1}}}
cfg["net_settings"] = {"classes": [{"name": "Default", "clearance": 0.1, "track_width": 0.15,
                                    "via_diameter": 0.45, "via_drill": 0.2, "diff_pair_width": 0.12,
                                    "diff_pair_gap": 0.12, "microvia_diameter": 0.3, "microvia_drill": 0.1}],
                       "meta": {"version": 3}}
json.dump(cfg, open(pro, "w"), indent=2)
board.SetFileName(OUT)
pcbnew.SaveBoard(OUT, board)
print("parts placed:", len(fps), "->", OUT)
