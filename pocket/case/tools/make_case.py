"""Printable case for the hand-wired prototype (P1): front half, back half, buttons, lens. Writes STL files.

  "%LOCALAPPDATA%\\Programs\\KiCad\\10.0\\bin\\python.exe" tools\\make_case.py  (needs manifold3d on the path:
  pip install --target <folder> manifold3d, then set PYLIBS=<folder>)

Same shape and sizes as the 3D model (pocket/model/model.js, prototype): 80.5 x 127.6 x 21 mm, rounded corners
R7, 1.6 mm walls, split in the middle. Coordinates are the model's: mm, origin at the centre, x right, y up
(screen at the top), z out of the front.
Two versions, only the fits differ:
  fdm_a1mini  for a 0.4 mm nozzle FDM printer (Bambu A1 mini): 0.3 mm gap round the buttons, 1.7 mm screw pilots
  resin       for a resin printer or a print service: 0.2 mm gaps, 1.6 mm pilots
Screws: 4 x M2 x 14 self-tapping (or M2 heat-set inserts: drill the pilots to 3.2 mm), 2 x M2 x 6 for the USB board.
"""
import os, sys, json
import numpy as np
sys.path.insert(0, os.environ.get("PYLIBS", ""))
import manifold3d as mf
from manifold3d import Manifold as M, CrossSection as CS

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(os.path.dirname(HERE), "stl")
Q = 64                                         # circle segments

# ---------------------------------------------------------------- sizes (from model.js, prototype)
W, H, T, R, WALL = 80.5, 127.6, 21.0, 7.0, 1.6
ZF = T / 2                                     # 10.5: front face; back face at -10.5
PLATE_IN_F, PLATE_IN_B = ZF - WALL, -ZF + WALL  # inner faces of the front and back plates: 8.9 / -8.9
LW, LH, LY = 78.1, 67.5, 26.65                 # lens (recess in the front)
PANEL = (76.9, 63.9, 26.25, 6.3, 9.5)          # w, h, centre y, z back, z front
DP, AB, SS, MENU, SPK = (-19.5, -27), [(23, -21.5), (10.5, -28.5)], [(-8, -46), (8, -46)], (0, -36), (22, -48)
SPEAKER = (22, -44, 10.0)                      # centre and radius of the 20 mm speaker (z 2..5)
CZ = ZF - 12.6                                 # cartridge centre plane: -2.1
SLOT = (59.0, 9.2)                             # cartridge opening in the top wall
SHOULDER_X, SHOULDER_SW_X = 34.0, 32.0         # shoulder buttons and their right-angle switches
SCREWS_TOP, SCREWS_BOT = [(-36.6, 53.6), (36.6, 53.6)], [(-31.0, -57.0), (31.0, -57.0)]
USB_Y0 = -62.0                                 # USB board's lower edge (its connector sticks out 0.5 mm more)
USB_HOLES = [(-7.7, -50.0), (7.7, -50.0)]      # its M2 holes
USB_PCB_Z = (-4.9, -3.3)                       # USB board, component side to the front
USB_Z = USB_PCB_Z[1] + 1.63                    # centre of the USB-C socket's mouth
SD = dict(y0=-5.2, y1=11.1, z0=1.3, z1=3.1)    # microSD socket where it passes the right wall
PWR = dict(y=46.5, z=0.5)                      # power switch (C&K OS102011, lever out through the left wall)
CARTSW = (32.5, 13.2)                          # cartridge-type switch (OS102011, lever out through the back), clear of the slot

VARIANTS = {
    "fdm_a1mini": dict(gap=0.1, pilot=1.7, thru=2.5, usb=(9.6, 3.8)),
    "resin": dict(gap=0.2, pilot=1.6, thru=2.3, usb=(9.4, 3.6)),
}


# ---------------------------------------------------------------- helpers
def rr(w, h, r, cx=0.0, cy=0.0):
    r = max(0.01, min(r, w / 2 - 0.01, h / 2 - 0.01))
    return CS.square((w - 2 * r, h - 2 * r), True).offset(r, mf.JoinType.Round, quality=Q).translate((cx, cy))
def ext(cs, z0, z1):
    return M.extrude(cs, z1 - z0).translate((0, 0, z0))
