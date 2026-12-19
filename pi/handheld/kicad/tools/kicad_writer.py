"""Minimal KiCad 10 schematic writer.

Places symbols on a grid and connects every pin with a short wire and a
global label (one label per pin). Unused pins get a no-connect flag.
Run with KiCad's bundled Python. No KiCad API needed.
"""
import os, re, uuid as _uuid

KICAD_SYMBOLS = os.environ.get(
    "KICAD_SYMBOLS",
    r"C:\Users\Detro\AppData\Local\Programs\KiCad\10.0\share\kicad\symbols")
GRID = 2.54
STUB = 2.54

# ---------------------------------------------------------------- s-expr
def tokenize(s):
    return re.findall(r'\(|\)|"(?:[^"\\]|\\.)*"|[^\s()]+', s)

def parse(s):
    stack = [[]]
    for t in tokenize(s):
        if t == "(":
            stack.append([])
        elif t == ")":
            x = stack.pop(); stack[-1].append(x)
        else:
            stack[-1].append(t)
    return stack[0]

def unq(t):
    return t[1:-1].replace('\\"', '"') if isinstance(t, str) and t.startswith('"') else t

def q(s):
    return '"' + str(s).replace("\\", "\\\\").replace('"', '\\"') + '"'

def dump(node, ind=0):
    if not isinstance(node, list):
        return node
    if all(not isinstance(c, list) for c in node):
        return "(" + " ".join(node) + ")"
    head = [c for c in node if not isinstance(c, list)]
    out = "(" + " ".join(head)
    for c in node:
        if isinstance(c, list):
            out += "\n" + "\t" * (ind + 1) + dump(c, ind + 1)
    return out + "\n" + "\t" * ind + ")"

def uid():
    return str(_uuid.uuid4())

def f2(v):
    s = f"{v:.4f}".rstrip("0").rstrip(".")
    return "0" if s in ("-0", "") else s

# ---------------------------------------------------------------- symbols
_libs = {}
def _lib(path):
    if path not in _libs:
        tree = parse(open(path, encoding="utf-8").read())[0]
        _libs[path] = {unq(c[1]): c for c in tree if isinstance(c, list) and c and c[0] == "symbol"}
    return _libs[path]

def lib_path(lib):
    return lib if os.path.isabs(lib) else os.path.join(KICAD_SYMBOLS, lib + ".kicad_sym")

def get_symbol(lib, name):
    syms = _lib(lib_path(lib))
    s = syms[name]
    ext = [c for c in s if isinstance(c, list) and c and c[0] == "extends"]
    if not ext:
        return list(s)
    parent = get_symbol(lib, unq(ext[0][1]))
    pname = unq(parent[1])
    child_props = {unq(c[1]): c for c in s if isinstance(c, list) and c and c[0] == "property"}
    out = ["symbol", q(name)]
    for c in parent[2:]:
        if isinstance(c, list) and c and c[0] == "property" and unq(c[1]) in child_props:
            out.append(child_props.pop(unq(c[1])))
        elif isinstance(c, list) and c and c[0] == "symbol":
            sub = list(c)
            sub[1] = q(unq(c[1]).replace(pname, name, 1))
            out.append(sub)
        else:
            out.append(c)
    for p in child_props.values():
        out.insert(2, p)
    return out

def sym_pins(sym):
    """[(unit, number, name, etype, x, y, angle)] ; unit 0 = common."""
    res = []
    for sub in sym:
        if isinstance(sub, list) and sub and sub[0] == "symbol":
            m = re.search(r"_(\d+)_(\d+)$", unq(sub[1]))
            unit, style = int(m.group(1)), int(m.group(2))
            if style == 2:
                continue
            for p in sub:
                if isinstance(p, list) and p and p[0] == "pin":
                    at = next(c for c in p if isinstance(c, list) and c[0] == "at")
                    nm = next(c for c in p if isinstance(c, list) and c[0] == "name")
                    nu = next(c for c in p if isinstance(c, list) and c[0] == "number")
                    res.append((unit, unq(nu[1]), unq(nm[1]), p[1], float(at[1]), float(at[2]),
                                float(at[3]) if len(at) > 3 else 0.0))
    return res

def sym_units(sym):
    us = {int(re.search(r"_(\d+)_(\d+)$", unq(s[1])).group(1))
          for s in sym if isinstance(s, list) and s and s[0] == "symbol"}
    us.discard(0)
    return sorted(us) or [1]

