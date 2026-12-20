"""Create the prototype core board (KiCad 10) from the netlist and place every part.

  kicad-cli sch export netlist --format kicadsexpr -o core.net pocket_coreboard.kicad_sch
  python tools\\place_core.py core.net

Coordinates are the 3D model's (pocket/model/model.js, prototype version): mm, origin at the Pocket's centre,
x right, y up, seen from the FRONT. The board is 77.1 x 57 mm (y -14 .. 43), 4 layers, behind the screen.
Every machine-assembled part sits on the FRONT, in the 2.4 mm between the board and the screen (one-side
assembly is cheaper); taller parts (screen FPC, battery plug, cartridge-type switch) sit in the strip below the
screen. The module and the cartridge slot are on the back, soldered by hand, like the wires.
"""
import json, math, os, sys
from collections import defaultdict
import pcbnew

HERE = os.path.dirname(os.path.abspath(__file__))
PRJ = os.path.dirname(HERE)
sys.path.insert(0, os.path.join(PRJ, "..", "..", "pi", "handheld", "kicad", "tools"))
from kicad_writer import parse, unq  # noqa: E402

KFP = os.path.expandvars(r"%LOCALAPPDATA%\Programs\KiCad\10.0\share\kicad\footprints")
NET = sys.argv[1] if len(sys.argv) > 1 else os.path.join(PRJ, "core.net")
OUT = os.path.join(PRJ, "pocket_coreboard.kicad_pcb")
X0, X1, Y0, Y1, BR = -38.55, 38.55, -14.0, 43.0, 2.0
CX, CY = 100.0, 100.0
mm = pcbnew.FromMM
def kpos(x, y):
    return pcbnew.VECTOR2I(mm(CX + x), mm(CY - y))

def parse_netlist(path):
    tree = parse(open(path, encoding="utf-8").read())[0]
    kids = lambda node, tag: [c for c in node if isinstance(c, list) and c and c[0] == tag]
    val = lambda node, tag: unq(kids(node, tag)[0][1]) if kids(node, tag) else ""
    comps, pads = {}, defaultdict(dict)
    for c in kids(kids(tree, "components")[0], "comp"):
        comps[val(c, "ref")] = (val(c, "value"), val(c, "footprint"))
    for n in kids(kids(tree, "nets")[0], "net"):
        for node in kids(n, "node"):
            pads[val(node, "ref")][val(node, "pin")] = val(n, "name")
    return comps, pads
comps, pads = parse_netlist(NET)

board = pcbnew.BOARD()
board.SetCopperLayerCount(4)
ds = board.GetDesignSettings()
netinfo = {}
def net(name):
    if name not in netinfo:
        ni = pcbnew.NETINFO_ITEM(board, name); board.Add(ni); netinfo[name] = ni
    return netinfo[name]

def seg(x0, y0, x1, y1):
    s = pcbnew.PCB_SHAPE(board); s.SetShape(pcbnew.SHAPE_T_SEGMENT); s.SetStart(kpos(x0, y0)); s.SetEnd(kpos(x1, y1))
    s.SetLayer(pcbnew.Edge_Cuts); s.SetWidth(mm(0.1)); board.Add(s)
def arc(cx, cy, sx, sy):
    a = pcbnew.PCB_SHAPE(board); a.SetShape(pcbnew.SHAPE_T_ARC); a.SetCenter(kpos(cx, cy)); a.SetStart(kpos(sx, sy))
    a.SetArcAngleAndEnd(pcbnew.EDA_ANGLE(90, pcbnew.DEGREES_T), True); a.SetLayer(pcbnew.Edge_Cuts); a.SetWidth(mm(0.1)); board.Add(a)
r = BR
seg(X0 + r, Y1, X1 - r, Y1); seg(X1, Y1 - r, X1, Y0 + r); seg(X1 - r, Y0, X0 + r, Y0); seg(X0, Y0 + r, X0, Y1 - r)
for cx, cy, sx, sy in ((X1 - r, Y1 - r, X1 - r, Y1), (X1 - r, Y0 + r, X1, Y0 + r), (X0 + r, Y0 + r, X0 + r, Y0), (X0 + r, Y1 - r, X0, Y1 - r)):
    arc(cx, cy, sx, sy)

def load(fpid):
    lib, name = fpid.split(":", 1)
    path = os.path.join(PRJ, lib + ".pretty") if lib == "Core" else os.path.join(KFP, lib + ".pretty")
    fp = pcbnew.FootprintLoad(path, name); assert fp is not None, fpid
    fp.SetFPID(pcbnew.LIB_ID(lib, name)); return fp
def court(fp):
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
    fp = load(fpid); fp.SetReference(ref); fp.SetValue(value)
    for p in fp.Pads():
        n = pads.get(ref, {}).get(p.GetNumber())
        if n:
            p.SetNet(net(n))
    board.Add(fp); fps[ref] = fp

