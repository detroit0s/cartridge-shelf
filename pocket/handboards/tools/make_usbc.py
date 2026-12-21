"""The prototype's USB-C board: a bare 2-layer board you solder yourself (no assembly fee).

  "%LOCALAPPDATA%\\Programs\\KiCad\\10.0\\bin\\python.exe" tools\\make_usbc.py

Same size and pad row as the Adafruit 4090 breakout it replaces (20.4 x 14.2 mm, VBUS / D+ / D- / GND on 2.54 mm),
so the case and the 3D model don't change. Parts (LCSC, all hand-soldered with an iron):
  J1  Kinghelm KH-TYPE-C-W-16P-T (C2919653): USB-C 2.0, all pins through-hole (16 x 0.4 mm on 0.85 mm, 2 rows)
  R1  5.1k 0805 (C27834): CC1 to GND, on the top
  R2  5.1k 0805 (C27834): CC2 to GND, on the BOTTOM, under the connector
The 5.1k pull-downs make any USB-C charger give 5 V. ESD protection is on the core board (SRV05-4).
Connector land pattern from the maker's EasyEDA footprint (units 10 mil): pads 0.65 mm, holes 0.4 mm, rows 1.35 mm
apart; shell legs in plated slots 0.7 x 2.0 mm (front) and 0.7 x 1.6 mm (rear), 8.64 mm apart.
"""
import os
import pcbnew

HERE = os.path.dirname(os.path.abspath(__file__))
PRJ = os.path.dirname(HERE)
OUT = os.path.join(PRJ, "pocket_usbc.kicad_pcb")
mm = pcbnew.FromMM
CX, CY = 100.0, 100.0
W, H = 20.4, 14.2
V = lambda x, y: pcbnew.VECTOR2I(mm(CX + x), mm(CY + y))     # KiCad axes: y down

b = pcbnew.BOARD()
b.SetCopperLayerCount(2)
ds = b.GetDesignSettings()
ds.m_TrackMinWidth = mm(0.15); ds.m_MinClearance = mm(0.15); ds.m_ViasMinSize = mm(0.5)
ds.m_MinThroughDrill = mm(0.3); ds.m_CopperEdgeClearance = mm(0.3)
nets = {}
def net(n):
    if n not in nets:
        nets[n] = pcbnew.NETINFO_ITEM(b, n); b.Add(nets[n])
    return nets[n]

# ---- outline, rounded corners
r = 1.0
x0, x1, y0, y1 = -W / 2, W / 2, -H / 2, H / 2
def seg(a, c):
    s = pcbnew.PCB_SHAPE(b); s.SetShape(pcbnew.SHAPE_T_SEGMENT); s.SetStart(V(*a)); s.SetEnd(V(*c))
    s.SetLayer(pcbnew.Edge_Cuts); s.SetWidth(mm(0.1)); b.Add(s)
def arc(c, st, mid, en):
    s = pcbnew.PCB_SHAPE(b); s.SetShape(pcbnew.SHAPE_T_ARC); s.SetArcGeometry(V(*st), V(*mid), V(*en))
    s.SetLayer(pcbnew.Edge_Cuts); s.SetWidth(mm(0.1)); b.Add(s)
k = r * (1 - 0.7071)
seg((x0 + r, y0), (x1 - r, y0)); seg((x1, y0 + r), (x1, y1 - r)); seg((x1 - r, y1), (x0 + r, y1)); seg((x0, y1 - r), (x0, y0 + r))
arc(None, (x1 - r, y0), (x1 - k, y0 + k), (x1, y0 + r)); arc(None, (x1, y1 - r), (x1 - k, y1 - k), (x1 - r, y1))
arc(None, (x0 + r, y1), (x0 + k, y1 - k), (x0, y1 - r)); arc(None, (x0, y0 + r), (x0 + k, y0 + k), (x0 + r, y0))

def footprint(ref, value, x, y, back=False):
    fp = pcbnew.FOOTPRINT(b); fp.SetReference(ref); fp.SetValue(value)
    fp.SetPosition(V(x, y)); b.Add(fp)
    fp.Reference().SetVisible(False); fp.Value().SetVisible(False)
    return fp
def pad(fp, num, netname, x, y, w, h, drill=None, slot=None, shape=pcbnew.PAD_SHAPE_CIRCLE, smd_layer=None):
    p = pcbnew.PAD(fp); p.SetNumber(num)
    if drill or slot:
        p.SetAttribute(pcbnew.PAD_ATTRIB_PTH); p.SetLayerSet(pcbnew.PAD.PTHMask())
        if slot:
            p.SetDrillShape(pcbnew.PAD_DRILL_SHAPE_OBLONG); p.SetDrillSize(pcbnew.VECTOR2I(mm(slot[0]), mm(slot[1])))
        else:
            p.SetDrillSize(pcbnew.VECTOR2I(mm(drill), mm(drill)))
    else:
        p.SetAttribute(pcbnew.PAD_ATTRIB_SMD)
        ls = pcbnew.LSET(); [ls.AddLayer(l) for l in smd_layer]
        p.SetLayerSet(ls)
    p.SetShape(shape); p.SetSize(pcbnew.VECTOR2I(mm(w), mm(h)))
    fp.Add(p); p.SetPosition(V(x, y))
    if netname:
        p.SetNet(net(netname))
    return p

