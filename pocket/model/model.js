// Cartridge Pocket mini v0.1 — 3D model (Three.js r128, units = mm).
// X = width, Y = up (screen at the top), Z = out of the front. Body 80.5 x 127.6 x 20 mm
// (Game Boy Pocket height, 2.9 mm wider for the 3.5" panel, 5.3 mm thinner; our own shape details, buttons and logo).
// buildPocket(THREE) returns a THREE.Group. Recolourable materials: shell, accent, button.
// Every mesh has userData.layer (lens, front, controls, screen, board, battery, back, cart).
// Real sizes: Newhaven NHD-3.5-640480EF-MSXP panel 76.9 x 63.9 x 3.2 (active 70.08 x 52.56), LiPo 103450
// 50 x 34 x 10, Game Boy cartridge 57 x 65 x 8, ESP32-P4 10 x 10. No Wi-Fi module (microSD only).
function buildPocket(THREE, opts = {}) {
  const PROTO = !!opts.proto;   // hand-wired first prototype: same front, Waveshare module on a small core board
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
  const circ = (x, y, r) => new THREE.Path().absarc(x, y, r, 0, Math.PI * 2, true);
  // extrude a face shape along Z from z0 to z0 + d
  const plate = (shape, z0, d, b = 0) => {
    const g = new THREE.ExtrudeGeometry(shape, { depth: d - 2 * b, bevelEnabled: b > 0, bevelThickness: b, bevelSize: b * .85, bevelSegments: 4, curveSegments: 24 });
    g.translate(0, 0, z0 + b); return g;
  };
  const root = new THREE.Group(); root.name = 'Cartridge Pocket mini v0.1';
  const inner = new THREE.Group(); inner.name = 'inner'; root.add(inner);
  const cartG = new THREE.Group(); cartG.name = 'cartridge'; root.add(cartG);
  const mk = (name, geo, mat, x, y, z, layer, parent = root) => { const m = new THREE.Mesh(geo, mat); m.name = name; m.position.set(x, y, z); m.castShadow = m.receiveShadow = true; m.userData.layer = layer; parent.add(m); return m; };
  const box = (n, w, h, d, mat, x, y, z, layer, parent = inner) => mk(n, new THREE.BoxGeometry(w, h, d), mat, x, y, z, layer, parent);
  const merged = (boxes, n, mat, layer, parent = inner) => {
    const pos = [], nor = [];
    boxes.forEach(([w, h, d, x, y, z]) => { const g = new THREE.BoxGeometry(w, h, d).toNonIndexed(); g.translate(x, y, z); pos.push(...g.attributes.position.array); nor.push(...g.attributes.normal.array); });
    const g = new THREE.BufferGeometry(); g.setAttribute('position', new THREE.Float32BufferAttribute(pos, 3)); g.setAttribute('normal', new THREE.Float32BufferAttribute(nor, 3));
    return mk(n, g, mat, 0, 0, 0, layer, parent);
  };
  const textCanvas = (txt, w, h, col, font = '700', bg = null) => {
    const cv = document.createElement('canvas'), W = 512, H = Math.max(32, Math.round(512 * h / w)); cv.width = W; cv.height = H;
    const q = cv.getContext('2d'); if (bg) { q.fillStyle = bg; q.fillRect(0, 0, W, H); }
    q.fillStyle = col; let fs = H * .62; q.font = `${font} ${fs}px sans-serif`; const tw = q.measureText(txt).width; if (tw > W * .9) { fs *= W * .9 / tw; q.font = `${font} ${fs}px sans-serif`; }
    q.textAlign = 'center'; q.textBaseline = 'middle'; q.fillText(txt, W / 2, H / 2 + 2); return cv;
  };
  const printMat = (cv, name = 'print') => { const m = new THREE.MeshBasicMaterial({ map: canvasTex(cv), transparent: true, depthWrite: false }); m.name = name; return m; };

  // ---- materials -----------------------------------------------------------------
  const shell = P('shell', 0xe4e0d8, { roughness: .5, clearcoat: .2, side: THREE.DoubleSide });
  const accent = P('accent', 0xb8395f, { roughness: .35, clearcoat: .5 });
  const button = P('button', 0x2c2e34, { roughness: .4, clearcoat: .4 });
  const rubber = S('rubber', 0x3a3c42, { roughness: .85 });
  const hole = S('opening', 0x070708, { roughness: .9 });
  const glass = P('glass', 0xffffff, { transparent: true, opacity: .08, roughness: 0, clearcoat: 1, clearcoatRoughness: 0, depthWrite: false });
  const metal = S('metal', 0xc8ccd2, { metalness: .85, roughness: .3 });
  const tin = S('solder', 0xb9bcc0, { metalness: .8, roughness: .35 });
  const pcb = S('pcb', 0x173d26, { roughness: .6 }), chipBody = S('chip', 0x141416, { roughness: .45 }), capTan = S('passive', 0x9b7d55, { roughness: .6 });
  const black = S('black plastic', 0x1b1c1f, { roughness: .7 }), white = S('white plastic', 0xe9e6df, { roughness: .6 });
  const silicone = S('silicone pad', 0x6e7178, { roughness: .85, transparent: true, opacity: .9 });

  // ---- body: two hollow halves, split at z = 0 ------------------------------------
  const W = 80.5, H = 127.6, T = PROTO ? 21 : 20, R = 7, WALL = 1.6, ZF = T / 2;
  const outline = () => rr(W, H, R), innerO = () => rr(W - 2 * WALL, H - 2 * WALL, R - WALL, new THREE.Path());
  // front face: full-front lens recess, button holes, speaker holes
  const LW = 78.1, LH = 67.5, LY = 26.65;                 // lens (covers the whole top of the front)
  const DP = [-19.5, -27], AB = [[23, -21.5, 'A'], [10.5, -28.5, 'B']], SS = [[-8, -46, 'Select'], [8, -46, 'Start']], MENU = [0, -36], SPK = [22, -48];
  { const s = outline(); s.holes.push(rr(LW, LH, 3, new THREE.Path(), 0, LY));
    const cross = new THREE.Path(), a = 4.6, L = 12.2; const [cx, cy] = DP;
    cross.moveTo(cx - a, cy + L); cross.lineTo(cx + a, cy + L); cross.lineTo(cx + a, cy + a); cross.lineTo(cx + L, cy + a); cross.lineTo(cx + L, cy - a); cross.lineTo(cx + a, cy - a);
    cross.lineTo(cx + a, cy - L); cross.lineTo(cx - a, cy - L); cross.lineTo(cx - a, cy - a); cross.lineTo(cx - L, cy - a); cross.lineTo(cx - L, cy + a); cross.lineTo(cx - a, cy + a); cross.lineTo(cx - a, cy + L);
    s.holes.push(cross);
    AB.forEach(([x, y]) => s.holes.push(circ(x, y, 5.3)));
    SS.forEach(([x, y]) => s.holes.push(rr(10.4, 3.8, 1.9, new THREE.Path(), x, y)));
    s.holes.push(circ(MENU[0], MENU[1], 2.4));
    for (let i = -2; i <= 2; i++) for (let j = -2; j <= 2; j++) if (i * i + j * j <= 5) s.holes.push(circ(SPK[0] + i * 2.6, SPK[1] + j * 2.6, .75));
    mk('Front shell', plate(s, ZF - 1.6, 1.6, .6), shell, 0, 0, 0, 'front'); }
  { const s = outline(); s.holes.push(innerO()); mk('Front shell walls', plate(s, 0, ZF - 1.6 + .01), shell, 0, 0, 0, 'front'); }
  { const s = outline(); s.holes.push(innerO()); mk('Back shell walls', plate(s, -ZF + 1.6 - .01, ZF - 1.6 + .01), shell, 0, 0, 0, 'back'); }
  { const s = outline(); mk('Back shell', plate(s, -ZF, 1.6, .6), shell, 0, 0, 0, 'back'); }
  // seam groove
  { const s = rr(W + .3, H + .3, R + .15); s.holes.push(rr(W - .5, H - .5, R - .25, new THREE.Path()));
    mk('Seam', plate(s, -.25, .5), S('seam', 0x2a2b2f, { roughness: .9 }), 0, 0, 0, 'front'); }
  // full-front lens: glass with a black printed border, window over the picture, logo under it
  const AW = 70.1, AH = 52.6, AY = 30.2;                 // active area and its centre
  { const cv = document.createElement('canvas'); cv.width = 1024; cv.height = Math.round(1024 * LH / LW); const q = cv.getContext('2d'), k = cv.width / LW;
    q.fillStyle = '#0c0c0e'; q.fillRect(0, 0, cv.width, cv.height);
    q.clearRect((LW - AW - .6) / 2 * k, (LH / 2 - (AY - LY) - AH / 2 - .3) * k, (AW + .6) * k, (AH + .6) * k);
    q.fillStyle = 'rgba(200,204,212,.75)'; q.font = `600 ${3 * k}px sans-serif`; q.textAlign = 'center'; q.fillText('CARTRIDGE  POCKET', cv.width / 2, (LH - 3.6) * k);
    q.fillStyle = '#b8395f'; q.beginPath(); q.arc((LW / 2 - 25) * k, (LH - 4.6) * k, .9 * k, 0, 7); q.fill();
    const border = printMat(cv, 'lens print'); border.depthWrite = false;
    mk('Front lens print', new THREE.PlaneGeometry(LW - .2, LH - .2), border, 0, LY, ZF - .45, 'lens');
    const lg = plate(rr(LW - .2, LH - .2, 2.8, null, 0, LY), ZF - 1.0, .9); mk('Front lens (glass, full width)', lg, glass, 0, 0, 0, 'lens');
    mk('Power light', new THREE.CircleGeometry(.9, 20), S('glow', 0x5DCAA5, { emissive: 0x1D9E75, emissiveIntensity: 1 }), LW / 2 - 25 - LW / 2 + 0 , LY - LH / 2 + 4.6, ZF - .4, 'lens'); }
  // screen picture: a 2D version of the Cartridge Shelf
  { const cv = document.createElement('canvas'); cv.width = 640; cv.height = 480; const q = cv.getContext('2d');
    const g = q.createLinearGradient(0, 0, 0, 480); g.addColorStop(0, '#1d2433'); g.addColorStop(1, '#0d1018'); q.fillStyle = g; q.fillRect(0, 0, 640, 480);
    q.fillStyle = '#eef0f3'; q.font = '600 30px sans-serif'; q.fillText('Cartridge', 28, 50); q.fillStyle = '#8b93a3'; q.font = '20px sans-serif'; q.fillText('12:30', 560, 48);
    q.fillStyle = '#7a5a3a'; q.fillRect(20, 330, 600, 14);
    const cols = ['#c0392b', '#2e86de', '#27ae60', '#8e44ad', '#f39c12', '#16a085', '#d35400'], tags = ['GBA', 'GB', 'GBC', 'NES', 'GBA', 'GB', 'NES'];
    cols.forEach((c, i) => { const x = 40 + i * 82, sel = i === 2, h = sel ? 210 : 180, y = 330 - h; q.fillStyle = c; q.fillRect(x, y, 66, h); q.fillStyle = 'rgba(255,255,255,.85)'; q.fillRect(x + 8, y + 14, 50, 70); q.fillStyle = '#222'; q.font = '600 16px sans-serif'; q.fillText(tags[i], x + 14, y + 56); if (sel) { q.strokeStyle = '#5DCAA5'; q.lineWidth = 5; q.strokeRect(x - 4, y - 4, 74, h + 8); } });
    q.fillStyle = '#eef0f3'; q.font = '600 26px sans-serif'; q.textAlign = 'center'; q.fillText('Pixel Quest', 320, 392); q.fillStyle = '#8b93a3'; q.font = '18px sans-serif'; q.fillText('Game Boy Color  ·  cartridge in slot', 320, 420);
    const sm = new THREE.MeshBasicMaterial({ map: canvasTex(cv) }); sm.name = 'screen';
    mk('Screen picture (640 x 480)', new THREE.PlaneGeometry(AW, AH), sm, 0, AY, ZF - .97, 'screen'); }
  // ---- buttons on the front ------------------------------------------------------
  { const [cx, cy] = DP, a = 4.2, L = 11.8; const s = new THREE.Shape();
    s.moveTo(cx - a, cy + L); s.lineTo(cx + a, cy + L); s.lineTo(cx + a, cy + a); s.lineTo(cx + L, cy + a); s.lineTo(cx + L, cy - a); s.lineTo(cx + a, cy - a);
    s.lineTo(cx + a, cy - L); s.lineTo(cx - a, cy - L); s.lineTo(cx - a, cy - a); s.lineTo(cx - L, cy - a); s.lineTo(cx - L, cy + a); s.lineTo(cx - a, cy + a); s.lineTo(cx - a, cy + L);
    mk('D-pad', plate(s, ZF - 4.6, 5.4, .5), button, 0, 0, 0, 'controls');
    const dm = new THREE.CircleGeometry(2.1, 24); mk('D-pad dimple', dm, S('dimple', 0x1f2025, { roughness: .9 }), cx, cy, ZF + .81, 'controls'); }
  AB.forEach(([x, y, n]) => {
    const g = new THREE.CylinderGeometry(4.9, 4.9, 5.4, 40); g.rotateX(Math.PI / 2); mk(n + ' button', g, accent, x, y, ZF - 1.9, 'controls');
    const top = new THREE.SphereGeometry(4.9, 32, 10, 0, Math.PI * 2, 0, .5); top.rotateX(Math.PI / 2); top.scale(1, 1, .5); mk(n + ' button top', top, accent, x, y, ZF - 1.35, 'controls');
    mk(n + ' label', new THREE.PlaneGeometry(4, 4), printMat(textCanvas(n, 4, 4, 'rgba(255,255,255,.9)')), x, y, ZF + 1.13, 'controls');
    mk(n + ' print', new THREE.PlaneGeometry(4, 2.4), printMat(textCanvas(n, 4, 2.4, 'rgba(60,62,68,.8)')), x + 6.4, y - 4.8, ZF + .02, 'front');
  });
  SS.forEach(([x, y, n]) => { mk(n, plate(rr(9.6, 3.2, 1.6, null, x, y), ZF - 3.4, 4, .4), rubber, 0, 0, 0, 'controls');
    mk(n + ' print', new THREE.PlaneGeometry(10, 2.2), printMat(textCanvas(n.toUpperCase(), 10, 2.2, 'rgba(60,62,68,.8)')), x, y - 3.6, ZF + .02, 'front'); });
  { const g = new THREE.CylinderGeometry(2, 2, 3.6, 24); g.rotateX(Math.PI / 2); mk('Menu button', g, rubber, MENU[0], MENU[1], ZF - 1.3, 'controls');
    mk('Menu print', new THREE.PlaneGeometry(8, 2), printMat(textCanvas('MENU', 8, 2, 'rgba(60,62,68,.8)')), MENU[0], MENU[1] - 3.6, ZF + .02, 'front'); }
  // ---- edges: cartridge slot + shoulders on top, power on the left, USB-C / microSD at the bottom
  const CZ = ZF - 12.6;                                        // cartridge centre plane (z)
  const ZB = ZF - 7.6, BT = 1.0;   // board back face, 7.6 mm behind the front: room for buttons + pads
  // (was 25.3 mm, the Game Boy Pocket's thickness; the parts need ~20 mm)
  mk('Cartridge slot', new THREE.PlaneGeometry(59, 9.2), hole, 0, H / 2 + .02, CZ, 'back').rotation.x = -Math.PI / 2;
  { const s = rr(61.4, 11.4, 2.5); s.holes.push(rr(59, 9.2, 1.5, new THREE.Path())); const g = plate(s, 0, .6); g.rotateX(-Math.PI / 2); mk('Cartridge slot bezel', g, button, 0, H / 2 - .3, CZ, 'back'); }
  [[-1, 'L shoulder button'], [1, 'R shoulder button']].forEach(([s, n]) => {
    const g = plate(rr(7, 6, 2.6), 0, 3.2, .8); g.rotateX(-Math.PI / 2); mk(n, g, button, s * (PROTO ? 34 : 35), H / 2 - 2.2, -ZF + 4, 'controls');
    mk(n.split(' ')[0] + ' print', new THREE.PlaneGeometry(4, 2.4), printMat(textCanvas(n[0], 4, 2.4, 'rgba(60,62,68,.8)')), s * 33, H / 2 - 9, -ZF - .02, 'back').rotation.y = Math.PI;
  });
  if (PROTO) { box('Power switch lever (through a 5 x 2.6 mm slot)', 3.3, 1.3, 2, black, -W / 2 + .2, 46.5, .5, 'controls', root);
    const g = new THREE.ExtrudeGeometry(rr(2.6, 5, 1), { depth: .3, bevelEnabled: false }); g.rotateY(-Math.PI / 2); mk('Power switch slot', g, hole, -W / 2 - .05, 46.5, .5, 'back'); }
  else { const g = plate(rr(3.4, 9, 1.4), 0, 2, .5); g.rotateY(-Math.PI / 2); mk('Power button', g, accent, -W / 2 + .4, 47, 0, 'controls'); }
  (PROTO ? [['USB-C (charging + programming)', 0, 9.4, 3.4, 1.6]] : [['USB-C (charging)', 0, 9.4, 3.4, 1.6], ['microSD slot', -17, 12, 1.6, .5]]).forEach(([n, x, w, h, r]) => {
    const g = new THREE.ExtrudeGeometry(rr(w, h, r), { depth: .3, bevelEnabled: false }); g.rotateX(Math.PI / 2); mk(n, g, hole, x, -H / 2 - .05, PROTO ? ZF - 12.17 : ZB + .5, 'back'); });
  if (PROTO) { const g = new THREE.ExtrudeGeometry(rr(16.3, 1.8, .5), { depth: .3, bevelEnabled: false }); g.rotateX(Math.PI / 2); g.rotateZ(Math.PI / 2); mk('microSD slot (right side)', g, hole, W / 2 + .05, 2.95, ZF - 8.3, 'back'); }
  // back: logo, label, screws
  mk('Back logo print', new THREE.PlaneGeometry(40, 6), printMat(textCanvas('CARTRIDGE', 40, 6, 'rgba(70,72,78,.7)', '800')), 0, 10, -ZF - .02, 'back').rotation.y = Math.PI;
  mk('Label print', new THREE.PlaneGeometry(46, 3), printMat(textCanvas(PROTO ? 'POCKET MINI  ·  PROTOTYPE P1  ·  3.7 V 1500 mAh' : 'POCKET MINI  ·  MODEL CP-0  ·  3.7 V 2000 mAh', 46, 3, 'rgba(70,72,78,.65)', '600')), 0, -40, -ZF - .02, 'back').rotation.y = Math.PI;
  (PROTO ? [[-36.6, 53.6], [36.6, 53.6], [-31, -57], [31, -57]] : [[-31, 54], [31, 54], [-31, -56], [31, -56]]).forEach(([x, y]) => {
    const g = new THREE.CircleGeometry(1.6, 20); mk('Screw', g, metal, x, y, -ZF - .03, 'back').rotation.y = Math.PI; });

  // ---- inside --------------------------------------------------------------------
  if (!PROTO) {
  box('Main board (our design)', 77.1, 124.2, BT, pcb, 0, 0, ZB + BT / 2, 'board');
  // screen module behind the lens
  box('Newhaven 3.5" 640 x 480 IPS panel, MIPI-DSI (76.9 x 63.9 x 3.2 mm)', 76.9, 63.9, 3.2, S('panel', 0x1a1b1f, { metalness: .3, roughness: .5 }), 0, LY - .4, ZF - 1.0 - 1.6, 'screen');
  { const fl = S('flex', 0xc9822b, { roughness: .45, side: THREE.DoubleSide }); box('Screen flex cable', 18, 8, .15, fl, 0, -9.8, 7.5, 'screen'); }
  box('Screen foam spacer', 60, 40, 2.4, S('foam', 0x2a2b2e, { roughness: .95 }), 0, 30, ZB + BT + 1.2, 'screen');
  // silicone pads and contacts under the buttons (aftermarket Game Boy Pocket-size pads)
  box('D-pad silicone pad', 26, 26, 2, silicone, DP[0], DP[1], ZB + BT + 1, 'board');
  box('A/B silicone pad', 26, 18, 2, silicone, 16.75, -25, ZB + BT + 1, 'board');
  box('Start/Select silicone pad', 24, 7, 2, silicone, 0, -46, ZB + BT + 1, 'board');
  box('Speaker 20 mm', 20, 20, 4, black, SPK[0], SPK[1] + 2, ZB + BT + 2, 'board');
  // chips on the back of the board
  const marked = (txt, w, h) => printMat(textCanvas(txt, w, h, 'rgba(215,218,224,.85)', '600'), 'marking');
  const chip = (n, txt, w, h, t, x, y, opt = {}) => {
    box(n, w, h, t, opt.mat || chipBody, x, y, ZB - t / 2, 'board');
    if (txt) mk(n + ' marking', new THREE.PlaneGeometry(w * .9, h * .9), marked(txt, w, h), x, y, ZB - t - .03, 'board', inner).rotation.y = Math.PI;
    if (opt.leads) { const [np, pitch] = opt.leads, b = []; for (let i = 0; i < np; i++) { const o = (i - (np - 1) / 2) * pitch; b.push([.25, .7, .22, x + o, y - h / 2 - .35, ZB - .11], [.25, .7, .22, x + o, y + h / 2 + .35, ZB - .11]); } merged(b, n + ' pins', tin, 'board'); }
  };
  chip('ESP32-P4NRW32X processor (32 MB PSRAM inside)', 'ESP32-P4', 10, 10, .9, 0, 40);
  chip('16 MB program flash', 'W25Q128', 5, 6, .8, 12, 40);
  chip('40 MHz crystal', '', 3.2, 2.5, .8, -9, 40, { mat: metal });
  chip('Battery charger (power path)', 'CHG', 4, 4, .8, 24, -10);
  chip('3.3 V regulator', 'BUCK', 2, 2, .8, 24, -2);
  chip('MAX17048 fuel gauge', '17048', 2, 2, .75, 16, -10);
  chip('MAX98357A speaker amp', '98357A', 3, 3, .75, 30, -36);
  chip('5 V boost (for Game Boy cartridges)', 'BOOST', 2.5, 2, .8, -26, 8);
  [-14, 14].forEach(x => chip('Level translator 74LVC16T245 (cartridge)', 'LVC16T245', 12.5, 6.1, 1, x, 8, { leads: [12, .5] }));
  chip('Slot voltage switch (feels the cartridge notch)', '', 4, 3, 2.5, 32, 26, { mat: metal });
  box('microSD socket', 12, 11.5, 1.4, metal, -17, -57, ZB - .7, 'board');
  box('USB-C socket', 8.9, 7.4, 3.2, metal, 0, -59.8, ZB + .5, 'board');
  [-1, 1].forEach(s => box('Shoulder switch (on a small flex)', 5, 3.5, 3.5, metal, s * 35, H / 2 - 6.5, -ZF + 4, 'board'));
  box('Power switch', 3, 6, 3.5, metal, -W / 2 + 4.2, 47, ZB - 1.75, 'board');
  // cartridge connector on the back of the board: the cartridge slides in from the top, parallel to the board
  box('Cartridge connector, 32-pin GB/GBC/GBA', 62, 9, ZB - (CZ - 4), black, 0, 21.5, (ZB + CZ - 4) / 2, 'board');
  { const b = []; for (let i = 0; i < 32; i++) b.push([.6, 9.4, .3, -23.25 + i * 1.5, 21.5, CZ + 1.5]); merged(b, 'Cartridge connector pins', S('gold', 0xc9a14a, { metalness: .9, roughness: .3 }), 'board'); }
  // battery behind the board, lower half
  box('LiPo battery 103450, 2000 mAh (50 x 34 x 10 mm)', 50, 34, 10, S('battery', 0x9aa0a8, { metalness: .5, roughness: .4 }), 0, -33, ZB - 5.4, 'battery');
  mk('Battery label', new THREE.PlaneGeometry(40, 10), printMat(textCanvas('3.7 V  2000 mAh  LiPo', 40, 10, 'rgba(30,32,36,.8)', '700')), 0, -33, ZB - 10.45, 'battery').rotation.y = Math.PI;
  { const w = (c, dx) => mk('Battery wire', new THREE.TubeGeometry(new THREE.CatmullRomCurve3([new THREE.Vector3(18 + dx, -16, ZB - 4), new THREE.Vector3(21 + dx, -14, ZB - 2), new THREE.Vector3(22 + dx, -13, ZB - .2)]), 16, .35, 6), S(c === 'r' ? 'wire red' : 'wire black', c === 'r' ? 0xd63a3a : 0x222222), 0, 0, 0, 'battery', inner); w('r', 0); w('b', -1.6); }
  // passives on the back of the board
  { let seed = 9; const rnd = () => (seed = seed * 16807 % 2147483647) / 2147483647; const b = [], c = [];
    const keep = [[0, 40, 12, 12], [12, 40, 7, 8], [-9, 40, 5, 4], [-24, -4, 15, 18], [24, -10, 6, 6], [24, -2, 4, 4], [16, -10, 4, 4], [30, -36, 5, 5], [-26, 8, 5, 4], [-14, 8, 14, 9], [14, 8, 14, 9], [32, 26, 6, 5], [-22, -57, 14, 14], [0, -59, 11, 9], [0, 21.5, 64, 11], [0, -33, 52, 36], [-34, 40, 6, 9]];
    for (let i = 0, t = 0; i < 120 && t < 2400; t++) { const x = -35 + 70 * rnd(), y = -60 + 118 * rnd(); if (keep.some(([kx, ky, kw, kh]) => Math.abs(x - kx) < kw / 2 + 1 && Math.abs(y - ky) < kh / 2 + 1)) continue;
      const big = rnd() < .3, rot = rnd() < .5, w = big ? 1.6 : 1, h = big ? .8 : .5, d = big ? .45 : .35; (rnd() < .55 ? c : b).push([rot ? h : w, rot ? w : h, d, x, y, ZB - d / 2]); i++; }
    merged(b, 'Board resistors', chipBody, 'board'); merged(c, 'Board capacitors', capTan, 'board'); }

  } else {
  // ---- inside the hand-wired prototype (P1): real parts and sizes (researched 2026-12-20) ----
  // Ordered: the core board (JLCPCB-assembled). Everything else is a bought module or part, wired by hand.
  const perf = S('perfboard', 0xc79a55, { roughness: .7 }), gold = S('gold', 0xc9a14a, { metalness: .9, roughness: .3 });
  const blue = S('blue plastic', 0x2d5bd0, { roughness: .5 }), red = S('red pcb', 0x2a2a6a, { roughness: .6 });
  const wire = (pts, col, r = .3, n = 'Wire') => mk(n, new THREE.TubeGeometry(new THREE.CatmullRomCurve3(pts.map(([x, y, z]) => new THREE.Vector3(x, y, z))), 24, r, 6), S('wire ' + col, col), 0, 0, 0, 'board', inner);
  const marked = (txt, w, h) => printMat(textCanvas(txt, w, h, 'rgba(215,218,224,.85)', '600'), 'marking');
  const label = (txt, w, h, x, y, z) => mk(txt + ' marking', new THREE.PlaneGeometry(w, h), marked(txt, w, h), x, y, z, 'board', inner).rotation.y = Math.PI;
  box('Newhaven 3.5" 640 x 480 IPS panel, MIPI-DSI (76.9 x 63.9 x 3.2 mm)', 76.9, 63.9, 3.2, S('panel', 0x1a1b1f, { metalness: .3, roughness: .5 }), 0, LY - .4, ZF - 1.0 - 1.6, 'screen');
  { const fl = S('flex', 0xc9822b, { roughness: .45, side: THREE.DoubleSide }); box('Screen flex cable', 18, 4.5, .15, fl, 0, -7.6, ZF - 3.7, 'screen'); }
  // core board, 77.1 x 57 mm: parts and positions from the KiCad board (core_layout.js, exported by
  // pocket/coreboard/tools/export_layout.py). Front (towards the screen): every machine-soldered part.
  // Back: the module, microSD socket, cartridge-type switch and the slot, soldered by hand.
  const cbf = ZF - 6.6, cbk = ZF - 7.6;                   // board front and back faces (as the final Pocket's board)
  box('Core board (ordered, JLCPCB-assembled, 77.1 x 57 mm)', 77.1, 57, 1, pcb, 0, 14.5, (cbf + cbk) / 2, 'board');
  const LAY = typeof CORE_LAYOUT !== 'undefined' ? CORE_LAYOUT : [];
  const matFor = p => /Waveshare|microSD/.test(p.fp) ? metal : /FH12|JST/.test(p.fp) ? white : /Slide/.test(p.fp) ? blue
    : /^C_/.test(p.fp) ? capTan : /NR-30xx/.test(p.fp) ? S('inductor', 0x33353b, { roughness: .6 }) : /PTS810/.test(p.fp) ? metal : chipBody;
  LAY.forEach(p => {
    const name = `${p.value} (${p.ref})`;
    if (/Slide/.test(p.fp)) { box('Cartridge-type switch holes (wired to the switch on the back shell)', p.w * .8, 2.5, .1, gold, p.x, p.y, cbk - .05, 'board'); return; }
    if (p.pads) { box(name + ' solder pads', p.w, p.h, .1, gold, p.x, p.y, cbk - .05, 'board'); box(name + ' solder pads (front)', p.w, p.h, .1, gold, p.x, p.y, cbf + .05, 'board'); return; }
    const z = p.side === 'F' ? cbf + p.t / 2 : cbk - p.t / 2;
    box(name, p.w, p.h, p.t, matFor(p), p.x, p.y, z, 'board');
    if (/Waveshare/.test(p.fp)) label('ESP32-P4-Module', 20, 4, p.x, p.y, cbk - p.t - .03);
  });
  // copper tracks on the outer layers and the vias (from the routed KiCad board)
  { const copper = S('copper', 0xb8743a, { metalness: .7, roughness: .35 });
    const strips = (segs, z, name) => {
      const pos = [], nor = [], nz = z > (cbf + cbk) / 2 ? 1 : -1;
      segs.forEach(([x0, y0, x1, y1, w]) => {
        const dx = x1 - x0, dy = y1 - y0, L = Math.hypot(dx, dy) || 1, px = -dy / L * w / 2, py = dx / L * w / 2;
        const ex = dx / L * w / 2, ey = dy / L * w / 2;                 // extend by half a width: rounded-end look
        const a = [x0 - ex + px, y0 - ey + py], b2 = [x0 - ex - px, y0 - ey - py], c = [x1 + ex - px, y1 + ey - py], d = [x1 + ex + px, y1 + ey + py];
        [a, b2, c, a, c, d].forEach(([x, y]) => { pos.push(x, y, z); nor.push(0, 0, nz); });
      });
      const g = new THREE.BufferGeometry(); g.setAttribute('position', new THREE.Float32BufferAttribute(pos, 3)); g.setAttribute('normal', new THREE.Float32BufferAttribute(nor, 3));
      const m = mk(name, g, copper, 0, 0, 0, 'board', inner); m.material.side = THREE.DoubleSide; return m;
    };
    if (typeof CORE_TRACKS !== 'undefined') { strips(CORE_TRACKS.F, cbf + .02, 'Copper tracks (front)'); strips(CORE_TRACKS.B, cbk - .02, 'Copper tracks (back)'); }
    if (typeof CORE_VIAS !== 'undefined') {
      const v = CORE_VIAS.map(([x, y]) => [x, y, x, y, .45]);
      strips(v.map(([x, y]) => [x - .01, y, x + .01, y, .45]), cbf + .03, 'Vias (front)'); strips(v.map(([x, y]) => [x - .01, y, x + .01, y, .45]), cbk - .03, 'Vias (back)');
    } }
  const at = v => LAY.find(p => p.value.startsWith(v)) || { x: 0, y: 0 };
  // cartridge-type slide switch mounted on the back shell, lever through a slot, 3 wires to its holes on the board
  { const sw0 = at('Cartridge type switch'), sw = { x: sw0.x, y: sw0.y - 1.5 }, wb = -ZF + 1.6;   // inner face of the back wall; pocket clear of the slot
    const g = new THREE.ExtrudeGeometry(rr(6.4, 2.6, 1.2), { depth: .3, bevelEnabled: false });
    mk('Slot in the back shell for the cartridge-type switch', g, hole, sw.x, sw.y, -ZF - .05, 'back').rotation.y = Math.PI;
    mk('Back print: GB 5V / GBA 3.3V', new THREE.PlaneGeometry(14, 2.4), printMat(textCanvas('GB  5V  |  GBA  3.3V', 14, 2.4, 'rgba(60,62,68,.8)')), sw.x, sw.y - 3.4, -ZF - .02, 'back').rotation.y = Math.PI;
    box('Cartridge-type slide switch (C&K OS102011, 8.6 x 4.3 x 4.7), in a pocket on the back shell', 8.6, 4.3, 4.7, blue, sw.x, sw.y, wb + 1.5 + 2.35, 'board');
    box('Switch lever (pokes through the slot: GB / GBA)', 1.3, 2, 4, black, sw.x - 1, sw.y, wb + 1.5 - 2, 'board');
    { const s = rr(11.3, 7, 1); s.holes.push(rr(8.9, 4.6, .4, new THREE.Path())); mk('Printed switch pocket (part of the back shell)', plate(s, wb, 4.7), shell, sw.x, sw.y, 0, 'back'); }
    [-2.54, 0, 2.54].forEach((dx, i) => wire([[sw.x + dx, sw.y, wb + 6.3], [sw.x + dx * .8, sw.y + 1.2, (wb + cbk) / 2 + 2], [sw0.x + dx, sw0.y, cbk - .2]], [0xd63a3a, 0xe0b030, 0x222222][i], .22, 'Cartridge-type switch wire ' + (i + 1))); }
  const padUSB = at('USB-C board pads'), padSpk = at('Speaker pads'), padBtn = at('Button pads'), padPwr = at('Power slide switch'), plug = at('Battery plug');
  // cartridge slot soldered onto the core board (as on the final Pocket)
  box('Cartridge slot, original Game Boy style (Silent Modding; size from footprint)', 62, 9, cbk - (CZ - 4), black, 0, 21.5, (cbk + CZ - 4) / 2, 'board');
  { const b = []; for (let i = 0; i < 32; i++) b.push([.6, 9.4, .3, -23.25 + i * 1.5, 21.5, CZ + 1.5]); merged(b, 'Cartridge connector pins', gold, 'board'); }
  // button perfboard (74 x 34 mm, ordered with the core board) with 6 x 6 x 4.3 mm push buttons under the real button tops
  const pz = ZF - 9.4;
  box('Button perfboard 74 x 34 mm (ordered with the core board)', 74, 34, 1.6, perf, 0, -33, pz, 'board');
  const tact = (x, y, n) => { box(n + ' push button 6 x 6 x 4.3', 6, 6, 3.4, black, x, y, pz + .8 + 1.7, 'board'); const g = new THREE.CylinderGeometry(1.75, 1.75, .9, 16); g.rotateX(Math.PI / 2); mk(n + ' push button stem', g, S('stem', 0x111111), x, y, pz + .8 + 3.85, 'board', inner); };
  [['Up', 0, 8], ['Down', 0, -8], ['Left', -8, 0], ['Right', 8, 0]].forEach(([n, dx, dy]) => tact(DP[0] + dx, DP[1] + dy, n));
  AB.forEach(([x, y, n]) => tact(x, y, n)); SS.forEach(([x, y, n]) => tact(x, y, n)); tact(MENU[0], MENU[1], 'Menu');
  { const g = new THREE.CylinderGeometry(10, 10, 3, 40); g.rotateX(Math.PI / 2); mk('Speaker 20 mm, 8 ohm (Dragonstate HDK-2008AA, LCSC)', g, black, 22, -44, ZF - 7.0, 'board', inner); }
  wire([[-2, -16.5, pz - 1], [-2, -14.6, cbk - 1.6], [padBtn.x, padBtn.y - 3, cbk - 1], [padBtn.x, padBtn.y, cbk - .2]], 0x8d8fa0, .45, 'Button wires (11 + ground) -> button pads');
  // behind the perfboard
  box('LiPo battery 1500 mAh, 50 x 35 x 8 mm (Ampul 803450, bare wires)', 50, 35, 8, S('battery', 0x9aa0a8, { metalness: .5, roughness: .4 }), -11, -30.1, pz - .8 - 4.45, 'battery');
  mk('Battery label', new THREE.PlaneGeometry(40, 10), printMat(textCanvas('3.7 V  1500 mAh  LiPo', 40, 10, 'rgba(30,32,36,.8)', '700')), -11, -30.1, pz - .8 - 8.5, 'battery').rotation.y = Math.PI;
  box('USB-C board (ordered with the core board, through-hole USB-C, 20.4 x 14.2 x 5)', 20.4, 14.2, 5, S('pcb', 0x1f5a35, { roughness: .6 }), 0, -H / 2 + 1.6 + 7.1 + .2, ZF - 12.9, 'board');
  box('Power slide switch (C&K OS102011, 8.6 x 4.3 x 4.7, lever through the left wall)', 4.7, 8.6, 4.3, blue, -W / 2 + 1.6 + 2.35, 46.5, .5, 'board');
  [-1, 1].forEach(s => box('Shoulder push button, right-angle 6 x 6 (Kinghelm KH-6X6X5H)', 6, 4.3, 6, black, s * 32, H / 2 - 5.5, -ZF + 5, 'board'));
  // wires (30 AWG) along the edges
  wire([[-1, -12.3, pz - 4.5], [6, -12.2, ZF - 13], [plug.x - 1, plug.y - 2.4, cbk - 6.6]], 0xd63a3a, .35, 'Battery lead + (soldered to the battery pads)');
  wire([[-2.5, -12.3, pz - 5.5], [7, -12.2, ZF - 13.8], [plug.x + 1, plug.y - 2.4, cbk - 6.6]], 0x222222, .35, 'Battery lead - (soldered to the battery pads)');
  wire([[11, -54, ZF - 12.9], [30, -58, ZF - 12.6], [37.4, -48, ZF - 12.6], [37.6, -16, ZF - 12], [padUSB.x, padUSB.y - 2, cbk - .8], [padUSB.x, padUSB.y, cbk - .2]], 0x3b7dd8, .3, 'USB VBUS / D+ / D- / GND -> USB pads');
  wire([[31, -44, ZF - 7.5], [36.6, -44, ZF - 7.5], [37, -18, ZF - 7], [24, -15, cbf + 1.2], [padSpk.x, padSpk.y - 1.5, cbf + .8], [padSpk.x, padSpk.y, cbf + .2]], 0x222222, .22, 'Speaker wires -> speaker pads (the amp is on the core board)');
  wire([[-W / 2 + 4.2, 44, ZF - 9.6], [-37.3, 20, ZF - 11], [-12, 16, ZF - 9.5], [padPwr.x, padPwr.y, cbk - .2]], 0xe0b030, .25, 'Power switch wires -> power pads');
  [-1, 1].forEach(s => wire([[s * 32, H / 2 - 8.5, -ZF + 5], [s * 37.6, 40, -ZF + 5], [s * 37.6, -6, ZF - 12], [s * 8, -6, ZF - 12], [padBtn.x + s * 4, padBtn.y - 2, cbk - 1], [padBtn.x, padBtn.y, cbk - .2]], 0xe0b030, .22, 'Shoulder wires -> button pads'));
  }
  // ---- example cartridge: Game Boy size, our neutral design ---------------------------
  { const cw = 57, ch = 65, ct = 8, y0 = 21.5 - 3.5;      // inserted down into the connector
    const g = new THREE.ExtrudeGeometry(rr(cw - 2, ch - 2, 2.5), { depth: ct - 2, bevelEnabled: true, bevelThickness: 1, bevelSize: 1, bevelSegments: 3, curveSegments: 12 });
    g.translate(0, ch / 2, -(ct - 2) / 2); mk('Example Game Boy cartridge (57 x 65 x 8 mm)', g, S('cartridge', 0x8f9196, { roughness: .55 }), 0, y0, CZ, 'cart', cartG);
    mk('Example cartridge label', new THREE.PlaneGeometry(46, 30), printMat(textCanvas('YOUR GAME', 46, 30, '#2a2d33', '800', '#e9e4d8'), 'cartridge label'), 0, y0 + 40, CZ - ct / 2 - .05, 'cart', cartG).rotation.y = Math.PI; }

  root.traverse(o => (Array.isArray(o.material) ? o.material : [o.material]).forEach(m => { if (!m || m.userData.linear) return; if (m.color) m.color.convertSRGBToLinear(); if (m.emissive) m.emissive.convertSRGBToLinear(); m.userData.linear = true; }));
  return root;
}
