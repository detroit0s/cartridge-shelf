// 3D renderer for Cartridge Shelf: game cases on a carousel, cartridges inside them,
// and detailed console models. Everything is modelled in code (original stylised designs, no logos).
import * as THREE from './vendor/three.module.min.js';
import { RoundedBoxGeometry } from './vendor/addons/RoundedBoxGeometry.js';
import { RoomEnvironment } from './vendor/addons/RoomEnvironment.js';
import { GLTFLoader } from './vendor/addons/loaders/GLTFLoader.js';

const U = 0.01;              // shelf pixels -> 3D units
const FLOOR_Y = -3.7;
const SPACE = 2.7;            // distance between cases on the shelf
const PLANK_Y = -1.25;        // top of the shelf board
const CASE = { w: 3.6, h: 5.0, d: 0.62, shelfScale: 0.58 };
CASE.shelfY = 0.75; // cases float above the console shelf
const CONSOLE_Z = 4.2;        // consoles appear in front of the shelf

const CORNERS = {
  pc:   [[0.16, 'c'], [0.16, 'c'], [0.03, 'r'], [0.03, 'r']],
  nes:  [[0.06, 'c'], [0.06, 'c'], [0.03, 'r'], [0.03, 'r']],
  snes: [[0.46, 'r'], [0.46, 'r'], [0.08, 'r'], [0.08, 'r']],
  md:   [[0.12, 'r'], [0.12, 'r'], [0.04, 'r'], [0.04, 'r']],
  gb:   [[0.03, 'r'], [0.26, 'c'], [0.03, 'r'], [0.03, 'r']],
  gba:  [[0.12, 'c'], [0.12, 'c'], [0.03, 'r'], [0.03, 'r']],
  n64:  [[0.28, 'r'], [0.28, 'r'], [0.06, 'r'], [0.06, 'r']],
};
CORNERS.gbc = CORNERS.gb;
CORNERS.nds = [[0.03, 'r'], [0.2, 'c'], [0.03, 'r'], [0.03, 'r']];
CORNERS['3ds'] = CORNERS.nds;
CORNERS.steam = CORNERS.pc;

// colour of the band at the top of each game case
const BANNER = {
  pc: ['#2b2b33', '#ffcc33'], steam: ['#1b2838', '#66c0f4'], nes: ['#1a1a1a', '#e8e8e8'], snes: ['#5b4fa8', '#ffffff'],
  md: ['#111111', '#e23b3b'], gb: ['#8b8b96', '#2a2a6e'], gbc: ['#5b3fa8', '#ffe14d'], gba: ['#3a2f9e', '#ffffff'], n64: ['#1d1d1f', '#3cba54'],
  nds: ['#e8e8ec', '#2b2b33'], '3ds': ['#d12229', '#ffffff'], gc: ['#4d3f8c', '#ffffff'], wii: ['#f4f4f6', '#33a6e6'], wiiu: ['#1e8fd6', '#ffffff'], vb: ['#151517', '#e0161b'],
};

const ease = {
  inOut: (t) => (t < 0.5 ? 4 * t * t * t : 1 - Math.pow(-2 * t + 2, 3) / 2),
  out: (t) => 1 - Math.pow(1 - t, 3),
  in: (t) => t * t * t,
  lin: (t) => t,
  back: (t) => { const c = 1.6; return 1 + (c + 1) * Math.pow(t - 1, 3) + c * Math.pow(t - 1, 2); },
};
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const lerp = (a, b, k) => a + (b - a) * k;

// ------------------------------------------------------------------ geometry helpers
function roundedShape(w, h, corners, cx = 0, cy = 0) {
  const s = new THREE.Shape();
  const x0 = cx - w / 2, x1 = cx + w / 2, y0 = cy - h / 2, y1 = cy + h / 2;
  const [tl, tr, br, bl] = corners;
  const corner = ([r, kind], cxp, cyp, ex, ey) => {
    if (!r) return;
    if (kind === 'c') s.lineTo(ex, ey); else s.quadraticCurveTo(cxp, cyp, ex, ey);
  };
  s.moveTo(x0 + bl[0], y0);
  s.lineTo(x1 - br[0], y0); corner(br, x1, y0, x1, y0 + br[0]);
  s.lineTo(x1, y1 - tr[0]); corner(tr, x1, y1, x1 - tr[0], y1);
  s.lineTo(x0 + tl[0], y1); corner(tl, x0, y1, x0, y1 - tl[0]);
  s.lineTo(x0, y0 + bl[0]); corner(bl, x0, y0, x0 + bl[0], y0);
  return s;
}
const allRound = (r) => [[r, 'r'], [r, 'r'], [r, 'r'], [r, 'r']];

// rounded box, base at y = 0
function rb(w, h, d, r = 0.08, seg = 4) {
  const g = new RoundedBoxGeometry(w, h, d, seg, Math.min(r, w / 2 - 0.001, h / 2 - 0.001, d / 2 - 0.001));
  g.translate(0, h / 2, 0);
  return g;
}
// soft-edged slab with a custom front outline (handhelds), base at y = 0, centred in z
function profile(w, h, d, corners, bevel = 0.09) {
  const g = new THREE.ExtrudeGeometry(roundedShape(w - bevel * 2, h - bevel * 2, corners, 0, h / 2), {
    depth: d - bevel * 2, bevelEnabled: true, bevelThickness: bevel, bevelSize: bevel, bevelSegments: 5, curveSegments: 20,
  });
  g.translate(0, 0, -d / 2 + bevel);
  return g;
}
function plastic(color, o = {}) {
  return new THREE.MeshPhysicalMaterial({
    color, roughness: o.rough ?? 0.42, metalness: 0, clearcoat: o.coat ?? 0.35, clearcoatRoughness: o.coatRough ?? 0.35,
    transparent: !!o.opacity, opacity: o.opacity ?? 1, ...(o.extra || {}),
  });
}
const rubber = (color) => new THREE.MeshStandardMaterial({ color, roughness: 0.85, metalness: 0 });
const hole = () => new THREE.MeshStandardMaterial({ color: '#040405', roughness: 0.95 });
function mesh(geo, material, x = 0, y = 0, z = 0) {
  const m = new THREE.Mesh(geo, material);
  m.position.set(x, y, z);
  m.castShadow = true;
  m.receiveShadow = true;
  return m;
}
const box = (w, h, d) => new THREE.BoxGeometry(w, h, d);
function flat(w, d, material, x, y, z) { // horizontal plane facing up
  const m = new THREE.Mesh(new THREE.PlaneGeometry(w, d), material);
  m.rotation.x = -Math.PI / 2;
  m.position.set(x, y, z);
  m.receiveShadow = true;
  return m;
}
function front(w, h, material, x, y, z) { // vertical plane facing +z
  const m = new THREE.Mesh(new THREE.PlaneGeometry(w, h), material);
  m.position.set(x, y, z);
  m.receiveShadow = true;
  return m;
}
function parseColor(css) {
  const m = /rgba?\(([^)]+)\)/.exec(css);
  if (!m) return { color: new THREE.Color(css), alpha: 1 };
  const p = m[1].split(',').map((x) => parseFloat(x));
  return { color: new THREE.Color(p[0] / 255, p[1] / 255, p[2] / 255), alpha: p[3] ?? 1 };
}
function hueOf(name) { let h = 7; for (const c of name) h = (h * 31 + c.codePointAt(0)) | 0; return Math.abs(h) % 360; }
function wrapLines(c, text, maxW) {
  const words = text.split(/\s+/), lines = [];
  let line = '';
  for (const wd of words) {
    const t = line ? line + ' ' + wd : wd;
    if (c.measureText(t).width > maxW && line) { lines.push(line); line = wd; } else line = t;
  }
  if (line) lines.push(line);
  return lines;
}
const FONT = '"Press Start 2P", Consolas, monospace';

