// Cartridge Shelf OS on the RG40XX V: page content and the 3D model (Three.js r128). Units = mm.
{
const $ = (id) => document.getElementById(id);
const esc = (s) => String(s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));

// ------------------------------------------------------------------ page content
const LAYERS = [
  ['Your games', 'Second microSD card (TF2), FAT32 or exFAT, any folders', 1],
  ['Cartridge Shelf', 'The shelf (same app as the PC and Pi console) in a WPE web view, full screen; our Rust emulator cores', 1],
  ['Our system', 'Debian trixie: boot screen and chime, controls bridge, Wi-Fi, sound, saves on a separate layer', 1],
  ['Linux kernel 7.2 + drivers', 'Screen, buttons, GPU (Panfrost), sound, Wi-Fi, battery, HDMI. From ROCKNIX', 0],
  ['Bootloader', 'Mainline U-Boot for the H700 (LPDDR4). From ROCKNIX', 0],
];
$('layers').innerHTML = LAYERS.map(([t, d, ours]) =>
  `<div class="${ours ? 'ours' : ''}"><strong>${esc(t)}</strong><span>${esc(d)}<small>${ours ? 'ours' : 'reused, tested on this console'}</small></span></div>`).join('');

const STATUS = [
  ['done', 'Card image builds automatically on GitHub (about 300 MB)'],
  ['done', 'GPU, joypad and screen drivers checked in every build'],
  ['done', 'Boots into the shelf with the Cartridge boot screen and chime (built, not yet run on the console)'],
  ['done', 'Built-in buttons and stick work as a standard gamepad (tested with a virtual gamepad)'],
  ['done', 'Games from the second card, Wi-Fi from a file, factory reset'],
  ['done', 'Native game player: our cores full screen with sound and saves (tested in CI, not yet on the console)'],
  ['now', 'First boot on the real console, as soon as it arrives'],
  ['', 'Wi-Fi settings screen, battery %, sleep, brightness and volume keys'],
  ['', 'Save states and speed measurements in the native player'],
  ['', 'System updates without reflashing'],
];
$('status').innerHTML = STATUS.map(([c, t]) => `<li class="${c}">${esc(t)}</li>`).join('');

const SPECS = [
  ['Processor', 'Allwinner H700, 4 × Cortex-A53 at 1.5 GHz'], ['Graphics', 'Mali-G31 MP2 (open Panfrost driver)'],
  ['Memory', '1 GB LPDDR4'], ['Screen', '4.0" IPS, 640 × 480, laminated'], ['Storage', '2 microSD slots, no internal memory'],
  ['Wireless', 'Wi-Fi 5 (2.4/5 GHz), Bluetooth 4.2'], ['Video out', 'mini-HDMI'], ['Controls', 'D-pad, A/B/X/Y, L1/R1/L2/R2, Start, Select, Menu, 1 stick'],
  ['Battery', '3200 mAh, about 6 h'], ['Size', 'about 139 × 92 × 22 mm, 216 g'],
];
$('specs').innerHTML = SPECS.map(([k, v]) => `<tr><th>${esc(k)}</th><td>${esc(v)}</td></tr>`).join('');

const SPEED = [['Game Boy / Color', 100], ['NES', 100], ['Game Boy Advance', 100], ['SNES', 100], ['PlayStation', 80], ['Nintendo DS', 45]];
$('speed').innerHTML = SPEED.map(([n, p]) => `<div style="margin:8px 0"><div style="display:flex;justify-content:space-between;font-size:15px"><span>${esc(n)}</span><span style="color:var(--dim)">${p === 100 ? 'full speed' : p >= 70 ? 'most games' : 'light games'}</span></div><div style="height:8px;border-radius:4px;background:var(--line)"><div style="height:8px;border-radius:4px;width:${p}%;background:${p === 100 ? 'var(--acc)' : 'var(--warm)'}"></div></div></div>`).join('');

