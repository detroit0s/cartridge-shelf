"""Bring the ROUTED core board in line with a changed schematic, keeping the routing that is still valid.

  kicad-cli sch export netlist --format kicadsexpr -o core.net pocket_coreboard.kicad_sch
  python tools\\update_core.py core.net out.kicad_pcb

Parts whose footprint changed are swapped in place (same position, side and rotation unless MOVES says otherwise),
new parts are put at MOVES positions, values and pad nets are refreshed from the netlist. Tracks and vias that
touched a removed pad, or that end up on a different net, are deleted along with whatever dangles afterwards.
The missing connections are then routed again (Freerouting), unlike place_core.py, which starts from nothing.
"""
import os, sys
import pcbnew

HERE = os.path.dirname(os.path.abspath(__file__))
PRJ = os.path.dirname(HERE)
sys.path.insert(0, os.path.join(PRJ, "..", "..", "pi", "handheld", "kicad", "tools"))
from kicad_writer import parse, unq  # noqa: E402

KFP = os.path.expandvars(r"%LOCALAPPDATA%\Programs\KiCad\10.0\share\kicad\footprints")
NET = sys.argv[1] if len(sys.argv) > 1 else os.path.join(PRJ, "core.net")
OUT = sys.argv[2] if len(sys.argv) > 2 else os.path.join(PRJ, "pocket_coreboard.kicad_pcb")
CX, CY = 100.0, 100.0
mm = pcbnew.FromMM

# new or moved parts: ref -> (x, y, rotation, side), the 3D model's coordinates (see place_core.py)
MOVES = {
    "U15": (16.2, 5.4, 0, "F"),       # MAX98357A (the strip where the amp module's pads were is too narrow)
    "C39": (16.2, 7.6, 0, "F"),       # 10u, next to VDD
    "C40": (18.3, 5.4, 90, "F"),      # 100n
    "R41": (14.3, 5.4, 90, "F"),      # 100k SD_MODE
    "J8": (20.6, -11.4, 90, "F"),     # speaker pads, in the strip
}


def parse_netlist(path):
    tree = parse(open(path, encoding="utf-8").read())[0]
    kids = lambda node, tag: [c for c in node if isinstance(c, list) and c and c[0] == tag]
    val = lambda node, tag: unq(kids(node, tag)[0][1]) if kids(node, tag) else ""
    comps, pads = {}, {}
    for c in kids(kids(tree, "components")[0], "comp"):
        comps[val(c, "ref")] = (val(c, "value"), val(c, "footprint"))
    for n in kids(kids(tree, "nets")[0], "net"):
        for node in kids(n, "node"):
            pads.setdefault(val(node, "ref"), {})[val(node, "pin")] = val(n, "name")
    return comps, pads


def load_fp(libid):
    lib, name = libid.split(":")
    path = os.path.join(PRJ, lib + ".pretty") if lib == "Core" else os.path.join(KFP, lib + ".pretty")
    fp = pcbnew.FootprintLoad(path, name)
    fp.SetFPID(pcbnew.LIB_ID(lib, name))        # keep the library nickname, as the schematic has it
    return fp


def TR(b):
    return [t.Cast() for t in b.GetTracks()]


def pos(x, y):
    return pcbnew.VECTOR2I(mm(CX + x), mm(CY - y))