def box(x0, x1, y0, y1, z0, z1):
    return M.cube((x1 - x0, y1 - y0, z1 - z0)).translate((x0, y0, z0))
def cyl(x, y, r, z0, z1):
    return M.cylinder(z1 - z0, r, r, Q).translate((x, y, z0))
def thru_y(cs_xz, y0, y1):
    """Cut along y: cs drawn in (x, z)."""
    return M.extrude(cs_xz, y1 - y0).rotate((90, 0, 0)).translate((0, y1, 0))
def thru_x(cs_yz, x0, x1):
    """Cut along x: cs drawn in (y, z)."""
    cs = cs_yz.transform([[0, -1, 0], [1, 0, 0]])  # (y, z) -> (u, v) = (-z, y); 2 x 3 affine
    return M.extrude(cs, x1 - x0).rotate((0, 90, 0)).translate((x0, 0, 0))
def cross(cx, cy, a, L):
    pts = [(cx - a, cy + L), (cx + a, cy + L), (cx + a, cy + a), (cx + L, cy + a), (cx + L, cy - a), (cx + a, cy - a),
           (cx + a, cy - L), (cx - a, cy - L), (cx - a, cy - a), (cx - L, cy - a), (cx - L, cy + a), (cx - a, cy + a)]
    return CS([pts[::-1]])                     # counter-clockwise
def union(parts):
    return M.batch_boolean(parts, mf.OpType.Add) if parts else M()