placed = []                                   # (side, x0, y0, x1, y1)
KEEPOUT = []
PANEL_Y = -5.7                                # screen's bottom edge: above it only parts <= 2.2 mm on the front
TALL = ("Connector_JST", "Button_Switch_THT", "Connector_FFC", "Button_Switch_SMD")
def free(side, box, tall=False):
    x0, y0, x1, y1 = box
    if x0 < X0 + .3 or x1 > X1 - .3 or y0 < Y0 + .3 or y1 > Y1 - .3:
        return False
    if tall and side == "F" and y1 > PANEL_Y:
        return False
    sides = ("F", "B", "both") if side == "both" else (side, "both")
    return not any(x0 < k[3] and x1 > k[1] and y0 < k[4] and y1 > k[2] for k in KEEPOUT + placed if k[0] in sides)
def put(ref, x, y, rot=0, check=True, side="F"):
    fp = fps[ref]
    if side == "B" and not fp.IsFlipped():
        fp.Flip(fp.GetPosition(), pcbnew.FLIP_DIRECTION_LEFT_RIGHT)
    fp.SetOrientationDegrees(rot); fp.SetPosition(kpos(x, y))
    box = court(fp)
    tht = any(p.GetAttribute() == pcbnew.PAD_ATTRIB_PTH for p in fp.Pads())
    if check and not free("both" if tht else side, box, comps[ref][1].startswith(TALL)):
        return False
    placed.append(("both" if tht else side,) + box); return True
by = lambda v: [r for r, (val, _) in comps.items() if val == v]
one = lambda v: by(v)[0]

# ---- fixed by the case and by the hand-soldered parts
SLOT = one("Cartridge slot (Silent Modding DMG-01 style)")
put(SLOT, 0, 21.5, 180, check=False, side="B"); placed.pop()
xs = [pcbnew.ToMM(p.GetPosition().x) - CX for p in fps[SLOT].Pads() if p.GetNumber() in ("1", "32")]
put(SLOT, -(xs[0] + xs[1]) / 2, 21.5, 180, check=False, side="B"); placed[-1] = ("B",) + placed[-1][1:]
for p in fps[SLOT].Pads():                    # its pins and mounting holes go through to the front
    x, y = pcbnew.ToMM(p.GetPosition().x) - CX, CY - pcbnew.ToMM(p.GetPosition().y)
    rr = pcbnew.ToMM(max(p.GetSize().x, p.GetSize().y)) / 2 + .5
    KEEPOUT.append(("F", x - rr, y - rr, x + rr, y + rr))
fixed = [   # (ref, x, y, rotation, side)
    (one("Waveshare ESP32-P4-Module (16 MB)"), -23.5, 0.5, 0, "B"),
    (one("Newhaven NHD-3.5-640480EF-MSXP panel"), 0, -10.5, 180, "F"),   # below the screen; its flex comes straight down
    (one("microSD"), 31.5, 3, 270, "B"),
    (one("Battery plug (JST-PH 2-pin)"), 14, -10, 0, "B"),         # hand-soldered, just above the battery
    (one("Cartridge type switch: GB / GBA"), 30.5, 15, 0, "B"),         # behind a hole in the back shell
]
for ref, x, y, rot, side in fixed:
    put(ref, x, y, rot, check=False, side=side)

# ---- chips near where they belong, then everything else next to what it connects to
SPOTS = {"SN74LVC8T245PWR": [(-20, 14), (-8, 14), (4, 14), (16, 14)], "SN74LVC1T45DBVR": [(26, 14)],
         "PCAL6416APWR": [(-20, 3)], "BQ24074RGTR": [(14, -2)], "MAX17048G+T10": [(20, -2)],
         "TPS63001DRCR": [(26, -2)], "MT3608": [(26, 6)], "TLV75530PDBVR": [(-8, -3)], "TPS61165DBVR": [(-2, -3)],
         "USBLC6-2SC6": [(16, -9)]}
def spiral(x, y, step=0.5, rmax=45):
    yield x, y
    rr = step
    while rr < rmax:
        n = max(8, int(2 * math.pi * rr / step))
        for k in range(n):
            a = 2 * math.pi * k / n
            yield x + rr * math.cos(a), y + rr * math.sin(a)
        rr += step
def near(ref, x, y, rots=(0, 90)):
    for px, py in spiral(x, y):
        for rot in rots:
            if put(ref, round(px * 4) / 4, round(py * 4) / 4, rot):
                return

    raise RuntimeError("no room for " + ref)