// ------------------------------------------------------------------ 3D model
const stage = $('stage'), tip = $('tip');
const W = 92, H = 139, T = 22, R = 9;
const renderer = new THREE.WebGLRenderer({ antialias: true, alpha: true });
renderer.setPixelRatio(Math.min(devicePixelRatio, 2));
renderer.outputEncoding = THREE.sRGBEncoding;
renderer.toneMapping = THREE.ACESFilmicToneMapping;
stage.prepend(renderer.domElement);
const scene = new THREE.Scene();
scene.environment = new THREE.PMREMGenerator(renderer).fromScene(new THREE.RoomEnvironment(), 0.04).texture;
const camera = new THREE.PerspectiveCamera(32, 1, 1, 2000);
camera.position.set(150, 90, 300);
const controls = new THREE.OrbitControls(camera, renderer.domElement);
controls.enableDamping = true; controls.minDistance = 150; controls.maxDistance = 600; controls.enablePan = false;
const key = new THREE.DirectionalLight(0xffffff, 0.9); key.position.set(120, 200, 260); scene.add(key);

const root = new THREE.Group(); scene.add(root);
const S = (c, o = {}) => new THREE.MeshStandardMaterial(Object.assign({ color: c, roughness: 0.5, metalness: 0 }, o));
const mk = (name, geo, mat, x, y, z, parent = root) => { const m = new THREE.Mesh(geo, mat); m.name = name; m.position.set(x, y, z); parent.add(m); return m; };
function rr(w, h, r, cx = 0, cy = 0, path) {
  const s = path || new THREE.Shape(), x0 = cx - w / 2, x1 = cx + w / 2, y0 = cy - h / 2, y1 = cy + h / 2;
  s.moveTo(x0 + r, y0); s.lineTo(x1 - r, y0); s.quadraticCurveTo(x1, y0, x1, y0 + r); s.lineTo(x1, y1 - r);
  s.quadraticCurveTo(x1, y1, x1 - r, y1); s.lineTo(x0 + r, y1); s.quadraticCurveTo(x0, y1, x0, y1 - r);
  s.lineTo(x0, y0 + r); s.quadraticCurveTo(x0, y0, x0 + r, y0); return s;
}
const plate = (shape, z0, d, bevel = 0) => {
  const g = new THREE.ExtrudeGeometry(shape, { depth: d - 2 * bevel, bevelEnabled: bevel > 0, bevelThickness: bevel, bevelSize: bevel * 0.9, bevelSegments: 4, curveSegments: 20 });
  g.translate(0, 0, z0 + bevel); return g;
};
const circle = (x, y, r) => new THREE.Path().absarc(x, y, r, 0, Math.PI * 2, true);

const shell = S(0x1c1d22, { roughness: 0.4, transparent: true, opacity: 0.94, envMapIntensity: 0.35 });
const black = S(0x15161a, { roughness: 0.6 }), btn = S(0x2a2c33, { roughness: 0.35 }), metal = S(0xb9bdc4, { metalness: 0.8, roughness: 0.3 });
const glass = S(0x000000, { roughness: 0.05, metalness: 0.2 });