def build(v):
    g = v["gap"]
    outer_cs, cavity_cs = rr(W, H, R), rr(W - 2 * WALL, H - 2 * WALL, R - WALL)
    shell = ext(outer_cs, -ZF, ZF) - ext(cavity_cs, -ZF + WALL, ZF - WALL)
    outer_solid = ext(outer_cs, -ZF, ZF)

    # ---- cuts through both halves (edges)
    cuts = [
        thru_y(rr(SLOT[0], SLOT[1], 1.5, 0, CZ), H / 2 - 2.5, H / 2 + 1),                                    # cartridge
        thru_y(rr(v["usb"][0], v["usb"][1], 1.6, 0, USB_Z), -H / 2 - 1, -H / 2 + 2.5),                       # USB-C
        thru_y(rr(12.6, 6.6, 2.5, 0, USB_Z), -H / 2 - 1, -H / 2 + 1.0),                                      # plug recess
        box(W / 2 - 2.2, W / 2 + 1, SD["y0"], SD["y1"], SD["z0"], SD["z1"]),                                  # microSD
        box(W / 2 - 0.7, W / 2 + 1, SD["y0"] - 2, SD["y1"] + 2, SD["z0"] - 1.6, SD["z1"] + 1.6),             # finger dip
        thru_x(rr(5.0, 2.6, 1.0, PWR["y"], PWR["z"]), -W / 2 - 1, -W / 2 + 2.5),                             # power lever
    ]
    for s in (-1, 1):                                                                                         # shoulders
        cuts.append(thru_y(rr(7.4, 5.9, 2.4, s * SHOULDER_X, -6.05), H / 2 - 3.6, H / 2 + 1))
    shell = shell - union(cuts)

    # ---- FRONT half
    front = shell ^ box(-W, W, -H, H, 0, ZF + 1)
    holes = [rr(LW + 2 * g, LH + 2 * g, 3, 0, LY)]                                                           # lens recess
    f_cuts = [ext(holes[0], ZF - 1.0, ZF + 1)]
    f_cuts.append(ext(rr(PANEL[0] + 0.3, PANEL[1] + 0.3, 0.5, 0, PANEL[2]), PLATE_IN_F - .1, ZF))            # panel window
    f_cuts.append(ext(cross(*DP, 4.6, 12.2), PLATE_IN_F - .1, ZF + 1))
    for x, y in AB:
        f_cuts.append(cyl(x, y, 5.3, PLATE_IN_F - .1, ZF + 1))
    for x, y in SS:
        f_cuts.append(ext(rr(10.4, 3.8, 1.9, x, y), PLATE_IN_F - .1, ZF + 1))
    f_cuts.append(cyl(*MENU, 2.4, PLATE_IN_F - .1, ZF + 1))
    for i in range(-2, 3):
        for j in range(-2, 3):
            if i * i + j * j <= 5:
                f_cuts.append(cyl(SPK[0] + i * 2.6, SPK[1] + j * 2.6, 0.75, PLATE_IN_F - .1, ZF + 1))
    front = front - union(f_cuts)
    adds = [
        box(-20, 20, PANEL[2] + PANEL[1] / 2 + 0.25, PANEL[2] + PANEL[1] / 2 + 1.25, PANEL[3], PLATE_IN_F + .05),   # panel stops
        box(-30, -11, PANEL[2] - PANEL[1] / 2 - 1.25, PANEL[2] - PANEL[1] / 2 - 0.25, PANEL[3], PLATE_IN_F + .05),
        box(11, 30, PANEL[2] - PANEL[1] / 2 - 1.25, PANEL[2] - PANEL[1] / 2 - 0.25, PANEL[3], PLATE_IN_F + .05),
    ]
    import math
    for ang in (0, 90, 135, 270):                                                                            # speaker tabs
        a = math.radians(ang); r0 = SPEAKER[2] + 0.3
        cx, cy = SPEAKER[0] + (r0 + 0.5) * math.cos(a), SPEAKER[1] + (r0 + 0.5) * math.sin(a)
        adds.append(ext(CS.square((1.0, 2.0), True).rotate(ang).translate((cx, cy)), 5.1, PLATE_IN_F + .05))
    for x, y in SCREWS_BOT:
        adds.append(cyl(x, y, 2.4, 0, PLATE_IN_F + .05))
    for x, y in SCREWS_TOP:
        adds.append(cyl(x, y, 2.3, 0, PANEL[3] - 0.2))
    # alignment lip below the seam, against the inside of the walls, broken where things pass
    lip = ext(cavity_cs - rr(W - 2 * WALL - 1.6, H - 2 * WALL - 1.6, R - WALL - 0.8), -1.5, 0.01)
    lip = lip - union([box(-31.5, 31.5, 50, 70, -3, 1), box(-12.5, 12.5, -70, -50, -3, 1),
                       box(-50, 0, PWR["y"] - 5.5, PWR["y"] + 5.5, -3, 1), box(0, 50, SD["y0"] - 1, SD["y1"] + 1, -3, 1)]
                      + [cyl(x, y, 2.9, -3, 1) for x, y in SCREWS_TOP + SCREWS_BOT])
    adds.append(lip)
    # power switch cradle (front part)
    for y in (PWR["y"] - 4.3 - 0.2 - 0.8, PWR["y"] + 4.3 + 0.2):
        adds.append(box(-W / 2 + WALL - .05, -W / 2 + WALL + 4.0, y, y + 0.8, 0, PWR["z"] + 2.15))
    front = (front + union(adds)) ^ outer_solid
    pil = [cyl(x, y, v["pilot"] / 2, -0.1, PLATE_IN_F - 1.4) for x, y in SCREWS_BOT] + \
          [cyl(x, y, v["pilot"] / 2, -0.1, PANEL[3] - 0.7) for x, y in SCREWS_TOP]
    front = front - union(pil)

    # ---- BACK half
    back = shell ^ box(-W, W, -H, H, -ZF - 1, 0)
    b_adds = []
    for x, y in SCREWS_BOT:
        b_adds.append(cyl(x, y, 2.4, PLATE_IN_B - .05, 0))
    for x, y in SCREWS_TOP:
        b_adds.append(cyl(x, y, 2.3, PLATE_IN_B - .05, 0))
    for x, y in USB_HOLES:                                                                                    # USB board posts
        b_adds.append(cyl(x, y, 2.2, PLATE_IN_B - .05, USB_PCB_Z[0]))
    sx, sy = CARTSW                                                                                           # switch pocket
    pocket = ext(rr(8.9 + 2.4, 4.6 + 2.4, 1.0, sx, sy) - rr(8.9, 4.6, 0.4, sx, sy), PLATE_IN_B - .05, PLATE_IN_B + 4.7)
    ledges = [box(sx - 4.45, sx - 3.25, sy - 2.3, sy + 2.3, PLATE_IN_B - .05, PLATE_IN_B + 1.5),
              box(sx + 3.25, sx + 4.45, sy - 2.3, sy + 2.3, PLATE_IN_B - .05, PLATE_IN_B + 1.5)]
    b_adds += [pocket] + ledges
    for y in (PWR["y"] - 4.3 - 0.2 - 0.8, PWR["y"] + 4.3 + 0.2):                                             # power cradle
        b_adds.append(box(-W / 2 + WALL - .05, -W / 2 + WALL + 4.0, y, y + 0.8, PWR["z"] - 2.15, 0))
    back = (back + union(b_adds)) ^ outer_solid
    b_cuts = [ext(rr(5.0, 2.6, 1.0, sx, sy), -ZF - 1, PLATE_IN_B + 0.1)]                                     # switch lever
    for x, y in SCREWS_BOT + SCREWS_TOP:
        b_cuts.append(cyl(x, y, v["thru"] / 2, -ZF - 1, 0.1))
        b_cuts.append(cyl(x, y, 2.2, -ZF - 1, -ZF + 1.0))                                                    # screw heads
    for x, y in USB_HOLES:
        b_cuts.append(cyl(x, y, v["pilot"] / 2, PLATE_IN_B + 1.0, USB_PCB_Z[0] + 0.1))
    back = back - union(b_cuts)

    # ---- buttons (assembly position; each has a base wider than its hole, inside the case, so it prints flat)
    inside = ext(cavity_cs.offset(-0.3, mf.JoinType.Round, quality=Q), -ZF + WALL + .3, ZF - WALL)
    btn = {}
    z0, ftop = 6.3, PLATE_IN_F - 0.1                                                                         # above the switches
    btn["dpad"] = ext(cross(*DP, 4.2 + g, 11.8 + g), z0, ZF + 0.8) + ext(cross(*DP, 5.5, 13.1), z0, ftop) \
        + cyl(*DP, 1.2, 2.0, z0 + .01)
    for n, (x, y) in zip(("a", "b"), AB):
        btn[n] = cyl(x, y, 4.9 + g, z0, ZF + 0.8) + cyl(x, y, 6.3, z0, ftop)
    for n, (x, y) in zip(("select", "start"), SS):
        btn[n] = ext(rr(9.6 + 2 * g, 3.2 + 2 * g, 1.6 + g, x, y), z0, ZF + 0.5) + ext(rr(12.0, 5.6, 2.8, x, y), z0, ftop)
    btn["menu"] = cyl(*MENU, 2.0 + g, z0, ZF + 0.5) + cyl(*MENU, 3.3, z0, ftop)
    for n, s in (("l", -1), ("r", 1)):
        x = s * SHOULDER_X
        body = thru_y(rr(7.0 + 2 * g - .4, 5.5 + 2 * g - .4, 2.2, x, -6.05), H / 2 - 2.6, H / 2 + 1.0)
        flange = thru_y(rr(9.0, 6.9, 2.4, x, -5.35), H / 2 - 2.6, H / 2 - 1.8) ^ inside
        nub = thru_y(rr(2.0, 2.0, 0.6, s * SHOULDER_SW_X, -5.5), H / 2 - 3.2, H / 2 - 2.5)
        btn["shoulder_" + n] = body + flange + nub
    lens = ext(rr(LW - 0.3, LH - 0.3, 2.8, 0, LY), ZF - 1.0, ZF)
    return front, back, btn, lens