def main():
    comps, padnets = parse_netlist(NET)
    b = pcbnew.LoadBoard(os.path.join(PRJ, "pocket_coreboard.kicad_pcb"))
    onboard = {fp.GetReference(): fp for fp in b.GetFootprints()}
    nets = {}
    def net(name):
        if name not in nets:
            ni = b.FindNet(name)
            if ni is None:
                ni = pcbnew.NETINFO_ITEM(b, name); b.Add(ni)
            nets[name] = ni
        return nets[name]

    dead_pts = []          # (x, y, layerset) of removed pads: tracks ending there go
    def kill(fp):
        for p in fp.Pads():
            dead_pts.append((p.GetPosition(), p.GetLayerSet(), p.GetBoundingBox()))
        b.Remove(fp)

    newfps = []
    changed = []
    for ref, (value, libid) in sorted(comps.items()):
        old = onboard.get(ref)
        if old is not None and old.GetFPIDAsString() == libid and ref not in MOVES:
            old.SetValue(value)
            continue
        fp = load_fp(libid)
        fp.SetReference(ref); fp.SetValue(value)
        b.Add(fp)
        if ref in MOVES:
            x, y, rot, side = MOVES[ref]
        else:
            side = "B" if old.IsFlipped() else "F"
            rot = old.GetOrientationDegrees()
            x, y = pcbnew.ToMM(old.GetPosition().x) - CX, CY - pcbnew.ToMM(old.GetPosition().y)
        if side == "B":
            fp.Flip(fp.GetPosition(), pcbnew.FLIP_DIRECTION_LEFT_RIGHT)
        fp.SetOrientationDegrees(rot); fp.SetPosition(pos(x, y))
        if old is not None:
            kill(old)
        changed.append(ref)
        newfps.append((fp, x, y, rot))
    for ref, fp in onboard.items():
        if ref not in comps and not ref.startswith(("H", "#", "MH", "LOGO")):
            kill(fp); changed.append(ref + " (removed)")

    # find room for each new/changed part near its spot: no overlap with other parts (THT: both sides),
    # inside the board, not in the edge band
    def box(fp, grow=0.1):
        bb = fp.GetBoundingBox(False)
        g = mm(grow)
        return (bb.GetLeft() - g, bb.GetTop() - g, bb.GetRight() + g, bb.GetBottom() + g)
    def tht(fp):
        return any(p.GetAttribute() == pcbnew.PAD_ATTRIB_PTH for p in fp.Pads())
    def clash(fp):
        a = box(fp)
        edge = b.GetBoardEdgesBoundingBox()
        e = mm(0.6)
        if a[0] < edge.GetLeft() + e or a[1] < edge.GetTop() + e or a[2] > edge.GetRight() - e or a[3] > edge.GetBottom() - e:
            return True
        for o in b.GetFootprints():
            if o.GetReference() == fp.GetReference():
                continue
            if not (tht(fp) or tht(o) or o.IsFlipped() == fp.IsFlipped()):
                continue
            c = box(o, 0)
            if a[0] < c[2] and a[2] > c[0] and a[1] < c[3] and a[3] > c[1]:
                return True
        return False
    for k, (fp, *_) in enumerate(newfps):      # park them all off the board, then place the biggest first
        fp.SetPosition(pos(300 + 20 * k, 300))
    area = lambda f: (lambda a: (a[2] - a[0]) * (a[3] - a[1]))(box(f, 0))
    for fp, x, y, rot in sorted(newfps, key=lambda e: -area(e[0])):
        best = None
        for r in [k * 0.25 for k in range(0, 81)]:
            for ang in range(0, 360, 10) if r else [0]:
                import math
                dx, dy = r * math.cos(math.radians(ang)), r * math.sin(math.radians(ang))
                for rr in (rot, rot + 90):
                    fp.SetOrientationDegrees(rr); fp.SetPosition(pos(x + dx, y + dy))
                    if not clash(fp):
                        best = (x + dx, y + dy, rr); break
                if best: break
            if best: break
        if best is None:
            fp.SetOrientationDegrees(rot + 90); fp.SetPosition(pos(x, y)); a = box(fp)
            print("clash list", [(o.GetReference(), [round(pcbnew.ToMM(v), 1) for v in box(o, 0)]) for o in b.GetFootprints() if o.GetReference() != fp.GetReference() and box(o, 0)[0] < a[2] and box(o, 0)[2] > a[0] and box(o, 0)[1] < a[3] and box(o, 0)[3] > a[1]], [round(pcbnew.ToMM(v), 1) for v in a])
            raise SystemExit("no room for " + fp.GetReference())
        fp.SetOrientationDegrees(best[2]); fp.SetPosition(pos(best[0], best[1]))
        print("  %s at (%.2f, %.2f) rot %d" % (fp.GetReference(), best[0], best[1], best[2]))

    # pad nets from the netlist
    for fp in b.GetFootprints():
        m = padnets.get(fp.GetReference(), {})
        for p in fp.Pads():
            n = m.get(p.GetNumber())
            if n:
                p.SetNet(net(n))
            elif p.GetNumber():
                p.SetNetCode(0)

    # tracks/vias: drop those touching removed pads or a pad of another net, then whatever dangles
    def touches_dead(t):
        pts = [t.GetStart(), t.GetEnd()] if t.GetClass() != "PCB_VIA" else [t.GetPosition()]
        return any(bb.Contains(pt) and any(t.IsOnLayer(l) for l in ls.Seq()) for pt in pts for (_, ls, bb) in dead_pts)
    def under_new(t):
        if t.GetClass() == "PCB_VIA":
            pts = [(t.GetPosition().x, t.GetPosition().y)]
        else:
            s0, e0 = t.GetStart(), t.GetEnd()
            pts = [(s0.x + (e0.x - s0.x) * k / 20, s0.y + (e0.y - s0.y) * k / 20) for k in range(21)]
        w = (t.GetWidth(pcbnew.F_Cu) if t.GetClass() == "PCB_VIA" else t.GetWidth()) // 2 + mm(0.12)
        for fp, *_ in newfps:
            if not (tht(fp) or t.GetClass() == "PCB_VIA" or t.IsOnLayer(pcbnew.B_Cu if fp.IsFlipped() else pcbnew.F_Cu)):
                continue
            a = box(fp, 0)
            if any(a[0] - w < qx < a[2] + w and a[1] - w < qy < a[3] + w for qx, qy in pts):
                return True
        return False
    gone = [t for t in TR(b) if touches_dead(t) or under_new(t)]
    for t in gone:
        b.Remove(t)
    pad_at = []
    for fp in b.GetFootprints():
        for p in fp.Pads():
            pad_at.append(p)
    def mismatched(t):
        pts = [t.GetStart(), t.GetEnd()] if t.GetClass() != "PCB_VIA" else [t.GetPosition()]
        for p in pad_at:
            if p.GetNetCode() != t.GetNetCode() and any(p.HitTest(pt) for pt in pts) and \
                    any(t.IsOnLayer(l) for l in p.GetLayerSet().Seq()):
                return True
        return False
    bad = [t for t in TR(b) if mismatched(t)]
    for t in bad:
        b.Remove(t)
    removed = len(gone) + len(bad)
    # dangling: an end that meets no other track end, via or pad of the same net (worked out on plain data)
    recs = []
    for t in TR(b):
        via = t.GetClass() == "PCB_VIA"
        pts = [t.GetPosition()] if via else [t.GetStart(), t.GetEnd()]
        recs.append(dict(t=t, via=via, net=t.GetNetCode(), pts=[(q.x, q.y) for q in pts],
                         layers=set(t.GetLayerSet().Seq())))
    pads = [(p.GetNetCode(), p, set(p.GetLayerSet().Seq())) for p in pad_at]
    def on_pad(r, pt):
        v = pcbnew.VECTOR2I(pt[0], pt[1])
        return any(n == r["net"] and (ls & r["layers"]) and p.HitTest(v) for n, p, ls in pads)
    for r in recs:
        r["pad"] = [on_pad(r, pt) for pt in r["pts"]]
    alive = set(range(len(recs)))
    while True:
        ends = {}
        for k in alive:
            for pt in recs[k]["pts"]:
                ends.setdefault((recs[k]["net"], pt), set()).add(k)
        dang = [k for k in alive if not recs[k]["via"] and
                not all(recs[k]["pad"][m] or len(ends[(recs[k]["net"], pt)]) > 1 for m, pt in enumerate(recs[k]["pts"]))]
        if not dang:
            break
        alive -= set(dang)
    zoned = {z.GetNetCode() for z in b.Zones()}          # plane stitching vias have no tracks: keep those
    used = {(recs[k]["net"], pt) for k in alive if not recs[k]["via"] for pt in recs[k]["pts"]}
    lone = {k for k in alive if recs[k]["via"] and recs[k]["net"] not in zoned and (recs[k]["net"], recs[k]["pts"][0]) not in used}
    alive -= lone
    for k in range(len(recs)):
        if k not in alive:
            b.Remove(recs[k]["t"])
    removed += len(recs) - len(alive)
    pcbnew.SaveBoard(OUT, b)
    print("changed:", ", ".join(changed))
    print("tracks/vias removed:", removed)


main()