// ======================================================================== main
export function createGfx({ canvas, carts, systems, shells }) {
  const renderer = new THREE.WebGLRenderer({ canvas, antialias: true, alpha: true, powerPreference: 'high-performance' });
  renderer.setPixelRatio(Math.min(devicePixelRatio, 2));
  renderer.toneMapping = THREE.ACESFilmicToneMapping;
  renderer.toneMappingExposure = 1.0;
  renderer.shadowMap.enabled = true;
  renderer.shadowMap.type = THREE.PCFSoftShadowMap;

  const scene = new THREE.Scene();
  const pmrem = new THREE.PMREMGenerator(renderer);
  scene.environment = pmrem.fromScene(new RoomEnvironment(), 0.04).texture;
  scene.environmentIntensity = 0.55;

  const camera = new THREE.PerspectiveCamera(34, 16 / 9, 0.1, 200);
  const camLook = new THREE.Vector3();
  const shelfCam = { pos: new THREE.Vector3(0, 0.7, 12.5), look: new THREE.Vector3(0, -0.2, 0) };
  camera.position.copy(shelfCam.pos);
  camLook.copy(shelfCam.look);

  // lights
  const hemi = new THREE.HemisphereLight(0xcfd8ff, 0x2a1830, 0.6);
  scene.add(hemi);
  const key = new THREE.DirectionalLight(0xfff1dc, 2.2);
  key.position.set(4, 9, 8);
  key.castShadow = true;
  key.shadow.mapSize.set(2048, 2048);
  Object.assign(key.shadow.camera, { left: -12, right: 12, top: 10, bottom: -10, near: 1, far: 40 });
  key.shadow.bias = -0.0004;
  key.shadow.normalBias = 0.02;
  scene.add(key);
  const rim = new THREE.DirectionalLight(0xff4f7b, 1.4);
  rim.position.set(-7, 3, -6);
  scene.add(rim);
  const rim2 = new THREE.DirectionalLight(0x4fb3ff, 0.8);
  rim2.position.set(7, 2, -5);
  scene.add(rim2);
  const spot = new THREE.PointLight(0xffd27a, 14, 12, 2);
  spot.position.set(0, 3.2, 3.6);
  scene.add(spot);

  // floor: glossy dark with a glowing grid that fades out
  const gridCanvas = document.createElement('canvas');
  gridCanvas.width = gridCanvas.height = 256;
  // floor tile per room theme (the texture repeats 40x40 across the floor)
  const FLOORS = {
    neon(c) {
      c.fillStyle = '#0b0a14'; c.fillRect(0, 0, 256, 256);
      c.strokeStyle = 'rgba(255,79,123,.55)'; c.lineWidth = 3;
      c.strokeRect(0, 0, 256, 256);
    },
    bedroom(c) {
      // wooden planks: two boards per tile with grain and a dark seam
      for (let i = 0; i < 2; i++) {
        const y = i * 128;
        c.fillStyle = i ? '#5a3a22' : '#64422a'; c.fillRect(0, y, 256, 128);
        for (let k = 0; k < 14; k++) {
          c.strokeStyle = `rgba(30,16,6,${0.08 + (k % 3) * 0.04})`; c.lineWidth = 1 + (k % 2);
          const gy = y + 8 + k * 8.5;
          c.beginPath(); c.moveTo(0, gy); c.bezierCurveTo(80, gy + 4, 170, gy - 4, 256, gy + 1); c.stroke();
        }
        c.fillStyle = 'rgba(20,10,4,.75)'; c.fillRect(0, y + 125, 256, 3);
        c.fillRect(i ? 60 : 190, y, 3, 128);
      }
    },
    arcade(c) {
      // dark carpet with scattered neon shapes
      c.fillStyle = '#120a24'; c.fillRect(0, 0, 256, 256);
      const cols = ['#ff3ea5', '#36e0ff', '#ffe14a', '#8a5cff'];
      for (let k = 0; k < 9; k++) {
        c.strokeStyle = cols[k % 4]; c.lineWidth = 4; c.globalAlpha = 0.55;
        const x = (k * 97) % 256, y = (k * 61 + 30) % 256;
        c.beginPath();
        if (k % 3 === 0) c.arc(x, y, 12, 0, Math.PI * 2);
        else if (k % 3 === 1) { c.moveTo(x - 12, y + 10); c.lineTo(x, y - 12); c.lineTo(x + 12, y + 10); c.closePath(); }
        else { c.moveTo(x - 14, y); c.lineTo(x - 5, y - 8); c.lineTo(x + 5, y + 8); c.lineTo(x + 14, y); }
        c.stroke();
      }
      c.globalAlpha = 1;
    },
    night(c) {
      c.fillStyle = '#070b18'; c.fillRect(0, 0, 256, 256);
      c.strokeStyle = 'rgba(110,150,255,.28)'; c.lineWidth = 2;
      c.strokeRect(0, 0, 256, 256);
    },
  };
  FLOORS.neon(gridCanvas.getContext('2d'));
  const gridTex = new THREE.CanvasTexture(gridCanvas);
  gridTex.wrapS = gridTex.wrapT = THREE.RepeatWrapping;
  gridTex.repeat.set(40, 40);
  gridTex.colorSpace = THREE.SRGBColorSpace;
  gridTex.anisotropy = 8;
  const fadeCanvas = document.createElement('canvas');
  fadeCanvas.width = fadeCanvas.height = 128;
  {
    const c = fadeCanvas.getContext('2d');
    const g = c.createRadialGradient(64, 64, 8, 64, 64, 64);
    g.addColorStop(0, '#fff'); g.addColorStop(0.55, '#888'); g.addColorStop(1, '#000');
    c.fillStyle = g; c.fillRect(0, 0, 128, 128);
  }
  const floor = new THREE.Mesh(new THREE.PlaneGeometry(80, 80), new THREE.MeshStandardMaterial({
    map: gridTex, alphaMap: new THREE.CanvasTexture(fadeCanvas), roughness: 0.75, metalness: 0.0, transparent: true, opacity: 0.92,
    envMapIntensity: 0.4,
  }));
  floor.rotation.x = -Math.PI / 2;
  floor.position.y = FLOOR_Y;
  floor.receiveShadow = true;
  scene.add(floor);

  // ------------------------------------------------------------------ textures
  function canvasTex(w, h, draw) {
    const cv = document.createElement('canvas');
    cv.width = w; cv.height = h;
    const c = cv.getContext('2d');
    const tex = new THREE.CanvasTexture(cv);
    tex.colorSpace = THREE.SRGBColorSpace;
    tex.anisotropy = 8;
    const redraw = (...a) => { draw(c, w, h, ...a); tex.needsUpdate = true; };
    redraw();
    return { tex, redraw, c };
  }
  // covers stay in memory once loaded, so rebuilt cases show their art straight away
  // (cover file names change whenever a cover is replaced, so a cached image is never stale)
  const imgCache = new Map(); // src -> { img, ready, waiting: [callbacks] }
  function loadImg(src, cb, tries = 3) {
    const hit = imgCache.get(src);
    if (hit) {
      if (hit.ready) cb(hit.img); else hit.waiting.push(cb);
      return;
    }
    const entry = { img: new Image(), ready: false, waiting: [cb] };
    imgCache.set(src, entry);
    entry.img.decoding = 'async';
    entry.img.onload = () => {
      entry.ready = true;
      const w = entry.waiting; entry.waiting = [];
      w.forEach((f) => f(entry.img));
    };
    entry.img.onerror = () => {
      imgCache.delete(src);
      if (tries > 1) setTimeout(() => entry.waiting.forEach((f) => loadImg(src, f, tries - 1)), 600);
    };
    entry.img.src = src;
  }
  function coverFit(c, img, x, y, w, h) {
    const r = Math.max(w / img.width, h / img.height);
    const dw = img.width * r, dh = img.height * r;
    c.save(); c.beginPath(); c.rect(x, y, w, h); c.clip();
    c.drawImage(img, x + (w - dw) / 2, y + (h - dh) / 2, dw, dh);
    c.restore();
  }
  function genArt(c, x, y, w, h, game, sysKey, size) {
    const hue = hueOf(game.name);
    const g = c.createLinearGradient(x, y, x + w * 0.3, y + h);
    g.addColorStop(0, `hsl(${hue} 70% 45%)`); g.addColorStop(1, `hsl(${hue + 40} 70% 20%)`);
    c.fillStyle = g; c.fillRect(x, y, w, h);
    c.save(); c.beginPath(); c.rect(x, y, w, h); c.clip();
    c.strokeStyle = 'rgba(255,255,255,.07)'; c.lineWidth = size;
    for (let k = -h; k < w + h; k += size * 3.4) { c.beginPath(); c.moveTo(x + k, y); c.lineTo(x + k + h, y + h); c.stroke(); }
    c.restore();
    c.fillStyle = '#fff'; c.textAlign = 'center'; c.textBaseline = 'middle';
    c.font = `${size}px ${FONT}`;
    c.shadowColor = 'rgba(0,0,0,.6)'; c.shadowOffsetX = size / 5; c.shadowOffsetY = size / 5;
    const lines = wrapLines(c, game.name, w * 0.8).slice(0, 5);
    lines.forEach((l, i) => c.fillText(l, x + w / 2, y + h / 2 + (i - (lines.length - 1) / 2) * size * 1.6));
    c.shadowColor = 'transparent';
  }

  // sticker on the cartridge
  function labelTexture(game, sysKey, wPx, hPx) {
    const W = Math.round(wPx * 2), H = Math.round(hPx * 2), pad = 10;
    let img = null;
    const [band, ink] = BANNER[sysKey] || BANNER.pc;
    const t = canvasTex(W, H, (c) => {
      // printed sticker: a coloured header strip with the console's name, the art below, a soft sheen
      c.fillStyle = '#ece6d6'; c.fillRect(0, 0, W, H);
      const head = Math.round(H * 0.13);
      c.fillStyle = band; c.fillRect(pad, pad, W - pad * 2, head);
      c.fillStyle = ink; c.textBaseline = 'middle'; c.textAlign = 'left';
      c.font = `${Math.max(10, Math.round(head * 0.5))}px ${FONT}`;
      c.fillText((systems[sysKey]?.name || 'PC').toUpperCase(), pad + head * 0.4, pad + head / 2 + 1, W - pad * 2 - head * 0.8);
      const ay = pad + head + 4, ah = H - ay - pad;
      if (img) coverFit(c, img, pad, ay, W - pad * 2, ah);
      else genArt(c, pad, ay, W - pad * 2, ah, game, sysKey, Math.max(14, Math.round(W / 13)));
      const sheen = c.createLinearGradient(0, 0, W, H);
      sheen.addColorStop(0, 'rgba(255,255,255,0.16)'); sheen.addColorStop(0.35, 'rgba(255,255,255,0)');
      sheen.addColorStop(0.8, 'rgba(0,0,0,0)'); sheen.addColorStop(1, 'rgba(0,0,0,0.12)');
      c.fillStyle = sheen; c.fillRect(0, 0, W, H);
    });
    if (game.cover) loadImg('/covers/' + encodeURIComponent(game.cover), (i) => { img = i; t.redraw(); });
    else document.fonts?.load(`16px ${FONT}`).then(() => t.redraw()).catch(() => {});
    return t.tex;
  }

  // front of a series folder: up to four covers in a grid, the series name and how many games
  function folderTexture(game, sysKey) {
    const W = 576, H = 800;
    const [band, ink] = BANNER[sysKey] || BANNER.pc;
    const files = (game.covers || []).slice(0, 4);
    const imgs = new Array(files.length).fill(null);
    const t = canvasTex(W, H, (c) => {
      c.fillStyle = band; c.fillRect(0, 0, W, H);
      const top = 64, bottom = 150, gap = 8;
      const n = Math.max(1, files.length);
      const cols = n === 1 ? 1 : 2, rows = n <= 2 ? 1 : 2;
      const cw = (W - gap * (cols + 1)) / cols, ch = (H - top - bottom - gap * (rows + 1)) / rows;
      for (let k = 0; k < Math.max(1, Math.min(4, n === 3 ? 4 : n)); k++) {
        const x = gap + (k % cols) * (cw + gap), y = top + gap + Math.floor(k / cols) * (ch + gap);
        if (imgs[k]) coverFit(c, imgs[k], x, y, cw, ch);
        else { c.fillStyle = 'rgba(0,0,0,.25)'; c.fillRect(x, y, cw, ch); }
      }
      if (!files.length) genArt(c, gap, top + gap, W - gap * 2, H - top - bottom - gap * 2, game, sysKey, 30);
      // header: console name and "SERIES"
      c.fillStyle = ink; c.textBaseline = 'middle'; c.font = `22px ${FONT}`;
      c.textAlign = 'left'; c.fillText((systems[sysKey]?.name || 'PC').toUpperCase(), 24, top / 2 + 2);
      c.textAlign = 'right'; c.fillText('SERIES', W - 24, top / 2 + 2);
      // footer: the series name and count
      c.fillStyle = 'rgba(0,0,0,.35)'; c.fillRect(0, H - bottom, W, bottom);
      c.fillStyle = '#fff'; c.textAlign = 'center';
      c.font = `30px ${FONT}`;
      const lines = wrapLines(c, game.name.toUpperCase(), W - 50).slice(0, 2);
      lines.forEach((l, i) => c.fillText(l, W / 2, H - bottom + 44 + i * 40 - (lines.length - 1) * 8));
      c.font = `18px ${FONT}`; c.fillStyle = ink;
      c.fillText(`${game.games.length} GAMES`, W / 2, H - 26);
    });
    files.forEach((f, k) => loadImg('/covers/' + encodeURIComponent(f), (i) => { imgs[k] = i; t.redraw(); }));
    document.fonts?.load(`16px ${FONT}`).then(() => t.redraw()).catch(() => {});
    return t.tex;
  }

  // gold star sticker for favorites
  function favBadge(c, x, y, r) {
    c.save();
    c.shadowColor = 'rgba(0,0,0,.5)'; c.shadowBlur = 8; c.shadowOffsetY = 3;
    c.fillStyle = '#1a1430'; c.beginPath(); c.arc(x, y, r, 0, Math.PI * 2); c.fill();
    c.shadowColor = 'transparent';
    c.fillStyle = '#ffd84a'; c.beginPath();
    for (let k = 0; k < 10; k++) {
      const a = -Math.PI / 2 + k * Math.PI / 5, rr = k % 2 ? r * 0.36 : r * 0.78;
      c[k ? 'lineTo' : 'moveTo'](x + Math.cos(a) * rr, y + Math.sin(a) * rr);
    }
    c.closePath(); c.fill();
    c.restore();
  }

  // front cover of the game case: coloured banner + cover art
  function coverTexture(game, sysKey) {
    if (game.folder) return folderTexture(game, sysKey);
    const W = 576, H = 800;
    const [band, ink] = BANNER[sysKey] || BANNER.pc;
    let img = null;
    const t = canvasTex(W, H, (c) => {
      c.fillStyle = band; c.fillRect(0, 0, W, H);
      const top = 64;
      if (img) coverFit(c, img, 0, top, W, H - top);
      else genArt(c, 0, top, W, H - top, game, sysKey, 30);
      c.fillStyle = band; c.fillRect(0, 0, W, top);
      c.fillStyle = 'rgba(255,255,255,.12)'; c.fillRect(0, top - 4, W, 4);
      c.fillStyle = ink; c.textAlign = 'left'; c.textBaseline = 'middle';
      c.font = `22px ${FONT}`;
      const nm = (systems[sysKey]?.name || 'PC').toUpperCase(), tag = systems[sysKey]?.tag || '';
      c.fillText(nm, 24, top / 2 + 2);
      if (tag && !nm.includes(tag)) { c.textAlign = 'right'; c.fillText(tag, W - 24, top / 2 + 2); }
      if (game.favorite) favBadge(c, W - 58, top + 52, 40);
    });
    if (game.cover) loadImg('/covers/' + encodeURIComponent(game.cover), (i) => { img = i; t.redraw(); });
    else document.fonts?.load(`16px ${FONT}`).then(() => t.redraw()).catch(() => {});
    return t.tex;
  }

  // spine of the case: banner colour with the title written along it
  function spineTexture(game, sysKey) {
    const W = 800, H = 100;
    const [band, ink] = BANNER[sysKey] || BANNER.pc;
    const t = canvasTex(W, H, (c) => {
      c.fillStyle = band; c.fillRect(0, 0, W, H);
      c.fillStyle = ink; c.textBaseline = 'middle'; c.textAlign = 'left';
      c.font = `26px ${FONT}`;
      const full = game.folder ? `${game.name} (${game.games.length})` : (game.favorite ? '★ ' : '') + game.name;
      let name = full;
      while (c.measureText(name).width > W - 180 && name.length > 4) name = name.slice(0, -2);
      if (name !== full) name = name.trimEnd() + '…';
      c.fillText(name, 30, H / 2 + 2);
      c.textAlign = 'right'; c.font = `16px ${FONT}`;
      c.fillText(systems[sysKey]?.tag || '', W - 26, H / 2 + 2);
    });
    document.fonts?.load(`16px ${FONT}`).then(() => t.redraw()).catch(() => {});
    return t.tex;
  }

  // ------------------------------------------------------------------ cartridges
  const geoCache = new Map();
  const arrowGeo = new THREE.ShapeGeometry((() => {
    const s = new THREE.Shape(); s.moveTo(-0.09, 0.05); s.lineTo(0.09, 0.05); s.lineTo(0, -0.05); s.lineTo(-0.09, 0.05); return s;
  })());
  const darkMat = new THREE.MeshStandardMaterial({ color: '#000', roughness: 0.6, transparent: true, opacity: 0.35 });
  const ridgeGeo = box(1, 0.022, 0.025);
  const pinMat = new THREE.MeshStandardMaterial({ color: '#c9a23a', roughness: 0.3, metalness: 0.9 });

  function cartGeo(sys) {
    if (geoCache.has(sys)) return geoCache.get(sys);
    const d = carts[sys] || carts.pc;
    const w = d.w * U, h = d.h * U, depth = d.d * U, bevel = 0.03;
    const g = new THREE.ExtrudeGeometry(roundedShape(w - bevel * 2, h - bevel * 2, CORNERS[sys] || CORNERS.pc), {
      depth: depth - bevel * 2, bevelEnabled: true, bevelThickness: bevel, bevelSize: bevel, bevelSegments: 3, curveSegments: 14,
    });
    g.translate(0, 0, -depth / 2 + bevel);
    geoCache.set(sys, g);
    return g;
  }

  function shellMaterial(key) {
    const s = shells[key] || shells.grey;
    const { color, alpha } = parseColor(s.base);
    const clear = alpha < 1;
    return new THREE.MeshPhysicalMaterial({
      color, roughness: clear ? 0.12 : 0.45, metalness: 0, clearcoat: clear ? 1 : 0.3, clearcoatRoughness: 0.3,
      transparent: clear, opacity: clear ? 0.72 : 1,
    });
  }

  // optical disc: printed label on the front, shiny rainbow data side on the back
  const discBackMat = new THREE.MeshPhysicalMaterial({ color: '#d8dde6', metalness: 1, roughness: 0.12, iridescence: 1, iridescenceIOR: 1.6, side: THREE.DoubleSide });
  function makeDisc(game, sysKey, d) {
    const r = (d.w * U) / 2, hole = r * 0.125, depth = 0.04;
    const group = new THREE.Group();
    const W = 512;
    let img = null;
    const t = canvasTex(W, W, (c) => {
      c.clearRect(0, 0, W, W);
      c.save();
      c.beginPath(); c.arc(W / 2, W / 2, W / 2 - 2, 0, Math.PI * 2); c.clip();
      if (img) coverFit(c, img, 0, 0, W, W);
      else genArt(c, 0, 0, W, W, game, sysKey, 26);
      c.restore();
      c.fillStyle = 'rgba(255,255,255,.85)';
      c.beginPath(); c.arc(W / 2, W / 2, W * 0.2, 0, Math.PI * 2); c.fill();      // clear hub ring
      c.fillStyle = '#c9cdd6';
      c.beginPath(); c.arc(W / 2, W / 2, W * 0.14, 0, Math.PI * 2); c.fill();
    });
    if (game.cover) loadImg('/covers/' + encodeURIComponent(game.cover), (i) => { img = i; t.redraw(); });
    const labelMat = new THREE.MeshPhysicalMaterial({ map: t.tex, roughness: 0.4, clearcoat: 0.6, transparent: true });
    const front = new THREE.Mesh(new THREE.RingGeometry(hole, r, 96, 1), labelMat);
    front.position.z = depth / 2;
    // ring UVs map the whole texture square onto the disc
    const uv = front.geometry.attributes.uv, pos = front.geometry.attributes.position;
    for (let i = 0; i < uv.count; i++) uv.setXY(i, pos.getX(i) / (2 * r) + 0.5, pos.getY(i) / (2 * r) + 0.5);
    const back = new THREE.Mesh(new THREE.RingGeometry(hole, r, 96, 1), discBackMat);
    back.position.z = -depth / 2; back.rotation.y = Math.PI;
    const edge = new THREE.Mesh(new THREE.CylinderGeometry(r, r, depth, 96, 1, true), discBackMat);
    edge.rotation.x = Math.PI / 2;
    for (const m of [front, back, edge]) { m.castShadow = true; group.add(m); }
    front.userData.cart = group; back.userData.cart = group;
    group.userData = { tex: t.tex, shellMat: labelMat, w: 2 * r, h: 2 * r, depth, disc: true };
    return group;
  }

  function makeCart(game, sysKey, shellKey) {
    const d = carts[sysKey] || carts.pc;
    if (d.disc) return makeDisc(game, sysKey, d);
    const w = d.w * U, h = d.h * U, depth = d.d * U;
    const group = new THREE.Group();
    const shellMat = shellMaterial(shellKey);
    group.add(mesh(cartGeo(sysKey), shellMat));
    const [lx, ly, lw, lh] = d.label;
    const tex = labelTexture(game, sysKey, lw, lh);
    const label = front(lw * U, lh * U, new THREE.MeshPhysicalMaterial({ map: tex, roughness: 0.55, clearcoat: 0.4, clearcoatRoughness: 0.5 }),
      (lx + lw / 2) * U - w / 2, h / 2 - (ly + lh / 2) * U, depth / 2 + 0.004);
    group.add(label);
    const [gx, gy, gw, gh] = d.grip;
    for (let y = gy + 3; y < gy + gh - 2; y += 6) {
      const r = new THREE.Mesh(ridgeGeo, shellMat);
      r.scale.x = gw * U;
      r.position.set((gx + gw / 2) * U - w / 2, h / 2 - y * U, depth / 2 + 0.008);
      group.add(r);
    }
    const arrow = new THREE.Mesh(arrowGeo, darkMat);
    arrow.position.set(0, -h / 2 + 0.13, depth / 2 + 0.003);
    group.add(arrow);
    // gold contacts peeking out at the bottom edge
    const pins = mesh(box(w * 0.7, 0.04, depth * 0.5), pinMat, 0, -h / 2 + 0.005, 0);
    pins.castShadow = false;
    group.add(pins);
    group.userData = { tex, shellMat, w, h, depth };
    return group;
  }

  // ------------------------------------------------------------------ game cases
  const caseMat = plastic('#15151a', { rough: 0.35, coat: 0.6 });
  const caseInnerMat = plastic('#22222a', { rough: 0.6, coat: 0.1 });
  const sleeveMat = new THREE.MeshPhysicalMaterial({ color: '#ffffff', roughness: 0.05, clearcoat: 1, transparent: true, opacity: 0.08 });
  const lidGeo = rb(CASE.w, CASE.h, 0.07, 0.035, 3);
  lidGeo.translate(0, -CASE.h, 0); // hangs down from the hinge
  const backGeo = rb(CASE.w, CASE.h, 0.07, 0.035, 3);
  backGeo.translate(0, -CASE.h / 2, 0);
  const wallTB = box(CASE.w - 0.08, 0.07, CASE.d - 0.12);
  const wallLR = box(0.07, CASE.h - 0.08, CASE.d - 0.12);
  const clipGeo = rb(0.5, 0.12, 0.2, 0.04, 2);

  let stackGeo = null;
  function makeCase(entry) {
    const { game, sys, shell } = entry;
    const W = CASE.w, H = CASE.h, D = CASE.d;
    const group = new THREE.Group();
    const inner = new THREE.Group();
    group.add(inner);

    // tray: back + walls
    inner.add(mesh(backGeo, caseMat, 0, 0, -D / 2 + 0.035));
    inner.add(mesh(wallTB, caseMat, 0, H / 2 - 0.035, 0.02));
    inner.add(mesh(wallTB, caseMat, 0, -H / 2 + 0.035, 0.02));
    inner.add(mesh(wallLR, caseMat, -W / 2 + 0.035, 0, 0.02));
    inner.add(mesh(wallLR, caseMat, W / 2 - 0.035, 0, 0.02));
    inner.add(front(W - 0.16, H - 0.16, caseInnerMat, 0, 0, -D / 2 + 0.072));
    // a series folder looks like a small stack of cases
    if (game.folder) {
      const dd = CASE.d * 0.8;
      if (!stackGeo) { stackGeo = rb(CASE.w, CASE.h, dd, 0.035, 3); stackGeo.translate(0, -CASE.h / 2, 0); }
      // two more cases behind this one, each a little higher and to the right
      for (const k of [1, 2]) inner.add(mesh(stackGeo, caseMat, k * 0.12, k * 0.1, -D / 2 - k * (dd + 0.03) + dd / 2));
    }
    const spineTex = spineTexture(game, sys);
    const spineMat = new THREE.MeshStandardMaterial({ map: spineTex, roughness: 0.45 });
    for (const sgn of [-1, 1]) {
      const sp = new THREE.Mesh(new THREE.PlaneGeometry(H - 0.1, D - 0.14), spineMat);
      sp.rotation.set(0, sgn * Math.PI / 2, sgn * Math.PI / 2);
      sp.position.set(sgn * (W / 2 + 0.002), 0, 0.02);
      inner.add(sp);
    }

    // lid, hinged on the left edge
    const pivot = new THREE.Group();
    pivot.position.set(-W / 2, H / 2, D / 2 - 0.035);
    const lid = new THREE.Group();
    lid.position.x = W / 2;
    lid.add(mesh(lidGeo, caseMat));
    const coverTex = coverTexture(game, sys);
    const cover = front(W - 0.1, H - 0.1, new THREE.MeshStandardMaterial({ map: coverTex, roughness: 0.5 }), 0, -H / 2, 0.037);
    lid.add(cover);
    lid.add(front(W - 0.1, H - 0.1, sleeveMat, 0, -H / 2, 0.042));
    const back = front(W - 0.2, H - 0.2, caseInnerMat, 0, -H / 2, -0.037);
    back.rotation.y = Math.PI;
    lid.add(back);
    pivot.add(lid);
    inner.add(pivot);

    // where the cartridge rests inside
    const slot = new THREE.Group();
    slot.position.set(0, -0.15, -D / 2 + 0.08);
    inner.add(slot);
    inner.add(mesh(clipGeo, caseInnerMat, 0, CASE.h / 2 - 0.3, -D / 2 + 0.08));

    group.userData = { entry, inner, pivot, slot, cart: null, lid: 0, lidTarget: 0, coverTex, spineTex, spineMat, view: 1 };
    return group;
  }

  function ensureCart(caseGroup) {
    const u = caseGroup.userData;
    if (u.cart) return u.cart;
    const { game, sys, shell } = u.entry;
    const cart = makeCart(game, sys, shell);
    cart.position.set(0, 0, cart.userData.depth / 2);
    u.slot.add(cart);
    u.cart = cart;
    return cart;
  }

  function disposeCase(group) {
    const u = group.userData;
    u.coverTex.dispose(); u.spineTex.dispose(); u.spineMat.dispose();
    if (u.cart) { u.cart.userData.tex.dispose(); u.cart.userData.shellMat.dispose(); }
    group.traverse((o) => {
      if (!o.material) return;
      if ([caseMat, caseInnerMat, sleeveMat, darkMat, pinMat, u.spineMat].includes(o.material)) return;
      if (u.cart && o.material === u.cart.userData.shellMat) return;
      o.material.dispose();
    });
    group.parent?.remove(group);
  }

  // ------------------------------------------------------------------ shelf state
  const shelf = new THREE.Group();
  scene.add(shelf);
  let games = [];
  const live = new Map(); // index -> case group
  let playing = null;
  let time = 0;

  // ------------------------------------------------------------------ the wooden wall shelf
  const woodTex = canvasTex(1024, 128, (c, W, H) => {
    const g = c.createLinearGradient(0, 0, 0, H);
    g.addColorStop(0, '#6b4429'); g.addColorStop(0.5, '#5a3820'); g.addColorStop(1, '#4a2d19');
    c.fillStyle = g; c.fillRect(0, 0, W, H);
    let seed = 7;
    const rnd = () => ((seed = (seed * 16807) % 2147483647) / 2147483647);
    for (let i = 0; i < 70; i++) {           // grain lines
      const y = rnd() * H, amp = 2 + rnd() * 5, len = 0.004 + rnd() * 0.01;
      c.strokeStyle = `rgba(${rnd() < 0.5 ? '30,16,6' : '140,95,60'},${0.12 + rnd() * 0.2})`;
      c.lineWidth = 0.6 + rnd() * 1.6;
      c.beginPath();
      for (let x = 0; x <= W; x += 8) c.lineTo(x, y + Math.sin(x * len + i) * amp);
      c.stroke();
    }
    for (let i = 0; i < 4; i++) {            // a few knots
      const x = rnd() * W, y = H * (0.3 + rnd() * 0.4);
      c.fillStyle = 'rgba(40,20,8,.35)';
      c.beginPath(); c.ellipse(x, y, 10 + rnd() * 14, 3 + rnd() * 3, 0, 0, Math.PI * 2); c.fill();
    }
  });
  woodTex.tex.wrapS = THREE.RepeatWrapping;
  const woodMat = new THREE.MeshPhysicalMaterial({ map: woodTex.tex, roughness: 0.55, clearcoat: 0.35, clearcoatRoughness: 0.4 });
  const metalMat = new THREE.MeshStandardMaterial({ color: '#2a2a30', roughness: 0.35, metalness: 0.8 });
  const glowMat = new THREE.MeshStandardMaterial({ color: '#ffb84a', emissive: '#ffb84a', emissiveIntensity: 2.2 });
  const shelfUnit = new THREE.Group();
  scene.add(shelfUnit);
  const underGlow = new THREE.PointLight(0xffb84a, 0, 9, 2);
  underGlow.position.set(0, PLANK_Y - 0.6, 1.2);
  scene.add(underGlow);

  // the shelf curves: the selected case in the middle, the others angled and curving away
  function curve(o) {
    const a = Math.abs(o), s = Math.sign(o);
    const n = Math.tanh(a * 1.25);
    return { x: s * (n * 3.25 + (a - n) * 1.5), z: -(n * 2.2 + (a - n) * 0.75), ry: -s * n * 0.75 };
  }

  // a board that follows the curve (rectangular cross-section swept along it)
  function sweepBoard(o0, o1, D, T, zOff, mat) {
    const pts = [];
    for (let o = o0; o <= o1 + 1e-6; o += 0.06) { const c = curve(o); pts.push(new THREE.Vector2(c.x, c.z)); }
    const fr = [], bk = [];
    let len = 0;
    const us = [];
    pts.forEach((p, i) => {
      const a = pts[Math.max(0, i - 1)], b = pts[Math.min(pts.length - 1, i + 1)];
      const t = b.clone().sub(a).normalize();
      const n = new THREE.Vector2(-t.y, t.x);         // points towards the viewer
      const c = p.clone().add(n.clone().multiplyScalar(zOff));
      fr.push(c.clone().add(n.clone().multiplyScalar(D / 2)));
      bk.push(c.clone().add(n.clone().multiplyScalar(-D / 2)));
      if (i) len += p.distanceTo(pts[i - 1]);
      us.push(len / 9);
    });
    const pos = [], uv = [], idx = [];
    const strip = (A, B, ya, yb) => {
      const base = pos.length / 3;
      for (let i = 0; i < A.length; i++) {
        pos.push(A[i].x, ya, A[i].y, B[i].x, yb, B[i].y);
        uv.push(us[i], 0, us[i], 1);
      }
      for (let i = 0; i < A.length - 1; i++) {
        const k = base + i * 2;
        idx.push(k, k + 1, k + 3, k, k + 3, k + 2);
      }
    };
    const top = PLANK_Y, bot = PLANK_Y - T;
    strip(bk, fr, top, top);   // top
    strip(fr, bk, bot, bot);   // underside
    strip(fr, fr, top, bot);   // front edge
    strip(bk, bk, bot, top);   // back edge
    const g = new THREE.BufferGeometry();
    g.setAttribute('position', new THREE.Float32BufferAttribute(pos, 3));
    g.setAttribute('uv', new THREE.Float32BufferAttribute(uv, 2));
    g.setIndex(idx);
    g.computeVertexNormals();
    const m = new THREE.Mesh(g, mat);
    m.castShadow = true; m.receiveShadow = true;
    return m;
  }

  let shelfBuilt = false;
  function buildShelf(n) {
    if (shelfBuilt || !n) return;   // the curve is fixed; cases slide along it
    shelfBuilt = true;
    const boardMat = woodMat.clone(); boardMat.side = THREE.DoubleSide;
    const T = 0.24, D = 1.7;
    shelfUnit.add(sweepBoard(-9, 9, D, T, -0.15, boardMat));
    const strip = sweepBoard(-9, 9, 0.035, 0.035, -0.15 + D / 2 - 0.02, glowMat);
    strip.position.y = -0.1;
    shelfUnit.add(strip);
    // brackets under the board
    for (const o of [-5.5, -2.6, 0, 2.6, 5.5]) {
      const c = curve(o);
      const br = new THREE.Group();
      br.position.set(c.x, 0, c.z - 0.15);
      br.rotation.y = c.ry * 0.9;
      br.add(mesh(box(0.12, 0.09, D - 0.3), metalMat, 0, PLANK_Y - T - 0.045, -0.1));
      br.add(mesh(box(0.12, 1.0, 0.09), metalMat, 0, PLANK_Y - T - 1.0, -D / 2 + 0.2));
      const brace = mesh(box(0.1, 1.15, 0.08), metalMat, 0, PLANK_Y - T - 0.6, -0.25);
      brace.rotation.x = -0.72; br.add(brace);
      shelfUnit.add(br);
    }
    underGlow.intensity = 6;
  }

  function setGames(list) {
    for (const g of live.values()) disposeCase(g);
    live.clear();
    games = list;
  }
  function caseFor(i) {
    let g = live.get(i);
    if (!g) {
      g = makeCase(games[i]);
      g.userData.index = i;
      live.set(i, g);
      shelf.add(g);
    }
    return g;
  }
  function refreshCart(i, entry) {
    games[i] = entry;
    const old = live.get(i);
    if (old && old !== playing?.case) { disposeCase(old); live.delete(i); }
  }
  function previewShell(i, key) {
    const g = live.get(i);
    const cart = g?.userData.cart;
    if (!cart) return;
    const { color, alpha } = parseColor(shells[key].base);
    const m = cart.userData.shellMat;
    const clear = alpha < 1;
    m.color.copy(color);
    m.transparent = clear; m.opacity = clear ? 0.72 : 1; m.roughness = clear ? 0.12 : 0.45; m.clearcoat = clear ? 1 : 0.3;
    m.needsUpdate = true;
    g.userData.lidTarget = -1.2; // open wider while choosing a colour
  }

  // cases stand on the curved board; the selected one comes forward off it
  function shelfPose(i, pos) {
    const o = i - pos, a = Math.abs(o), c = curve(o);
    const n = Math.max(0, 1 - a);
    return { x: c.x, y: n * 0.3, z: c.z + n * 0.8, ry: c.ry, sc: CASE.shelfScale * (1 + n * 0.12), a };
  }

  let previewIdx = -1;
  function layoutShelf(pos, activeIdx, dt) {
    const lo = Math.max(0, Math.floor(pos - 8)), hi = Math.min(games.length - 1, Math.ceil(pos + 8));
    for (const [i, g] of live) {
      if ((i < lo - 4 || i > hi + 4) && g !== playing?.case) { disposeCase(g); live.delete(i); }
    }
    for (let i = lo; i <= hi; i++) {
      const p = shelfPose(i, pos);
      const g = live.get(i) || (p.a < 7.5 ? caseFor(i) : null);
      if (!g) continue;
      const u = g.userData;
      if (playing && g === playing.case) { animateLid(u, dt); continue; }
      g.visible = p.a < 7.5;
      g.position.set(p.x, CASE.shelfY + p.y, p.z);
      g.rotation.set(0, p.ry, 0);
      g.scale.setScalar(p.sc);
      const active = i === activeIdx && !playing;
      const folder = !!u.entry.game.folder; // series folders have no cartridge inside
      if (active) {
        if (!folder) ensureCart(g);
        u.inner.position.y += ((0.1 + Math.sin(time * 2.2) * 0.06) - u.inner.position.y) * Math.min(1, dt * 8);
        u.inner.rotation.y = Math.sin(time * 0.8) * 0.06;
        if (!folder && (i !== previewIdx || u.lidTarget === 0)) u.lidTarget = -0.55;
      } else {
        u.inner.position.y += (0 - u.inner.position.y) * Math.min(1, dt * 8);
        u.inner.rotation.y *= 1 - Math.min(1, dt * 6);
        u.lidTarget = 0;
      }
      animateLid(u, dt);
    }
    previewIdx = activeIdx;
  }
  function animateLid(u, dt) {
    if (u.lidLocked) return;
    u.lid += (u.lidTarget - u.lid) * Math.min(1, dt * 6);
    u.pivot.rotation.y = u.lid;
  }

  // ------------------------------------------------------------------ consoles
  function makeLed(x, y, z, r = 0.06) {
    const g = new THREE.Group();
    g.position.set(x, y, z);
    g.add(mesh(new THREE.CylinderGeometry(r * 1.8, r * 1.8, 0.02, 20), rubber('#1a1a1d'), 0, 0, 0));
    const bulb = mesh(new THREE.SphereGeometry(r, 16, 12), new THREE.MeshPhysicalMaterial({
      color: '#3a0c0c', roughness: 0.15, clearcoat: 1, emissive: '#ff2020', emissiveIntensity: 0 }), 0, 0.01, 0);
    bulb.scale.y = 0.6;
    g.add(bulb);
    const light = new THREE.PointLight(0xff3030, 0, 2.5, 2);
    light.position.y = 0.15;
    g.add(light);
    g.userData = { bulb, light };
    return g;
  }
  function frontLed(x, y, z, r = 0.06) {
    const l = makeLed(x, y, z, r);
    l.rotation.x = Math.PI / 2;
    return l;
  }
  function slotOpening(w, d, x, y, z, frameMat) {
    const g = new THREE.Group();
    g.add(flat(w, d, hole(), x, y + 0.003, z));
    const t = 0.06;
    for (const [fw, fd, fx, fz] of [[w + t * 2, t, 0, -d / 2 - t / 2], [w + t * 2, t, 0, d / 2 + t / 2], [t, d, -w / 2 - t / 2, 0], [t, d, w / 2 + t / 2, 0]]) {
      g.add(mesh(rb(fw, 0.05, fd, 0.02, 2), frameMat, x + fx, y - 0.01, z + fz));
    }
    return g;
  }
  function port(x, y, z, w = 0.62, h = 0.42) {
    const g = new THREE.Group();
    g.position.set(x, y, z);
    const surround = mesh(rb(w, h, 0.08, 0.1, 3), plastic('#1c1c21', { rough: 0.6 }), 0, -h / 2, 0);
    g.add(surround);
    g.add(front(w * 0.72, h * 0.5, hole(), 0, 0, 0.041));
    for (let i = 0; i < 5; i++) g.add(mesh(box(0.04, h * 0.14, 0.02), pinMat, -w * 0.25 + i * w * 0.125, 0, 0.035));
    return g;
  }
  function vents(n, x0, gap, y, z, len, mat, alongZ = true) {
    const g = new THREE.Group();
    for (let i = 0; i < n; i++) {
      const m = alongZ ? flat(0.06, len, mat, x0 + i * gap, y + 0.002, z) : flat(len, 0.06, mat, x0, y + 0.002, z + i * gap);
      g.add(m);
    }
    return g;
  }
  function feet(w, d, mat) {
    const g = new THREE.Group();
    for (const [x, z] of [[-1, -1], [1, -1], [-1, 1], [1, 1]]) {
      g.add(mesh(new THREE.CylinderGeometry(0.22, 0.22, 0.08, 16), mat, x * (w / 2 - 0.5), 0.04, z * (d / 2 - 0.5)));
    }
    return g;
  }
  function slider(x, y, z, color, len = 0.9) {
    const g = new THREE.Group();
    g.add(flat(len, 0.2, hole(), x, y + 0.004, z));
    g.add(mesh(rb(0.42, 0.18, 0.4, 0.07, 3), plastic(color, { coat: 0.5 }), x - len / 4, y, z));
    for (let i = 0; i < 3; i++) g.add(mesh(box(0.3, 0.012, 0.02), plastic('#000000', { opacity: 0.4 }), x - len / 4, y + 0.185, z - 0.08 + i * 0.08));
    return g;
  }

  function screenFor(w, h, off, on, ink) {
    const t = canvasTex(320, Math.round(320 * h / w), (c, W, H, lit, text, k) => {
      c.fillStyle = lit ? on : off; c.fillRect(0, 0, W, H);
      if (lit && text) {
        c.fillStyle = ink; c.textAlign = 'center'; c.textBaseline = 'middle';
        c.font = `${Math.round(W / 14)}px ${FONT}`;
        c.fillText(text.length > 13 ? text.slice(0, 12) + '…' : text, W / 2, -20 + k * (H / 2 + 20));
      }
    });
    const m = new THREE.MeshStandardMaterial({ map: t.tex, emissive: '#ffffff', emissiveMap: t.tex, emissiveIntensity: 0, roughness: 0.3 });
    const p = new THREE.Mesh(new THREE.PlaneGeometry(w, h), m);
    const glass = new THREE.Mesh(new THREE.PlaneGeometry(w * 1.06, h * 1.06),
      new THREE.MeshPhysicalMaterial({ color: '#ffffff', roughness: 0.02, clearcoat: 1, transparent: true, opacity: 0.1 }));
    glass.position.z = 0.012;
    p.add(glass);
    return { mesh: p, mat: m, tex: t.tex, w, h, draw: (lit, text, k) => { t.redraw(lit, text, k); m.emissiveIntensity = lit ? 0.85 : 0; } };
  }

  // Console models follow the real hardware's shape, proportions, colours and controls
  // (1 unit is about 35 mm). No logos or printed text.
  const BUILD = {
    // NES (front loader): grey top half, dark lower half, ribbed rear deck, ribbed door left of centre
    nes() {
      const g = new THREE.Group();
      const W = 7.2, D = 5.7;
      const light = plastic('#c5c5c9', { rough: 0.62, coat: 0.12 }), dark = plastic('#3b3b40', { rough: 0.55, coat: 0.12 });
      const ribMat = plastic('#b6b6bb', { rough: 0.6, coat: 0.1 });
      g.add(feet(W, D, rubber('#111')));
      g.add(mesh(rb(W, 1.0, D, 0.08), dark, 0, 0.06, 0));
      g.add(mesh(box(W - 0.06, 0.05, D - 0.06), plastic('#141416'), 0, 1.08, 0));
      g.add(mesh(rb(W, 1.3, D, 0.08), light, 0, 1.1, 0));
      // ribbed panel over the rear of the top
      g.add(mesh(rb(W - 0.7, 0.05, D * 0.44, 0.03, 2), ribMat, 0, 2.4, -D / 2 + 0.35 + D * 0.22));
      for (let i = 0; i < 17; i++) g.add(mesh(box(W - 0.9, 0.05, 0.06), ribMat, 0, 2.45, -D / 2 + 0.45 + i * 0.135));
      g.add(flat(W - 0.3, 0.025, plastic('#9d9da3'), 0, 2.405, 0.05));       // seam of the top lid
      // the door: dark opening with a hinged ribbed flap
      g.add(front(4.5, 0.78, hole(), -0.35, 1.72, D / 2 + 0.005));
      const flapPivot = new THREE.Group();
      flapPivot.position.set(-0.35, 2.13, D / 2 + 0.05);
      flapPivot.add(mesh(rb(4.6, 0.82, 0.08, 0.03, 2), plastic('#bebec3', { rough: 0.6 }), 0, -0.82, 0));
      for (let i = 0; i < 6; i++) flapPivot.add(mesh(box(4.3, 0.03, 0.02), plastic('#a8a8ae'), 0, -0.14 - i * 0.11, 0.045));
      g.add(flapPivot);
      // power + reset on the dark band, red light at the far left, ports on the right
      for (const x of [-2.35, -1.5]) {
        g.add(front(0.78, 0.36, hole(), x, 0.53, D / 2 + 0.004));
        g.add(mesh(rb(0.66, 0.26, 0.12, 0.04, 2), plastic('#dcdce0', { rough: 0.5 }), x, 0.4, D / 2));
      }
      g.add(port(2.2, 0.72, D / 2 + 0.01, 0.6, 0.44));
      g.add(port(2.95, 0.72, D / 2 + 0.01, 0.6, 0.44));
      const led = frontLed(-3.0, 0.53, D / 2 + 0.02, 0.05); g.add(led);
      return { g, led, flap: flapPivot, loader: 'front', slot: new THREE.Vector3(-0.35, 1.72, D / 2),
        view: { pos: [6.4, 6.2, 13.2], look: [0, 1.4, 1.2] }, dive: [-0.35, 1.72, D / 2 + 0.1] };
    },

    // Super Nintendo (European / Japanese design): rounded light-grey body, dark-grey hood over the slot
    snes() {
      const g = new THREE.Group();
      const W = 5.8, D = 6.6;
      const light = plastic('#c9c8ce', { rough: 0.5, coat: 0.25 }), hood = plastic('#6f6d78', { rough: 0.45, coat: 0.3 });
      g.add(feet(W, D, rubber('#222')));
      g.add(mesh(rb(W, 0.95, D, 0.55), light, 0, 0.06, 0));
      g.add(mesh(rb(W - 0.3, 0.38, D - 0.45, 0.5), light, 0, 0.88, -0.05));
      g.add(mesh(rb(4.4, 0.6, 3.1, 0.48), hood, 0, 1.08, -1.0));
      g.add(mesh(rb(3.9, 0.08, 2.5, 0.3, 2), plastic('#7d7b86', { rough: 0.5 }), 0, 1.66, -1.0));
      g.add(slotOpening(3.5, 0.44, 0, 1.74, -1.0, hood));
      // power (left) and reset (right) sliders, eject lever in front of the slot
      g.add(slider(-1.85, 1.26, 1.55, '#e4e3e8', 0.95));
      g.add(slider(1.85, 1.26, 1.55, '#e4e3e8', 0.95));
      g.add(mesh(rb(1.0, 0.24, 0.5, 0.12, 3), hood, 0, 1.2, 0.85));
      g.add(vents(10, -1.35, 0.3, 1.26, -2.85, 0.5, hole()));
      g.add(port(-1.05, 0.58, D / 2 + 0.01, 0.62, 0.44));
      g.add(port(-0.25, 0.58, D / 2 + 0.01, 0.62, 0.44));
      const led = makeLed(-1.85, 1.27, 2.2, 0.05); g.add(led);
      return { g, led, loader: 'top', slot: new THREE.Vector3(0, 1.74, -1.0),
        view: { pos: [0, 6.0, 11.4], look: [0, 1.6, -0.5] }, dive: [0, 2.1, -1.0] };
    },

    // Mega Drive / Genesis (model 1): glossy black, round raised dish with the slot, vent grille on the right
    md() {
      const g = new THREE.Group();
      const W = 8.0, D = 6.0;
      const black = plastic('#131315', { rough: 0.22, coat: 0.9 }), deck = plastic('#1b1b1f', { rough: 0.28, coat: 0.85 });
      g.add(feet(W, D, rubber('#111')));
      g.add(mesh(rb(W, 1.15, D, 0.35), black, 0, 0.06, 0));
      g.add(mesh(new THREE.CylinderGeometry(2.3, 2.5, 0.22, 72), deck, 0.35, 1.32, -0.35));
      for (const r of [2.05, 1.7]) {
        const ring = mesh(new THREE.TorusGeometry(r, 0.022, 8, 96), plastic('#34343c', { rough: 0.3 }), 0.35, 1.435, -0.35);
        ring.rotation.x = Math.PI / 2; g.add(ring);
      }
      g.add(mesh(rb(3.9, 0.18, 0.95, 0.1), black, 0.35, 1.43, -0.35));
      g.add(slotOpening(3.45, 0.44, 0.35, 1.61, -0.35, deck));
      // angled vent grille on the right of the top
      for (let i = 0; i < 11; i++) {
        const v = flat(0.07, 1.5, hole(), 2.95 + i * 0.07, 1.215, -0.2 + i * 0.05);
        v.rotation.z = 0.0; v.rotation.order = 'YXZ'; v.rotation.y = 0.55; g.add(v);
      }
      g.add(slider(-3.1, 1.21, 1.85, '#5c5c66', 0.85));                       // power
      g.add(mesh(rb(0.6, 0.12, 0.38, 0.08, 3), plastic('#2a2a31'), 3.25, 1.21, 1.95)); // reset
      g.add(slider(-2.0, 1.21, 2.55, '#5c5c66', 0.6));                        // volume
      const jack = mesh(new THREE.CylinderGeometry(0.08, 0.08, 0.04, 16), hole(), -2.85, 1.225, 2.55); g.add(jack);
      g.add(port(-2.7, 0.62, D / 2 + 0.01, 0.62, 0.44));
      g.add(port(-1.85, 0.62, D / 2 + 0.01, 0.62, 0.44));
      const led = makeLed(-2.55, 1.22, 1.85, 0.05); g.add(led);
      return { g, led, loader: 'top', slot: new THREE.Vector3(0.35, 1.61, -0.35),
        view: { pos: [0, 5.6, 11.4], look: [0, 1.6, -0.2] }, dive: [0.35, 2.0, -0.35] };
    },

    // N64: sculpted charcoal body, side shoulders, central hump with spring flaps, expansion lid, 4 ports
    n64() {
      const g = new THREE.Group();
      const W = 7.4, D = 5.6;
      const body = plastic('#2c2c32', { rough: 0.5, coat: 0.2 }), hump = plastic('#34343b', { rough: 0.5, coat: 0.2 });
      g.add(feet(W, D, rubber('#111')));
      g.add(mesh(rb(W, 0.95, D, 0.75), body, 0, 0.06, 0));
      g.add(mesh(rb(2.2, 0.48, 4.5, 0.5), hump, -2.45, 0.85, -0.35));
      g.add(mesh(rb(2.2, 0.48, 4.5, 0.5), hump, 2.45, 0.85, -0.35));
      g.add(mesh(rb(3.7, 0.62, 2.1, 0.42), hump, 0, 0.85, -0.85));
      g.add(slotOpening(3.35, 0.46, 0, 1.47, -0.85, body));
      for (const s of [-1, 1]) {   // spring flaps inside the slot
        const fl = mesh(box(3.3, 0.02, 0.22), plastic('#1e1e22'), 0, 1.38, -0.85 + s * 0.1);
        fl.rotation.x = s * 0.6; g.add(fl);
      }
      g.add(mesh(rb(2.8, 0.06, 1.25, 0.18, 2), plastic('#38383f'), 0, 0.98, 1.6));
      for (let i = 0; i < 5; i++) g.add(mesh(box(1.8, 0.012, 0.04), plastic('#26262b'), 0, 1.045, 1.25 + i * 0.16));
      g.add(slider(-1.0, 1.0, 0.55, '#5b5b64', 0.75));
      g.add(slider(1.0, 1.0, 0.55, '#5b5b64', 0.75));
      for (const x of [-2.55, -1.35, 1.35, 2.55]) g.add(port(x, 0.62, D / 2 + 0.01, 0.78, 0.5));
      const led = makeLed(0, 1.01, 0.55, 0.05); g.add(led);
      return { g, led, loader: 'top', slot: new THREE.Vector3(0, 1.47, -0.85),
        view: { pos: [0, 5.6, 11.2], look: [0, 1.6, -0.4] }, dive: [0, 1.95, -0.85] };
    },

    // Nintendo DS (Lite): white clamshell standing open, two screens, card goes in the top edge
    nds() { return clamshell({ body: '#f1f1f4', inner: '#e3e3e8', bezel: '#1b1b20', btn: '#2b2b33', top: '#f1f1f4', w: 4.8, three: false }); },
    // Nintendo 3DS: red clamshell, wider top screen, circle pad
    '3ds'() { return clamshell({ body: '#c51f27', inner: '#1f1f24', bezel: '#0e0e12', btn: '#d9d9de', top: '#c51f27', w: 4.6, three: true }); },

    // GameCube: indigo cube, round lid on top that opens, carry handle at the back
    gc() {
      const g = new THREE.Group();
      const indigo = plastic('#4b3d8f', { rough: 0.4, coat: 0.5 }), dark = plastic('#2c2457', { rough: 0.45 });
      g.add(feet(4.6, 4.6, rubber('#111')));
      g.add(mesh(rb(4.6, 3.6, 4.6, 0.4), indigo, 0, 0.06, 0));
      g.add(mesh(rb(4.7, 0.5, 4.7, 0.3), dark, 0, 0.06, 0));                         // darker base band
      g.add(mesh(new THREE.CylinderGeometry(1.65, 1.65, 0.06, 64), hole(), 0, 3.67, -0.1)); // disc bay
      const lid = new THREE.Group();
      lid.position.set(0, 3.72, -1.85);                                              // hinged at the back
      const lidDisc = mesh(new THREE.CylinderGeometry(1.75, 1.75, 0.14, 64), dark, 0, 0.07, 1.75);
      lid.add(lidDisc);
      lid.add(mesh(new THREE.CylinderGeometry(0.5, 0.5, 0.03, 32), plastic('#3a3170'), 0, 0.15, 1.75));
      g.add(lid);
      const handle = mesh(new THREE.TorusGeometry(1.2, 0.14, 12, 32, Math.PI), dark, 0, 3.6, -2.25);
      g.add(handle);
      for (const [x, z] of [[-1.55, 1.75], [1.55, 1.75]]) g.add(button(x, 3.72, z, '#2c2457', 0.2)).children.at(-1).rotation.x = -Math.PI / 2;
      g.add(mesh(new THREE.CylinderGeometry(0.22, 0.22, 0.08, 24), plastic('#2c2457'), 1.55, 3.7, -1.6));
      for (const x of [-1.6, -0.55, 0.55, 1.6]) g.add(port(x, 0.95, 2.31, 0.62, 0.5));
      const led = frontLed(1.9, 2.4, 2.31, 0.05); g.add(led);
      return { g, led, flap: lid, loader: 'lid', slot: new THREE.Vector3(0, 3.7, -0.1),
        view: { pos: [0, 8.2, 11.5], look: [0, 2.6, -0.2] }, dive: [0, 4.1, -0.1] };
    },

    // Wii: slim white console standing upright on a stand, glowing vertical disc slot
    wii() {
      const g = new THREE.Group();
      const white = plastic('#f4f4f6', { rough: 0.25, coat: 0.8 });
      g.add(mesh(rb(2.2, 0.25, 4.4, 0.12), plastic('#e9e9ec'), 0, 0, -0.2));                // stand
      g.add(mesh(rb(1.3, 4.6, 6.0, 0.2), white, 0, 0.2, 0));
      g.add(mesh(rb(0.08, 3.2, 0.06, 0.03, 2), new THREE.MeshStandardMaterial({ color: '#6fd0ff', emissive: '#37b7ff', emissiveIntensity: 1.6 }), 0, 0.9, 3.01));
      g.add(front(0.05, 3.1, hole(), 0, 2.5, 3.045));                                      // the slot itself
      g.add(mesh(rb(0.5, 0.18, 0.06, 0.05, 2), plastic('#dcdce0'), 0, 4.45, 3.0));          // power
      g.add(mesh(rb(0.5, 0.18, 0.06, 0.05, 2), plastic('#dcdce0'), 0, 0.5, 3.0));           // reset
      const led = frontLed(0.35, 4.45, 3.03, 0.04); g.add(led);
      return { g, led, loader: 'slot', discQuat: Q(0, Math.PI / 2, 0), slot: new THREE.Vector3(0, 2.5, 3.0),
        view: { pos: [5.5, 4.8, 12.5], look: [0, 2.4, 0.8] }, dive: [0, 2.5, 3.1] };
    },

    // Wii U: glossy black, lying flat, disc slot across the front
    wiiu() {
      const g = new THREE.Group();
      const black = plastic('#121214', { rough: 0.15, coat: 1 });
      g.add(feet(5.0, 7.6, rubber('#111')));
      g.add(mesh(rb(5.0, 1.3, 7.6, 0.25), black, 0, 0.06, 0));
      g.add(mesh(box(5.02, 0.03, 7.62), plastic('#2a2a2e'), 0, 0.72, 0));                 // seam
      g.add(front(3.4, 0.05, hole(), -0.35, 0.95, 3.82));                                   // disc slot
      g.add(mesh(rb(0.4, 0.4, 0.06, 0.18, 3), plastic('#1c1c20'), 1.85, 0.6, 3.8));        // power
      g.add(mesh(rb(0.32, 0.16, 0.06, 0.06, 2), plastic('#1c1c20'), 1.85, 0.25, 3.8));     // sync
      const led = frontLed(2.2, 0.6, 3.83, 0.04); g.add(led);
      led.userData.bulb.material.emissive.set('#3aa2ff'); led.userData.light.color.set('#3aa2ff');
      return { g, led, loader: 'slot', discQuat: Q(-Math.PI / 2, 0, 0), slot: new THREE.Vector3(-0.35, 0.95, 3.8),
        view: { pos: [4.5, 4.6, 13.5], look: [0, 0.9, 1.5] }, dive: [-0.35, 0.95, 3.9] };
    },

    // Virtual Boy: black visor with a red front band on a two-legged stand; the game shows
    // inside the eyepiece, the cartridge goes into a slot on top
    vb() {
      const g = new THREE.Group();
      const black = plastic('#17171a', { rough: 0.35, coat: 0.6 }), red = plastic('#c8141a', { rough: 0.35, coat: 0.6 });
      const W = 5.0, H = 2.0, D = 2.4, Y = 2.7;
      // stand: two legs and a foot each
      for (const s of [-1, 1]) {
        const leg = mesh(rb(0.32, Y + 0.2, 0.32, 0.1, 2), black, s * 1.25, 0, -0.1);
        leg.rotation.z = s * 0.08;
        g.add(leg);
        g.add(mesh(rb(1.1, 0.14, 1.8, 0.07, 2), black, s * 1.38, 0, -0.1));
      }
      g.add(mesh(rb(3.0, 0.25, 0.5, 0.1, 2), black, 0, Y - 0.25, -0.1));
      // visor body
      g.add(mesh(rb(W, H, D, 0.5), black, 0, Y, 0));
      g.add(mesh(rb(W + 0.04, 0.5, D * 0.6, 0.2, 2), red, 0, Y + H * 0.62, D * 0.18));
      // eyepiece hood facing the player, the screen inside it
      g.add(mesh(rb(3.8, 1.3, 0.55, 0.3, 3), plastic('#0d0d10', { rough: 0.8 }), 0, Y + 0.32, D / 2 + 0.05));
      const scr = screenFor(3.1, 0.95, '#050505', '#1a0000', '#ff2020');
      scr.mesh.position.set(0, Y + 0.97, D / 2 + 0.62);
      g.add(scr.mesh);
      // cartridge slot on top, towards the back
      g.add(slotOpening(2.0, 0.3, 0, Y + H, -0.55, black));
      const led = makeLed(1.9, Y + H + 0.02, 0.6, 0.05); g.add(led);
      return { g, led, loader: 'top', slot: new THREE.Vector3(0, Y + H, -0.55), screen: scr, stickOut: 1.2,
        view: { pos: [0, Y + 2.6, 10.5], look: [0, Y + 1.0, 0] }, dive: [0, Y + 0.97, D / 2 + 0.7] };
    },

    gb() { return dmg(); },
    gbc() { return gbcBuild(); },

    // Game Boy Advance: wide indigo body with rounded ends, L/R shoulders
    gba() {
      const g = new THREE.Group();
      const body = plastic('#5145c0', { rough: 0.35, coat: 0.6 }), dark = plastic('#26263a', { rough: 0.4 });
      g.add(mesh(profile(5.9, 3.3, 0.95, allRound(1.35), 0.14), body));
      for (const s of [-1, 1]) {
        const sh = mesh(rb(1.4, 0.36, 0.7, 0.16), plastic('#3e34a2', { rough: 0.4 }), s * 2.0, 2.92, -0.1);
        sh.rotation.z = -s * 0.22; g.add(sh);
      }
      g.add(mesh(profile(2.95, 2.15, 0.06, allRound(0.18), 0.01), dark, 0, 0.72, 0.48));
      const scr = screenFor(2.24, 1.5, '#1c1d2a', '#e8f2ff', '#3a3ad0');
      scr.mesh.position.set(0, 1.8, 0.52); g.add(scr.mesh);
      g.add(dpad(-2.05, 2.0, 0.49));
      g.add(button(2.18, 2.18, 0.49, '#2c2c3a', 0.22));
      g.add(button(1.62, 1.84, 0.49, '#2c2c3a', 0.22));
      for (const y of [0.95, 0.68]) g.add(mesh(rb(0.42, 0.12, 0.12, 0.06, 3), rubber('#3a3a48'), -2.05, y, 0.49));
      g.add(speaker(1.6, 0.6, 0.48, 3, 4));
      g.add(flat(2.4, 0.22, hole(), 0, 3.31, -0.18));
      const led = frontLed(-1.6, 0.9, 0.48, 0.04); g.add(led);
      return { g, led, screen: scr, loader: 'handheld', slot: new THREE.Vector3(0, 3.3, -0.18), stickOut: 0.42,
        view: { pos: [0, 4.0, 11.0], look: [0, 2.4, 0] }, dive: [0, 1.8, 0.52] };
    },
  };

  function dpad(x, y, z, s = 1) {
    const g = new THREE.Group();
    g.position.set(x, y, z);
    const m = plastic('#2a2a30', { rough: 0.35, coat: 0.5 });
    const well = mesh(new THREE.CylinderGeometry(0.48 * s, 0.48 * s, 0.03, 32), plastic('#000000', { opacity: 0.2 }), 0, 0, 0);
    well.rotation.x = Math.PI / 2;
    g.add(well);
    const a = mesh(rb(0.72 * s, 0.24 * s, 0.14, 0.05, 3), m, 0, -0.12 * s, 0.03); g.add(a);
    const b = mesh(rb(0.24 * s, 0.72 * s, 0.14, 0.05, 3), m, 0, -0.36 * s, 0.03); g.add(b);
    const dimple = mesh(new THREE.SphereGeometry(0.06 * s, 12, 8), plastic('#18181c'), 0, 0, 0.11); dimple.scale.z = 0.3; g.add(dimple);
    return g;
  }
  function button(x, y, z, color, r = 0.23) {
    const b = new THREE.Group();
    b.position.set(x, y, z);
    const base = mesh(new THREE.CylinderGeometry(r, r, 0.1, 32), plastic(color, { rough: 0.3, coat: 0.7 }), 0, 0, 0.05);
    base.rotation.x = Math.PI / 2; b.add(base);
    const cap = mesh(new THREE.SphereGeometry(r, 32, 12, 0, Math.PI * 2, 0, Math.PI / 2), plastic(color, { rough: 0.3, coat: 0.7 }), 0, 0, 0.1);
    cap.rotation.x = Math.PI / 2; cap.scale.y = 0.35; b.add(cap);
    return b;
  }
  function speaker(x, y, z, rows, cols) {
    const g = new THREE.Group();
    g.position.set(x, y, z);
    g.rotation.z = 0.45;
    for (let r = 0; r < rows; r++) for (let c = 0; c < cols; c++) {
      const h = mesh(new THREE.CylinderGeometry(0.035, 0.035, 0.02, 10), hole(), c * 0.13, r * 0.13, 0.005);
      h.rotation.x = Math.PI / 2; g.add(h);
    }
    return g;
  }

  // DS / 3DS: opened clamshell standing upright (bottom half, hinge, top half with the main screen)
  function clamshell(c) {
    const g = new THREE.Group();
    const W = c.w, Hb = 2.75, Ht = 2.75, D = 0.42;
    const body = plastic(c.body, { rough: 0.2, coat: 0.9 });
    // bottom half
    g.add(mesh(profile(W, Hb, D, allRound(0.35), 0.08), body));
    g.add(mesh(profile(W - 0.25, Hb - 0.25, 0.04, allRound(0.28), 0.01), plastic(c.inner, { rough: 0.35 }), 0, 0.12, D / 2));
    // the touch screen: lights up with the game's bottom screen
    const touch = screenFor(2.25, 1.69, '#2a2f38', '#eef4ff', '#2a5ad8');
    touch.mesh.position.set(0, Hb / 2 + 0.05, D / 2 + 0.03);
    g.add(touch.mesh);
    // game card slot: on the back of the lower half, behind the hinge (like the real thing)
    const slotZ = -D / 2 - 0.15;
    g.add(mesh(rb(2.3, Hb * 0.4, 0.36, 0.1, 3), body, 0, Hb * 0.6, slotZ + 0.02));
    g.add(flat(1.7, 0.2, hole(), 0, Hb + 0.004, slotZ));
    g.add(dpad(-1.65, Hb / 2 + 0.2, D / 2, 0.75));
    for (const [x, y] of [[1.65, 1.72], [1.65, 1.08], [1.33, 1.4], [1.97, 1.4]]) g.add(button(x, y, D / 2, c.btn, 0.13));
    if (c.three) {   // circle pad above the d-pad
      const pad = mesh(new THREE.CylinderGeometry(0.32, 0.32, 0.12, 32), plastic('#2b2b30', { rough: 0.6 }), -1.65, 2.2, D / 2 + 0.06);
      pad.rotation.x = Math.PI / 2; g.add(pad);
    }
    for (const x of [1.3, 1.65]) g.add(mesh(rb(0.22, 0.08, 0.05, 0.03, 2), rubber('#555'), x, 0.45, D / 2 + 0.02));
    // hinge
    const hinge = mesh(new THREE.CylinderGeometry(0.2, 0.2, W - 0.3, 24), plastic(c.top, { rough: 0.3 }), 0, Hb + 0.05, -0.05);
    hinge.rotation.z = Math.PI / 2; g.add(hinge);
    // top half
    const top = new THREE.Group();
    top.position.set(0, Hb + 0.15, -0.05);
    top.add(mesh(profile(W, Ht, 0.32, allRound(0.35), 0.07), plastic(c.top, { rough: 0.2, coat: 0.9 })));
    top.add(mesh(profile(W - 0.2, Ht - 0.2, 0.03, allRound(0.3), 0.01), plastic(c.bezel, { rough: 0.3 }), 0, 0.1, 0.17));
    const scr = screenFor(c.three ? 3.1 : 2.5, 1.85, '#20242c', '#eef4ff', '#2a5ad8');
    scr.mesh.position.set(0, Ht / 2, 0.2); top.add(scr.mesh);
    for (const s of [-1, 1]) top.add(speaker(s * (c.three ? 1.95 : 1.75) - 0.15, Ht / 2 - 0.2, 0.19, 3, 2));
    g.add(top);
    const led = frontLed(W / 2 - 0.35, 0.3, D / 2 + 0.01, 0.04); g.add(led);
    return { g, led, screen: scr, screen2: touch, loader: 'handheld', slot: new THREE.Vector3(0, Hb, slotZ), stickOut: 0.3,
      // the card goes in at the back, so watch it from behind, then come round to the front
      insertView: { pos: [7.4, 7.6, -1.6], look: [0, Hb + 0.4, slotZ] },
      view: { pos: [0, 4.6, 12.5], look: [0, 3.0, 0] }, dive: [0, Hb + 0.15 + Ht / 2, 0.25] };
  }

  // original Game Boy: grey brick, big rounded bottom-right corner, angled speaker slots
  function dmg() {
    const g = new THREE.Group();
    const body = plastic('#c9c7cd', { rough: 0.5, coat: 0.25 });
    g.add(mesh(profile(3.2, 5.2, 1.0, [[0.14, 'r'], [0.14, 'r'], [0.85, 'r'], [0.14, 'r']], 0.1), body));
    g.add(mesh(box(2.95, 0.02, 0.03), plastic('#9a98a0'), 0, 4.95, 0.5));
    g.add(mesh(box(0.02, 0.18, 0.03), plastic('#9a98a0'), -1.2, 5.05, 0.5));
    g.add(mesh(box(0.02, 0.18, 0.03), plastic('#9a98a0'), 1.2, 5.05, 0.5));
    g.add(mesh(profile(2.62, 1.98, 0.06, [[0.07, 'r'], [0.07, 'r'], [0.4, 'r'], [0.07, 'r']], 0.01), plastic('#5b5c70', { rough: 0.4 }), 0, 3.16, 0.5));
    const scr = screenFor(1.6, 1.44, '#59622c', '#9bbc0f', '#1d3b12');
    scr.mesh.position.set(0, 4.15, 0.54); g.add(scr.mesh);
    g.add(dpad(-0.78, 2.3, 0.5));
    g.add(button(0.95, 2.5, 0.5, '#97234f'));
    g.add(button(0.42, 2.22, 0.5, '#97234f'));
    for (const x of [-0.32, 0.3]) { const b = mesh(rb(0.46, 0.13, 0.1, 0.06, 3), rubber('#6b6b75'), x, 1.32, 0.52); b.rotation.z = 0.45; g.add(b); }
    for (let i = 0; i < 6; i++) {   // speaker slots
      const s = mesh(rb(0.09, 0.78, 0.04, 0.04, 2), hole(), 0.5 + i * 0.17, 0.35, 0.49);
      s.rotation.z = 0.5; g.add(s);
    }
    g.add(mesh(rb(0.5, 0.12, 0.3, 0.05, 2), plastic('#8c8b93'), -1.05, 5.18, -0.1));   // power switch
    g.add(flat(2.25, 0.24, hole(), 0, 5.22, -0.22));
    for (const s of [-1, 1]) {   // contrast / volume wheels on the sides
      const wh = mesh(new THREE.CylinderGeometry(0.28, 0.28, 0.12, 24), plastic('#77767e'), s * 1.62, 3.4, -0.05);
      wh.rotation.z = Math.PI / 2; g.add(wh);
    }
    const led = frontLed(-1.05, 4.25, 0.53, 0.045); g.add(led);
    return { g, led, screen: scr, loader: 'handheld', slot: new THREE.Vector3(0, 5.2, -0.22), stickOut: 0.38,
      view: { pos: [0, 5.6, 14.5], look: [0, 3.9, 0] }, dive: [0, 4.15, 0.55] };
  }

  // Game Boy Color: slimmer, rounded bottom, see-through purple
  function gbcBuild() {
    const g = new THREE.Group();
    const body = plastic('#6b4fc2', { rough: 0.15, coat: 1, opacity: 0.86 });
    g.add(mesh(profile(2.85, 4.8, 0.92, [[0.25, 'r'], [0.25, 'r'], [0.95, 'r'], [0.95, 'r']], 0.1), body));
    g.add(mesh(profile(2.45, 2.0, 0.05, allRound(0.16), 0.01), plastic('#1c1c22', { rough: 0.35 }), 0, 2.62, 0.46));
    const scr = screenFor(1.55, 1.4, '#2c3238', '#d9f0ff', '#284fa8');
    scr.mesh.position.set(0, 3.62, 0.5); g.add(scr.mesh);
    g.add(dpad(-0.72, 1.95, 0.46, 0.92));
    g.add(button(0.85, 2.12, 0.46, '#3b3a46', 0.21));
    g.add(button(0.35, 1.85, 0.46, '#3b3a46', 0.21));
    for (const x of [-0.27, 0.27]) g.add(mesh(rb(0.36, 0.11, 0.1, 0.05, 3), rubber('#4a4a56'), x, 1.05, 0.47));
    g.add(speaker(0.55, 0.35, 0.46, 4, 4));
    g.add(mesh(rb(0.45, 0.11, 0.28, 0.05, 2), plastic('#4a3a8a'), -0.9, 4.78, -0.1));
    g.add(flat(2.2, 0.22, hole(), 0, 4.82, -0.2));
    const led = frontLed(-0.98, 3.92, 0.49, 0.04); g.add(led);
    return { g, led, screen: scr, loader: 'handheld', slot: new THREE.Vector3(0, 4.8, -0.2), stickOut: 0.38,
      view: { pos: [0, 5.3, 13.8], look: [0, 3.6, 0] }, dive: [0, 3.62, 0.5] };
  }

  // ------------------------------------------------------------------ tweens
  const tweens = new Set();
  function tween(dur, fn, e = ease.inOut) {
    return new Promise((res) => tweens.add({ t0: performance.now(), dur: dur * 1000, fn, e, res }));
  }
  function runTweens(now) {
    for (const t of tweens) {
      const p = Math.min(1, (now - t.t0) / t.dur);
      t.fn(t.e(p));
      if (p >= 1) { tweens.delete(t); t.res(); }
    }
  }
  function poseOf(obj) { return { pos: obj.position.clone(), quat: obj.quaternion.clone(), scale: obj.scale.x }; }
  function worldPose(obj) {
    obj.updateWorldMatrix(true, false);
    const pos = new THREE.Vector3(), quat = new THREE.Quaternion(), sc = new THREE.Vector3();
    obj.matrixWorld.decompose(pos, quat, sc);
    return { pos, quat, scale: sc.x };
  }
  function applyPose(obj, a, b, k) {
    obj.position.lerpVectors(a.pos, b.pos, k);
    obj.quaternion.slerpQuaternions(a.quat, b.quat, k);
    obj.scale.setScalar(lerp(a.scale, b.scale, k));
  }
  const tweenPose = (obj, a, b, dur, e) => tween(dur, (k) => applyPose(obj, a, b, k), e);
  const V = (a) => new THREE.Vector3(a[0], a[1] + FLOOR_Y, a[2] + CONSOLE_Z);
  const Q = (x = 0, y = 0, z = 0, order = 'XYZ') => new THREE.Quaternion().setFromEuler(new THREE.Euler(x, y, z, order));
  function moveCamera(toPos, toLook, dur, e = ease.inOut) {
    const p0 = camera.position.clone(), l0 = camLook.clone();
    return tween(dur, (k) => { camera.position.lerpVectors(p0, toPos, k); camLook.lerpVectors(l0, toLook, k); }, e);
  }
  function setLed(c, on) {
    if (!c.led) return;
    c.led.userData.bulb.material.emissiveIntensity = on ? 5 : 0;
    c.led.userData.light.intensity = on ? 1.6 : 0;
  }

  // ------------------------------------------------------------------ your own console models (models/<system>.glb)
  const custom = {};      // system -> loaded glTF scene
  let overrides = {};     // models/models.json
  const WIDTH = { nes: 7.2, snes: 7.2, md: 7.4, n64: 7.6, gb: 3.2, gbc: 3.2, gba: 5.9, nds: 4.8, '3ds': 4.6, gc: 4.6, wii: 1.4, wiiu: 5.0, vb: 5.0 };

  async function loadCustomModels(files = []) {
    const names = new Set(files.map((f) => f.toLowerCase()));
    if (names.has('models.json')) {
      try {
        const txt = await (await fetch('/models/models.json', { cache: 'no-store' })).text();
        overrides = JSON.parse(txt.replace(/(^|\s)\/\/.*$/gm, '$1').replace(/,(\s*[}\]])/g, '$1'));
      } catch (e) { console.warn('models.json could not be read', e); overrides = {}; }
    }
    const loader = new GLTFLoader();
    const jobs = Object.keys(WIDTH).map(async (sys) => {
      const file = overrides[sys]?.file || `${sys}.glb`;
      if (!names.has(file.toLowerCase())) return;
      try {
        const gltf = await loader.loadAsync('/models/' + encodeURIComponent(file));
        custom[sys] = gltf.scene;
      } catch (e) { console.warn('Could not load model for', sys, e); }
    });
    await Promise.all(jobs);
    return Object.keys(custom);
  }

  function buildCustom(sys) {
    const o = overrides[sys] || {};
    const base = BUILD[sys](); // the built-in model gives the loading style and camera defaults
    const g = new THREE.Group();
    const model = custom[sys].clone(true);
    // auto-orient: downloaded models are often lying down or turned sideways.
    // handhelds: the thinnest side should face the camera (z); home consoles: the flattest side goes down (y)
    const orient = new THREE.Group();
    orient.add(model);
    if (o.autoOrient !== false) {
      const raw = new THREE.Box3().setFromObject(model).getSize(new THREE.Vector3());
      const thin = raw.x <= raw.y && raw.x <= raw.z ? 'x' : raw.y <= raw.z ? 'y' : 'z';
      const handheldSys = ['gb', 'gbc', 'gba', 'nds', '3ds'].includes(sys);
      if (handheldSys) {
        if (thin === 'x') model.rotation.y = -Math.PI / 2;
        else if (thin === 'y') model.rotation.x = Math.PI / 2;
        // the long side of a GBA runs left-right; GB / GBC stand tall
        orient.updateMatrixWorld(true);
        const after = new THREE.Box3().setFromObject(orient, true).getSize(new THREE.Vector3());
        if ((sys === 'gba') !== (after.x > after.y)) orient.rotation.z = Math.PI / 2;
      } else {
        if (thin === 'z') model.rotation.x = -Math.PI / 2;
        else if (thin === 'x') model.rotation.z = Math.PI / 2;
      }
    }
    orient.rotation.x += ((o.rotationX || 0) * Math.PI) / 180;
    orient.rotation.y += ((o.rotationY || 0) * Math.PI) / 180;
    const holder = new THREE.Group();
    holder.add(orient);
    g.add(holder);
    // fit to the size of the built-in console, centred, standing on the floor
    const measure = () => { holder.updateMatrixWorld(true); return new THREE.Box3().setFromObject(holder, true); };
    let bb = measure();
    const size = bb.getSize(new THREE.Vector3());
    holder.scale.setScalar((WIDTH[sys] * (o.scale || 1)) / Math.max(size.x, 0.0001));
    bb = measure();
    const ctr = bb.getCenter(new THREE.Vector3());
    holder.position.set(-ctr.x, -bb.min.y, -ctr.z);
    bb = measure();
    const top = bb.max.y, depth = bb.max.z - bb.min.z;
    model.traverse((m) => { if (m.isMesh) { m.castShadow = true; m.receiveShadow = true; } });

    const loader = o.loader || base.loader;
    let slot;
    if (o.slot) slot = new THREE.Vector3(...o.slot);
    else if (loader === 'front') slot = new THREE.Vector3(0, top * 0.62, bb.max.z);
    else if (loader === 'handheld') slot = new THREE.Vector3(0, top, bb.min.z + depth * 0.3);
    else slot = new THREE.Vector3(0, top, 0);
    const handheldModel = ['gb', 'gbc', 'gba', 'nds', '3ds'].includes(sys);
    const width = bb.max.x - bb.min.x;
    // power LED: from models.json, or a sensible spot on the front face
    let led = null;
    if (Array.isArray(o.led)) led = makeLed(...o.led);
    else if (o.led !== false) led = frontLed(-width * (handheldModel ? 0.36 : 0.38), top * (handheldModel ? 0.84 : 0.3), bb.max.z + 0.02, 0.05);
    if (led) g.add(led);
    // handhelds get a screen panel over the model's own screen (adjust with "screen" in models.json)
    let screen = null;
    if (handheldModel && o.screen !== false) {
      const def = { gb: [0.72, 0.5, 160 / 144], gbc: [0.72, 0.5, 160 / 144], gba: [0.57, 0.4, 1.5], nds: [0.76, 0.5, 4 / 3], '3ds': [0.76, 0.55, 5 / 3] }[sys];
      const so = typeof o.screen === 'object' ? o.screen : {};
      const sw = so.w ?? width * def[1];
      const sh = so.h ?? sw / def[2];
      const scr = screenFor(sw, sh, '#101010', '#dfe6d8', '#222');
      scr.mesh.position.set(...(so.pos || [0, top * def[0], bb.max.z + 0.012]));
      scr.mesh.visible = false;
      const draw0 = scr.draw;
      scr.draw = (lit, text, k) => { scr.mesh.visible = !!lit; draw0(lit, text, k); };
      g.add(scr.mesh);
      screen = scr;
    }
    const view = o.view || (loader === 'handheld'
      ? { pos: [0, top * 1.05, 8 + top * 1.2], look: [0, top * 0.72, 0] }
      : loader === 'front' ? base.view
      : { pos: [0, top + 4, 11.2], look: [0, top * 0.85, -0.2] });
    const dive = o.dive || (loader === 'handheld' ? [0, top * 0.78, bb.max.z] : [slot.x, slot.y + 0.35, slot.z]);
    return { g, led, loader, slot, stickOut: o.stickOut ?? base.stickOut ?? 0.4, view, dive, flap: null, screen, custom: true };
  }

  const buildConsole = (sys) => (custom[sys] ? buildCustom(sys) : BUILD[sys]());

  function insertPoses(c, cart) {
    const { h } = cart.userData;
    const s = c.slot.clone();
    s.y += FLOOR_Y; s.z += CONSOLE_Z;
    if (c.loader === 'front') {
      const flatQ = Q(-Math.PI / 2, Math.PI, 0, 'YXZ');
      return {
        hover: { pos: new THREE.Vector3(s.x, s.y + 1.3, s.z + h / 2 + 0.9), quat: flatQ, scale: 1 },
        line: { pos: new THREE.Vector3(s.x, s.y, s.z + h / 2 + 0.35), quat: flatQ, scale: 1 },
        inside: { pos: new THREE.Vector3(s.x, s.y, s.z - h / 2 - 0.15), quat: flatQ, scale: 1 },
        down: { pos: new THREE.Vector3(s.x, s.y - 0.22, s.z - h / 2 - 0.15), quat: flatQ, scale: 1 },
      };
    }
    if (c.loader === 'lid') {      // GameCube: disc lies flat and drops into the bay under the lid
      const flatQ = Q(-Math.PI / 2, 0, 0);
      const inside = { pos: new THREE.Vector3(s.x, s.y - 0.02, s.z), quat: flatQ, scale: 1 };
      return {
        hover: { pos: new THREE.Vector3(s.x, s.y + 1.4, s.z + 0.4), quat: flatQ, scale: 1 },
        line: { pos: new THREE.Vector3(s.x, s.y + 0.35, s.z), quat: flatQ, scale: 1 },
        inside, down: inside,
      };
    }
    if (c.loader === 'slot') {     // Wii / Wii U: the disc slides straight into the slot
      const q = c.discQuat;
      return {
        hover: { pos: new THREE.Vector3(s.x, s.y + 0.8, s.z + h / 2 + 1.2), quat: q, scale: 1 },
        line: { pos: new THREE.Vector3(s.x, s.y, s.z + h / 2 + 0.15), quat: q, scale: 1 },
        inside: { pos: new THREE.Vector3(s.x, s.y, s.z - h / 2 - 0.2), quat: q, scale: 1 },
        down: null,
      };
    }
    const up = Q(0, 0, 0);
    const finalY = c.loader === 'handheld' ? s.y + c.stickOut - h / 2 : s.y + h / 2 - h * 0.55;
    return {
      hover: { pos: new THREE.Vector3(s.x, s.y + h / 2 + 0.9, s.z), quat: up, scale: 1 },
      line: { pos: new THREE.Vector3(s.x, s.y + h / 2 + 0.05, s.z), quat: up, scale: 1 },
      inside: { pos: new THREE.Vector3(s.x, finalY, s.z), quat: up, scale: 1 },
      down: null,
    };
  }
  // fly an object between two poses along an arc (used for the console leaving / returning to the shelf)
  function flyConsole(obj, a, b, dur, arc) {
    return tween(dur, (k) => {
      applyPose(obj, a, b, k);
      if (arc) obj.position.y += Math.sin(k * Math.PI) * 2.2;
    }, ease.inOut);
  }

  function shake(group) {
    const y0 = group.position.y;
    return tween(0.25, (k) => { group.position.y = y0 - Math.sin(k * Math.PI * 3) * 0.05 * (1 - k); }, ease.lin);
  }

  const PRESENT = { pos: new THREE.Vector3(0.6, 0.5, 5.5), quat: new THREE.Quaternion(), scale: 0.5 };

  // step 1: the case comes forward, swings open and the cartridge slides out
  async function playOpen(index, sfx) {
    if (!games[index]) throw new Error('Nothing selected');
    const kase = caseFor(index);
    const u = kase.userData;
    const cart = ensureCart(kase);
    playing = { case: kase, cart, others: 1, from: poseOf(kase), c: null, p: null };
    u.inner.position.set(0, 0, 0); u.inner.rotation.set(0, 0, 0);
    u.lidLocked = true;
    spot.intensity = 6;
    const lid0 = u.pivot.rotation.y;
    await Promise.all([
      tweenPose(kase, playing.from, PRESENT, 0.7),
      tween(0.7, (k) => { u.pivot.rotation.y = lerp(lid0, -0.2, k); }),
    ]);
    sfx?.open?.();
    await tween(0.55, (k) => { u.pivot.rotation.y = lerp(-0.2, -2.35, k); }, ease.out);
    // lift the cartridge out of its case
    scene.attach(cart);
    const a = poseOf(cart);
    const b = { pos: a.pos.clone().add(new THREE.Vector3(0, 0.35, 1.1)), quat: a.quat.clone(), scale: a.scale };
    sfx?.eject?.();
    await tweenPose(cart, a, b, 0.55, ease.out);
    playing.lifted = b;
  }

  // step 2: the console rises and the cartridge goes in
  async function playInsert(sysKey, name, sfx, opts = {}) {
    if (!playing || !BUILD[sysKey]) throw new Error('No console model for this system');
    const c = buildConsole(sysKey);
    // take the matching mini console off the shelf; it grows into the full-size one
    const mini = shelfItems.find((it) => it.key === sysKey);
    const onFloor = { pos: new THREE.Vector3(0, FLOOR_Y, CONSOLE_Z), quat: new THREE.Quaternion(), scale: 1 };
    const fromShelf = mini ? worldPose(mini.spin) : { pos: new THREE.Vector3(0, FLOOR_Y - 6, CONSOLE_Z), quat: new THREE.Quaternion(), scale: 1 };
    applyPose(c.g, fromShelf, fromShelf, 1);
    if (mini) { mini.taken = true; mini.holder.visible = false; }
    playing.mini = mini; playing.fromShelf = fromShelf; playing.onFloor = onFloor;
    c.g.traverse((o) => { if (o.isMesh) { o.castShadow = true; o.receiveShadow = true; } });
    scene.add(c.g);
    const { cart, case: kase } = playing;
    const p = insertPoses(c, cart);
    playing.c = c; playing.p = p;
    const view = { pos: V(c.view.pos), look: V(c.view.look) };
    const watch = c.insertView ? { pos: V(c.insertView.pos), look: V(c.insertView.look) } : view;
    // the empty case closes and goes back to its spot on the shelf, the cart waits above
    const ku = kase.userData;
    const lidFrom = ku.pivot.rotation.y;
    const waiting = { pos: playing.lifted.pos.clone().add(new THREE.Vector3(0, 1.4, 0.6)), quat: playing.lifted.quat, scale: playing.lifted.scale };
    await Promise.all([
      tweenPose(kase, poseOf(kase), playing.from, 0.65),
      tween(0.5, (k) => { ku.pivot.rotation.y = lerp(lidFrom, 0, k); }),
      tweenPose(cart, poseOf(cart), waiting, 0.6),
    ]);
    await Promise.all([
      flyConsole(c.g, fromShelf, onFloor, 1.2, !!mini),
      moveCamera(watch.pos, watch.look, 1.3),
      tweenPose(cart, poseOf(cart), p.hover, 1.3),
    ]);
    sfx.eject();
    if (c.flap) await tween(0.35, (k) => { c.flap.rotation.x = -1.35 * k; }, ease.out);
    await tweenPose(cart, p.hover, p.line, 0.55);
    await tweenPose(cart, p.line, p.inside, c.loader === 'front' ? 0.7 : 0.6, ease.in);
    sfx.clunk();
    if (c.flap) {
      await tween(0.3, (k) => { c.flap.rotation.x = -1.35 * (1 - k); }, ease.out);
      await sleep(150);
      sfx.clunk();
      tweenPose(cart, p.inside, p.down, 0.18);
    }
    await shake(c.g);
    if (watch !== view) await moveCamera(view.pos, view.look, 0.9);   // round to the front
    await sleep(350);
    setLed(c, true);
    sfx.power();
    // home consoles get a TV behind them: for the live picture, or (outside emulators) to show
    // the game's title while the emulator starts
    if (opts.preview || opts.tv) {
      if (!c.screen) {
        // sized and placed from the console's real size, so even a big model never hides it
        c.g.updateMatrixWorld(true);
        const bb = new THREE.Box3().setFromObject(c.g, true);
        bb.union(new THREE.Box3().setFromObject(cart, true));   // a top-loader's cartridge sticks up
        const k = Math.max(1, ((bb.max.x - bb.min.x) * 1.05) / TV_W);
        const stand = Math.max(2.6, (bb.max.y - FLOOR_Y + 0.35) / k);
        const tv = buildTV(stand);
        playing.tv = tv;
        const z = bb.min.z - (TV_D / 2 + 0.5) * k;
        const drop = (stand + TV_H + 1) * k;
        const a = { pos: new THREE.Vector3(0, FLOOR_Y - drop, z), quat: new THREE.Quaternion(), scale: k };
        const b = { pos: new THREE.Vector3(0, FLOOR_Y, z), quat: new THREE.Quaternion(), scale: k };
        tv.drop = drop;
        applyPose(tv.g, a, a, 1);
        scene.add(tv.g);
        kase.visible = false;   // its case is back in the middle of the shelf; deep consoles push the TV behind it
        // step back so the console and the whole TV are in view, looking over the console
        const screenY = FLOOR_Y + (stand + TV_H / 2 + 0.3) * k;
        const tvTop = FLOOR_Y + (stand + TV_H + 0.22) * k;
        const look = new THREE.Vector3(0, (tvTop + bb.min.y) / 2 + 0.3 * k, (z + bb.max.z) / 2);
        const span = Math.max(tvTop - FLOOR_Y, (bb.max.x - bb.min.x) * 0.75);
        const camPos = look.clone().add(new THREE.Vector3(0, span * 0.75, span * 2.0));
        await Promise.all([tweenPose(tv.g, a, b, 0.7, ease.out), moveCamera(camPos, look, 0.8)]);
      } else if (opts.preview) {
        c.screen.draw(true, '', 0);
        c.screen2?.draw(true, '', 0);
      }
      if (opts.preview) return;
    }
    const scr = c.screen || playing.tv?.screen;
    if (scr) await tween(1.1, (k) => { scr.draw(true, name, k); c.screen2?.draw(true, '', k); }, ease.out);
    else await sleep(600);
    if (opts.dive === false) return;
    const dive = V(c.dive);
    const camEnd = dive.clone().add(new THREE.Vector3(0, c.loader === 'handheld' ? 0 : 0.5, c.loader === 'handheld' ? 1.1 : 0.9));
    await moveCamera(camEnd, dive, 0.75, ease.in);
  }

  // ------------------------------------------------------------------ TV + live preview
  // A retro CRT TV (original design) for home consoles, which have no screen of their own.
  const TV_W = 5.6, TV_H = 4.3, TV_D = 3.0;
  function buildTV(S = 2.6) {
    const g = new THREE.Group();
    const W = TV_W, H = TV_H, D = TV_D;
    // a wooden stand lifts the screen above the console (S: its height, made taller for big
    // consoles), so the camera can fly straight in
    g.add(mesh(rb(W + 0.8, S, D + 0.6, 0.12, 3), plastic('#5a3a22', { rough: 0.7 }), 0, 0, 0));   // rb() already sits on y = 0
    g.add(mesh(rb(W + 0.3, 0.06, 0.06, 0.02, 2), plastic('#2a1a10'), 0, S * 0.5, D / 2 + 0.31));
    const tv = new THREE.Group();
    tv.position.y = S;
    g.add(tv);
    // (rb() boxes sit on their base; the screen, knobs and vents are centred)
    tv.add(mesh(rb(W, H, D, 0.4, 4), plastic('#3a3633', { rough: 0.55 }), 0, 0.22, 0));
    tv.add(mesh(rb(W - 0.45, H - 0.55, 0.22, 0.3, 3), plastic('#161618', { rough: 0.4 }), 0, 0.24 + 0.275, D / 2 + 0.02));
    const scr = screenFor(4.0, 3.0, '#0a0c0b', '#cfd8d0', '#222');
    scr.mesh.position.set(-0.35, H / 2 + 0.3, D / 2 + 0.14);
    tv.add(scr.mesh);
    for (const y of [H / 2 + 1.0, H / 2 + 0.25]) {
      const k = mesh(new THREE.CylinderGeometry(0.2, 0.22, 0.16, 20), plastic('#202024', { rough: 0.35 }), W / 2 - 0.62, y, D / 2 + 0.17);
      k.rotation.x = Math.PI / 2;
      tv.add(k);
    }
    for (let i = 0; i < 6; i++) tv.add(mesh(box(0.5, 0.04, 0.02), plastic('#0d0d0f'), W / 2 - 0.62, H / 2 - 0.45 - i * 0.14, D / 2 + 0.14));
    g.traverse((o) => { if (o.isMesh) { o.castShadow = true; o.receiveShadow = true; } });
    return { g, screen: scr };
  }

  // The running game is copied onto the console's screen (or the TV) every frame.
  let preview = null;
  function previewScreen() { return playing?.c?.screen || playing?.tv?.screen || null; }
  // one live texture per screen: DS / 3DS have two (top + touch screen)
  function previewTarget(scr) {
    const cv = document.createElement('canvas');
    cv.width = 256; cv.height = 192;
    const tex = new THREE.CanvasTexture(cv);
    tex.colorSpace = THREE.SRGBColorSpace;
    tex.magFilter = THREE.NearestFilter;
    tex.generateMipmaps = false;
    tex.minFilter = THREE.LinearFilter;
    scr.mesh.visible = true;
    return { scr, cv, ctx: cv.getContext('2d'), tex, old: { map: scr.mat.map, emap: scr.mat.emissiveMap }, live: false };
  }
  function setPreview(getSource) {
    const scr = previewScreen();
    if (!scr) return false;
    const targets = [scr, playing?.c?.screen2].filter(Boolean).map(previewTarget);
    preview = { targets, getSource };
    return true;
  }
  function updatePreview() {
    if (!preview) return;
    let src = null;
    try { src = preview.getSource(); } catch { /* frame not ready */ }
    if (!src || !src.width || !src.height) return;
    // a DS picture is both screens stacked: the top half goes on the top screen, the bottom
    // half on the touch screen; single-screen consoles show the whole picture
    const tall = src.height > src.width * 1.2;
    const sh = tall ? src.height / 2 : src.height;
    preview.targets.forEach((t, i) => {
      if (i > 0 && !tall) return;
      const { cv, ctx, tex, scr } = t;
      if (cv.width !== src.width || cv.height !== sh) { cv.width = src.width; cv.height = sh; }
      ctx.imageSmoothingEnabled = false;
      ctx.drawImage(src, 0, i * sh, src.width, sh, 0, 0, cv.width, cv.height);
      tex.needsUpdate = true;
      if (!t.live) {
        t.live = true;
        scr.mat.map = tex; scr.mat.emissiveMap = tex;
        scr.mat.emissiveIntensity = 1;
        scr.mat.needsUpdate = true;
      }
    });
  }
  function clearPreview() {
    if (!preview) return;
    for (const { scr, old, tex } of preview.targets) {
      scr.mat.map = old.map; scr.mat.emissiveMap = old.emap; scr.mat.emissiveIntensity = 0;
      scr.mat.needsUpdate = true;
      tex.dispose();
    }
    preview = null;
  }
  /** Move the camera straight in front of the preview screen so it fills the view like the player will. */
  async function zoomToScreen(dur = 0.9) {
    const scr = previewScreen();
    if (!scr) return;
    const m = scr.mesh;
    m.updateMatrixWorld(true);
    let center = m.getWorldPosition(new THREE.Vector3());
    const normal = new THREE.Vector3(0, 0, 1).applyQuaternion(m.getWorldQuaternion(new THREE.Quaternion()));
    const s = m.getWorldScale(new THREE.Vector3());
    let h = scr.h * s.y, w = scr.w * s.x;
    const two = playing?.c?.screen2;
    if (two) {
      // DS / 3DS: frame both screens, like the game shows them
      two.mesh.updateMatrixWorld(true);
      const c2 = two.mesh.getWorldPosition(new THREE.Vector3());
      const s2 = two.mesh.getWorldScale(new THREE.Vector3());
      h = (Math.abs(center.y - c2.y) + (scr.h * s.y + two.h * s2.y) / 2) * 1.06;
      w = Math.max(w, two.w * s2.x);
      center = center.clone().add(c2).multiplyScalar(0.5);
    }
    const t = Math.tan((camera.fov * Math.PI) / 360);
    const d = Math.max(h / 2 / t, w / 2 / (t * camera.aspect));
    await moveCamera(center.clone().add(normal.multiplyScalar(d)), center, dur, ease.inOut);
  }

  // back out: console -> case -> shelf (also used for PC games, where there is no console)
  async function playEject(sfx) {
    if (!playing) return;
    const { cart, case: kase, c, p, from } = playing;
    const u = kase.userData;
    if (c) {
      clearPreview();
      const view = { pos: V(c.view.pos), look: V(c.view.look) };
      await moveCamera(view.pos, view.look, 0.8, ease.out);
      if (playing.tv) {
        const tv = playing.tv;
        playing.tv = null;
        const a = poseOf(tv.g);
        tweenPose(tv.g, a, { pos: a.pos.clone().add(new THREE.Vector3(0, -(tv.drop || 5.5), 0)), quat: a.quat, scale: a.scale }, 0.6, ease.in)
          .then(() => { scene.remove(tv.g); kase.visible = true; });
      }
      await sleep(200);
      setLed(c, false);
      if (c.screen) c.screen.draw(false);
      c.screen2?.draw(false);
      sfx.off();
      await sleep(450);
      if (c.insertView) await moveCamera(V(c.insertView.pos), V(c.insertView.look), 0.8);   // the slot is at the back
      if (c.flap) {
        await tween(0.3, (k) => { c.flap.rotation.x = -1.35 * k; }, ease.out);
        applyPose(cart, p.down || p.inside, p.inside, 1);
      }
      sfx.eject();
      await tweenPose(cart, p.inside, p.line, 0.55, ease.out);
      if (c.flap) tween(0.3, (k) => { c.flap.rotation.x = -1.35 * (1 - k); });
      await tweenPose(cart, p.line, p.hover, 0.45);
      // console sinks, case comes back open, camera returns
      // console sinks and the camera returns, then the case comes off the shelf and opens
      const waiting = { pos: playing.lifted.pos.clone().add(new THREE.Vector3(0, 1.4, 0.6)), quat: playing.lifted.quat, scale: playing.lifted.scale };
      const mini = playing.mini;
      await Promise.all([
        flyConsole(c.g, playing.onFloor, playing.fromShelf, 1.1, !!mini).then(() => {
          // swap back: the big console disappears exactly when the mini one reappears
          if (mini) { mini.taken = false; mini.holder.visible = true; scene.remove(c.g); }
        }),
        moveCamera(shelfCam.pos, shelfCam.look, 1.1),
        tweenPose(cart, p.hover, waiting, 1.1),
      ]);
      sfx.open?.();
      await Promise.all([
        tweenPose(kase, poseOf(kase), PRESENT, 0.6, ease.out),
        tween(0.6, (k) => { u.pivot.rotation.y = lerp(0, -2.35, k); }, ease.out),
        tweenPose(cart, waiting, playing.lifted, 0.6),
      ]);
      scene.remove(c.g);
      if (!c.custom) c.g.traverse((o) => {
        o.geometry?.dispose();
        if (o.material && o.material !== pinMat) { o.material.map?.dispose(); o.material.dispose(); }
      });
    }
    // cartridge back into its case
    const restLocal = { pos: new THREE.Vector3(0, 0, cart.userData.depth / 2), quat: new THREE.Quaternion(), scale: 1 };
    const tmp = new THREE.Object3D();
    u.slot.add(tmp);
    tmp.position.copy(restLocal.pos);
    const rest = worldPose(tmp);
    u.slot.remove(tmp);
    await tweenPose(cart, poseOf(cart), rest, 0.55, ease.inOut);
    u.slot.attach(cart);
    cart.position.copy(restLocal.pos); cart.quaternion.identity(); cart.scale.setScalar(1);
    sfx?.close?.();
    await tween(0.5, (k) => { u.pivot.rotation.y = lerp(-2.35, 0, k); }, ease.inOut);
    u.lid = 0; u.lidTarget = 0; u.lidLocked = false;
    await Promise.all([
      tweenPose(kase, poseOf(kase), from, 0.8),
    ]);
    playing = null;
    spot.intensity = 14;
  }

  // ------------------------------------------------------------------ frame + input helpers
  let viewW = 0, viewH = 0;
  function resize() {
    const w = canvas.clientWidth, h = canvas.clientHeight;
    if (w === viewW && h === viewH) return;
    viewW = w; viewH = h;
    renderer.setSize(w, h, false);
    camera.aspect = w / h;
    const z = 13.2 * Math.max(1, 1.7 / camera.aspect);
    shelfCam.pos.z = z;
    if (!playing) camera.position.z = z;
    camera.updateProjectionMatrix();
  }
  function frame(pos, activeIdx, dt, now) {
    time += dt;
    resize();
    runTweens(now);
    fadeFloor(dt);
    layoutShelf(pos, activeIdx, dt);
    updateConsoleShelf(dt);
    updatePreview();
    camera.lookAt(camLook);
    renderer.render(scene, camera);
  }

  const ray = new THREE.Raycaster();
  function pickAt(clientX, clientY) {
    const r = canvas.getBoundingClientRect();
    const v = new THREE.Vector2(((clientX - r.left) / r.width) * 2 - 1, -((clientY - r.top) / r.height) * 2 + 1);
    ray.setFromCamera(v, camera);
    let best = -1, bestD = Infinity;
    for (const [i, g] of live) {
      if (!g.visible) continue;
      const hit = ray.intersectObject(g, true)[0];
      if (hit && hit.distance < bestD) { bestD = hit.distance; best = i; }
    }
    return best;
  }

  // ------------------------------------------------------------------ console shelf (bottom, behind the cases)
  // one mini console per system you have games for; clicking one filters the cases
  const CS = { y: -3.3, z: -1.6, space: 2.1, scale: 0.19 };
  const consoleShelf = new THREE.Group();
  scene.add(consoleShelf);
  let shelfItems = [];
  let shelfKeys = '';
  let csActive = 'all', csHover = null, csFocus = null;
  const LABELS = { all: 'ALL GAMES', pc: 'PC', nes: 'NES', snes: 'SUPER NES', md: 'GENESIS', n64: 'N64', gb: 'GAME BOY', gbc: 'GB COLOR', gba: 'GB ADVANCE', nds: 'DS', '3ds': '3DS', gc: 'GAMECUBE', wii: 'WII', wiiu: 'WII U', vb: 'VIRTUAL BOY' };

  function miniAll() {
    const g = new THREE.Group();
    const cols = ['#e2403b', '#3a7be0', '#f2c230', '#3fb35a'];
    cols.forEach((c, i) => {
      const k = mesh(rb(3.4, 0.55, 4.8, 0.06, 2), plastic(c, { rough: 0.4, coat: 0.5 }), (i % 2 ? 0.25 : -0.2), i * 0.58, 0);
      k.rotation.y = (i - 1.5) * 0.12;
      g.add(k);
    });
    g.scale.setScalar(1.15);
    return g;
  }
  function miniPC() {
    const g = new THREE.Group();
    const beige = plastic('#d8d2c2', { rough: 0.55 });
    g.add(mesh(rb(5.2, 0.7, 4.0, 0.12), beige, 0, 0, 0));                 // desktop case
    g.add(front(1.2, 0.12, hole(), 1.2, 0.4, 2.01));                        // drive slot
    g.add(mesh(rb(4.2, 3.4, 3.6, 0.3), beige, 0, 0.7, -0.2));             // CRT monitor
    const scr = front(3.3, 2.5, new THREE.MeshStandardMaterial({ color: '#0d2a3a', emissive: '#2a8bd6', emissiveIntensity: 0.6, roughness: 0.2 }), 0, 2.4, 1.61);
    g.add(scr);
    return g;
  }
  function labelTex(text, on) {
    const t = canvasTex(512, 64, (c, W, H, lit) => {
      c.clearRect(0, 0, W, H);
      c.fillStyle = lit ? '#ffcc33' : 'rgba(244,241,232,.75)';
      c.font = `26px ${FONT}`; c.textAlign = 'center'; c.textBaseline = 'middle';
      c.fillText(text, W / 2, H / 2 + 2);
    });
    t.redraw(on);
    return t;
  }

  function setConsoles(keys, active, force = false) {
    const changed = (active || 'all') !== csActive;
    csActive = active || 'all';
    const sig = keys.join(',');
    if (sig === shelfKeys && !force) { refreshConsoleLabels(); if (changed) centerConsole(csActive); return; }
    shelfKeys = sig;
    consoleShelf.children.slice().forEach((c) => {
      consoleShelf.remove(c);
      c.traverse((o) => { o.geometry?.dispose(); if (o.material && o.material !== woodMat && o.material !== glowMat && o.material !== pinMat) { o.material.map?.dispose(); o.material.dispose(); } });
    });
    shelfItems = [];
    const n = keys.length;
    const total = (n - 1) * CS.space;
    consoleShelf.position.set(0, CS.y, CS.z);
    // everything sits on a track that slides left / right
    csTrack = new THREE.Group();
    consoleShelf.add(csTrack);
    const L = total + 2.6, D = 1.5, T = 0.2;
    woodTex.tex.repeat.set(L / 9, 1);
    const board = mesh(rb(L, T, D, 0.05, 3), woodMat, total / 2, -T, 0);
    const strip = mesh(box(L - 0.1, 0.03, 0.03), glowMat, total / 2, -T - 0.02, D / 2 - 0.02);
    csTrack.add(board, strip);
    const brackets = [];
    for (const s of [-1, 1]) {
      const b = new THREE.Group();
      b.add(mesh(box(0.1, 0.08, D - 0.3), metalMat, 0, -T - 0.04, -0.1));
      b.add(mesh(box(0.1, 0.9, 0.08), metalMat, 0, -T - 0.9 - 0.04, -D / 2 + 0.2));
      b.position.x = total / 2 + s * (L / 2 - 0.6);
      csTrack.add(b);
    }
    keys.forEach((k, i) => {
      const holder = new THREE.Group();
      holder.position.set(i * CS.space, 0, 0);
      let model;
      if (k === 'all') model = miniAll();
      else if (k === 'pc') model = miniPC();
      else {
        const c = buildConsole(k);
        model = c.g;
        if (c.screen) c.screen.draw(true, '', 0);
        model.traverse((o) => { if (o.isPointLight) o.intensity = 0; });
        if (c.led) c.led.userData.bulb.material.emissiveIntensity = 3;
      }
      const spin = new THREE.Group();
      spin.add(model);
      spin.scale.setScalar(CS.scale);
      holder.add(spin);
      const lt = labelTex(LABELS[k] || k.toUpperCase(), k === csActive);
      const label = front(1.9, 0.24, new THREE.MeshBasicMaterial({ map: lt.tex, transparent: true }), 0, -T / 2, D / 2 + 0.006);
      holder.add(label);
      // invisible hit box so the whole spot is clickable
      const hit = new THREE.Mesh(box(1.8, 1.4, 1.4), new THREE.MeshBasicMaterial({ visible: false }));
      hit.position.y = 0.6;
      holder.add(hit);
      csTrack.add(holder);
      shelfItems.push({ key: k, holder, spin, baseRy: 0, lt, hit, lit: k === csActive });
    });
    const ai = Math.max(0, keys.indexOf(csActive));
    csScroll = csScrollTarget = ai;
  }
  function refreshConsoleLabels() {
    for (const it of shelfItems) {
      const on = it.key === csActive || it.key === csFocus;
      if (on !== it.lit) { it.lit = on; it.lt.redraw(on); }
    }
  }
  // scroll state of the console shelf (in consoles)
  let csTrack = null, csScroll = 0, csScrollTarget = 0;

  function updateConsoleShelf(dt) {
    // slide the shelf smoothly towards where it should be
    csScroll += (csScrollTarget - csScroll) * Math.min(1, dt * 9);
    if (csTrack) csTrack.position.x = -csScroll * CS.space;
    shelfItems.forEach((it, i) => {
      const off = i - csScroll;
      // a console that has flown off to the floor stays hidden until it comes back
      it.holder.visible = !it.taken && Math.abs(off) < 9;
      it.baseRy = -off * CS.space * 0.04;      // each console turns a little towards you
      const lifted = it.key === csActive ? 0.14 : 0;
      const look = it.key === csHover || it.key === csFocus;
      const ty = lifted + (look ? 0.12 : 0);
      it.holder.position.y += (ty - it.holder.position.y) * Math.min(1, dt * 8);
      if (look || it.key === csActive) it.spin.rotation.y += dt * (look ? 0.9 : 0.25);
      else it.spin.rotation.y += (it.baseRy - it.spin.rotation.y) * Math.min(1, dt * 3);
    });
  }
  function setConsoleHover(k) { csHover = k; }
  function setConsoleFocus(k) { csFocus = k; refreshConsoleLabels(); if (k) centerConsole(k); }
  function centerConsole(k) {
    const i = shelfItems.findIndex((it) => it.key === k);
    if (i >= 0) csScrollTarget = i;
  }
  // scrolling the console shelf (wheel / drag); value is in "consoles"
  function scrollConsoles(delta) { csScrollTarget = clamp01(csScrollTarget + delta); }
  function setConsoleScroll(v) { csScrollTarget = clamp01(v); csScroll = csScrollTarget; }
  function getConsoleScroll() { return csScrollTarget; }
  function clamp01(v) { return Math.max(0, Math.min(Math.max(0, shelfItems.length - 1), v)); }
  // how many screen pixels one console step takes up (for dragging)
  function consolePixelsPerItem() {
    const dist = camera.position.z - CS.z;
    const visW = 2 * dist * Math.tan((camera.fov * Math.PI) / 360) * camera.aspect;
    return (viewW / visW) * CS.space;
  }
  // is a screen point over the bottom shelf area?
  function overConsoleShelf(clientY) {
    const r = canvas.getBoundingClientRect();
    const p = new THREE.Vector3(0, CS.y + 0.9, CS.z).project(camera);
    const top = (1 - (p.y + 1) / 2) * r.height + r.top;
    return clientY > top;
  }
  function pickConsole(clientX, clientY) {
    if (!shelfItems.length) return null;
    const r = canvas.getBoundingClientRect();
    const v = new THREE.Vector2(((clientX - r.left) / r.width) * 2 - 1, -((clientY - r.top) / r.height) * 2 + 1);
    ray.setFromCamera(v, camera);
    const hit = ray.intersectObjects(shelfItems.map((it) => it.hit), false)[0];
    return hit ? shelfItems.find((it) => it.hit === hit.object).key : null;
  }

  // clean shelf: fade the grid floor so the background art shows through
  let floorTarget = 0.92;
  function setClean(on) { floorTarget = on ? 0.25 : 0.92; }
  function fadeFloor(dt) {
    const m = floor.material;
    if (Math.abs(m.opacity - floorTarget) > 0.002) m.opacity += (floorTarget - m.opacity) * Math.min(1, dt * 2.5);
  }

  // room themes: light colours and strength, floor tile, reflections
  const THEMES = {
    neon:    { hemi: [0xcfd8ff, 0x2a1830, 0.6], key: [0xfff1dc, 2.2], rim: [0xff4f7b, 1.4], rim2: [0x4fb3ff, 0.8], spot: [0xffd27a, 14], env: 0.55, exp: 1.0 },
    bedroom: { hemi: [0xffe6c8, 0x3a2618, 0.75], key: [0xffd9a8, 2.4], rim: [0xffa040, 0.9], rim2: [0xffd08a, 0.5], spot: [0xffc070, 18], env: 0.6, exp: 1.05 },
    arcade:  { hemi: [0xb08cff, 0x200a30, 0.5], key: [0xf0e0ff, 1.6], rim: [0xff2fa0, 2.6], rim2: [0x2fe0ff, 2.2], spot: [0xff7ad8, 12], env: 0.5, exp: 1.0 },
    night:   { hemi: [0x7f9cff, 0x0a0c1c, 0.35], key: [0xa8c0ff, 1.3], rim: [0x3050c0, 0.8], rim2: [0x6a8cff, 0.7], spot: [0xffc27a, 10], env: 0.3, exp: 0.95 },
  };
  let theme = 'neon';
  function setTheme(name) {
    const t = THEMES[name] || THEMES.neon;
    theme = THEMES[name] ? name : 'neon';
    hemi.color.set(t.hemi[0]); hemi.groundColor.set(t.hemi[1]); hemi.intensity = t.hemi[2];
    key.color.set(t.key[0]); key.intensity = t.key[1];
    rim.color.set(t.rim[0]); rim.intensity = t.rim[1];
    rim2.color.set(t.rim2[0]); rim2.intensity = t.rim2[1];
    spot.color.set(t.spot[0]); spot.intensity = t.spot[1];
    scene.environmentIntensity = t.env;
    renderer.toneMappingExposure = t.exp;
    FLOORS[theme](gridCanvas.getContext('2d'));
    gridTex.needsUpdate = true;
    floor.material.roughness = theme === 'bedroom' ? 0.55 : 0.75;
  }

  // dev only: show a console with the first cartridge already inserted (no animation)
  function debugConsole(sysKey) {
    const kase = caseFor(0), cart = ensureCart(kase);
    playing = { case: kase, cart, others: 0, from: poseOf(kase) };
    kase.visible = false;
    const c = buildConsole(sysKey);
    c.g.position.set(0, FLOOR_Y, CONSOLE_Z);
    scene.add(c.g);
    scene.attach(cart);
    const p = insertPoses(c, cart);
    applyPose(cart, p.inside, p.inside, 1);
    setLed(c, true);
    if (c.screen) c.screen.draw(true, 'Test', 1);
    camera.position.copy(V(c.view.pos));
    camLook.copy(V(c.view.look));
  }

  return {
    setGames, refreshCart, previewShell, frame, pickAt, playOpen, playInsert, playEject, setPreview, clearPreview, zoomToScreen, debugConsole, loadCustomModels, setClean, setTheme,
    setConsoles, setConsoleHover, setConsoleFocus, pickConsole, scrollConsoles, setConsoleScroll, getConsoleScroll, consolePixelsPerItem, overConsoleShelf, centerConsole,
    _debug: { scene, THREE, custom },
    pixelsPerSlot: () => (viewW / (2 * Math.tan((camera.fov * Math.PI) / 360) * camera.position.z * camera.aspect)) * 3.25,
    get busy() { return !!playing; },
  };
}