// body with holes for the controls
const DP = [-24, -22], ABXY = [24, -22], STICK = [-24, -48];
{
  const s = rr(W, H, R);
  s.holes.push(circle(STICK[0], STICK[1], 9));
  mk('Shell', plate(s, -T / 2, T, 2.5), shell, 0, 0, 0);
}
// screen: glass bezel and the shelf picture (4" 4:3)
mk('Screen glass', plate(rr(86, 70, 5, 0, 29), T / 2 - 0.4, 0.8), glass, 0, 0, 0);
{
  const cv = document.createElement('canvas'); cv.width = 640; cv.height = 480; const q = cv.getContext('2d');
  const g = q.createLinearGradient(0, 0, 0, 480); g.addColorStop(0, '#1d2433'); g.addColorStop(1, '#0d1018'); q.fillStyle = g; q.fillRect(0, 0, 640, 480);
  q.fillStyle = '#eef0f3'; q.font = '600 30px Outfit, sans-serif'; q.fillText('Cartridge', 28, 50);
  q.fillStyle = '#8b93a3'; q.font = '20px Inter, sans-serif'; q.fillText('12:30', 560, 48);
  q.fillStyle = '#7a5a3a'; q.fillRect(20, 330, 600, 14);
  const cols = ['#c0392b', '#2e86de', '#27ae60', '#8e44ad', '#f39c12', '#16a085', '#d35400'], tags = ['GBA', 'GB', 'GBC', 'NES', 'SNES', 'GB', 'PS1'];
  cols.forEach((c, i) => { const x = 40 + i * 82, sel = i === 2, h = sel ? 210 : 180, y = 330 - h; q.fillStyle = c; q.fillRect(x, y, 66, h);
    q.fillStyle = 'rgba(255,255,255,.85)'; q.fillRect(x + 8, y + 14, 50, 70); q.fillStyle = '#222'; q.font = '600 16px Inter, sans-serif'; q.fillText(tags[i], x + 12, y + 56);
    if (sel) { q.strokeStyle = '#5DCAA5'; q.lineWidth = 5; q.strokeRect(x - 4, y - 4, 74, h + 8); } });
  q.fillStyle = '#eef0f3'; q.font = '600 26px Outfit, sans-serif'; q.textAlign = 'center'; q.fillText('Pixel Quest', 320, 392);
  q.fillStyle = '#8b93a3'; q.font = '18px Inter, sans-serif'; q.fillText('Game Boy Color · card 2', 320, 420);
  const tex = new THREE.CanvasTexture(cv); tex.encoding = THREE.sRGBEncoding; tex.anisotropy = 8;
  mk('Screen: Cartridge Shelf (4" 640 × 480)', new THREE.PlaneGeometry(81.3, 61), new THREE.MeshBasicMaterial({ map: tex }), 0, 30, T / 2 + 0.45);
}
// D-pad
{
  const [cx, cy] = DP, a = 4.2, L = 11.5, s = new THREE.Shape();
  s.moveTo(cx - a, cy + L); s.lineTo(cx + a, cy + L); s.lineTo(cx + a, cy + a); s.lineTo(cx + L, cy + a); s.lineTo(cx + L, cy - a); s.lineTo(cx + a, cy - a);
  s.lineTo(cx + a, cy - L); s.lineTo(cx - a, cy - L); s.lineTo(cx - a, cy - a); s.lineTo(cx - L, cy - a); s.lineTo(cx - L, cy + a); s.lineTo(cx - a, cy + a); s.lineTo(cx - a, cy + L);
  mk('D-pad', plate(s, T / 2 - 0.5, 2.3, 0.5), btn, 0, 0, 0);
}
// A B X Y
[['X', 0, 9], ['A', 9, 0], ['B', 0, -9], ['Y', -9, 0]].forEach(([n, dx, dy]) => {
  const g = new THREE.CylinderGeometry(4.3, 4.3, 2.4, 32); g.rotateX(Math.PI / 2);
  mk(n + ' button', g, btn, ABXY[0] + dx, ABXY[1] + dy, T / 2 + 0.9);
});
// stick with its light ring
{
  const ring = new THREE.TorusGeometry(10.2, 0.8, 12, 48);
  mk('Stick light (RGB)', ring, S(0x5dcaa5, { emissive: 0x2a9d7a, emissiveIntensity: 1.2 }), STICK[0], STICK[1], T / 2 - 0.2);
  const base = new THREE.CylinderGeometry(8.4, 8.4, 3, 32); base.rotateX(Math.PI / 2);
  mk('Analog stick', base, black, STICK[0], STICK[1], T / 2 + 1);
  const top = new THREE.CylinderGeometry(7.2, 7.6, 1.6, 32); top.rotateX(Math.PI / 2);
  mk('Analog stick', top, btn, STICK[0], STICK[1], T / 2 + 3);
}
// start, select, menu
[['Select', -2, -45], ['Start', 8, -45], ['Menu', 3, -56]].forEach(([n, x, y]) => mk(n + ' button', plate(rr(7, 3.2, 1.6, x, y), T / 2 - 0.3, 1.5, 0.3), black, 0, 0, 0));
// speaker
for (let i = 0; i < 4; i++) for (let j = 0; j < 3; j++) {
  const g = new THREE.CircleGeometry(0.8, 12); mk('Speaker', g, black, 22 + i * 3, -48 - j * 3, T / 2 + 0.02);
}
// top edge: shoulders and power
[[-1, 'L1'], [1, 'R1']].forEach(([s, n]) => {
  mk(n + ' shoulder button', plate(rr(20, 6, 2.5), 0, 3, 0.8).rotateX(-Math.PI / 2), black, s * 30, H / 2 - 0.5, 4);
  mk(n.replace('1', '2') + ' trigger', plate(rr(18, 6, 2.5), 0, 4, 0.8).rotateX(-Math.PI / 2), btn, s * 30, H / 2 - 1, -5);
});
mk('Power button', plate(rr(3, 8, 1.4), 0, 2, 0.5).rotateY(Math.PI / 2), black, W / 2 - 0.5, 40, 0);
// bottom edge: USB-C and the two card slots
const holeMat = S(0x050506, { roughness: 0.9 });
[['USB-C (charging)', 0, 9, 3.2], ['microSD TF1: Cartridge Shelf OS', -26, 13, 1.6], ['microSD TF2: your games', 26, 13, 1.6]].forEach(([n, x, w, h]) => {
  const g = new THREE.PlaneGeometry(w, h); g.rotateX(Math.PI / 2); mk(n, g, holeMat, x, -H / 2 - 0.05, n.startsWith('USB') ? 0 : -3);
});
root.rotation.x = -0.12;

