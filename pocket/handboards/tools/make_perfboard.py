"""The prototype's button perfboard, ordered as a bare board with the others (replaces a bought, cut perfboard).

  "%LOCALAPPDATA%\\Programs\\KiCad\\10.0\\bin\\python.exe" tools\\make_perfboard.py

74 x 34 mm, the size in the 3D model, so nothing needs cutting: a 2.54 mm grid of separate plated holes
(1.0 mm, 1.8 mm pads, both sides) like a normal perfboard, plus 4 M2 holes in the corners. You place the
6 x 6 mm push buttons where the 3D model shows them and wire each to the core board's button pads.
"""
import os
import pcbnew

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(os.path.dirname(HERE), "pocket_perfboard.kicad_pcb")
mm = pcbnew.FromMM
CX, CY = 100.0, 100.0
W, H, P = 74.0, 34.0, 2.54
V = lambda x, y: pcbnew.VECTOR2I(mm(CX + x), mm(CY + y))

b = pcbnew.BOARD()
b.SetCopperLayerCount(2)
x0, x1, y0, y1 = -W / 2, W / 2, -H / 2, H / 2
r = 1.5
def edge(shape, *pts):
    s = pcbnew.PCB_SHAPE(b); s.SetShape(shape); s.SetLayer(pcbnew.Edge_Cuts); s.SetWidth(mm(0.1))
    if shape == pcbnew.SHAPE_T_SEGMENT:
        s.SetStart(V(*pts[0])); s.SetEnd(V(*pts[1]))
    else:
        s.SetArcGeometry(V(*pts[0]), V(*pts[1]), V(*pts[2]))
    b.Add(s)
k = r * (1 - 0.7071)
edge(pcbnew.SHAPE_T_SEGMENT, (x0 + r, y0), (x1 - r, y0)); edge(pcbnew.SHAPE_T_SEGMENT, (x1, y0 + r), (x1, y1 - r))
edge(pcbnew.SHAPE_T_SEGMENT, (x1 - r, y1), (x0 + r, y1)); edge(pcbnew.SHAPE_T_SEGMENT, (x0, y1 - r), (x0, y0 + r))
edge(pcbnew.SHAPE_T_ARC, (x1 - r, y0), (x1 - k, y0 + k), (x1, y0 + r)); edge(pcbnew.SHAPE_T_ARC, (x1, y1 - r), (x1 - k, y1 - k), (x1 - r, y1))
edge(pcbnew.SHAPE_T_ARC, (x0 + r, y1), (x0 + k, y1 - k), (x0, y1 - r)); edge(pcbnew.SHAPE_T_ARC, (x0, y0 + r), (x0 + k, y0 + k), (x0 + r, y0))

HOLES = [(sx * (W / 2 - 2.5), sy * (H / 2 - 2.5)) for sx in (-1, 1) for sy in (-1, 1)]
fp = pcbnew.FOOTPRINT(b); fp.SetReference("PB1"); fp.SetValue("2.54 mm grid"); b.Add(fp)
fp.Reference().SetVisible(False); fp.Value().SetVisible(False)
nx, ny = int((W - 3.0) // P) + 1, int((H - 3.0) // P) + 1
gx0, gy0 = -(nx - 1) * P / 2, -(ny - 1) * P / 2
n = 0
for i in range(nx):
    for j in range(ny):
        x, y = gx0 + i * P, gy0 + j * P
        if any((x - hx) ** 2 + (y - hy) ** 2 < 3.2 ** 2 for hx, hy in HOLES):
            continue
        n += 1
        p = pcbnew.PAD(fp); p.SetNumber(str(n)); p.SetAttribute(pcbnew.PAD_ATTRIB_PTH); p.SetLayerSet(pcbnew.PAD.PTHMask())
        p.SetShape(pcbnew.PAD_SHAPE_CIRCLE); p.SetSize(pcbnew.VECTOR2I(mm(1.8), mm(1.8))); p.SetDrillSize(pcbnew.VECTOR2I(mm(1.0), mm(1.0)))
        fp.Add(p); p.SetPosition(V(x, y))
for hx, hy in HOLES:
    p = pcbnew.PAD(fp); p.SetAttribute(pcbnew.PAD_ATTRIB_NPTH); p.SetLayerSet(pcbnew.PAD.UnplatedHoleMask())
    p.SetShape(pcbnew.PAD_SHAPE_CIRCLE); p.SetSize(pcbnew.VECTOR2I(mm(2.2), mm(2.2))); p.SetDrillSize(pcbnew.VECTOR2I(mm(2.2), mm(2.2)))
    fp.Add(p); p.SetPosition(V(hx, hy))
pcbnew.SaveBoard(OUT, b)
print("saved", OUT, "holes", n)
