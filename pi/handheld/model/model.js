// Cartridge handheld v0.4 — 3D model (Three.js r128, units = mm).
// buildHandheld(THREE) returns a THREE.Group. Materials are named
// (shell, accent, trim, rubber, pad, well) so viewers can recolour them,
// and the internal parts sit in a group named "inner".
// Used by build.html to export cartridge-handheld.glb.
function buildHandheld(THREE) {
  const P = (n, c, o = {}) => Object.assign(new THREE.MeshPhysicalMaterial(Object.assign({ color: c, roughness: .45, metalness: 0, clearcoat: .3, clearcoatRoughness: .4, envMapIntensity: .6 }, o)), { name: n });
  const S = (n, c, o = {}) => Object.assign(new THREE.MeshStandardMaterial(Object.assign({ color: c, roughness: .6, metalness: 0, envMapIntensity: .5 }, o)), { name: n });
  const canvasTex = c => { const t = new THREE.CanvasTexture(c); t.encoding = THREE.sRGBEncoding; t.anisotropy = 8; t.flipY = true; return t; };
  function rr(w, h, r, path) {
    const s = path || new THREE.Shape();
    s.moveTo(-w / 2 + r, -h / 2); s.lineTo(w / 2 - r, -h / 2); s.quadraticCurveTo(w / 2, -h / 2, w / 2, -h / 2 + r);
    s.lineTo(w / 2, h / 2 - r); s.quadraticCurveTo(w / 2, h / 2, w / 2 - r, h / 2); s.lineTo(-w / 2 + r, h / 2);
    s.quadraticCurveTo(-w / 2, h / 2, -w / 2, h / 2 - r); s.lineTo(-w / 2, -h / 2 + r); s.quadraticCurveTo(-w / 2, -h / 2, -w / 2 + r, -h / 2);
    return s;
  }
  const ext = (shape, depth, bev, seg = 5) => new THREE.ExtrudeGeometry(shape, { depth, bevelEnabled: bev > 0, bevelThickness: bev, bevelSize: bev * .85, bevelSegments: seg, curveSegments: 24 });

  const root = new THREE.Group(); root.name = 'Cartridge handheld v0.4';
  const inner = new THREE.Group(); inner.name = 'inner'; root.add(inner);
  const mk = (name, geo, mat, x, y, z, parent = root) => { const m = new THREE.Mesh(geo, mat); m.name = name; m.position.set(x, y, z); m.castShadow = m.receiveShadow = true; parent.add(m); return m; };

  const shell = P('shell', 0x262a30, { transparent: true, opacity: .7, roughness: .16, clearcoat: .6, clearcoatRoughness: .06, envMapIntensity: .3, side: THREE.DoubleSide, depthWrite: false });
  const accent = P('accent', 0x8c2347, { roughness: .32, clearcoat: .5, clearcoatRoughness: .2, envMapIntensity: .6 });
  const trim = P('trim', 0x26282d, { roughness: .38, clearcoat: .7, clearcoatRoughness: .25 });
  const rubber = S('rubber', 0x1f2024, { roughness: .75 });
  const hole = S('opening', 0x050506, { roughness: .9 });
  const well = P('well', 0x2a2d33, { roughness: .55, transparent: true, opacity: .35 });
  const teal = S('teal', 0x5DCAA5, { roughness: .35 });
  const glow = S('glow', 0x5DCAA5, { emissive: 0x1D9E75, emissiveIntensity: .9 });

  const HW = 103, HH = 44, Z = 13;
  // ---- shell: one continuous lofted surface ----------------------------------
  // Outline: 206 x 88 mm rounded rectangle (R 20) whose grips reach 2.5 mm lower.
  // Front: flat face at z = +13 with a 3.5 mm edge round. Back: z = -13 in the
  // centre, swelling into two grips up to 8 mm deeper, with a soft 6 mm edge round.
  const sm = t => t <= 0 ? 0 : t >= 1 ? 1 : t * t * (3 - 2 * t), Dg = 8, R = 20, R1 = 3.5, R2 = 6, ZB = -13;
  const gx = x => sm((Math.abs(x) - 54) / 22);
  const gy = y => .7 + .3 * sm((22 - y) / 46);
  const gz = (x, y) => ZB - Dg * gx(x) * gy(y);
  const dip = x => 2.5 * sm((Math.abs(x) - 56) / 26);
  const N = 256;
  const outline = rr(2 * HW, 2 * HH, R).getSpacedPoints(N).slice(0, N).map(p => new THREE.Vector2(p.x, p.y < 0 ? p.y - dip(p.x) * (-p.y / HH) : p.y));
  const normals = outline.map((p, i) => { const a = outline[(i + N - 1) % N], b = outline[(i + 1) % N]; return new THREE.Vector2(b.y - a.y, -(b.x - a.x)).normalize(); });
  const loft = [];
  const addRing = f => loft.push(outline.map((p, i) => f(p, normals[i])));
  const KF = 10, KA = 7, KB = 26;
  for (let k = 0; k <= KF; k++) { const s = k / KF; addRing((p, n) => new THREE.Vector3((p.x - n.x * R1) * s, (p.y - n.y * R1) * s, Z)); }
  for (let k = 1; k <= KA; k++) { const f = k / KA * Math.PI / 2; addRing((p, n) => { const ins = R1 - R1 * Math.sin(f); return new THREE.Vector3(p.x - n.x * ins, p.y - n.y * ins, Z - R1 + R1 * Math.cos(f)); }); }
  for (let k = 0; k <= KA; k++) {
    const f = k / KA * Math.PI / 2;
    addRing((p, n) => { const bx = p.x - n.x * R2, by = p.y - n.y * R2, zb = gz(bx, by), ins = R2 - R2 * Math.cos(f); return new THREE.Vector3(p.x - n.x * ins, p.y - n.y * ins, zb + R2 - R2 * Math.sin(f)); });
  }
  for (let k = 1; k <= KB; k++) { const s = 1 - k / KB; addRing((p, n) => { const x = (p.x - n.x * R2) * s, y = (p.y - n.y * R2) * s; return new THREE.Vector3(x, y, gz(x, y)); }); }
  {
    const pos = [], idx = [];
    loft.forEach(r => r.forEach(v => pos.push(v.x, v.y, v.z)));
    for (let j = 0; j < loft.length - 1; j++) for (let i = 0; i < N; i++) {
      const a = j * N + i, b = j * N + (i + 1) % N, c = a + N, d = b + N;
      idx.push(a, c, b, b, c, d);
    }
    const g = new THREE.BufferGeometry(); g.setIndex(idx); g.setAttribute('position', new THREE.Float32BufferAttribute(pos, 3)); g.computeVertexNormals();
    mk('Shell', g, shell, 0, 0, 0);
    const seam = new THREE.TubeGeometry(new THREE.CatmullRomCurve3(outline.map(p => new THREE.Vector3(p.x, p.y, -1)), true), N, .35, 6, true);
    mk('Seam', seam, S('seam', 0x101114, { roughness: .9 }), 0, 0, 0);
  }
  function surf(x0, x1, y0, y1, nx, ny, off = 0) {
    const g = new THREE.BufferGeometry(), p = [], u = [], idx = [];
    for (let j = 0; j <= ny; j++) for (let i = 0; i <= nx; i++) { const x = x0 + (x1 - x0) * i / nx, y = y0 + (y1 - y0) * j / ny; p.push(x, y, gz(x, y) - off); u.push(i / nx, j / ny); }
    for (let j = 0; j < ny; j++) for (let i = 0; i < nx; i++) { const a = j * (nx + 1) + i, b = a + 1, c = a + nx + 1, d = c + 1; idx.push(a, c, b, b, c, d); }
    g.setIndex(idx); g.setAttribute('position', new THREE.Float32BufferAttribute(p, 3)); g.setAttribute('uv', new THREE.Float32BufferAttribute(u, 2)); g.computeVertexNormals(); return g;
  }
  const tc = document.createElement('canvas'); tc.width = tc.height = 256; const t2 = tc.getContext('2d');
  t2.fillStyle = '#fff'; t2.fillRect(0, 0, 256, 256); t2.strokeStyle = '#b8b8b8'; t2.lineWidth = 3;
  for (let i = -256; i < 512; i += 16) { t2.beginPath(); t2.moveTo(i, 0); t2.lineTo(i + 256, 256); t2.stroke(); t2.beginPath(); t2.moveTo(i + 256, 0); t2.lineTo(i, 256); t2.stroke(); }
  const gt = canvasTex(tc); gt.wrapS = gt.wrapT = THREE.RepeatWrapping; gt.repeat.set(3, 5);
  const pad = S('pad', 0x2a2b30, { map: gt, roughness: .95 });
  // rounded teardrop grip pads, wrapped onto the grip surface (polar grid so the edge is smooth)
  function padGeo(cx) {
    const g = new THREE.BufferGeometry(), p = [], u = [], idx = [], NR = 14, NT = 72, cy = -8;
    const edge = t => { const c = Math.cos(t), s = Math.sin(t), w = 9.5 + 2.5 * Math.max(0, -s); return [w * c, (s > 0 ? 22 : 26) * s]; };
    for (let j = 0; j <= NR; j++) for (let i = 0; i <= NT; i++) {
      const r = j / NR, [ex, ey] = edge(i / NT * Math.PI * 2), x = cx + ex * r, y = cy + ey * r;
      p.push(x, y, gz(x, y) - .3); u.push((x - cx) / 24 + .5, (y - cy) / 48 + .5);
    }
    for (let j = 0; j < NR; j++) for (let i = 0; i < NT; i++) { const a = j * (NT + 1) + i, b = a + 1, c = a + NT + 1, d = c + 1; idx.push(a, b, c, b, d, c); }
    g.setIndex(idx); g.setAttribute('position', new THREE.Float32BufferAttribute(p, 3)); g.setAttribute('uv', new THREE.Float32BufferAttribute(u, 2)); g.computeVertexNormals(); return g;
  }
  gt.repeat.set(2, 4);
  mk('Left grip pad', padGeo(-85), pad, 0, 0, 0);
  mk('Right grip pad', padGeo(85), pad, 0, 0, 0);

  // screen: Waveshare 5.5" 2K, picture 121.8 x 68.7 behind a 136 x 76 lens
  const LW = 136, LH = 76;
  const sc = document.createElement('canvas'); sc.width = 1360; sc.height = 760; const c = sc.getContext('2d');
  c.fillStyle = '#07070a'; c.fillRect(0, 0, 1360, 760); c.save(); c.translate(71, 36); c.scale(1218 / 1280, 687 / 720);
  c.fillStyle = '#141a2e'; c.fillRect(0, 0, 1280, 720); c.fillStyle = '#1c2442'; c.fillRect(0, 80, 1280, 420);
  c.fillStyle = '#e8ecf5'; c.font = '500 40px sans-serif'; c.fillText('Cartridge Shelf', 36, 58); c.textAlign = 'right'; c.font = '32px sans-serif'; c.fillText('12:30', 1130, 56);
  c.strokeStyle = '#e8ecf5'; c.lineWidth = 3; c.strokeRect(1150, 30, 70, 32); c.fillStyle = '#5DCAA5'; c.fillRect(1155, 35, 56, 22);
  ['#D85A30', '#378ADD', '#639922', '#7F77DD', '#EF9F27', '#D4537E', '#1D9E75', '#E24B4A', '#85B7EB', '#BA7517', '#534AB7', '#0F6E56', '#993C1D', '#185FA5'].forEach((col, i) => {
    const sel = i == 6, x = 40 + i * 87, h = 230 + (i % 3) * 18, y = 470 - h - (sel ? 26 : 0);
    c.fillStyle = col; c.fillRect(x, y, 70, h); c.fillStyle = 'rgba(255,255,255,.85)'; c.fillRect(x + 10, y + 22, 50, h * .45); c.fillStyle = 'rgba(0,0,0,.25)'; c.fillRect(x + 64, y, 6, h);
    if (sel) { c.strokeStyle = '#fff'; c.lineWidth = 6; c.strokeRect(x - 6, y - 6, 82, h + 12); }
  });
  c.fillStyle = '#8a5a32'; c.fillRect(0, 470, 1280, 26); c.fillStyle = '#5c3b20'; c.fillRect(0, 496, 1280, 12);
  c.textAlign = 'center'; c.fillStyle = '#fff'; c.font = '500 44px sans-serif'; c.fillText('Space Runner', 640, 590);
  c.fillStyle = '#9aa3bd'; c.font = '28px sans-serif'; c.fillText('PSP  ·  played 3h 12m', 640, 632); c.fillText('A play      B back      Start menu', 640, 690); c.restore();
  const screenMat = new THREE.MeshBasicMaterial({ map: canvasTex(sc) }); screenMat.name = 'screen';
  mk('Screen', new THREE.PlaneGeometry(LW, LH), screenMat, 0, 0, Z + .92);
  mk('Lens', ext(rr(LW, LH, 6), .6, .3, 3), S('lens edge', 0x07070a), 0, 0, Z);
  const frameS = rr(LW + 3, LH + 3, 7.5); frameS.holes.push(rr(LW + .4, LH + .4, 6.2, new THREE.Path()));
  mk('Lens frame', ext(frameS, .35, .25, 3), P('lens frame', 0x0d0e10, { roughness: .25, clearcoat: 1, clearcoatRoughness: .1 }), 0, 0, Z - .1);
  mk('Glass', new THREE.PlaneGeometry(LW, LH), P('glass', 0xffffff, { transparent: true, opacity: .06, roughness: 0, clearcoat: 1, clearcoatRoughness: 0 }), 0, 0, Z + .95);
  // soft diagonal reflection on the glass
  const gl = document.createElement('canvas'); gl.width = 512; gl.height = 288; const gq = gl.getContext('2d');
  const gr = gq.createLinearGradient(0, 0, 512, 288);
  gr.addColorStop(0, 'rgba(255,255,255,0)'); gr.addColorStop(.18, 'rgba(255,255,255,.10)'); gr.addColorStop(.26, 'rgba(255,255,255,.02)');
  gr.addColorStop(.32, 'rgba(255,255,255,.07)'); gr.addColorStop(.42, 'rgba(255,255,255,0)'); gr.addColorStop(1, 'rgba(255,255,255,0)');
  gq.fillStyle = gr; gq.fillRect(0, 0, 512, 288);
  const glare = new THREE.MeshBasicMaterial({ map: canvasTex(gl), transparent: true, depthWrite: false }); glare.name = 'glass reflection';
  mk('Glass reflection', new THREE.PlaneGeometry(LW, LH), glare, 0, 0, Z + .97);

  const ring = P('well ring', 0x15161a, { roughness: .5, transparent: true, opacity: .5 });
  const addWell = (n, x, y, r) => { mk(n + ' well', new THREE.CircleGeometry(r, 48), well, x, y, Z + .02); mk(n + ' well ring', new THREE.TorusGeometry(r, .45, 10, 64), ring, x, y, Z + .05); };
  addWell('D-pad', -84, -18, 13.5); addWell('Face buttons', 84, 14, 14.5);
  const dp = new THREE.Shape(), a = 3.8, b = 11;
  [[-a, b], [a, b], [a, a], [b, a], [b, -a], [a, -a], [a, -b], [-a, -b], [-a, -a], [-b, -a], [-b, a], [-a, a]].forEach(([x, y], i) => i ? dp.lineTo(x, y) : dp.moveTo(x, y)); dp.closePath();
  mk('D-pad', ext(dp, 1.6, .9, 6), rubber, -84, -18, Z + .1);
  const dpDetail = S('d-pad detail', 0x3a3c42, { roughness: .9 });
  mk('D-pad dimple', new THREE.CircleGeometry(2.2, 32), dpDetail, -84, -18, Z + 3.42);
  [[0, 7.5], [0, -7.5], [-7.5, 0], [7.5, 0]].forEach(([dx, dy]) => {
    const t = new THREE.Shape(), s = 1.25, ang = Math.atan2(dy, dx);
    t.moveTo(Math.cos(ang) * s, Math.sin(ang) * s); t.lineTo(Math.cos(ang + 2.3) * s, Math.sin(ang + 2.3) * s); t.lineTo(Math.cos(ang - 2.3) * s, Math.sin(ang - 2.3) * s);
    mk('D-pad arrow', new THREE.ShapeGeometry(t), dpDetail, -84 + dx, -18 + dy, Z + 3.42);
  });
  const glyph = t => { const cv = document.createElement('canvas'); cv.width = cv.height = 128; const q = cv.getContext('2d'); q.fillStyle = 'rgba(255,255,255,.88)'; q.font = '600 74px sans-serif'; q.textAlign = 'center'; q.textBaseline = 'middle'; q.fillText(t, 64, 70); const m = new THREE.MeshBasicMaterial({ map: canvasTex(cv), transparent: true }); m.name = 'label ' + t; return m; };
  [[93, 14, 'A'], [84, 5, 'B'], [84, 23, 'X'], [75, 14, 'Y']].forEach(([x, y, n]) => {
    const g = new THREE.SphereGeometry(4.3, 40, 20, 0, Math.PI * 2, 0, Math.PI / 2.6); g.rotateX(Math.PI / 2); g.scale(1, 1, .55);
    mk(n + ' button', g, accent, x, y, Z + .1); const cg = new THREE.CylinderGeometry(4.3, 4.3, .8, 40); cg.rotateX(Math.PI / 2); mk(n + ' button skirt', cg, accent, x, y, Z + .4);
    mk(n + ' label', new THREE.PlaneGeometry(4.1, 4.1), glyph(n), x, y, Z + 2.65);
  });
  const stickRing = P('stick ring', 0x18191c, { roughness: .4 }), stickTop = S('stick top', 0x26282d, { roughness: .95 });
  const stick = (n, x, y) => {
    mk(n + ' ring', new THREE.TorusGeometry(9.6, 1.1, 16, 64), stickRing, x, y, Z + .3);
    const st = new THREE.CylinderGeometry(2.6, 2.6, 4, 24); st.rotateX(Math.PI / 2); mk(n + ' shaft', st, rubber, x, y, Z + 2);
    const cg = new THREE.CylinderGeometry(7.6, 7.2, 2.6, 48); cg.rotateX(Math.PI / 2); mk(n + ' cap', cg, rubber, x, y, Z + 4.8);
    mk(n + ' grip ring', new THREE.TorusGeometry(6.4, 1, 12, 48), stickTop, x, y, Z + 6.1);
    const dish = new THREE.SphereGeometry(6, 32, 12, 0, Math.PI * 2, 0, .55); dish.rotateX(-Math.PI / 2); dish.scale(1, 1, .25);
    mk(n + ' dish', dish, stickTop, x, y, Z + 7.4);
  };
  stick('Left stick', -84, 14); stick('Right stick', 84, -18);
  mk('Select', ext(rr(7.5, 3, 1.5), .8, .6, 4), rubber, -76, 36, Z + .1);
  mk('Start', ext(rr(7.5, 3, 1.5), .8, .6, 4), rubber, 76, 36, Z + .1);
  const printed = (t, x, y, w) => {
    const cv = document.createElement('canvas'); cv.width = 160; cv.height = 40; const q = cv.getContext('2d');
    q.fillStyle = 'rgba(205,210,218,.8)'; q.font = '600 24px sans-serif'; q.textAlign = 'center'; q.fillText(t, 80, 29);
    const m = new THREE.MeshBasicMaterial({ map: canvasTex(cv), transparent: true }); m.name = 'print ' + t;
    mk(t + ' print', new THREE.PlaneGeometry(w, w / 4), m, x, y, Z + .03);
  };
  printed('SELECT', -76, 31.6, 11); printed('START', 76, 31.6, 11); printed('MENU', -80, -32.2, 9); printed('HOME', 80, -32.2, 9);
  // shoulder prints: L1/R1 on the front corners, L2/R2 on the back next to the triggers
  printed('L1', -88, 38, 6); printed('R1', 88, 38, 6);
  const backPrint = (t, x, y) => {
    const cv = document.createElement('canvas'); cv.width = 160; cv.height = 40; const q = cv.getContext('2d');
    q.fillStyle = 'rgba(205,210,218,.75)'; q.font = '600 26px sans-serif'; q.textAlign = 'center'; q.fillText(t, 80, 30);
    const m = new THREE.MeshBasicMaterial({ map: canvasTex(cv), transparent: true }); m.name = 'print ' + t;
    mk(t + ' print', new THREE.PlaneGeometry(8, 2), m, x, y, Math.min(-13.08, gz(x, y) - .12)).rotation.y = Math.PI;
  };
  backPrint('L2', -64, 40); backPrint('R2', 64, 40);
  const hg = new THREE.CylinderGeometry(2.8, 2.8, 1.2, 40); hg.rotateX(Math.PI / 2); mk('Home', hg, rubber, 80, -37, Z + .6);
  mk('Home light', new THREE.TorusGeometry(3.4, .3, 10, 48), glow, 80, -37, Z + .1);
  mk('Menu', ext(rr(5, 5, 1.4), .8, .5, 4), rubber, -80, -37, Z + .1);
  const dot = S('menu dot', 0x3a3c42, { roughness: .9 }); mk('Menu dot', new THREE.CircleGeometry(1, 24), dot, -80, -37, Z + 1.75);
  const lg = document.createElement('canvas'); lg.width = 300; lg.height = 60; const lq = lg.getContext('2d'); lq.fillStyle = 'rgba(200,206,214,.75)'; lq.font = 'italic 500 40px sans-serif'; lq.textAlign = 'center'; lq.fillText('Cartridge', 150, 44);
  const logoMat = new THREE.MeshBasicMaterial({ map: canvasTex(lg), transparent: true }); logoMat.name = 'logo';
  mk('Front logo', new THREE.PlaneGeometry(17, 3.4), logoMat, 0, -41, Z + .03);
  for (let i = 0; i < 9; i++) { const g = ext(rr(1.4, 6, .7), .2, 0); g.rotateX(Math.PI / 2); mk('Speaker slot', g, hole, -12 + i * 3, -HH - .05, -2); }
  [[1, .28, 'R1 bumper'], [-1, 1.58, 'L1 bumper']].forEach(([s, rot, n]) => { const g = new THREE.TorusGeometry(19.6, 2.3, 20, 64, 1.3); g.scale(1, 1, 2.1); mk(n, g, trim, (HW - 18) * s, HH - 18, -5.2).rotation.z = rot; });
  [[-1, 'L2 trigger'], [1, 'R2 trigger']].forEach(([s, n]) => {
    const sh = new THREE.Shape(); sh.moveTo(-10, -6); sh.bezierCurveTo(-10.5, 1, -7, 7, 0, 7.5); sh.bezierCurveTo(7, 7, 10.5, 1, 10, -6); sh.quadraticCurveTo(0, -7.5, -10, -6);
    mk(n, ext(sh, 2.4, 1.4, 8), trim, 82 * s, 30, gz(82 * s, 30) - 2.6).rotation.x = -.35;
  });
  const usb = new THREE.ExtrudeGeometry(rr(9.4, 3.6, 1.7), { depth: .3, bevelEnabled: false }); usb.rotateX(-Math.PI / 2); mk('USB-C opening', usb, hole, 0, HH + .1, -3.2);
  const jack = new THREE.CircleGeometry(2.9, 32); jack.rotateX(-Math.PI / 2); mk('Headphone jack', jack, hole, -28, HH + .12, -4.5);
  const led = new THREE.CircleGeometry(.7, 16); led.rotateX(-Math.PI / 2); mk('Charge light', led, glow, -14, HH + .13, -4.5);
  const pw = ext(rr(9, 3, 1.4), 1.4, .5, 4); pw.rotateX(-Math.PI / 2); mk('Power button', pw, teal, 28, HH - .4, -1.5);
  const vol = ext(rr(18, 3, 1.4), 1.4, .5, 4); vol.rotateX(-Math.PI / 2); mk('Volume rocker', vol, rubber, 48, HH - .4, -1.5);
  [-24, -17, -10, -3, 4].forEach(y => { mk('Vent', new THREE.ExtrudeGeometry(rr(44, 2.2, 1.1), { depth: .3, bevelEnabled: false }), hole, -6, y, -13.15).rotation.y = Math.PI; });
  const bl = document.createElement('canvas'); bl.width = 420; bl.height = 110; const b2 = bl.getContext('2d'); b2.fillStyle = 'rgba(255,255,255,.55)'; b2.font = 'italic 600 64px sans-serif'; b2.textAlign = 'center'; b2.fillText('Cartridge', 210, 78);
  const backLogo = new THREE.MeshBasicMaterial({ map: canvasTex(bl), transparent: true }); backLogo.name = 'back logo';
  mk('Back logo', new THREE.PlaneGeometry(30, 7.8), backLogo, 0, 26, -13.06).rotation.y = Math.PI;
  const screwHead = S('screw', 0x8d949e, { metalness: .8, roughness: .35 }), screwWell = S('screw well', 0x0b0b0d, { roughness: .6 });
  [[-48, 34], [48, 34], [-48, -34], [48, -34]].forEach(([x, y]) => {
    mk('Screw well', new THREE.CircleGeometry(1.8, 24), screwWell, x, y, -13.02).rotation.y = Math.PI;
    mk('Screw', new THREE.CircleGeometry(.9, 6), screwHead, x, y, -13.04).rotation.y = Math.PI;
  });
  const lp = document.createElement('canvas'); lp.width = 520; lp.height = 120; const p2 = lp.getContext('2d');
  p2.fillStyle = 'rgba(255,255,255,.5)'; p2.font = '500 30px sans-serif'; p2.textAlign = 'center'; p2.fillText('CARTRIDGE POCKET  ·  MODEL CP-1  ·  5V ⎓ 3A', 260, 72);
  const plateMat = new THREE.MeshBasicMaterial({ map: canvasTex(lp), transparent: true }); plateMat.name = 'label plate';
  mk('Label plate', new THREE.PlaneGeometry(36, 8.3), plateMat, 0, 16, -13.07).rotation.y = Math.PI;
  const foot = S('rubber foot', 0x111214, { roughness: .95 });
  [-58, 58].forEach(x => { const f = ext(rr(14, 5, 2.2), .6, .4, 3); f.rotateX(Math.PI / 2); mk('Rubber foot', f, foot, x, -HH + .2, -6.5); });

  // internals (real part sizes)
  const ib = (n, w, h, d, mat, x, y, z) => mk(n, new THREE.BoxGeometry(w, h, d), mat, x, y, z, inner);
  ib('Waveshare 5.5in 2K LCD (140.4 x 74.8 x 8.7)', 140.4, 74.8, 8.7, S('display back', 0x1a1b1f, { metalness: .3, roughness: .5 }), 0, 0, 6.6);
  ib('Raspberry Pi 5 (85 x 56)', 85, 56, 1.6, S('pcb green', 0x2f7a3e), 0, -6, -1.4);
  ib('Active Cooler', 48, 36, 6.5, S('aluminium', 0x8d949e, { metalness: .8, roughness: .35 }), -8, -6, -5.5);
  const fan = new THREE.CylinderGeometry(13, 13, 2.2, 40); fan.rotateX(Math.PI / 2); mk('Cooler fan', fan, S('fan', 0x161618), -8, -6, -9.8, inner);
  const pcb = S('pcb', 0x0f2a18, { roughness: .7, envMapIntensity: .2 }), chip = S('chip', 0x111113, { roughness: .4, envMapIntensity: .3 });
  const metal = S('metal', 0xc8ccd2, { metalness: .85, roughness: .3 }), gold = S('gold', 0xc9a14a, { metalness: .9, roughness: .3 });
  const blue = S('display board', 0x1f4fa0, { roughness: .5 });
  // display driver board and connectors (back of the screen)
  ib('Display driver board', 118, 30, 1.4, blue, 0, 22, 1.5);
  ib('Display HDMI socket', 15, 6, 5, metal, -12, 30, -1.5);
  ib('Display USB touch socket', 8, 3, 6, metal, 24, 30, -1.5);
  ib('Display chip', 9, 9, 1, chip, 12, 20, .3);
  // Raspberry Pi 5 details (component side faces the back)
  ib('RP1 I/O chip', 12, 12, 1.1, chip, 22, -14, -2.75);
  ib('LPDDR4X RAM', 14, 12, 1.1, chip, 25, 6, -2.75);
  ib('Pi 40-pin header', 51, 5, 8.5, chip, -5, 18.5, -6.45);
  ib('40-pin ribbon', 51, 1.2, 8, S('ribbon', 0x8f959c, { roughness: .7 }), -5, 21.6, -6.5);
  const hdmiFlex = new THREE.Mesh(new THREE.TubeGeometry(new THREE.CatmullRomCurve3([new THREE.Vector3(-30, -20, -2.4), new THREE.Vector3(-36, 4, -3.5), new THREE.Vector3(-20, 27, -1.6), new THREE.Vector3(-12, 30, -4)]), 40, .8, 6), S('flex cable', 0xd9822b, { roughness: .45 }));
  hdmiFlex.name = 'Flat micro-HDMI cable'; inner.add(hdmiFlex);
  // grip boards, cells, wiring
  const cell = S('18650 wrap', 0x2f6fb0, { metalness: .4, roughness: .35 }), label = S('18650 label', 0xe9eef3);
  [-1, 1].forEach(s => {
    mk('18650 cell 3500 mAh', new THREE.CylinderGeometry(9.2, 9.2, 65, 32), cell, 86 * s, -3, -5.2, inner);
    mk('18650 label', new THREE.CylinderGeometry(9.25, 9.25, 40, 32, 1, true), label, 86 * s, -3, -5.2, inner);
    [-35.6, 29.6].forEach(y => mk('Cell holder clip', new THREE.BoxGeometry(14, 1.2, 14), metal, 86 * s, y, -5.2, inner));
    const gb = ib(s < 0 ? 'Left grip board' : 'Right grip board', 26, 78, 1.6, pcb, 86 * s, 0, 5.6);
    [[-6, 26, 4, 4], [7, 20, 3, 5], [-7, -6, 5, 3], [6, -12, 3, 3], [0, -30, 6, 4]].forEach(([dx, dy, w, h]) => ib('Board chip', w, h, .9, chip, 86 * s + dx, dy, 4.35));
    [[-8, 12], [8, 2], [-9, -22], [9, -28]].forEach(([dx, dy]) => ib('Test pad', 1.6, 1.6, .1, gold, 86 * s + dx, dy, 4.75));
    const wire = (c, dz) => { const m = new THREE.Mesh(new THREE.TubeGeometry(new THREE.CatmullRomCurve3([new THREE.Vector3(86 * s, -36.5, -5.2 + dz), new THREE.Vector3(86 * s - 6 * s, -40, -1 + dz), new THREE.Vector3(86 * s - 12 * s, -36, 3.6)]), 20, .45, 6), S(c === 'red' ? 'wire red' : 'wire black', c === 'red' ? 0xd63a3a : 0x222222)); m.name = 'Battery wire'; inner.add(m); };
    wire('red', 1.5); wire('black', -1.5);
  });
  ib('Top board', 110, 8, 1, pcb, 0, 40, -5);
  ib('USB-C socket', 9, 7.4, 3.2, metal, 0, 41, -3.2);
  ib('Headphone jack body', 6, 12, 5, chip, -28, 38, -4.5);
  // assembly layers, for exploded views (exported to glTF as extras)
  const layerOf = n =>
    /^(Screw|Label plate|Back logo|Rubber foot|Seam|Vent|Speaker slot|L2 print|R2 print)/.test(n) ? 'shell' :
    /^(Screen|Glass|Lens)/.test(n) ? 'lens' :
    /18650|Cell holder|Battery wire/.test(n) ? 'battery' :
    /Raspberry|RP1|RAM|header|ribbon|Cooler|HDMI cable/i.test(n) ? 'pi' :
    /LCD|Display/.test(n) ? 'display' :
    /grip board|Board chip|Test pad|Top board|USB-C socket|Headphone jack body/.test(n) ? 'boards' :
    /button|D-pad|stick|Select|Start|Home|Menu|well|label|Front logo|print/i.test(n) ? 'controls' : 'shell';
  root.traverse(o => { if (o.isMesh) o.userData.layer = layerOf(o.name); });
  // colours above are written as sRGB hex; r128 materials (and glTF) expect linear values
  root.traverse(o => (Array.isArray(o.material) ? o.material : [o.material]).forEach(m => {
    if (!m || m.userData.linear) return;
    if (m.color) m.color.convertSRGBToLinear();
    if (m.emissive) m.emissive.convertSRGBToLinear();
    m.userData.linear = true;
  }));
  return root;
}
if (typeof module !== 'undefined') module.exports = { buildHandheld };