def sym_body_bbox(sym, unit):
    """Rough bbox (lib coords) of graphics + pins for a unit."""
    xs, ys = [], []
    for sub in sym:
        if isinstance(sub, list) and sub and sub[0] == "symbol":
            m = re.search(r"_(\d+)_(\d+)$", unq(sub[1]))
            if int(m.group(1)) not in (0, unit):
                continue
            def walk(n):
                if isinstance(n, list):
                    if n and n[0] in ("start", "end", "xy", "at", "center", "mid") and len(n) >= 3:
                        try:
                            xs.append(float(n[1])); ys.append(float(n[2]))
                        except ValueError:
                            pass
                    for c in n:
                        walk(c)
            walk(sub)
    if not xs:
        return (-5, -5, 5, 5)
    return (min(xs), min(ys), max(xs), max(ys))

def box_symbol(name, ref, left, right, footprint="", description="", top=(), bottom=()):
    """Build a simple rectangle library symbol. Pins: (number, name, etype)."""
    n = max(len(left), len(right), 1)
    h = (n + 1) * GRID
    w = max([len(p[1]) for p in left + right] + [6]) * 1.27 + 5.08
    w = round(w / GRID) * GRID
    y0 = round(h / 2 / GRID) * GRID
    body = ["symbol", q(name + "_0_1"),
            ["rectangle", ["start", f2(-w / 2), f2(y0)], ["end", f2(w / 2), f2(y0 - h)],
             ["stroke", ["width", "0.254"], ["type", "default"]], ["fill", ["type", "background"]]]]
    pins = ["symbol", q(name + "_1_1")]
    def pin(num, nm, et, x, y, ang):
        return ["pin", et, "line", ["at", f2(x), f2(y), f2(ang)], ["length", "2.54"],
                ["name", q(nm), ["effects", ["font", ["size", "1.27", "1.27"]]]],
                ["number", q(num), ["effects", ["font", ["size", "1.27", "1.27"]]]]]
    for i, (num, nm, et) in enumerate(left):
        pins.append(pin(num, nm, et, -w / 2 - 2.54, y0 - GRID * (i + 1), 0))
    for i, (num, nm, et) in enumerate(right):
        pins.append(pin(num, nm, et, w / 2 + 2.54, y0 - GRID * (i + 1), 180))
    def prop(k, v, y, hide=False):
        e = ["effects", ["font", ["size", "1.27", "1.27"]]]
        if hide:
            e.append(["hide", "yes"])
        return ["property", q(k), q(v), ["at", "0", f2(y), "0"], e]
    return ["symbol", q(name), ["pin_names", ["offset", "1.016"]],
            ["exclude_from_sim", "no"], ["in_bom", "yes"], ["on_board", "yes"],
            prop("Reference", ref, y0 + 2.54), prop("Value", name, y0 - h - 2.54),
            prop("Footprint", footprint, y0 - h - 5.08, True), prop("Datasheet", "", 0, True),
            prop("Description", description, 0, True), body, pins]

# ---------------------------------------------------------------- design model
class Part:
    def __init__(self, ref, lib, name, value, nets, footprint=None, note="", symbol=None):
        self.ref, self.lib, self.name, self.value = ref, lib, name, value
        self.nets = {str(k): v for k, v in nets.items()}
        self.symbol = symbol if symbol is not None else get_symbol(lib, name)
        self.footprint = footprint
        self.note = note

    @property
    def lib_id(self):
        return f"{self.libname}:{self.name}"

    @property
    def libname(self):
        return os.path.splitext(os.path.basename(self.lib))[0] if os.path.isabs(self.lib) else self.lib

class Sheet:
    def __init__(self, name, filename, title):
        self.name, self.filename, self.title = name, filename, title
        self.parts = []
        self.uuid = uid()

    def add(self, part):
        self.parts.append(part)
        return part

# ---------------------------------------------------------------- writer
def _effects(justify=None, hide=False, size=1.27):
    e = ["effects", ["font", ["size", f2(size), f2(size)]]]
    if justify:
        e.append(["justify"] + justify.split())
    if hide:
        e.append(["hide", "yes"])
    return e

def _pin_dir(angle):
    """Unit vector (schematic coords) pointing from pin end AWAY from body."""
    a = int(round(angle)) % 360
    return {0: (-1, 0), 180: (1, 0), 90: (0, 1), 270: (0, -1)}[a]

def _label(net, x, y, dx, dy):
    ang = {(-1, 0): 180, (1, 0): 0, (0, -1): 90, (0, 1): 270}[(dx, dy)]
    just = "left" if ang in (0, 90) else "right"
    return ["global_label", q(net), ["shape", "bidirectional"], ["at", f2(x), f2(y), str(ang)],
            ["fields_autoplaced", "yes"], _effects(just), ["uuid", q(uid())],
            ["property", q("Intersheetrefs"), q("${INTERSHEET_REFS}"),
             ["at", f2(x), f2(y), "0"], _effects(hide=True)]]

def _snap(v):
    return round(v / GRID) * GRID

PAPERS = [("A4", 297, 210), ("A3", 420, 297), ("A2", 594, 420), ("A1", 841, 594), ("A0", 1189, 841)]