# ---- connector: mouth toward +y (bottom edge), overhanging the edge by 0.5 mm
ROW_A = y1 + 0.5 - 8.06                  # body runs from row A -0.91 to row A +8.06 (mouth)
ROW_B = ROW_A + 1.35
J1 = footprint("J1", "KH-TYPE-C-W-16P-T", 0, ROW_A)
pitch = 0.85
A = {"A1": "GND", "A4": "VBUS", "A5": "CC1", "A6": "DP", "A7": "DN", "A8": None, "A9": "VBUS", "A12": "GND"}
B = {"B12": "GND", "B9": "VBUS", "B8": None, "B7": "DN", "B6": "DP", "B5": "CC2", "B4": "VBUS", "B1": "GND"}
PX = {}
for i, (n, nn) in enumerate(A.items()):
    PX[n] = (-3.5 * pitch + i * pitch, ROW_A); pad(J1, n, nn, *PX[n], 0.65, 0.65, drill=0.4)
for i, (n, nn) in enumerate(B.items()):
    PX[n] = (-3.5 * pitch + i * pitch, ROW_B); pad(J1, n, nn, *PX[n], 0.65, 0.65, drill=0.4)
for num, sx, dy, plen, slen in (("S1", -4.32, 0.50, 2.8, 2.0), ("S2", 4.32, 0.50, 2.8, 2.0),
                                ("S3", -4.32, 4.65, 2.3, 1.6), ("S4", 4.32, 4.65, 2.3, 1.6)):
    pad(J1, num, "GND", sx, ROW_A + dy, 1.3, plen, slot=(0.7, slen), shape=pcbnew.PAD_SHAPE_OVAL)
# body outline on the silkscreen and courtyard
def gline(fp, layer, a, c, w=0.12):
    s = pcbnew.PCB_SHAPE(fp); s.SetShape(pcbnew.SHAPE_T_SEGMENT); s.SetStart(V(*a)); s.SetEnd(V(*c))
    s.SetLayer(layer); s.SetWidth(mm(w)); fp.Add(s)
bx0, bx1, by0, by1 = -4.47, 4.47, ROW_A - 0.91, ROW_A + 8.06
for a, c in (((bx0, by0), (bx1, by0)), ((bx1, by0), (bx1, by1)), ((bx1, by1), (bx0, by1)), ((bx0, by1), (bx0, by0))):
    gline(J1, pcbnew.F_Fab, a, c, 0.1)
gline(J1, pcbnew.F_SilkS, (bx0 + 0.6, by0 - 0.3), (bx1 - 0.6, by0 - 0.3))

# ---- wire pads (same order as the Adafruit 4090: VBUS, D+, D-, GND... labelled on the board)
PY = y0 + 2.2
J2 = footprint("J2", "Wire pads", 0, PY)
WP = {}
for i, (n, nn) in enumerate((("1", "VBUS"), ("2", "DP"), ("3", "DN"), ("4", "GND"))):
    WP[nn] = (-3.81 + i * 2.54, PY)
    pad(J2, n, nn, *WP[nn], 1.7, 1.7, drill=1.0, shape=pcbnew.PAD_SHAPE_RECT if i == 0 else pcbnew.PAD_SHAPE_CIRCLE)

# ---- CC resistors (0805: pads 1.0 x 1.3 mm at +-0.95 mm)
R1 = footprint("R1", "5.1k", -2.2, ROW_A - 2.25)
pad(R1, "1", "GND", -3.15, ROW_A - 2.25, 1.0, 1.3, shape=pcbnew.PAD_SHAPE_ROUNDRECT, smd_layer=[pcbnew.F_Cu, pcbnew.F_Mask, pcbnew.F_Paste])
pad(R1, "2", "CC1", -1.25, ROW_A - 2.25, 1.0, 1.3, shape=pcbnew.PAD_SHAPE_ROUNDRECT, smd_layer=[pcbnew.F_Cu, pcbnew.F_Mask, pcbnew.F_Paste])
R2 = footprint("R2", "5.1k", 1.275, ROW_B + 2.6)
pad(R2, "1", "CC2", 1.275, ROW_B + 1.65, 1.3, 1.0, shape=pcbnew.PAD_SHAPE_ROUNDRECT, smd_layer=[pcbnew.B_Cu, pcbnew.B_Mask, pcbnew.B_Paste])
pad(R2, "2", "GND", 1.275, ROW_B + 3.55, 1.3, 1.0, shape=pcbnew.PAD_SHAPE_ROUNDRECT, smd_layer=[pcbnew.B_Cu, pcbnew.B_Mask, pcbnew.B_Paste])
# mounting holes, 2.2 mm (M2)
for i, hx in enumerate((-7.7, 7.7)):
    h = footprint(f"H{i + 1}", "M2 hole", hx, PY)
    p = pcbnew.PAD(h); p.SetAttribute(pcbnew.PAD_ATTRIB_NPTH); p.SetLayerSet(pcbnew.PAD.UnplatedHoleMask())
    p.SetShape(pcbnew.PAD_SHAPE_CIRCLE); p.SetSize(pcbnew.VECTOR2I(mm(2.2), mm(2.2))); p.SetDrillSize(pcbnew.VECTOR2I(mm(2.2), mm(2.2)))
    h.Add(p); p.SetPosition(V(hx, PY))

