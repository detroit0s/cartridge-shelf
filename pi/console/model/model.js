// Cartridge console v0.1 — 3D model (Three.js r128, units = mm, Y up, front = +Z).
// buildConsole(THREE) returns a THREE.Group. Recolourable materials: shell, accent, trim.
// Every mesh has userData.layer (base, top, main, reader, carts) for exploded views;
// the example cartridges sit in a group named "cartridges", internals in "inner".
// Body 272 x 210 mm. Real sizes: cartridges (NES 120 x 133 x 18, SNES 120 x 90 x 20, N64 116 x 75 x 18,
// GBA 57 x 35 x 8), CM5 55 x 40, port openings. Console shape is our own design.
function buildConsole(THREE) {
  const P = (n, c, o = {}) => Object.assign(new THREE.MeshPhysicalMaterial(Object.assign({ color: c, roughness: .45, metalness: 0, clearcoat: .3, clearcoatRoughness: .4, envMapIntensity: .6 }, o)), { name: n });
  const S = (n, c, o = {}) => Object.assign(new THREE.MeshStandardMaterial(Object.assign({ color: c, roughness: .6, metalness: 0, envMapIntensity: .5 }, o)), { name: n });
  const canvasTex = c => { const t = new THREE.CanvasTexture(c); t.encoding = THREE.sRGBEncoding; t.anisotropy = 8; return t; };
  function rr(w, h, r, path, cx = 0, cy = 0) {
    const s = path || new THREE.Shape(), x0 = cx - w / 2, x1 = cx + w / 2, y0 = cy - h / 2, y1 = cy + h / 2;
    s.moveTo(x0 + r, y0); s.lineTo(x1 - r, y0); s.quadraticCurveTo(x1, y0, x1, y0 + r);
    s.lineTo(x1, y1 - r); s.quadraticCurveTo(x1, y1, x1 - r, y1); s.lineTo(x0 + r, y1);
    s.quadraticCurveTo(x0, y1, x0, y1 - r); s.lineTo(x0, y0 + r); s.quadraticCurveTo(x0, y0, x0 + r, y0);
    return s;
  }
  // horizontal slab from a plan shape: shape (x, y) -> world (x, -z), from height y0 to y0 + h
  const slab = (shape, y0, h, b = 0) => {
    const g = new THREE.ExtrudeGeometry(shape, { depth: h - 2 * b, bevelEnabled: b > 0, bevelThickness: b, bevelSize: b * .85, bevelSegments: 4, curveSegments: 24 });
    g.rotateX(-Math.PI / 2); g.translate(0, y0 + b, 0); return g;
  };
  const root = new THREE.Group(); root.name = 'Cartridge console v0.1';
  const inner = new THREE.Group(); inner.name = 'inner'; root.add(inner);
  const carts = new THREE.Group(); carts.name = 'cartridges'; root.add(carts);
  const mk = (name, geo, mat, x, y, z, layer, parent = root) => { const m = new THREE.Mesh(geo, mat); m.name = name; m.position.set(x, y, z); m.castShadow = m.receiveShadow = true; m.userData.layer = layer; parent.add(m); return m; };
  const box = (n, w, h, d, mat, x, y, z, layer, parent = inner) => mk(n, new THREE.BoxGeometry(w, h, d), mat, x, y, z, layer, parent);
  const merged = (boxes, n, mat, layer, parent = inner) => {
    const pos = [], nor = [];
    boxes.forEach(([w, h, d, x, y, z]) => { const g = new THREE.BoxGeometry(w, h, d).toNonIndexed(); g.translate(x, y, z); pos.push(...g.attributes.position.array); nor.push(...g.attributes.normal.array); });
    const g = new THREE.BufferGeometry(); g.setAttribute('position', new THREE.Float32BufferAttribute(pos, 3)); g.setAttribute('normal', new THREE.Float32BufferAttribute(nor, 3));
    return mk(n, g, mat, 0, 0, 0, layer, parent);
  };
  const textMat = (txt, w, h, col = 'rgba(225,228,232,.85)', font = '600', bg = null) => {
    const cv = document.createElement('canvas'), W = 512, H = Math.max(32, Math.round(512 * h / w)); cv.width = W; cv.height = H;
    const q = cv.getContext('2d'); if (bg) { q.fillStyle = bg; q.fillRect(0, 0, W, H); }
    q.fillStyle = col; let fs = H * .62; q.font = `${font} ${fs}px sans-serif`; const tw = q.measureText(txt).width; if (tw > W * .86) { fs *= W * .86 / tw; q.font = `${font} ${fs}px sans-serif`; } q.textAlign = 'center'; q.textBaseline = 'middle'; q.fillText(txt, W / 2, H / 2 + 2);
    const m = new THREE.MeshBasicMaterial({ map: canvasTex(cv), transparent: !bg, depthWrite: !!bg }); m.name = 'print'; return m;
  };
  // flat plane on a face: dir 'top' | 'front' | 'back' | 'left' | 'right'
  const face = (n, geo, mat, x, y, z, dir, layer, parent = root) => {
    const m = mk(n, geo, mat, x, y, z, layer, parent);
    if (dir === 'top') m.rotation.x = -Math.PI / 2; else if (dir === 'back') m.rotation.y = Math.PI;
    else if (dir === 'left') m.rotation.y = -Math.PI / 2; else if (dir === 'right') m.rotation.y = Math.PI / 2;
    return m;
  };

  // ---- materials ----------------------------------------------------------------
  const shell = P('shell', 0x3a3d44, { roughness: .42, clearcoat: .4, clearcoatRoughness: .3, side: THREE.DoubleSide });
  const accent = P('accent', 0xb8395f, { roughness: .32, clearcoat: .6, clearcoatRoughness: .2 });
  const trim = P('trim', 0x23252a, { roughness: .4, clearcoat: .5, clearcoatRoughness: .3 });
  const rubber = S('rubber', 0x151618, { roughness: .9 });
  const hole = S('opening', 0x060607, { roughness: .9 });
  const glow = S('glow', 0x5DCAA5, { emissive: 0x1D9E75, emissiveIntensity: 1 });
  const metal = S('metal', 0xc8ccd2, { metalness: .85, roughness: .3 });
  const alu = S('aluminium', 0x9aa1aa, { metalness: .75, roughness: .38 });
  const gold = S('gold', 0xc9a14a, { metalness: .9, roughness: .3 });
  const tin = S('solder', 0xb9bcc0, { metalness: .8, roughness: .35 });
  const pcbG = S('pcb green', 0x1f6b35, { roughness: .55 }), pcb = S('pcb', 0x173d26, { roughness: .6 });
  const black = S('black plastic', 0x1b1c1f, { roughness: .7 }), white = S('white plastic', 0xe9e6df, { roughness: .6 });
  const chipBody = S('chip', 0x141416, { roughness: .45 }), capTan = S('passive', 0x9b7d55, { roughness: .6 });

  // ---- body: 260 x 210 mm, front deck 52 mm, rear deck 70 mm ----------------------
  const W = 272, D = 210, R = 20, HB = 21, HF = 52, HT = 70;
  const b1 = 3, b2 = 4, k1 = b1 * .85, k2 = b2 * .85;
  { const ring = rr(W - 2 * k1, D - 2 * k1, R - k1); ring.holes.push(rr(W - 6 - 2 * k1, D - 6 - 2 * k1, R - 3, new THREE.Path()));
    mk('Bottom case', slab(ring, 0, HB, b1), shell, 0, 0, 0, 'base');
    mk('Bottom case floor', slab(rr(W - 4, D - 4, R - 2), 0, 2.2), shell, 0, 0, 0, 'base'); }
  { const s = rr(W + 1.6, D + 1.6, R + .8); s.holes.push(rr(W - 4, D - 4, R - 2, new THREE.Path()));
    mk('Accent band', slab(s, HB - 1, 2.6), accent, 0, 0, 0, 'top'); }
  // slot openings (x, z, width, depth)
  const slots = { NES: [-66, -55, 123, 24], SNES: [66, -55, 123, 26], N64: [-50, 25, 119, 24] };
  { const s = rr(W - 2 * k1, D - 2 * k1, R - k1); const [x, z, w, d] = slots.N64; s.holes.push(rr(w + 2 * k1, d + 2 * k1, 3, new THREE.Path(), x, -z));
    mk('Top cover', slab(s, HB + 1.6, HF - HB - 1.6, b1), shell, 0, 0, 0, 'top'); }
  { const s = rr(W - 8 - 2 * k2, 104 - 2 * k2, 14, null, 0, 51);
    ['NES', 'SNES'].forEach(n => { const [x, z, w, d] = slots[n]; s.holes.push(rr(w + 2 * k2, d + 2 * k2, 3, new THREE.Path(), x, -z)); });
    mk('Top cover deck', slab(s, HF - 1, HT - HF + 1, b2), shell, 0, 0, 0, 'top'); }
  // slot bezels, dark walls, spring dust flaps
  Object.entries(slots).forEach(([n, [x, z, w, d]]) => {
    const top = n === 'N64' ? HF : HT;
    const s = rr(w + 8, d + 8, 5); s.holes.push(rr(w, d, 3, new THREE.Path()));
    mk(n + ' cartridge slot', slab(s, top - .4, 1.6), trim, x, 0, z, 'top');
    const wl = []; const dep = top - 38;
    wl.push([w, dep, 1, x, top - dep / 2, z - d / 2 + .5], [w, dep, 1, x, top - dep / 2, z + d / 2 - .5], [1, dep, d, x - w / 2 + .5, top - dep / 2, z], [1, dep, d, x + w / 2 - .5, top - dep / 2, z]);
    merged(wl, n + ' slot walls', hole, 'top', root);
    [-1, 1].forEach(s2 => { const f = box(n + ' slot dust flap', w - 2, 1, d / 2 - .6, trim, x, top - 3, z + s2 * (d / 4), 'top', root); });
  });
  // front deck: power button with light ring, logo
  { const g = new THREE.CylinderGeometry(11, 11.6, 3.2, 48); mk('Power button', g, accent, 74, HF + 1.6, 52, 'top');
    const ring = new THREE.TorusGeometry(13.4, .7, 12, 64); ring.rotateX(Math.PI / 2); mk('Power light ring', ring, glow, 74, HF + .3, 52, 'top');
    const sym = document.createElement('canvas'); sym.width = sym.height = 128; const q = sym.getContext('2d');
    q.strokeStyle = 'rgba(255,255,255,.85)'; q.lineWidth = 9; q.lineCap = 'round'; q.beginPath(); q.arc(64, 68, 34, -Math.PI * .32, Math.PI * 1.32); q.stroke(); q.beginPath(); q.moveTo(64, 22); q.lineTo(64, 62); q.stroke();
    const sm = new THREE.MeshBasicMaterial({ map: canvasTex(sym), transparent: true }); sm.name = 'print';
    face('Power symbol print', new THREE.PlaneGeometry(10, 10), sm, 74, HF + 3.25, 52, 'top', 'top');
    face('Front logo print', new THREE.PlaneGeometry(56, 8), textMat('CARTRIDGE', 56, 8, 'rgba(230,232,236,.8)', '700'), 74, HF + .05, 18, 'top', 'top'); }
  // front panel: Game Boy / GBA slot, status light, controller ports, pair button
  const ZF = D / 2;
  { const s = rr(72, 20, 5); s.holes.push(rr(64, 12, 3, new THREE.Path()));
    const g = new THREE.ExtrudeGeometry(s, { depth: 1.4, bevelEnabled: false, curveSegments: 16 }); mk('Game Boy / GBA cartridge slot', g, trim, -70, 37, ZF - .2, 'top');
    face('Game Boy / GBA slot opening', new THREE.PlaneGeometry(64, 12), hole, -70, 37, ZF + .06, 'front', 'top'); }
  face('Status light', new THREE.PlaneGeometry(36, 1.4), glow, 0, HB + .3, ZF + 1.05, 'front', 'top');
  [[78, 'Controller port 1 (USB-C)'], [100, 'Controller port 2 (USB-C)']].forEach(([x, n]) => {
    const g = new THREE.ExtrudeGeometry(rr(9.4, 3.6, 1.7), { depth: .3, bevelEnabled: false }); mk(n, g, hole, x, 10, ZF - .05, 'base'); });
  { const g = new THREE.CylinderGeometry(2.4, 2.4, 1.6, 24); g.rotateX(Math.PI / 2); mk('Controller pair button', g, trim, 56, 10, ZF + .3, 'base'); }
  face('Port numbers print', new THREE.PlaneGeometry(30, 3.4), textMat('1          2', 30, 3.4, 'rgba(200,204,210,.7)'), 89, 15.2, ZF + .05, 'front', 'base');
  // back panel: power in, HDMI, USB-A x2, Ethernet, microSD, vents
  const ZBk = -D / 2;
  [['USB-C power in (5 V 5 A)', -100, 10, 9.4, 3.6, 1.7], ['HDMI port', -78, 10.5, 15.4, 6, 1], ['USB-A port 1', -54, 11, 13.2, 5.8, .6], ['USB-A port 2', -36, 11, 13.2, 5.8, .6],
   ['Ethernet port', -12, 12, 16.2, 13.6, .6], ['microSD slot', 14, 8, 12.4, 1.8, .8]].forEach(([n, x, y, w, h, r]) => {
    const g = new THREE.ExtrudeGeometry(rr(w, h, r), { depth: .3, bevelEnabled: false }); g.rotateY(Math.PI); mk(n, g, hole, x, y, ZBk + .05, 'base'); });
  for (let i = 0; i < 8; i++) { const g = new THREE.ExtrudeGeometry(rr(84, 2.2, 1.1), { depth: .3, bevelEnabled: false }); g.rotateY(Math.PI); mk('Vent', g, hole, 62, 27 + i * 2.9 + 1, ZBk + .05, 'top'); }
  for (let i = 0; i < 10; i++) { const g = new THREE.ExtrudeGeometry(rr(2.2, 22, 1.1), { depth: .3, bevelEnabled: false }); g.rotateY(Math.PI / 2); mk('Vent', g, hole, W / 2 + .05, 37, 30 + i * 5, 'top'); }
  for (let i = 0; i < 10; i++) { const g = new THREE.ExtrudeGeometry(rr(2.2, 22, 1.1), { depth: .3, bevelEnabled: false }); g.rotateY(-Math.PI / 2); mk('Vent', g, hole, -W / 2 - .05, 37, -30 - i * 5, 'top'); }
  [[-100, -80], [100, -80], [-100, 80], [100, 80]].forEach(([x, z]) => { const g = new THREE.CylinderGeometry(8, 8, 1.6, 32); mk('Rubber foot', g, rubber, x, -.6, z, 'base'); });

  // ---- chips helper (Y up): part with its marking on top ---------------------------
  const marked = (txt, w, d) => { const m = textMat(txt, w, d, 'rgba(215,218,224,.85)', '600'); m.name = 'marking'; m.depthWrite = false; return m; };
  const chip = (n, txt, w, d, t, x, z, yf, layer, opt = {}) => {
    box(n, w, t, d, opt.mat || chipBody, x, yf + t / 2, z, layer);
    if (txt) face(n + ' marking', new THREE.PlaneGeometry(w * .9, d * .9), marked(txt, w, d), x, yf + t + .03, z, 'top', layer, inner);
    if (opt.leads) { const [np, pitch] = opt.leads, b = []; for (let i = 0; i < np; i++) { const o = (i - (np - 1) / 2) * pitch; b.push([.25, .22, .7, x + o, yf + .11, z - d / 2 - .35], [.25, .22, .7, x + o, yf + .11, z + d / 2 + .35]); } merged(b, n + ' pins', tin, layer); }
  };
  let seed = 5; const rnd = () => (seed = seed * 16807 % 2147483647) / 2147483647;
  const passives = (n, x0, x1, z0, z1, yf, count, keep, layer) => {
    const b = [], c = [];
    for (let i = 0, t = 0; i < count && t < count * 20; t++) {
      const x = x0 + (x1 - x0) * rnd(), z = z0 + (z1 - z0) * rnd();
      if (keep.some(([kx, kz, kw, kd]) => Math.abs(x - kx) < kw / 2 + 1 && Math.abs(z - kz) < kd / 2 + 1)) continue;
      const big = rnd() < .3, rot = rnd() < .5, w = big ? 1.6 : 1, d = big ? .8 : .5, h = big ? .45 : .35;
      (rnd() < .55 ? c : b).push([rot ? d : w, h, rot ? w : d, x, yf + h / 2, z]); i++;
    }
    merged(b, n + ' resistors', chipBody, layer); merged(c, n + ' capacitors', capTan, layer);
  };
  const wire = (n, pts, r, mat, layer) => mk(n, new THREE.TubeGeometry(new THREE.CatmullRomCurve3(pts.map(p => new THREE.Vector3(...p))), 40, r, 8), mat, 0, 0, 0, layer, inner);

  // ---- main board: CM5, power, ports ---------------------------------------------
  const YM = 5.6;   // main board top face
  box('Console main board (our design)', 236, 1.6, 186, pcb, 0, YM - .8, 0, 'main');
  [[-110, -85], [110, -85], [-110, 85], [110, 85]].forEach(([x, z]) => { const g = new THREE.CylinderGeometry(2.6, 2.6, 4, 6); mk('Board standoff', g, gold, x, 2, z, 'main', inner); });
  const CX = 62, CZ = 42, YC = YM + 1.5;   // CM5 position, module underside
  [[-7], [7]].forEach(([dz]) => box('Hirose DF40 100-pin connector', 22, 1.5, 3, black, CX, YM + .75, CZ + dz, 'main'));
  { const s = rr(55, 40, 2.5); [[-24, -16.5], [24, -16.5], [-24, 16.5], [24, 16.5]].forEach(([x, y]) => s.holes.push(new THREE.Path().absarc(x, y, 1.35, 0, Math.PI * 2, true)));
    mk('Raspberry Pi CM5 2GB Lite, Wi-Fi (55 x 40 mm)', slab(s, YC, 1.2), pcbG, CX, 0, CZ, 'main', inner); }
  const YT = YC + 1.2;
  chip('CM5 BCM2712 processor', 'BCM2712', 15, 15, 1.8, CX + 10, CZ - 3, YT, 'main', { mat: S('chip lid', 0xb5b9bf, { metalness: .8, roughness: .35 }) });
  chip('CM5 LPDDR4X RAM (2 GB)', 'LPDDR4X', 10, 14.5, 1, CX - 5, CZ - 2, YT, 'main');
  chip('CM5 RP1 I/O controller', 'RP1', 7, 7, .9, CX + 19, CZ + 11, YT, 'main');
  chip('CM5 Wi-Fi / Bluetooth (shielded)', '', 11, 11, 1.5, CX - 20.5, CZ + 9, YT, 'main', { mat: metal });
  chip('CM5 power management chip', 'DA9091', 5, 5, .9, CX - 18, CZ - 11, YT, 'main');
  // cooling: heatsink + 40 mm fan blowing down onto it, air out through the right-side vents
  { const YH = YT + 1.8; box('CM5 heatsink', 50, 2, 44, alu, CX + 2, YH + 1, CZ, 'main');
    const b = []; for (let i = 0; i < 14; i++) b.push([.9, 8, 42, CX - 22 + i * 3.5, YH + 6, CZ]); merged(b, 'CM5 heatsink fins', alu, 'main');
    const YF = YH + 10; const fs = rr(40, 40, 3); fs.holes.push(new THREE.Path().absarc(0, 0, 18.5, 0, Math.PI * 2, true));
    mk('Fan 40 mm (5 V, PWM)', slab(fs, YF, 10), S('fan', 0x1a1b1e, { roughness: .55 }), CX + 2, 0, CZ, 'main', inner);
    const hub = new THREE.CylinderGeometry(7, 7, 8, 32); mk('Fan hub', hub, S('fan hub', 0x26272b, { roughness: .4 }), CX + 2, YF + 5, CZ, 'main', inner);
    const bl = []; for (let i = 0; i < 7; i++) { const a = i / 7 * Math.PI * 2; bl.push([11, 6, 1.2, 0, 0, 0, a]); }
    const bp = [], bn = []; bl.forEach(([w, h, d, , , , a]) => { const g = new THREE.BoxGeometry(w, h, d).toNonIndexed(); g.rotateX(.35); g.translate(12.5, 0, 0); g.rotateY(a); g.translate(CX + 2, YF + 5, CZ); bp.push(...g.attributes.position.array); bn.push(...g.attributes.normal.array); });
    const bg = new THREE.BufferGeometry(); bg.setAttribute('position', new THREE.Float32BufferAttribute(bp, 3)); bg.setAttribute('normal', new THREE.Float32BufferAttribute(bn, 3));
    mk('Fan blades', bg, S('fan', 0x1a1b1e, { roughness: .55 }), 0, 0, 0, 'main', inner);
    wire('Fan cable', [[CX + 22, YF + 2, CZ - 18], [CX + 30, YM + 6, CZ - 26], [CX + 30, YM + 1.5, CZ - 32]], .5, S('wire black', 0x222222), 'main'); }
  // ports on the back edge, front controller ports
  [['HDMI socket', -78, 15, 6.5, 11.5, 10.5], ['USB-C power socket', -100, 9, 3.2, 7.5, 10], ['USB-A socket', -54, 14, 7, 14, 11], ['USB-A socket', -36, 14, 7, 14, 11],
   ['Ethernet jack', -12, 16, 13.5, 21, 12], ['microSD socket', 14, 12, 1.6, 11.5, 8]].forEach(([n, x, w, h, d, y]) => box(n, w, h, d, n === 'Ethernet jack' ? black : metal, x, YM + h / 2, ZBk + d / 2 + 1, 'main'));
  [78, 100].forEach(x => box('Controller USB-C socket', 9, 3.2, 7.5, metal, x, YM + 1.6, ZF - 4.75, 'main'));
  box('Controller pair switch', 4, 3, 3.5, metal, 56, YM + 1.5, ZF - 3, 'main');
  chip('USB 2.0 hub (4 ports)', 'USB HUB', 6, 6, .9, 20, -60, YM, 'main');
  chip('USB-C power controller (5 V 5 A)', 'PD SINK', 4, 4, .8, -92, -70, YM, 'main');
  chip('HDMI ESD protection', 'ESD', 4, 2.5, .8, -78, -80, YM, 'main');
  chip('Ethernet magnetics', 'LAN', 10, 7, 3, -12, -70, YM, 'main');
  chip('Fan driver MOSFET', '', 2.9, 1.3, 1, CX + 30, CZ - 34, YM, 'main', { leads: [2, 1.9] });
  chip('RTC battery', '', 12, 12, 2.6, -40, 20, YM, 'main', { mat: metal });
  passives('Main board', -115, 115, -90, 90, YM, 260, [[CX, CZ, 60, 46], [-78, -90, 18, 16], [-100, -90, 12, 12], [-54, -88, 16, 18], [-36, -88, 16, 18], [-12, -84, 19, 26], [14, -90, 14, 14], [78, 98, 12, 10], [100, 98, 12, 10], [56, 100, 6, 6], [20, -60, 8, 8], [-92, -70, 6, 6], [-78, -80, 6, 5], [-12, -70, 12, 9], [CX + 30, CZ - 34, 5, 4], [-40, 20, 14, 14], [-110, -85, 8, 8], [110, -85, 8, 8], [-110, 85, 8, 8], [110, 85, 8, 8]], 'main');
  // power button board and status light LEDs
  box('Power button board', 34, 1.2, 34, pcb, 74, HF - 7, 52, 'main');
  box('Power button switch', 6, 3.5, 6, metal, 74, HF - 4.6, 52, 'main');
  for (let i = 0; i < 4; i++) box('Status light LED', 3, 1, 1.6, white, -12 + i * 8, HB + .3, ZF - 3, 'main');

  // ---- cartridge reader board: RP2350B, translators, slot connectors ---------------
  const YR = 25.6;   // reader board top face
  { const s = new THREE.Shape(); s.moveTo(-122, 100); s.lineTo(122, 100); s.lineTo(122, 15); s.lineTo(-5, 15); s.lineTo(-5, -62); s.lineTo(-122, -62); s.lineTo(-122, 100);
    mk('Cartridge reader board (our design)', slab(s, YR - 1.6, 1.6), pcb, 0, 0, 0, 'reader', inner); }
  const conn = [['NES 72-pin cartridge connector', -66, -55, 100, 14], ['SNES 62-pin cartridge connector', 66, -55, 88, 12], ['N64 50-pin cartridge connector', -50, 25, 72, 12]];
  conn.forEach(([n, x, z, w, d]) => {
    box(n, w, 12, d, black, x, YR + 6, z, 'reader');
    const b = []; const np = Math.round(w / 2.6); for (let i = 0; i < np; i++) b.push([1, .6, d + 1.6, x - w / 2 + 3 + i * (w - 6) / (np - 1), YR + .3, z]);
    merged(b, n + ' pins', tin, 'reader');
  });
  // slot guide rails from the connector up to the opening
  Object.entries(slots).forEach(([n, [x, z, w, d]]) => {
    const top = n === 'N64' ? HF : HT, y0 = YR + 12, h = top - 2 - y0;
    [-1, 1].forEach(s => box(n + ' slot guide', 3, h, d - 2, black, x + s * (w / 2 - 1.5), y0 + h / 2, z, 'reader'));
  });
  chip('RP2350B microcontroller (cartridge reader)', 'RP2350B', 10, 10, .9, -30, 0, YR, 'reader');
  chip('QSPI flash 16 MB', 'W25Q128', 5, 6, 1.2, -30, 10, YR, 'reader', { leads: [4, 1.27] });
  chip('12 MHz crystal', '', 3.2, 2.5, .8, -40, 0, YR, 'reader', { mat: metal });
  [[-96, -80, 'NES'], [-66, -80, 'NES'], [-36, -80, 'NES PPU'], [34, -80, 'SNES'], [64, -80, 'SNES'], [-96, 2, 'N64'], [-66, 2, 'N64']].forEach(([x, z, s]) =>
    chip(`Level translator 74LVC16T245 (${s})`, 'LVC16T245', 12.5, 6.1, 1, x, z, YR, 'reader', { leads: [12, .5] }));
  [[-110, -30], [10, -30], [-110, 45], [-100, 55]].forEach(([x, z], i) => chip(['Slot power switch (NES)', 'Slot power switch (SNES)', 'Slot power switch (N64)', 'Slot power switch (Game Boy / GBA)'][i], '', 2, 2, .8, x, z, YR, 'reader'));
  chip('Reader USB connector', '', 6, 4.2, 3, -18, 12, YR, 'reader', { mat: white });
  wire('Reader USB cable to the main board', [[-18, YR + 3, 14], [-10, 16, 18], [5, YM + 3, 22]], .8, S('wire black', 0x222222), 'reader');
  passives('Reader', -120, 120, -98, 60, YR, 180, [[-66, -55, 104, 18], [66, -55, 92, 16], [-50, 25, 76, 16], [-30, 0, 12, 12], [-30, 10, 7, 9], [-40, 0, 5, 4], [-96, -80, 14, 9], [-66, -80, 14, 9], [-36, -80, 14, 9], [34, -80, 14, 9], [64, -80, 14, 9], [-96, 2, 14, 9], [-66, 2, 14, 9], [-18, 12, 8, 6], [-70, 52, 15, 9], [-100, 55, 4, 4], [-110, 45, 4, 4], [58, 22, 128, 76]], 'reader');
  // Game Boy / GBA slot: a small vertical board behind the front slot
  box('Game Boy / GBA slot board', 72, 24, 1.6, pcb, -70, 37, 68, 'reader');
  box('Game Boy / GBA 32-pin cartridge connector', 54, 10, 10, black, -70, 37, 74, 'reader');
  box('GB / GBA voltage switch (cartridge notch)', 4, 3, 5, metal, -40, 41, 74, 'reader');
  chip('Level translator 74LVC16T245 (GB/GBA)', 'LVC16T245', 12.5, 6.1, 1, -70, 52, YR, 'reader', { leads: [12, .5] });
  { const fl = S('flex', 0xc9822b, { roughness: .45, side: THREE.DoubleSide }); box('Game Boy slot flex', 30, .15, 12, fl, -70, YR + 1, 62, 'reader'); }

  // ---- example cartridges (own neutral design, real sizes) --------------------------
  const cart = (n, w, h, t, x, y0, z, col, lab, topR = 3) => {
    const g = new THREE.ExtrudeGeometry(rr(w - 2, h - 2, topR), { depth: t - 2, bevelEnabled: true, bevelThickness: 1, bevelSize: 1, bevelSegments: 3, curveSegments: 12 });
    g.translate(0, h / 2, -(t - 2) / 2);
    mk(n, g, S('cartridge ' + n, col, { roughness: .55 }), x, y0, z, 'carts', carts);
    face(n + ' label', new THREE.PlaneGeometry(w * .78, h * .5), textMat(lab, w * .78, h * .5, '#2a2d33', '700', '#e9e4d8'), x, y0 + h * .62, z + t / 2 + .05, 'front', 'carts', carts);
  };
  cart('Example NES cartridge (120 x 133 mm)', 120, 133, 18, -66, 31, -55, 0x8e9095, 'YOUR NES GAME');
  { const b = []; for (let i = 0; i < 9; i++) b.push([110, 1.2, 1.4, -66, 31 + 118 + i * 1.6 - 8, -55 + 9.4]); merged(b, 'Example NES cartridge grip', S('cartridge grip', 0x7c7e83), 'carts', carts); }
  cart('Example SNES cartridge (120 x 90 mm)', 120, 90, 20, 66, 31, -55, 0x9b9da2, 'YOUR SNES GAME', 10);
  cart('Example N64 cartridge (116 x 75 mm)', 116, 75, 18, -50, 31, 25, 0x4b4d52, 'YOUR N64 GAME', 6);
  { const g = new THREE.ExtrudeGeometry(rr(55, 33, 3), { depth: 6, bevelEnabled: true, bevelThickness: 1, bevelSize: 1, bevelSegments: 3 });
    g.rotateX(-Math.PI / 2); g.translate(0, -4, 0); mk('Example GBA cartridge (57 x 35 mm)', g, S('cartridge GBA', 0x6d6a8a, { roughness: .5 }), -70, 37, ZF - 13.5, 'carts', carts);
    face('Example GBA cartridge label', new THREE.PlaneGeometry(40, 3), textMat('GBA GAME', 40, 3, '#e9e4d8', '700'), -70, 37, ZF + 5.1, 'front', 'carts', carts); }

  // colours are written as sRGB; three r128 / glTF expect linear
  root.traverse(o => (Array.isArray(o.material) ? o.material : [o.material]).forEach(m => { if (!m || m.userData.linear) return; if (m.color) m.color.convertSRGBToLinear(); if (m.emissive) m.emissive.convertSRGBToLinear(); m.userData.linear = true; }));
  return root;
}
