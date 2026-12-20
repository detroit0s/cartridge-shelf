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

  // ---- internals: real parts at real sizes -------------------------------------
  // Raspberry Pi 5: board outline, mounting holes, GPIO header and port positions
  // follow the official mechanical drawing; the chips on it are placed approximately.
  // 18650 cells, chip packages and connectors use datasheet sizes. The grip and top
  // boards are our own design (MAINBOARD.md); they have no PCB layout yet, so their
  // part placement is a proposal.
  {
    const L = (o, layer) => { o.userData.layer = layer; return o; };
    const ib = (n, w, h, d, mat, x, y, z, layer) => L(mk(n, new THREE.BoxGeometry(w, h, d), mat, x, y, z, inner), layer);
    const merged = boxes => {
      const pos = [], nor = [];
      boxes.forEach(([w, h, d, x, y, z]) => { const g = new THREE.BoxGeometry(w, h, d).toNonIndexed(); g.translate(x, y, z); pos.push(...g.attributes.position.array); nor.push(...g.attributes.normal.array); });
      const g = new THREE.BufferGeometry(); g.setAttribute('position', new THREE.Float32BufferAttribute(pos, 3)); g.setAttribute('normal', new THREE.Float32BufferAttribute(nor, 3)); return g;
    };
    let seed = 11; const rnd = () => (seed = seed * 16807 % 2147483647) / 2147483647;
    const pcbGreen = S('pcb green', 0x1f6b35, { roughness: .55, envMapIntensity: .3 });
    const pcbDark = S('pcb', 0x173d26, { roughness: .6, envMapIntensity: .25 });
    const body = S('chip', 0x141416, { roughness: .45, envMapIntensity: .3 });
    const metal = S('metal', 0xc8ccd2, { metalness: .85, roughness: .3 });
    const alu = S('aluminium', 0x9aa1aa, { metalness: .75, roughness: .38 });
    const gold = S('gold', 0xc9a14a, { metalness: .9, roughness: .3 });
    const tin = S('solder', 0xb9bcc0, { metalness: .8, roughness: .35 });
    const blackPlastic = S('black plastic', 0x1b1c1f, { roughness: .7 });
    const whitePlastic = S('white plastic', 0xe9e6df, { roughness: .6 });
    const capTan = S('passive', 0x9b7d55, { roughness: .6 });
    // chip with its part number printed on the top; dir -1 = built toward the back
    const marked = (txt, w, h) => {
      const cv = document.createElement('canvas'), W = 256, H = Math.max(48, Math.round(256 * h / w)); cv.width = W; cv.height = H;
      const q = cv.getContext('2d'); q.fillStyle = 'rgba(0,0,0,0)'; q.fillRect(0, 0, W, H);
      q.fillStyle = 'rgba(215,218,224,.82)'; q.font = `600 ${Math.min(H * .3, 230 / Math.max(4, txt.length) * 1.4)}px monospace`;
      q.textAlign = 'center'; q.textBaseline = 'middle'; q.fillText(txt, W / 2, H / 2);
      q.beginPath(); q.arc(16, 16, 6, 0, 7); q.fill();
      const m = new THREE.MeshBasicMaterial({ map: canvasTex(cv), transparent: true, depthWrite: false }); m.name = 'marking'; return m;
    };
    const chip = (n, txt, w, h, t, x, y, zf, dir, layer, opt = {}) => {
      ib(n, w, h, t, opt.mat || body, x, y, zf + dir * t / 2, layer);
      if (txt) { const pl = L(mk(n + ' marking', new THREE.PlaneGeometry(w * .92, h * .92), marked(txt, w, h), x, y, zf + dir * (t + .03), inner), layer); if (dir < 0) pl.rotation.y = Math.PI; }
      if (opt.leads) { // gull-wing pins on the two long sides
        const [np, pitch] = opt.leads, b = [];
        for (let i = 0; i < np; i++) { const o = (i - (np - 1) / 2) * pitch; b.push([.25, .7, .22, x + o, y - h / 2 - .35, zf + dir * .11], [.25, .7, .22, x + o, y + h / 2 + .35, zf + dir * .11]); }
        L(mk(n + ' pins', merged(b), tin, 0, 0, 0, inner), layer);
      }
      if (opt.qfn) { // exposed pad edge on QFN parts
        const b = [], k = Math.round(w * 1.6); for (let i = 0; i < k; i++) { const o = (i - (k - 1) / 2) * (w * .8 / k); b.push([.22, .3, .12, x + o, y - h / 2 + .05, zf + dir * .06], [.22, .3, .12, x + o, y + h / 2 - .05, zf + dir * .06], [.3, .22, .12, x - w / 2 + .05, y + o, zf + dir * .06], [.3, .22, .12, x + w / 2 - .05, y + o, zf + dir * .06]); }
        L(mk(n + ' pins', merged(b), tin, 0, 0, 0, inner), layer);
      }
    };
    // scatter 0402/0603 resistors and capacitors around, avoiding big parts
    const passives = (n, x0, x1, y0, y1, zf, dir, count, keepOut, layer) => {
      const b = [], c = [];
      for (let i = 0, tries = 0; i < count && tries < count * 20; tries++) {
        const x = x0 + (x1 - x0) * rnd(), y = y0 + (y1 - y0) * rnd();
        if (keepOut.some(([kx, ky, kw, kh]) => Math.abs(x - kx) < kw / 2 + .9 && Math.abs(y - ky) < kh / 2 + .9)) continue;
        const big = rnd() < .3, rot = rnd() < .5, w = big ? 1.6 : 1, h = big ? .8 : .5, t = big ? .45 : .35;
        (rnd() < .55 ? c : b).push([rot ? h : w, rot ? w : h, t, x, y, zf + dir * t / 2]); i++;
      }
      L(mk(n + ' resistors', merged(b), body, 0, 0, 0, inner), layer);
      L(mk(n + ' capacitors', merged(c), capTan, 0, 0, 0, inner), layer);
    };
    const wire = (n, pts, r, mat, layer) => L(mk(n, new THREE.TubeGeometry(new THREE.CatmullRomCurve3(pts.map(p => new THREE.Vector3(...p))), 48, r, 8), mat, 0, 0, 0, inner), layer);

    // -- Waveshare 5.5" 2K LCD (glass 140.4 x 74.8, module 8.7 thick) ----------
    ib('Waveshare 5.5in 2K LCD panel', 140.4, 74.8, 6.2, S('display back', 0x1a1b1f, { metalness: .35, roughness: .5 }), 0, 0, 7.85, 'display');
    ib('LCD metal frame', 140.4, 74.8, .4, metal, 0, 0, 4.55, 'display');
    const blue = S('display board', 0x1f4fa0, { roughness: .5 });
    ib('Display driver board', 118, 30, 1.4, blue, 0, 22, 3.65, 'display');
    ib('LCD panel flex', 30, 6, .15, S('flex', 0xc9822b, { roughness: .45 }), 30, 7.5, 4.3, 'display');
    chip('Display HDMI-to-MIPI bridge chip', 'BRIDGE', 9, 9, 1, 12, 20, 2.95, -1, 'display', { qfn: true });
    chip('Display flash memory', '25Q', 5, 4, 1.2, -2, 17, 2.95, -1, 'display', { leads: [4, 1.27] });
    ib('Display HDMI socket', 15, 11.5, 5.8, metal, -12, 31, 0.05, 'display');
    ib('Display USB touch socket', 7.5, 5.5, 2.6, metal, 24, 33.5, 1.65, 'display');
    passives('Display', -55, 55, 9, 35, 2.95, -1, 70, [[12, 20, 9, 9], [-2, 17, 5, 6], [-12, 31, 15, 12], [24, 33.5, 8, 6], [30, 7.5, 30, 6]], 'display');

    // -- Raspberry Pi 5 (85 x 56 x 1.6, component side faces the back) --------
    // P(px, py): position on the official drawing (origin = corner by the USB-C
    // port, header along the top) -> handheld coordinates. Seen from the back.
    const P = (px, py) => [42.5 - px, py - 34];
    const ZB0 = -2.2, ZF0 = -.6;   // back (component) face, front face
    const holes = [[3.5, 3.5], [61.5, 3.5], [3.5, 52.5], [61.5, 52.5]];
    const ps = rr(85, 56, 3);
    holes.forEach(([px, py]) => { const [x, y] = P(px, py); ps.holes.push(new THREE.Path().absarc(x, y + 6, 1.35, 0, Math.PI * 2, true)); });
    const pg = new THREE.ExtrudeGeometry(ps, { depth: 1.6, bevelEnabled: false, curveSegments: 16 }); pg.translate(0, -6, ZB0);
    L(mk('Raspberry Pi 5 board (85 x 56 mm)', pg, pcbGreen, 0, 0, 0, inner), 'pi');
    const ringG = new THREE.RingGeometry(1.35, 3, 24);
    holes.forEach(([px, py]) => { const [x, y] = P(px, py); const r = L(mk('Pi 5 mounting hole (M2.5)', ringG, gold, x, y, ZB0 - .02, inner), 'pi'); r.rotation.y = Math.PI;
      const so = new THREE.CylinderGeometry(2.2, 2.2, 1.4, 6); so.rotateX(Math.PI / 2); L(mk('M2.5 brass standoff', so, gold, x, y, ZF0 + .7, inner), 'pi'); });
    const pc = (n, txt, px, py, w, h, t, opt) => { const [x, y] = P(px, py); chip(n, txt, w, h, t, x, y, ZB0, -1, 'pi', opt); };
    pc('Pi 5 BCM2712 processor (2.4 GHz, 4 cores)', 'BCM2712', 29, 31, 16, 16, 1.7, { mat: S('chip lid', 0xb5b9bf, { metalness: .8, roughness: .35 }) });
    pc('Pi 5 LPDDR4X RAM (4 GB)', 'LPDDR4X', 13, 30, 10, 14.5, 1, {});
    pc('Pi 5 RP1 I/O controller', 'RP1', 60, 27, 7, 7, .9, { qfn: true });
    pc('Pi 5 power management chip', 'DA9091', 20, 14, 6, 6, .9, { qfn: true });
    pc('Pi 5 Wi-Fi / Bluetooth (shielded)', '', 8, 44, 12, 10, 1.5, { mat: metal });
    pc('Pi 5 camera/display connector 0', '', 57, 6, 14, 4.5, 1.3, { mat: blackPlastic });
    pc('Pi 5 camera/display connector 1', '', 57, 12.5, 14, 4.5, 1.3, { mat: blackPlastic });
    pc('Pi 5 PCIe connector', '', 2.6, 28, 4.2, 11.5, 1.2, { mat: blackPlastic });
    pc('Pi 5 fan connector', '', 66, 48.5, 6, 4.2, 3, { mat: whitePlastic });
    pc('Pi 5 debug UART connector', '', 45.5, 3.2, 5, 3.2, 3, { mat: whitePlastic });
    pc('Pi 5 RTC battery connector', '', 19, 4.2, 4, 3.2, 3, { mat: whitePlastic });
    pc('Pi 5 power button', '', 1.8, 8, 3, 4, 1.6, { mat: blackPlastic });
    // ports on the bottom edge (they overhang the board edge by ~1 mm)
    [['Pi 5 micro-HDMI port 0', 25.8], ['Pi 5 micro-HDMI port 1', 39.2]].forEach(([n, px]) => { const [x, y] = P(px, 2.75); ib(n, 6.5, 7.5, 3.5, metal, x, y, ZB0 - 1.75, 'pi'); });
    { const [x, y] = P(11.2, 2.75); ib('Pi 5 USB-C power port', 9, 7.5, 3.2, metal, x, y, ZB0 - 1.6, 'pi'); }
    // USB-A and Ethernet are desoldered to reach 26 mm: only their pads remain
    { const b = []; [[10.2, 9], [29.1, 7], [47, 7]].forEach(([py, n]) => { for (let i = 0; i < n; i++) for (const px of [72, 80]) { const [x, y] = P(px + (i % 2) * 1.5, py + (i - (n - 1) / 2) * 2); b.push([1.5, 1.5, .08, x, y, ZB0 - .04]); } });
      L(mk('Pi 5 pads (USB-A and Ethernet removed)', merged(b), tin, 0, 0, 0, inner), 'pi'); }
    // GPIO header: 2 x 20 pins, 2.54 mm pitch
    { const [hx, hy] = P(32.5, 52.5); ib('Pi 5 GPIO header (40 pins)', 50.8, 5.08, 2.5, blackPlastic, hx, hy, ZB0 - 1.25, 'pi');
      const b = []; for (let i = 0; i < 20; i++) for (const r of [-1.27, 1.27]) b.push([.64, .64, 6, hx - 24.13 + i * 2.54, hy + r, ZB0 - 2.5 - 3]);
      L(mk('Pi 5 GPIO header pins', merged(b), gold, 0, 0, 0, inner), 'pi');
      ib('40-pin ribbon plug', 51, 6.4, 5.5, blackPlastic, hx, hy, ZB0 - 2.5 - 2.75, 'pi');
      const rib = S('ribbon', 0x9aa0a8, { roughness: .7 });
      ib('40-pin ribbon cable', 51, 15, .8, rib, hx, hy + 3.2 + 7.5 - 1, -11, 'pi');
      ib('40-pin ribbon cable pin-1 stripe', 1.2, 15, .82, S('ribbon stripe', 0xc0392b, { roughness: .7 }), hx + 24.9, hy + 3.2 + 7.5 - 1, -11, 'pi'); }
    passives('Pi 5', -40, 40, -31, 13, ZB0, -1, 220, [[13.5, -3, 16, 16], [29.5, -4, 10, 14.5], [-17.5, -7, 7, 7], [22.5, -20, 6, 6], [34.5, 10, 12, 10], [-14.5, -28, 14, 4.5], [-14.5, -21.5, 14, 4.5], [39.9, -6, 4.2, 11.5], [16.7, -31, 7, 8], [3.3, -31, 7, 8], [31.3, -31, 9, 8], [-3, -31, 5, 4], [23.5, -30, 4, 4], [40.7, -26, 3, 4], [-23.5, 14.5, 6, 4.2], [-34, -6, 12, 52], [39, -30.5, 6, 6], [-19, -30.5, 6, 6]], 'pi');
    // Active Cooler (shape approximate): heatsink fins + blower fan over the chips
    { const [x0, y0] = P(36, 27); ib('Active Cooler base plate', 62, 36, 1.5, alu, x0, y0, -4.75, 'pi');
      const b = []; for (let i = 0; i < 13; i++) { const [fx] = P(8 + i * 2.6, 0); b.push([.8, 34, 4.5, fx, y0, -7.75]); }
      L(mk('Active Cooler heatsink fins', merged(b), alu, 0, 0, 0, inner), 'pi');
      const [cx, cy] = P(55, 28);
      const hs = new THREE.Shape(); hs.moveTo(-13, -15); hs.lineTo(13, -15); hs.lineTo(13, 15); hs.lineTo(-13, 15); hs.lineTo(-13, -15); hs.holes.push(new THREE.Path().absarc(0, 0, 9, 0, Math.PI * 2, true));
      const hg = new THREE.ExtrudeGeometry(hs, { depth: 4.5, bevelEnabled: false, curveSegments: 32 }); hg.translate(cx, cy, -10);
      L(mk('Active Cooler fan housing', hg, S('fan', 0x1a1b1e, { roughness: .55 }), 0, 0, 0, inner), 'pi');
      const hub = new THREE.CylinderGeometry(4, 4, 3.6, 32); hub.rotateX(Math.PI / 2); L(mk('Active Cooler fan', hub, S('fan hub', 0x26272b, { roughness: .4 }), cx, cy, -8, inner), 'pi');
      const bl = []; for (let i = 0; i < 17; i++) { const a = i / 17 * Math.PI * 2, r = 6.4; const g = new THREE.BoxGeometry(4.6, .5, 3.2).toNonIndexed(); g.rotateZ(a + .5); g.translate(cx + Math.cos(a) * r, cy + Math.sin(a) * r, -8); bl.push(g); }
      const bp = [], bn = []; bl.forEach(g => { bp.push(...g.attributes.position.array); bn.push(...g.attributes.normal.array); });
      const bg = new THREE.BufferGeometry(); bg.setAttribute('position', new THREE.Float32BufferAttribute(bp, 3)); bg.setAttribute('normal', new THREE.Float32BufferAttribute(bn, 3));
      L(mk('Active Cooler fan blades', bg, S('fan', 0x1a1b1e, { roughness: .55 }), 0, 0, 0, inner), 'pi');
      const [fx, fy] = P(66, 48.5); wire('Active Cooler fan cable', [[cx - 6, cy + 13, -9], [fx + 3, fy - 3, -7], [fx, fy, -5.5]], .45, S('wire black', 0x222222), 'pi'); }
    // flat micro-HDMI cable from HDMI port 0 round the Pi to the display socket
    { const [x, y] = P(25.8, -1.5); wire('Flat micro-HDMI cable', [[x, y, -4], [x - 6, y - 4, -5], [-20, -39, -5], [-47, -34, -5], [-50, 0, -4.5], [-46, 26, -3], [-20, 33, -2], [-12, 31, -2.9]], .7, S('flex cable', 0xd9822b, { roughness: .45 }), 'pi'); }

    // -- 18650 cells: Samsung INR18650-35E, 18.4 x 65 mm, one per grip --------
    const cell = S('18650 wrap', 0x2f6fb0, { metalness: .4, roughness: .35 }), label = S('18650 label', 0xe9eef3);
    const ZC = -5.8;
    [-1, 1].forEach(s => {
      L(mk('18650 cell 3500 mAh', new THREE.CylinderGeometry(9.2, 9.2, 65, 40), cell, 86 * s, -3, ZC, inner), 'battery');
      L(mk('18650 label', new THREE.CylinderGeometry(9.25, 9.25, 40, 40, 1, true), label, 86 * s, -3, ZC, inner), 'battery');
      const cap = new THREE.CylinderGeometry(4, 4, .8, 24); L(mk('18650 positive cap', cap, metal, 86 * s, 29.9, ZC, inner), 'battery');
      [-35.9, 30.7].forEach(y => L(mk('Cell holder clip', new THREE.BoxGeometry(14, 1.2, 14), metal, 86 * s, y, ZC, inner), 'battery'));
      wire('Battery wire', [[86 * s + 2, -36.6, ZC], [86 * s - 2 * s, -38.5, 0], [86 * s - 5 * s, -36.5, 4.6]], .45, S('wire red', 0xd63a3a), 'battery');
      wire('Battery wire', [[86 * s - 2, -36.6, ZC], [86 * s - 6 * s, -38.5, -1], [86 * s - 9 * s, -36.5, 4.6]], .45, S('wire black', 0x222222), 'battery');
    });

    // -- grip boards (26 x 78 mm, 1.6 mm), stick module in a board cut-out ---
    const ZG = 5.6, GB = ZG - .8, GF = ZG + .8;   // board centre, back face, front face
    const padRing = new THREE.RingGeometry(1.4, 2.6, 32), padDot = new THREE.CircleGeometry(.9, 24);
    const contact = (x, y, sc = 1) => { L(mk('Button contact pad', padRing, gold, x, y, GF + .02, inner), 'boards').scale.setScalar(sc); L(mk('Button contact pad', padDot, gold, x, y, GF + .02, inner), 'boards').scale.setScalar(sc); };
    [[-1, -84, 14], [1, 84, -18]].forEach(([s, sx, sy]) => {
      const bx = 86 * s, sh = rr(26, 78, 2.5);
      const cut = new THREE.Path(); const cx = sx - bx, cy = sy, k = 9.2;
      cut.moveTo(cx - k, cy - k); cut.lineTo(cx - k, cy + k); cut.lineTo(cx + k, cy + k); cut.lineTo(cx + k, cy - k); cut.lineTo(cx - k, cy - k); sh.holes.push(cut);
      const g = new THREE.ExtrudeGeometry(sh, { depth: 1.6, bevelEnabled: false, curveSegments: 8 }); g.translate(bx, 0, GB);
      L(mk(s < 0 ? 'Left grip board' : 'Right grip board', g, pcbDark, 0, 0, 0, inner), 'boards');
      // Hall-effect thumbstick module, dropped into the cut-out
      ib('Hall thumbstick module (17 x 17 mm)', 17, 17, 7.6, alu, sx, sy, 7.5, 'boards');
      const dome = new THREE.CylinderGeometry(6.5, 7.5, 1, 32); dome.rotateX(Math.PI / 2); L(mk('Hall thumbstick module dome', dome, blackPlastic, sx, sy, 11.6, inner), 'boards');
      ib('Hall thumbstick module flex', 8, 6, .15, S('flex', 0xc9822b, { roughness: .45 }), sx, sy - 11 * s, GF + .1, 'boards');
      // battery solder pads at the bottom
      [-3, 3].forEach(d => ib('Battery solder pad', 3, 2.5, .08, tin, bx - 7 * s + d, -36.5, GB - .04, 'boards'));
      // FPC connector to the top board
      chip('Board link connector (16-pin FPC)', '', 11, 3.6, 1.2, bx, 37, GB, -1, 'boards', { mat: blackPlastic });
    });
    // left grip board: power section (MAINBOARD.md)
    chip('BQ25895 charger (QFN-24, 4 x 4 mm)', 'BQ25895', 4, 4, .9, -92, 31.5, GB, -1, 'boards', { qfn: true });
    chip('Charger inductor 1 µH', '1R0', 4, 4, 2, -86, 31.5, GB, -1, 'boards', { mat: S('inductor', 0x2a2b2e, { roughness: .8 }) });
    chip('SRP5030T boost inductor (5.4 x 5.2 mm)', '2R2', 5.4, 5.2, 3, -79, 31.5, GB, -1, 'boards', { mat: S('inductor', 0x2a2b2e, { roughness: .8 }) });
    chip('TPS61089 5 V boost (2 x 2.5 mm)', '61089', 2.5, 2, .9, -92, 25, GB, -1, 'boards', { qfn: true });
    chip('MAX17048 fuel gauge (2 x 2 mm)', '17048', 2, 2, .75, -80, 25, GB, -1, 'boards', { qfn: true });
    chip('Si2333 power switch (SOT-23)', '2333', 2.9, 1.3, 1, -92, 18, GB, -1, 'boards', { leads: [2, 1.9] });
    chip('2N7002 MOSFET (SOT-23)', '702', 2.9, 1.3, 1, -84, 18, GB, -1, 'boards', { leads: [2, 1.9] });
    passives('Left grip board', -98, -74, -35, 37, GB, -1, 60, [[-92, 31.5, 4, 4], [-86, 31.5, 4, 4], [-79, 31.5, 5.4, 5.2], [-92, 25, 2.5, 2], [-80, 25, 2, 2], [-92, 18, 3, 3], [-84, 18, 3, 3], [-84, 14, 19, 19], [-86, 37, 11, 4], [-93, -36.5, 9, 3], [-80, -36.5, 9, 3]], 'boards');
    // right grip board: audio, stick ADC, button expander
    chip('MAX98357A speaker amp (3 x 3 mm)', '98357A', 3, 3, .75, 92, 31.5, GB, -1, 'boards', { qfn: true });
    chip('PCM5102A headphone DAC (TSSOP-20)', 'PCM5102A', 6.5, 4.4, 1, 81.5, 31.5, GB, -1, 'boards', { leads: [10, .65] });
    chip('ADS1015 stick ADC (VSSOP-10)', 'ADS1015', 3, 3, .9, 92, 24, GB, -1, 'boards', { leads: [5, .5] });
    chip('PCAL6408A button expander (TSSOP-16)', 'PCAL6408', 5, 4.4, 1, 81, 24, GB, -1, 'boards', { leads: [8, .65] });
    chip('Speaker connector (JST SH 2-pin)', '', 4, 4.2, 3, 92, -30, GB, -1, 'boards', { mat: whitePlastic });
    passives('Right grip board', 74, 98, -35, 37, GB, -1, 60, [[92, 31.5, 3, 3], [81.5, 31.5, 7, 6], [92, 24, 3, 4], [81, 24, 6, 6], [92, -30, 4, 4.2], [84, -18, 19, 19], [86, 37, 11, 4], [93, -36.5, 9, 3], [80, -36.5, 9, 3]], 'boards');
    // membrane contacts under the buttons (front face of the boards)
    [[-90.5, -18], [-77.5, -18], [-84, -11.5], [-84, -24.5]].forEach(([x, y]) => contact(x, y, .8));
    [[93, 14], [84, 5], [84, 23], [75, 14]].forEach(([x, y]) => contact(x, y));
    [[-76, 36], [76, 36], [-80, -37], [80, -37]].forEach(([x, y]) => contact(x, y, .7));

    // -- top board: USB-C, headphone jack, LED, power/volume, L1/R1 ----------
    const tb = rr(176, 7, 2); const tg = new THREE.ExtrudeGeometry(tb, { depth: 1, bevelEnabled: false }); tg.translate(0, 38, -5.5);
    L(mk('Top board', tg, pcbDark, 0, 0, 0, inner), 'boards');
    ib('USB-C socket', 8.9, 7.4, 3.2, metal, 0, 41, -3.2, 'boards');
    ib('Headphone jack body', 6, 12, 5, blackPlastic, -28, 37, -2, 'boards');
    ib('Charge LED', 1.6, .8, .6, S('led', 0x5DCAA5, { emissive: 0x1D9E75, emissiveIntensity: .8 }), -14, 41.2, -4.2, 'boards');
    [['Power switch', 28], ['Volume up switch', 43], ['Volume down switch', 53], ['L1 switch', -86], ['R1 switch', 86]].forEach(([n, x]) => {
      ib(n, 6, 3.5, 3.5, metal, x, 39.5, -2.75, 'boards');
      const act = new THREE.CylinderGeometry(1.2, 1.2, 1.2, 16); L(mk(n + ' actuator', act, blackPlastic, x, 41.8, -2.75, inner), 'boards');
    });
    chip('Board link connector (40-pin)', '', 51, 5, 4.5, 10, 38, -5.5, -1, 'boards', { mat: blackPlastic });
    [-1, 1].forEach(s => ib('Board link flex', 8, 10, .15, S('flex', 0xc9822b, { roughness: .45 }), 80 * s, 34.2, 0, 'boards').rotation.x = Math.PI / 2);
    // -- button mechanics: cap + flange (keeps it in the shell) + plunger, pressing
    //    a silicone dome with a carbon pill onto the gold contact pads -----------
    const silicone = S('silicone membrane', 0x8a8f96, { roughness: .8, transparent: true, opacity: .85 });
    const capPlastic = S('button flange', 0x2b2d33, { roughness: .6 });
    const ZFl = Z - 1.9, ZDome = GF + .5;          // flange centre, top of the membrane sheet
    const domeG = new THREE.SphereGeometry(2.4, 24, 10, 0, Math.PI * 2, 0, Math.PI / 2); domeG.rotateX(Math.PI / 2); domeG.scale(1, 1, .6);
    const dome = (x, y) => L(mk('Silicone dome with carbon pill', domeG, silicone, x, y, ZDome, inner), 'boards');
    const sheet = (x, y, w, h) => ib('Silicone button membrane', w, h, .5, silicone, x, y, GF + .25, 'boards');
    const plunger = (n, x, y, r) => {
      const len = (ZFl - .4) - (ZDome + 1.45); const pg = new THREE.CylinderGeometry(r, r, len, 16); pg.rotateX(Math.PI / 2);
      L(mk(n + ' plunger', pg, capPlastic, x, y, ZDome + 1.45 + len / 2, inner), 'controls'); };
    const flangeDisc = (n, x, y, r) => { const g = new THREE.CylinderGeometry(r, r, .8, 40); g.rotateX(Math.PI / 2); L(mk(n + ' flange', g, capPlastic, x, y, ZFl, inner), 'controls'); };
    const flangeRect = (n, x, y, w, h) => { const g = new THREE.ExtrudeGeometry(rr(w, h, Math.min(w, h) / 2 - .01), { depth: .8, bevelEnabled: false, curveSegments: 12 }); g.translate(x, y, ZFl - .4); L(mk(n + ' flange', g, capPlastic, 0, 0, 0, inner), 'controls'); };
    // D-pad: one cross-shaped cap on a pivot, four domes
    { const x = -84, y = -18; sheet(x, y, 22, 22); flangeDisc('D-pad', x, y, 12.5);
      [[-6.5, 0], [6.5, 0], [0, 6.5], [0, -6.5]].forEach(([dx, dy]) => { dome(x + dx, y + dy); plunger('D-pad', x + dx, y + dy, 1.1); });
      const piv = new THREE.SphereGeometry(1.3, 16, 8); L(mk('D-pad pivot', piv, capPlastic, x, y, ZDome + .8, inner), 'controls'); }
    // A/B/X/Y
    [[93, 14, 'A'], [84, 5, 'B'], [84, 23, 'X'], [75, 14, 'Y']].forEach(([x, y, n]) => { dome(x, y); flangeDisc(n + ' button', x, y, 5.6); plunger(n + ' button', x, y, 2); });
    sheet(84, 14, 25, 25);
    // Select / Start / Menu / Home
    [['Select', -76, 36, 9.5, 5], ['Start', 76, 36, 9.5, 5], ['Menu', -80, -37, 7, 7]].forEach(([n, x, y, w, h]) => { sheet(x, y, 8, 7); dome(x, y); flangeRect(n, x, y, w, h); plunger(n, x, y, 1.4); });
    { sheet(80, -37, 8, 7); dome(80, -37); flangeDisc('Home', 80, -37, 4.1); plunger('Home', 80, -37, 1.4); }
    // L2/R2: small rear boards with a tact switch behind each trigger (2-pin JST SH to the grip board)
    [-1, 1].forEach(s => {
      const x = 82 * s, y = 30;
      ib(s < 0 ? 'L2 rear board' : 'R2 rear board', 14, 10, .8, pcbDark, x, y, -15.5, 'boards');
      ib(s < 0 ? 'L2 switch (low-profile tact)' : 'R2 switch (low-profile tact)', 4, 3, 1, metal, x, y, -16.4, 'boards');
      const a = new THREE.CylinderGeometry(.9, .9, .8, 16); a.rotateX(Math.PI / 2); L(mk((s < 0 ? 'L2' : 'R2') + ' switch actuator', a, blackPlastic, x, y, -17.3, inner), 'boards');
      [-1.2, 1.2].forEach(d => ib('Rear board wire pad', 1.6, 1.6, .06, tin, x + 5 * s, y + d, -15.93, 'boards'));
    });
    passives('Top board', -84, 84, 35.2, 40.8, -4.5, 1, 40, [[0, 41, 9, 7.4], [-28, 37, 6, 12], [-14, 41.2, 2, 1], [28, 39.5, 6, 3.5], [43, 39.5, 6, 3.5], [53, 39.5, 6, 3.5], [-86, 39.5, 6, 3.5], [86, 39.5, 6, 3.5]], 'boards');
  }
  // assembly layers, for exploded views (exported to glTF as extras)
  const layerOf = n =>
    /^(Screw|Label plate|Back logo|Rubber foot|Seam|Vent|Speaker slot|L2 print|R2 print)/.test(n) ? 'shell' :
    /^(Screen|Glass|Lens)/.test(n) ? 'lens' :
    /18650|Cell holder|Battery wire/.test(n) ? 'battery' :
    /Raspberry|RP1|RAM|header|ribbon|Cooler|HDMI cable/i.test(n) ? 'pi' :
    /LCD|Display/.test(n) ? 'display' :
    /grip board|Board chip|Test pad|Top board|USB-C socket|Headphone jack body/.test(n) ? 'boards' :
    /button|D-pad|stick|Select|Start|Home|Menu|well|label|Front logo|print/i.test(n) ? 'controls' : 'shell';
  root.traverse(o => { if (o.isMesh && !o.userData.layer) o.userData.layer = layerOf(o.name); });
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