done = {f[0] for f in fixed} | {SLOT}
# the module's back-side pads take the back only; mark the microSD socket's mouth edge clear on the front too
# wire pads on the free edge areas
for value, (x, y) in {"Button pads: 11 buttons + common ground": (-18, -9), "USB-C breakout (Pololu usb07b): VBUS, D+, D-, GND": (32, -10.5),
                      "Amp module pads (Adafruit MAX98357A): VIN, GND, BCLK, LRC, DIN": (20, -11),
                      "Power slide switch (wired): SYS / centre / GND": (-6, 8)}.items():
    near(one(value), x, y); done.add(one(value))
for value, spots in SPOTS.items():
    for ref, (x, y) in zip(sorted(by(value), key=lambda r: int(r[1:])), spots):
        near(ref, x, y); done.add(ref)
anchors = [r for r in fps if r.startswith(("U", "J"))]
def anchor(ref):
    nets = {n for n in pads.get(ref, {}).values() if n != "GND"}
    best, sc = None, 0
    for a in anchors:
        c = len(nets & set(pads.get(a, {}).values()))
        if c > sc:
            best, sc = a, c
    return best
for ref in sorted((r for r in fps if r not in done), key=lambda r: (r[0] not in "LQD", r)):
    a = anchor(ref)
    if a:
        p = fps[a].GetPosition(); near(ref, pcbnew.ToMM(p.x) - CX, CY - pcbnew.ToMM(p.y))
    else:
        near(ref, 0, 0)

for ref, fp in fps.items():
    fp.Reference().SetVisible(not ref.startswith(("C", "R", "TP")))
def plane(layer, netname):
    z = pcbnew.ZONE(board); z.SetLayer(layer); z.SetNet(net(netname)); z.SetMinThickness(mm(0.2)); z.SetLocalClearance(mm(0.25))
    pts = pcbnew.VECTOR_VECTOR2I()
    for x, y in ((X0 + .4, Y1 - .4), (X1 - .4, Y1 - .4), (X1 - .4, Y0 + .4), (X0 + .4, Y0 + .4)):
        pts.append(kpos(x, y))
    z.AddPolygon(pts); board.Add(z)
def edge_band(x0, y0, x1, y1):                # no tracks or vias within 0.45 mm of the board edge
    z = pcbnew.ZONE(board); z.SetIsRuleArea(True); z.SetDoNotAllowTracks(True); z.SetDoNotAllowVias(True)
    z.SetDoNotAllowPads(False); z.SetDoNotAllowFootprints(False); z.SetDoNotAllowZoneFills(False)
    z.SetLayerSet(pcbnew.LSET.AllCuMask())
    pts = pcbnew.VECTOR_VECTOR2I()
    for x, y in ((x0, y1), (x1, y1), (x1, y0), (x0, y0)):
        pts.append(kpos(x, y))
    z.AddPolygon(pts); board.Add(z)
E = .45
edge_band(X0 - .2, Y1 - E, X1 + .2, Y1 + .2); edge_band(X0 - .2, Y0 - .2, X1 + .2, Y0 + E)
edge_band(X0 - .2, Y0 - .2, X0 + E, Y1 + .2); edge_band(X1 - E, Y0 - .2, X1 + .2, Y1 + .2)
plane(pcbnew.In1_Cu, "GND")                   # solid ground: a power layer, never used for tracks
board.SetLayerType(pcbnew.In1_Cu, pcbnew.LT_POWER)
plane(pcbnew.In2_Cu, "+3V3")                  # signal layer; the 3.3 V fill takes the space left between tracks
pro = os.path.join(PRJ, "pocket_coreboard.kicad_pro")
cfg = json.load(open(pro))
cfg["board"] = {"design_settings": {"rules": {"min_clearance": 0.09, "min_track_width": 0.09, "min_via_diameter": 0.45,
    "min_via_annular_width": 0.1, "min_through_hole_diameter": 0.2, "min_hole_clearance": 0.2, "min_hole_to_hole": 0.25,
    "min_copper_edge_clearance": 0.3}}}
POWER = ["VBUS", "SYS", "BAT", "CART_5V", "CART_VCC", "VDD_LCD", "LEDA", "LEDK", "BL_SW", "BB_L1", "BB_L2", "C5_SW"]
cfg["net_settings"] = {"classes": [
    {"name": "Default", "clearance": 0.1, "track_width": 0.15, "via_diameter": 0.45, "via_drill": 0.2, "diff_pair_width": 0.12, "diff_pair_gap": 0.12},
    {"name": "Power", "clearance": 0.12, "track_width": 0.25, "via_diameter": 0.6, "via_drill": 0.3, "diff_pair_width": 0.12, "diff_pair_gap": 0.12}],
    "netclass_patterns": [{"netclass": "Power", "pattern": n} for n in POWER], "meta": {"version": 4}}
json.dump(cfg, open(pro, "w"), indent=2)
board.SetFileName(OUT); pcbnew.SaveBoard(OUT, board)
print("placed", len(fps), "->", OUT)