def write_sheet(sheet, project, root_uuid, out_dir, page):
    items, libsyms = [], {}
    # layout: each (part, unit) is a block
    blocks = []
    for p in sheet.parts:
        libsyms[p.lib_id] = p
        for u in sym_units(p.symbol):
            x0, y0, x1, y1 = sym_body_bbox(p.symbol, u)
            lab = 24.0
            blocks.append((p, u, x0, y0, x1, y1, (x1 - x0) + 2 * lab, (y1 - y0) + 2 * lab, lab))
    total_area = sum(b[6] * b[7] for b in blocks)
    paper = next((pp for pp in PAPERS if pp[1] * pp[2] * 0.45 > total_area and
                  max(b[6] for b in blocks) < pp[1] - 30 and max(b[7] for b in blocks) < pp[2] - 40), PAPERS[-1])
    pw, ph = paper[1], paper[2]
    x, y, rowh = 15.0, 25.0, 0.0
    placed = []
    for b in sorted(blocks, key=lambda b: -b[7]):
        p, u, bx0, by0, bx1, by1, bw, bh, lab = b
        if x + bw > pw - 10:
            x, y, rowh = 15.0, y + rowh, 0.0
        # symbol origin so that lib bbox (x0..x1, y up) sits inside block
        ox = _snap(x + lab - bx0)
        oy = _snap(y + lab + by1)        # lib y up -> sheet y down
        placed.append((p, u, ox, oy, bx0, by0, bx1, by1))
        x += bw
        rowh = max(rowh, bh)
    if y + rowh > ph - 10:
        print(f"WARNING: sheet {sheet.name} overflows {paper[0]} ({y + rowh:.0f} > {ph})")

    sym_items, wires, labels, ncs = [], [], [], []
    sheet_path = f"/{root_uuid}/{sheet.uuid}"
    for p, u, ox, oy, bx0, by0, bx1, by1 in placed:
        pins = [pp for pp in sym_pins(p.symbol) if pp[0] in (0, u)]
        props = []
        fp = p.footprint if p.footprint is not None else next(
            (unq(c[2]) for c in p.symbol if isinstance(c, list) and c and c[0] == "property" and unq(c[1]) == "Footprint"), "")
        props.append(["property", q("Reference"), q(p.ref), ["at", f2(ox + bx0), f2(oy - by1 - 1.5), "0"], _effects("left")])
        props.append(["property", q("Value"), q(p.value), ["at", f2(ox + bx0), f2(oy - by0 + 2.5), "0"], _effects("left")])
        props.append(["property", q("Footprint"), q(fp), ["at", f2(ox), f2(oy), "0"], _effects(hide=True)])
        props.append(["property", q("Datasheet"), q("~"), ["at", f2(ox), f2(oy), "0"], _effects(hide=True)])
        props.append(["property", q("Description"), q(p.note), ["at", f2(ox), f2(oy), "0"], _effects(hide=True)])
        sym_items.append(["symbol", ["lib_id", q(p.lib_id)], ["at", f2(ox), f2(oy), "0"], ["unit", str(u)],
                          ["exclude_from_sim", "no"], ["in_bom", "yes"], ["on_board", "yes"], ["dnp", "no"],
                          ["uuid", q(uid())]] + props +
                         [["pin", q(pp[1]), ["uuid", q(uid())]] for pp in pins] +
                         [["instances", ["project", q(project), ["path", q(sheet_path), ["reference", q(p.ref)], ["unit", str(u)]]]]])
        for unit, num, name, et, px, py, ang in pins:
            ax, ay = ox + px, oy - py
            net = p.nets.get(num, "MISSING")
            if net == "MISSING":
                raise SystemExit(f"{p.ref} pin {num} ({name}) has no net assignment")
            if net is None:
                ncs.append(["no_connect", ["at", f2(ax), f2(ay)], ["uuid", q(uid())]])
                continue
            dx, dy = _pin_dir(ang)
            ex, ey = ax + dx * STUB, ay + dy * STUB
            wires.append(["wire", ["pts", ["xy", f2(ax), f2(ay)], ["xy", f2(ex), f2(ey)]],
                          ["stroke", ["width", "0"], ["type", "default"]], ["uuid", q(uid())]])
            labels.append(_label(net, ex, ey, dx, dy))
        extra = set(p.nets) - {pp[1] for pp in sym_pins(p.symbol)}
        if extra:
            raise SystemExit(f"{p.ref}: nets given for unknown pins {sorted(extra)}")

    lib_symbols = ["lib_symbols"]
    for lid, p in sorted(libsyms.items()):
        s = list(p.symbol)
        s[1] = q(lid)
        lib_symbols.append(s)
    doc = ["kicad_sch", ["version", "20250610"], ["generator", q("cartridge_gen")], ["generator_version", q("10.0")],
           ["uuid", q(sheet.uuid)], ["paper", q(paper[0])],
           ["title_block", ["title", q(sheet.title)], ["company", q("Cartridge Pocket")], ["rev", q("0.1")],
            ["comment", "1", q("Generated by pi/handheld/kicad/tools/gen_schematic.py - edit the script, not this file")]],
           lib_symbols] + wires + ncs + labels + sym_items + [["embedded_fonts", "no"]]
    with open(os.path.join(out_dir, sheet.filename), "w", encoding="utf-8", newline="\n") as f:
        f.write(dump(doc) + "\n")
    return paper[0]