// colours
const COLORS = [['Transparent black', 0x1c1d22, 0.94], ['White', 0xeeeae2, 1], ['Indigo blue', 0x3a3f8f, 0.92]];
$('colors').innerHTML = COLORS.map(([n, c], i) => `<button type="button" data-i="${i}" aria-pressed="${i === 0}"><i style="background:#${c.toString(16).padStart(6, '0')}"></i>${esc(n)}</button>`).join('');
$('colors').addEventListener('click', (e) => {
  const b = e.target.closest('button'); if (!b) return;
  const [, c, o] = COLORS[+b.dataset.i]; shell.color.setHex(c); shell.opacity = o;
  for (const x of $('colors').children) x.setAttribute('aria-pressed', x === b);
});

// hover names
const ray = new THREE.Raycaster(), mouse = new THREE.Vector2();
renderer.domElement.addEventListener('pointermove', (e) => {
  const r = renderer.domElement.getBoundingClientRect();
  mouse.set(((e.clientX - r.left) / r.width) * 2 - 1, -((e.clientY - r.top) / r.height) * 2 + 1);
  ray.setFromCamera(mouse, camera);
  const hit = ray.intersectObjects(root.children, false)[0];
  if (hit && hit.object.name !== 'Shell') { tip.textContent = hit.object.name; tip.style.display = 'block'; tip.style.left = (e.clientX - r.left + 14) + 'px'; tip.style.top = (e.clientY - r.top + 10) + 'px'; }
  else tip.style.display = 'none';
});
renderer.domElement.addEventListener('pointerleave', () => { tip.style.display = 'none'; });

function size() { const w = stage.clientWidth, h = stage.clientHeight; renderer.setSize(w, h, false); camera.aspect = w / h; camera.updateProjectionMatrix(); }
const ro = new ResizeObserver(size); ro.observe(stage); size();
const still = matchMedia('(prefers-reduced-motion: reduce)').matches;
let idle = 0; controls.addEventListener('start', () => { idle = -1; });
renderer.setAnimationLoop(() => {
  if (!still && idle >= 0) { idle += 1; if (idle > 30) root.rotation.y = Math.sin(idle / 240) * 0.45; }
  controls.update(); renderer.render(scene, camera);
});
}
