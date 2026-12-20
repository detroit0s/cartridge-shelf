// Cartridge handheld v0.4 — 3D model (Three.js r128, units = mm).
// buildHandheld(THREE) returns a THREE.Group. Materials are named
// (shell, accent, trim, rubber, pad, well) so viewers can recolour them,
// and the internal parts sit in a group named "inner".
// Used by build.html to export cartridge-handheld.glb.
function buildHandheld(THREE) {
  const P = (n, c, o = {}) => Object.assign(new THREE.MeshPhysicalMaterial(Object.assign({ color: c, roughness: .45, metalness: 0, clearcoat: .3, clearcoatRoughness: .4 }, o)), { name: n });
  const S = (n, c, o = {}) => Object.assign(new THREE.MeshStandardMaterial(Object.assign({ color: c, roughness: .6, metalness: 0 }, o)), { name: n });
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

  const shell = P('shell', 0x3a3f47, { transparent: true, opacity: .55, roughness: .18, clearcoat: 1, clearcoatRoughness: .08, side: THREE.DoubleSide, depthWrite: false });
  const accent = P('accent', 0x993556, { roughness: .32, clearcoat: .8, clearcoatRoughness: .2 });
  const trim = P('trim', 0x26282d, { roughness: .38, clearcoat: .7, clearcoatRoughness: .25 });
  const rubber = S('rubber', 0x1f2024, { roughness: .75 });
  const hole = S('opening', 0x050506, { roughness: .9 });
  const well = P('well', 0x2a2d33, { roughness: .55, transparent: true, opacity: .35 });
  const teal = S('teal', 0x5DCAA5, { roughness: .35 });
  const glow = S('glow', 0x5DCAA5, { emissive: 0x1D9E75, emissiveIntensity: .9 });

  const HW = 103, HH = 44, Z = 13;
  // body: 206 x 88 mm, 26 mm thick
  mk('Shell body', ext(rr(2 * HW - 8, 2 * HH - 8, 14), 18, 4, 10).translate(0, 0, -9), shell);
  // sculpted grips (heightfield on the back of each side)
  const sm = t => t <= 0 ? 0 : t >= 1 ? 1 : t * t * (3 - 2 * t), Dg = 8;
  const fx = x => { const a = Math.abs(x); if (a < 58) return 0; if (a < 74) return sm((a - 58) / 16); if (a < 96) return 1; if (a < HW) return .5 * (1 + Math.cos(Math.PI * (a - 96) / (HW - 96))); return 0; };
  const fy = y => { let v = .7 + .3 * sm((22 - y) / 46); if (y > 34) v *= .5 * (1 + Math.cos(Math.PI * Math.min(1, (y - 34) / 10))); if (y < -36) v *= .5 * (1 + Math.cos(Math.PI * Math.min(1, (-36 - y) / 8))); return v; };
  const gz = (x, y) => -12.9 - Dg * fx(x) * fy(y);
  function surf(x0, x1, y0, y1, nx, ny, off = 0) {
    const g = new THREE.BufferGeometry(), p = [], u = [], idx = [];
    for (let j = 0; j <= ny; j++) for (let i = 0; i <= nx; i++) { const x = x0 + (x1 - x0) * i / nx, y = y0 + (y1 - y0) * j / ny; p.push(x, y, gz(x, y) - off); u.push(i / nx, j / ny); }
    for (let j = 0; j < ny; j++) for (let i = 0; i < nx; i++) { const a = j * (nx + 1) + i, b = a + 1, c = a + nx + 1, d = c + 1; idx.push(a, c, b, b, c, d); }
    g.setIndex(idx); g.setAttribute('position', new THREE.Float32BufferAttribute(p, 3)); g.setAttribute('uv', new THREE.Float32BufferAttribute(u, 2)); g.computeVertexNormals(); return g;
  }
  mk('Left grip', surf(-HW, -56, -HH, HH, 60, 90), shell, 0, 0, 0);
  mk('Right grip', surf(56, HW, -HH, HH, 60, 90), shell, 0, 0, 0);
  const tc = document.createElement('canvas'); tc.width = tc.height = 256; const t2 = tc.getContext('2d');
  t2.fillStyle = '#fff'; t2.fillRect(0, 0, 256, 256); t2.strokeStyle = '#b8b8b8'; t2.lineWidth = 3;
  for (let i = -256; i < 512; i += 16) { t2.beginPath(); t2.moveTo(i, 0); t2.lineTo(i + 256, 256); t2.stroke(); t2.beginPath(); t2.moveTo(i + 256, 0); t2.lineTo(i, 256); t2.stroke(); }
  const gt = canvasTex(tc); gt.wrapS = gt.wrapT = THREE.RepeatWrapping; gt.repeat.set(3, 5);
  const pad = S('pad', 0x2a2b30, { map: gt, roughness: .95 });
  mk('Left grip pad', surf(-97, -76, -34, 18, 24, 44, .35), pad, 0, 0, 0);
  mk('Right grip pad', surf(76, 97, -34, 18, 24, 44, .35), pad, 0, 0, 0);
  const ringS = rr(2 * HW + .4, 2 * HH + .4, 18.2); ringS.holes.push(rr(2 * HW - .4, 2 * HH - .4, 17.8, new THREE.Path()));
  mk('Seam', new THREE.ExtrudeGeometry(ringS, { depth: .5, bevelEnabled: false, curveSegments: 24 }), S('seam', 0x101114, { roughness: .9 }), 0, 0, -.25);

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
  mk('Glass', new THREE.PlaneGeometry(LW, LH), P('glass', 0xffffff, { transparent: true, opacity: .06, roughness: 0, clearcoat: 1, clearcoatRoughness: 0 }), 0, 0, Z + .95);

  const ring = P('well ring', 0x15161a, { roughness: .5, transparent: true, opacity: .5 });
  const addWell = (n, x, y, r) => { mk(n + ' well', new THREE.CircleGeometry(r, 48), well, x, y, Z + .02); mk(n + ' well ring', new THREE.TorusGeometry(r, .45, 10, 64), ring, x, y, Z + .05); };
  addWell('D-pad', -84, -18, 13.5); addWell('Face buttons', 84, 14, 14.5);
  const dp = new THREE.Shape(), a = 3.8, b = 11;
  [[-a, b], [a, b], [a, a], [b, a], [b, -a], [a, -a], [a, -b], [-a, -b], [-a, -a], [-b, -a], [-b, a], [-a, a]].forEach(([x, y], i) => i ? dp.lineTo(x, y) : dp.moveTo(x, y)); dp.closePath();
  mk('D-pad', ext(dp, 1.6, .9, 6), rubber, -84, -18, Z + .1);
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
  };
  stick('Left stick', -84, 14); stick('Right stick', 84, -18);
  mk('Select', ext(rr(7.5, 3, 1.5), .8, .6, 4), rubber, -76, 36, Z + .1);
  mk('Start', ext(rr(7.5, 3, 1.5), .8, .6, 4), rubber, 76, 36, Z + .1);
  const hg = new THREE.CylinderGeometry(2.8, 2.8, 1.2, 40); hg.rotateX(Math.PI / 2); mk('Home', hg, rubber, 76, -36, Z + .6);
  mk('Home light', new THREE.TorusGeometry(3.4, .3, 10, 48), glow, 76, -36, Z + .1);
  mk('Menu', ext(rr(5, 5, 1.4), .8, .5, 4), rubber, -76, -36, Z + .1);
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
  const screwHead = S('screw', 0x8d949e, { metalness: .8, roughness: .35 });
  [[-48, 34], [48, 34], [-48, -34], [48, -34]].forEach(([x, y]) => { mk('Screw', new THREE.CircleGeometry(.9, 6), screwHead, x, y, -13.04).rotation.y = Math.PI; });

  // internals (real part sizes)
  const ib = (n, w, h, d, mat, x, y, z) => mk(n, new THREE.BoxGeometry(w, h, d), mat, x, y, z, inner);
  ib('Waveshare 5.5in 2K LCD (140.4 x 74.8 x 8.7)', 140.4, 74.8, 8.7, S('display back', 0x1a1b1f, { metalness: .3, roughness: .5 }), 0, 0, 6.6);
  ib('Raspberry Pi 5 (85 x 56)', 85, 56, 1.6, S('pcb green', 0x2f7a3e), 0, -6, -1.4);
  ib('Active Cooler', 48, 36, 6.5, S('aluminium', 0x8d949e, { metalness: .8, roughness: .35 }), -8, -6, -5.5);
  const fan = new THREE.CylinderGeometry(13, 13, 2.2, 40); fan.rotateX(Math.PI / 2); mk('Cooler fan', fan, S('fan', 0x161618), -8, -6, -9.8, inner);
  const cell = S('18650 wrap', 0x2f6fb0, { metalness: .4, roughness: .35 }), label = S('18650 label', 0xe9eef3);
  [-1, 1].forEach(s => {
    mk('18650 cell 3500 mAh', new THREE.CylinderGeometry(9.2, 9.2, 65, 32), cell, 86 * s, -3, -5.2, inner);
    mk('18650 label', new THREE.CylinderGeometry(9.25, 9.25, 40, 32, 1, true), label, 86 * s, -3, -5.2, inner);
    ib(s < 0 ? 'Left grip board' : 'Right grip board', 26, 78, 1.6, S('pcb', 0x1d4d2c), 86 * s, 0, 5.6);
  });
  ib('Top board', 110, 8, 1, S('pcb', 0x1d4d2c), 0, 40, -5);
  return root;
}
if (typeof module !== 'undefined') module.exports = { buildHandheld };