def write_root(project, sheets, root_extra_parts, out_dir, title):
    root_uuid = uid()
    pages = {}
    for i, s in enumerate(sheets):
        pages[s.name] = write_sheet(s, project, root_uuid, out_dir, i + 2)
    # root: sheet boxes + extra parts (PWR_FLAGs)
    root = Sheet("root", project + ".kicad_sch", title)
    root.uuid = root_uuid
    for p in root_extra_parts:
        root.add(p)
    items = []
    for i, s in enumerate(sheets):
        x, y = 30 + (i % 3) * 80, 40 + (i // 3) * 40
        items.append(["sheet", ["at", f2(x), f2(y)], ["size", "60", "20"],
                      ["exclude_from_sim", "no"], ["in_bom", "yes"], ["on_board", "yes"], ["dnp", "no"],
                      ["fields_autoplaced", "yes"],
                      ["stroke", ["width", "0.1524"], ["type", "solid"]], ["fill", ["color", "0", "0", "0", "0.0000"]],
                      ["uuid", q(s.uuid)],
                      ["property", q("Sheetname"), q(s.title), ["at", f2(x), f2(y - 0.7), "0"], _effects("left bottom")],
                      ["property", q("Sheetfile"), q(s.filename), ["at", f2(x), f2(y + 20.6), "0"], _effects("left top", hide=True)],
                      ["instances", ["project", q(project), ["path", q("/" + root_uuid), ["page", q(str(i + 2))]]]]])
    # extra parts on root (placed in a row under the sheets)
    tmp_dir_items = []
    if root_extra_parts:
        # reuse sheet writer logic by writing to a temp sheet object, then merge
        fake = Sheet("rootparts", "_rootparts.kicad_sch", title)
        fake.uuid = root_uuid
        for p in root_extra_parts:
            fake.add(p)
        write_sheet(fake, project, root_uuid, out_dir, 1)
        txt = open(os.path.join(out_dir, "_rootparts.kicad_sch"), encoding="utf-8").read()
        os.remove(os.path.join(out_dir, "_rootparts.kicad_sch"))
        tree = parse(txt)[0]
        libsyms = next(c for c in tree if isinstance(c, list) and c[0] == "lib_symbols")
        body = [c for c in tree if isinstance(c, list) and c[0] in ("wire", "no_connect", "global_label", "symbol")]
        # shift root parts below the sheet boxes; fix instance paths to root
        rows = (len(sheets) + 2) // 3
        dy = _snap(40 + rows * 40)
        def shift(n):
            if isinstance(n, list):
                if n and n[0] in ("at", "xy") and len(n) >= 3 and n[0] != "path":
                    n[2] = f2(float(n[2]) + dy)
                for c in n:
                    shift(c)
        for c in body:
            shift(c)
            if c[0] == "symbol":
                for inst in c:
                    if isinstance(inst, list) and inst[0] == "instances":
                        inst[1][2][1] = q("/" + root_uuid)
        tmp_dir_items = body
    else:
        libsyms = ["lib_symbols"]
    doc = ["kicad_sch", ["version", "20250610"], ["generator", q("cartridge_gen")], ["generator_version", q("10.0")],
           ["uuid", q(root_uuid)], ["paper", q("A4")],
           ["title_block", ["title", q(title)], ["company", q("Cartridge Pocket")], ["rev", q("0.1")],
            ["comment", "1", q("Generated by pi/handheld/kicad/tools/gen_schematic.py - edit the script, not this file")]],
           libsyms] + tmp_dir_items + items + \
          [["sheet_instances", ["path", q("/"), ["page", q("1")]]], ["embedded_fonts", "no"]]
    with open(os.path.join(out_dir, project + ".kicad_sch"), "w", encoding="utf-8", newline="\n") as f:
        f.write(dump(doc) + "\n")
    return pages

def write_symbol_lib(path, symbols):
    doc = ["kicad_symbol_lib", ["version", "20241209"], ["generator", q("cartridge_gen")],
           ["generator_version", q("10.0")]] + symbols
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        f.write(dump(doc) + "\n")