# ---- tracks
def trk(pts, n, w, layer):
    for a, c in zip(pts, pts[1:]):
        t = pcbnew.PCB_TRACK(b); t.SetStart(V(*a)); t.SetEnd(V(*c)); t.SetWidth(mm(w)); t.SetLayer(layer)
        t.SetNet(net(n)); b.Add(t)
F, Bk = pcbnew.F_Cu, pcbnew.B_Cu
trk([PX["A6"], PX["B6"]], "DP", 0.2, Bk)                        # the two D+ pins, crossing under the D- pair
trk([PX["A7"], PX["B7"]], "DN", 0.2, F)
trk([PX["A6"], (PX["A6"][0], ROW_A - 3.6), WP["DP"]], "DP", 0.25, F)
trk([PX["A7"], (PX["A7"][0], ROW_A - 3.6), WP["DN"]], "DN", 0.25, F)
trk([PX["A4"], PX["B9"]], "VBUS", 0.3, Bk); trk([PX["A9"], PX["B4"]], "VBUS", 0.3, Bk)
trk([PX["A4"], (PX["A4"][0], ROW_A - 1.2), (PX["A9"][0], ROW_A - 1.2), PX["A9"]], "VBUS", 0.4, Bk)
trk([(PX["A4"][0], ROW_A - 1.2), WP["VBUS"]], "VBUS", 0.5, Bk)
trk([PX["A1"], PX["B12"]], "GND", 0.3, F); trk([PX["A12"], PX["B1"]], "GND", 0.3, F)
trk([PX["A12"], (PX["A12"][0], ROW_A - 1.6), WP["GND"]], "GND", 0.4, F)
trk([PX["A1"], (-3.15, ROW_A - 2.25)], "GND", 0.3, F)
trk([PX["A5"], (-1.25, ROW_A - 2.25)], "CC1", 0.25, F)
trk([PX["B5"], (1.275, ROW_B + 1.65)], "CC2", 0.25, Bk)
for vx, vy in ((-6.0, PY + 3.0), (6.0, PY + 3.0), (-6.5, y1 - 1.6), (6.5, y1 - 1.6), (0, y0 + 1.0)):
    v = pcbnew.PCB_VIA(b); v.SetPosition(V(vx, vy)); v.SetDrill(mm(0.3)); v.SetWidth(mm(0.6)); v.SetNet(net("GND")); b.Add(v)

# ---- ground on both sides
for layer in (F, Bk):
    z = pcbnew.ZONE(b); z.SetLayer(layer); z.SetNet(net("GND"))
    ol = z.Outline(); ol.NewOutline()
    e, c = 0.5, 1.5                       # inset from the edge, corners cut past the rounded ones
    for x, y in ((x0 + c, y0 + e), (x1 - c, y0 + e), (x1 - e, y0 + c), (x1 - e, y1 - c), (x1 - c, y1 - e),
                 (x0 + c, y1 - e), (x0 + e, y1 - c), (x0 + e, y0 + c)):
        ol.Append(mm(CX + x), mm(CY + y))
    z.SetIslandRemovalMode(pcbnew.ISLAND_REMOVAL_MODE_ALWAYS)
    z.SetLocalClearance(mm(0.25)); z.SetMinThickness(mm(0.2))
    z.SetPadConnection(pcbnew.ZONE_CONNECTION_THERMAL); z.SetThermalReliefGap(mm(0.3)); z.SetThermalReliefSpokeWidth(mm(0.35))
    b.Add(z)

# ---- labels
def text(s, x, y, size=0.8, layer=pcbnew.F_SilkS, mirror=False):
    t = pcbnew.PCB_TEXT(b); t.SetText(s); t.SetPosition(V(x, y)); t.SetLayer(layer)
    t.SetTextSize(pcbnew.VECTOR2I(mm(size), mm(size))); t.SetTextThickness(mm(0.15)); t.SetMirrored(mirror); b.Add(t)
for nn, lab in (("VBUS", "5V"), ("DP", "D+"), ("DN", "D-"), ("GND", "G")):
    text(lab, WP[nn][0], WP[nn][1] - 1.55, 0.8)
text("Pocket P1", 0, y0 + 4.8, 0.8, pcbnew.B_SilkS, True)
text("R2", 2.9, ROW_B + 2.6, 0.8, pcbnew.B_SilkS, True)

pcbnew.ZONE_FILLER(b).Fill(b.Zones())
pcbnew.SaveBoard(OUT, b)
print("saved", OUT)