# ---------------------------------------------------------------- checks against the parts inside
PARTS = [  # name, x0, x1, y0, y1, z0, z1 (from the 3D model, prototype, after this layout's moves)
    ("panel", -38.45, 38.45, -5.7, 58.2, 6.3, 9.5), ("screen flex", -9, 9, -9.85, -5.35, 6.72, 6.88),
    ("core board", -38.55, 38.55, -14, 43, 2.9, 3.9), ("FPC connector", -13.1, 13.1, -13.54, -5.56, 3.9, 5.9),
    ("module", -37.05, -9.95, -13.05, 14.05, -0.1, 2.9), ("battery plug", 11.51, 18.49, -12.25, -6.65, -3.1, 2.9),
    ("microSD (inside)", 22.63, 38.4, -4.92, 10.86, 1.5, 2.9), ("cartridge pins", -23.55, 23.55, 16.8, 26.2, -0.75, -0.45),
    ("cartridge", -28.5, 28.5, 17, 63.8, -6.1, 1.9), ("cartridge slot", -31, 31, 17, 26, -6.1, 2.9),
    ("perfboard", -37, 37, -50, -16, 0.3, 1.9), ("speaker", 12, 32, -54, -34, 2, 5),
    ("battery", -36, 14, -47.6, -12.6, -8.15, -0.15), ("USB board", -10.2, 10.2, -62.0, -47.8, -4.9, 0.1),
    ("power switch", -38.6, -33.9, 42.2, 50.8, -1.65, 2.65),
    ("shoulder switch L", -35, -29, 56.15, 60.45, -8.5, -2.5), ("shoulder switch R", 29, 35, 56.15, 60.45, -8.5, -2.5),
    ("cart-type switch", 28.2, 36.8, 11.05, 15.35, -7.4, -2.7),
] + [(n + " switch", x - 3, x + 3, y - 3, y + 3, 1.9, 6.2) for n, (x, y) in
     (("up", (-19.5, -19)), ("down", (-19.5, -35)), ("left", (-27.5, -27)), ("right", (-11.5, -27)),
      ("A", (23, -21.5)), ("B", (10.5, -28.5)), ("select", (-8, -46)), ("start", (8, -46)), ("menu", (0, -36)))]


def check(name, solid):
    bad = []
    for p in PARTS:
        n, x0, x1, y0, y1, z0, z1 = p
        if name.startswith("btn_shoulder") and "shoulder switch" in n:
            continue
        vol = (solid ^ box(x0, x1, y0, y1, z0, z1)).volume()
        if vol > 0.02:
            bad.append(f"{n} ({vol:.2f} mm3)")
    return bad


def stl(path, solid):
    mesh = solid.to_mesh()
    v = np.asarray(mesh.vert_properties)[:, :3].astype(np.float32)
    t = np.asarray(mesh.tri_verts).astype(np.int64)
    a, b, c = v[t[:, 0]], v[t[:, 1]], v[t[:, 2]]
    n = np.cross(b - a, c - a); n /= np.maximum(np.linalg.norm(n, axis=1, keepdims=True), 1e-12)
    rec = np.zeros(len(t), dtype=[("n", "<f4", 3), ("a", "<f4", 3), ("b", "<f4", 3), ("c", "<f4", 3), ("x", "<u2")])
    rec["n"], rec["a"], rec["b"], rec["c"] = n, a, b, c
    with open(path, "wb") as f:
        f.write(b"Cartridge Pocket mini P1 case".ljust(80, b" ")); f.write(np.uint32(len(t)).tobytes()); f.write(rec.tobytes())


def on_bed(solid, flip=False, side=None):
    """Turn a part to its printing position and put it on z = 0, centred."""
    if flip:
        solid = solid.rotate((180, 0, 0))
    if side == "y+":                                   # shoulder buttons: outer face down
        solid = solid.rotate((-90, 0, 0))
    lo, hi = np.array(solid.bounding_box()[:3]), np.array(solid.bounding_box()[3:])
    return solid.translate((-(lo[0] + hi[0]) / 2, -(lo[1] + hi[1]) / 2, -lo[2]))


def main():
    report = {}
    for vname, v in VARIANTS.items():
        front, back, btn, lens = build(v)
        d = os.path.join(OUT, vname); os.makedirs(d, exist_ok=True)
        parts = {"front_shell": (front, True, None), "back_shell": (back, False, None), "lens": (lens, False, None)}
        parts.update({"btn_" + k: (s, k == "dpad", "y+" if k.startswith("shoulder") else None) for k, s in btn.items()})
        rep = {}
        for name, (s, flip, side) in parts.items():
            assert s.status() == mf.Error.NoError, (name, s.status())
            issues = check(name, s) if name != "lens" else []
            stl(os.path.join(d, f"pocket_p1_{name}.stl"), on_bed(s, flip, side))
            bb = s.bounding_box()
            rep[name] = dict(size=[round(bb[3] - bb[0], 1), round(bb[4] - bb[1], 1), round(bb[5] - bb[2], 1)],
                             volume_cm3=round(s.volume() / 1000, 2), genus=s.genus(), clashes=issues)
        report[vname] = rep
    json.dump(report, open(os.path.join(OUT, "report.json"), "w"), indent=1)
    for vname, rep in report.items():
        print(vname)
        for k, r in rep.items():
            print(f"  {k:18s} {r['size']} {r['volume_cm3']} cm3  clashes: {r['clashes'] or 'none'}")


main()
