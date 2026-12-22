// Cartridge Shelf OS on the RG40XX V: page content and the 3D model (Three.js r128). Units = mm.
{
const $ = (id) => document.getElementById(id);
const esc = (s) => String(s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));

// ------------------------------------------------------------------ page content
const LAYERS = [
  ['Your games', 'Second microSD card (TF2), FAT32 or exFAT, any folders', 1],
  ['Cartridge Shelf', 'The shelf drawn natively (Rust, SDL2, OpenGL ES): the 3D room, menus, Wi-Fi, updates, art; our Rust emulator cores in the native player', 1],
  ['Our system', 'Debian trixie: boot screen and chime, controls bridge, Wi-Fi, sound, saves on a separate layer', 1],
  ['Linux kernel 7.2 + drivers', 'Screen, buttons, GPU (Panfrost), sound, Wi-Fi, battery, HDMI. From ROCKNIX', 0],
  ['Bootloader', 'Mainline U-Boot for the H700 (LPDDR4). From ROCKNIX', 0],
];
$('layers').innerHTML = LAYERS.map(([t, d, ours]) =>
  `<div class="${ours ? 'ours' : ''}"><strong>${esc(t)}</strong><span>${esc(d)}<small>${ours ? 'ours' : 'reused, tested on this console'}</small></span></div>`).join('');

const FEATS = [
  ['Native 3D shelf', 'The same room as the PC, drawn with SDL2 + OpenGL ES, no browser: game cases with the cover on the lid (the selected one opens on its cartridge), the consoles row to filter by system (your own .glb console models from the PC app work here too, read from the games card), the game\'s artwork behind, four room themes, pixel fonts, the insert animation when a game starts, chip-style sounds.'],
  ['Our emulators, native', 'Game Boy, Game Boy Color, NES, Game Boy Advance and DS on our own Rust cores, full screen, paced by the sound card. Pixel-perfect, fit or stretched; sharp or smooth; scanlines or LCD grid; all per game. Fast-forward on R2.'],
  ['Save states, rewind, cheats', 'Quick save and load in the pause menu; leaving a game keeps an auto state, so the shelf offers Continue or Start over. Hold L2 to rewind the last half minute. Cheats per game (GameShark, Game Genie, CodeBreaker, raw address:value), typed on the console, toggled in the pause menu.'],
  ['Art by itself', 'With a SteamGridDB key (a file on the card, or typed in), covers and backgrounds for games without them download in the background whenever the console is online.'],
  ['Wi-Fi and Bluetooth', 'Wi-Fi networks with an on-screen keyboard for the password. Bluetooth: pair controllers (they work on the shelf and in games) and headphones or speakers.'],
  ['Copy games over Wi-Fi', 'MENU → Copy games shows an address and a 4-digit code; drop ROM files on that page from any phone or PC and they appear on the shelf by themselves. A second microSD card works too.'],
  ['Online play nearby', 'Play online in a game\'s menu hosts it; Join a game nearby on another console (or a PC running the player) lists it. The game comes from the host; both run in lockstep. NES: the guest is controller 2.'],
  ['RetroAchievements', 'Log in on the console; GB, GBC, NES and GBA games are looked up by ROM hash and their achievements checked every frame, with a banner on each unlock. Softcore, since save states are allowed.'],
  ['The console\'s own things', 'Battery in the corner, volume rocker, MENU + volume for brightness, sleep on the power button, screen off when idle, the stick\'s RGB ring (effect, colour, brightness), mini-HDMI from the kernel, CPU and GPU kept at full clock.'],
  ['Updates from a card', 'Every build also makes an update folder: copy it to the games card, pick System update, restart. Checksums first; the previous system stays on the card for a rollback.'],
  ['PC game ports', 'MENU → Get ports reads PortMaster\'s catalogue (1500+ ports), downloads the one you pick over Wi-Fi with PortMaster\'s runtime, and it appears on the shelf as a PC port. Experimental: each port may or may not run on this OS.'],
  ['Try it before it arrives', 'A simulator with the console\'s buttons around the real shelf: on a PC, on a phone (tap the buttons), or as one offline HTML file that works from a double-click, with a pretend console behind it (sample games, Wi-Fi, ports, stick light). This page exists as an offline file too.'],
  ['Also', 'Stats & achievements of the shelf itself, factory reset from a file, SSH for development, and the web shelf kept as a fallback.'],
];
$('feats').innerHTML = FEATS.map(([t, d]) => `<div><b>${esc(t)}</b><span>${esc(d)}</span></div>`).join('');

const KEYS_SHELF = [['◀ ▶', 'slide along the shelf'], ['L1 / R1', 'jump five games'], ['A', 'open the cartridge: Play / Continue, Start over, Play online, Remove'], ['▼', 'the consoles row: pick one to show only its games'], ['START or MENU', 'the main menu'], ['B', 'back'], ['Volume keys', 'volume; with MENU held, brightness'], ['Power', 'short press: sleep; 5 s: off']];
const KEYS_GAME = [['D-pad, A, B, X, Y, L1, R1, Start, Select', 'the game (A confirms, B cancels, as printed)'], ['MENU (tap)', 'pause menu: resume, save / load state, cheats, scaling, filter, overlay, quit'], ['L2 (hold)', 'rewind, 3x backwards'], ['MENU held + R1 / L1', 'quick save / quick load'], ['R2 (hold)', 'fast-forward, 4×'], ['SELECT + START held 1 s', 'back to the shelf'], ['Volume keys', 'volume; with MENU held, brightness']];
$('keys-shelf').innerHTML = KEYS_SHELF.map(([k, v]) => `<tr><th>${esc(k)}</th><td>${esc(v)}</td></tr>`).join('');
$('keys-game').innerHTML = KEYS_GAME.map(([k, v]) => `<tr><th>${esc(k)}</th><td>${esc(v)}</td></tr>`).join('');

const STATUS = [
  ['done', 'Card image builds automatically on GitHub (about 300 MB)'],
  ['done', 'GPU, joypad and screen drivers checked in every build'],
  ['done', 'Boots into the shelf with the Cartridge boot screen and chime (built, not yet run on the console)'],
  ['done', 'Built-in buttons and stick work as a standard gamepad (tested with a virtual gamepad)'],
  ['done', 'Games from the second card, Wi-Fi from a file, factory reset'],
  ['done', 'Native game player: our cores full screen with sound and saves (tested in CI, not yet on the console)'],
  ['done', 'Wi-Fi settings screen with an on-screen keyboard (tested in the PC simulator)'],
  ['done', 'Battery level, volume keys, brightness (MENU + volume), sleep, screen off when idle'],
  ['done', 'Save states: Continue / Start over, quick save and load in a game (all four cores, tested bit for bit)'],
  ['done', 'System updates from the games card, no reflash (old system kept for rollback)'],
  ['done', 'Native shelf: the same room as the PC (cases with opening lids, consoles row, artwork background, insert animation, pixel fonts), drawn with SDL2 + OpenGL ES, no browser'],
  ['done', 'Covers and backgrounds from SteamGridDB download by themselves when the console is online'],
  ['done', 'Pause menu in games: save/load state, scaling, filter, scanlines / LCD grid, per game'],
  ['done', 'Bluetooth controllers and headphones; copy games over Wi-Fi from any browser; PC game ports folder; stats & achievements'],
  ['done', 'Online play on the local network: host from a game, join from the menu, lockstep with checksums'],
  ['done', 'RetroAchievements: log in on the console, achievements checked every frame in GB / GBC / NES / GBA games, unlock banners'],
  ['done', 'Get ports: built-in PortMaster downloader (catalogue, search, progress, runtime fetched once)'],
  ['done', 'Stick light: the RGB ring (effect, colour, brightness), remembered across boots'],
  ['done', 'Your own .glb console models (the PC app\'s models folder) on the native shelf: read from the card, turned, scaled and textured like on the PC'],
  ['done', 'Rewind (hold L2) and cheats (GameShark, Game Genie, CodeBreaker, raw), with a Cheats screen on the shelf and in the pause menu'],
  ['done', 'Handheld mode: compact 640×480 menus, lighter 3D (no shadows, plain materials, 30 fps idle), CPU/GPU tuning'],
  ['done', 'Simulator for a phone or a PC, plus offline HTML copies of the simulator and this page in the repository'],
  ['done', 'Final image 20261222-904298e built, tested in the cloud (cores, save states, cheat codes, controls, player, online play, achievements engine, shelf render) and downloaded: everything above is in it'],
  ['now', 'First boot on the real console, as soon as it arrives'],
  ['', 'Speed measurements and HDMI out on the console'],
];
$('status').innerHTML = STATUS.map(([c, t]) => `<li class="${c}">${esc(t)}</li>`).join('');

const SPECS = [
  ['Processor', 'Allwinner H700, 4 × Cortex-A53 at 1.5 GHz'], ['Graphics', 'Mali-G31 MP2 (open Panfrost driver)'],
  ['Memory', '1 GB LPDDR4'], ['Screen', '4.0" IPS, 640 × 480, laminated'], ['Storage', '2 microSD slots, no internal memory'],
  ['Wireless', 'Wi-Fi 5 (2.4/5 GHz), Bluetooth 4.2'], ['Video out', 'mini-HDMI'], ['Controls', 'D-pad, A/B/X/Y, L1/R1/L2/R2, Start, Select, Menu, 1 stick'],
  ['Battery', '3200 mAh, about 6 h'], ['Size', 'about 139 × 92 mm, 16 mm thin (thicker at the grip), 216 g'],
];
$('specs').innerHTML = SPECS.map(([k, v]) => `<tr><th>${esc(k)}</th><td>${esc(v)}</td></tr>`).join('');

const SPEED = [['Game Boy / Color', 100], ['NES', 100], ['Game Boy Advance', 100], ['SNES', 100], ['PlayStation', 80], ['Nintendo DS', 45]];
$('speed').innerHTML = SPEED.map(([n, p]) => `<div style="margin:8px 0"><div style="display:flex;justify-content:space-between;font-size:15px"><span>${esc(n)}</span><span style="color:var(--dim)">${p === 100 ? 'full speed' : p >= 70 ? 'most games' : 'light games'}</span></div><div style="height:8px;border-radius:4px;background:var(--line)"><div style="height:8px;border-radius:4px;width:${p}%;background:${p === 100 ? 'var(--acc)' : 'var(--warm)'}"></div></div></div>`).join('');

// ------------------------------------------------------------------ 3D model
// Proportions and layout taken from product photos of the RG40XX V; no logos. Origin = centre of the
// front body, x right, y up, z towards the viewer. The front body is 16 mm thick, the grip on the back
// adds about 6 mm.
const stage = $('stage'), tip = $('tip');
const W = 92, H = 139, D = 16, TOP = H / 2, FZ = D / 2;   // FZ = front surface
const renderer = new THREE.WebGLRenderer({ antialias: true, alpha: true });
renderer.setPixelRatio(Math.min(devicePixelRatio, 2));
renderer.outputEncoding = THREE.sRGBEncoding;
renderer.toneMapping = THREE.ACESFilmicToneMapping;
renderer.toneMappingExposure = 0.9;
renderer.sortObjects = true;
stage.prepend(renderer.domElement);
const scene = new THREE.Scene();
scene.environment = new THREE.PMREMGenerator(renderer).fromScene(new THREE.RoomEnvironment(), 0.04).texture;
const camera = new THREE.PerspectiveCamera(30, 1, 1, 2000);
camera.position.set(120, 60, 320);
const controls = new THREE.OrbitControls(camera, renderer.domElement);
controls.enableDamping = true; controls.minDistance = 140; controls.maxDistance = 600; controls.enablePan = false;
const key = new THREE.DirectionalLight(0xffffff, 0.8); key.position.set(120, 200, 260); scene.add(key);
const rim = new THREE.DirectionalLight(0xffffff, 0.35); rim.position.set(-200, 80, -150); scene.add(rim);

const root = new THREE.Group(); scene.add(root);
const S = (c, o = {}) => new THREE.MeshStandardMaterial(Object.assign({ color: c, roughness: 0.5, metalness: 0 }, o));
const mk = (name, geo, mat, x = 0, y = 0, z = 0, parent = root) => { const m = new THREE.Mesh(geo, mat); m.name = name; m.position.set(x, y, z); parent.add(m); return m; };
// rounded rectangle with its own radius per corner [bottom-left, bottom-right, top-right, top-left]
function rr(w, h, r, cx = 0, cy = 0) {
  const [bl, br, tr, tl] = Array.isArray(r) ? r : [r, r, r, r];
  const s = new THREE.Shape(), x0 = cx - w / 2, x1 = cx + w / 2, y0 = cy - h / 2, y1 = cy + h / 2;
  s.moveTo(x0 + bl, y0); s.lineTo(x1 - br, y0); s.quadraticCurveTo(x1, y0, x1, y0 + br); s.lineTo(x1, y1 - tr);
  s.quadraticCurveTo(x1, y1, x1 - tr, y1); s.lineTo(x0 + tl, y1); s.quadraticCurveTo(x0, y1, x0, y1 - tl);
  s.lineTo(x0, y0 + bl); s.quadraticCurveTo(x0, y0, x0 + bl, y0); return s;
}
// extrusion from z0 to z0 + d; a bevel of b rounds the edges and stays inside the outline
function slab(shapeFn, z0, d, b = 0) {
  const g = new THREE.ExtrudeGeometry(shapeFn(b), { depth: Math.max(0.01, d - 2 * b), bevelEnabled: b > 0, bevelThickness: b, bevelSize: b, bevelSegments: 5, curveSegments: 24 });
  g.translate(0, 0, z0 + b); return g;
}
const cyl = (r, h, seg = 40) => { const g = new THREE.CylinderGeometry(r, r, h, seg); g.rotateX(Math.PI / 2); return g; };
function label(text, w, h, color, px = 64, font = '600') {
  const c = document.createElement('canvas'); c.width = 256; c.height = Math.round(256 * h / w);
  const q = c.getContext('2d'); q.fillStyle = color; q.font = `${font} ${px}px Inter, sans-serif`; q.textAlign = 'center'; q.textBaseline = 'middle';
  q.fillText(text, c.width / 2, c.height / 2 + 2);
  const t = new THREE.CanvasTexture(c); t.encoding = THREE.sRGBEncoding; t.anisotropy = 8;
  return new THREE.MeshBasicMaterial({ map: t, transparent: true, depthWrite: false });
}

// materials that change with the shell colour
const shell = S(0x2e3038, { roughness: 0.18, transparent: true, opacity: 0.72 });
const keys = S(0x15161a, { roughness: 0.25 });
const recess = S(0x24262d, { roughness: 0.4, transparent: true, opacity: 0.85 });
const black = S(0x0d0e11, { roughness: 0.6 }), metal = S(0xaeb3ba, { metalness: 0.85, roughness: 0.3 });
const glass = S(0x040405, { roughness: 0.04, metalness: 0.1 });
const hole = S(0x030304, { roughness: 0.9 });

// ---- body: square top corners, a large round bottom-right corner (held in the right hand)
const outline = (b) => rr(W - 2 * b, H - 2 * b, [5, 20, 4, 4].map((r) => Math.max(1, r - b)));
mk('Shell', slab(outline, -FZ, D, 2.4), shell);
// grip on the back (lower part), with the shoulder buttons on its top edge
const GRIP_TOP = 6, GRIP_D = 6.5;
const gripShape = (b) => rr(W - 6 - 2 * b, TOP + GRIP_TOP - 1 - 2 * b, [5, 18, 3, 3].map((r) => Math.max(1, r - b)), 0, (GRIP_TOP - TOP + 1) / 2);
mk('Shell', slab(gripShape, -FZ - GRIP_D, GRIP_D + 1, 2.2), shell);
[[-1, 'L'], [1, 'R']].forEach(([s, n]) => {
  mk(n + '1 shoulder button', slab((b) => rr(15 - 2 * b, 3.4 - 2 * b, 0.9), 0, 3.2, 0.7).rotateX(-Math.PI / 2), keys, s * 31, GRIP_TOP - 1, -FZ - 1.8);
  mk(n + '2 trigger', slab((b) => rr(15 - 2 * b, 3.4 - 2 * b, 0.9), 0, 3.2, 0.7).rotateX(-Math.PI / 2), keys, s * 31, GRIP_TOP - 1, -FZ - 5.2);
});
[[-38, 62], [38, 62], [-38, -62], [30, -62]].forEach(([x, y]) => mk('Screw', cyl(1.3, 0.6, 16), metal, x, y, -FZ - (y < 0 ? GRIP_D : 0) - 0.05));

// ---- inside, visible through the transparent shell: the board, the battery, the speaker
const inner = new THREE.Group(); root.add(inner);
mk('Main board (Allwinner H700, 1 GB)', new THREE.BoxGeometry(84, 128, 1.2), S(0x1a2621, { roughness: 0.7 }), 0, 0, -1.5, inner);
[[0, 38, 14, 14, 'H700'], [16, 38, 10, 7, ''], [-18, 30, 12, 9, ''], [22, 12, 8, 8, '']].forEach(([x, y, w, h]) =>
  mk('Main board (Allwinner H700, 1 GB)', new THREE.BoxGeometry(w, h, 1.4), S(0x101113, { roughness: 0.5 }), x, y, -0.4, inner));
mk('Battery (3200 mAh)', new THREE.BoxGeometry(70, 52, 6), S(0x2b2d33, { roughness: 0.6 }), 0, -36, -FZ - 2, inner);
mk('Speaker', cyl(8, 3), S(0x1b1c20, { roughness: 0.4 }), 30, -50, 2.5, inner);

// ---- screen: glass across the top, the 4" 640 x 480 panel inside it
const GLASS_H = 67, GY = TOP - 2 - GLASS_H / 2;
mk('Screen glass', slab((b) => rr(W - 4 - 2 * b, GLASS_H - 2 * b, 2.5), FZ - 0.3, 0.9, 0.3), glass, 0, GY, 0);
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
  const screenMat = new THREE.MeshBasicMaterial({ map: tex, toneMapped: false });
  mk('Screen: the native Cartridge Shelf (4" IPS, 640 × 480)', new THREE.PlaneGeometry(81.3, 61), screenMat, 0, GY + 0.5, FZ + 0.62);
  // a real frame of the native shelf (screen.png, rendered by the program itself) replaces the drawing once loaded
  new THREE.TextureLoader().load('screen.png', (t) => { t.encoding = THREE.sRGBEncoding; t.anisotropy = 8; screenMat.map = t; screenMat.needsUpdate = true; });
}

// ---- controls (positions in mm from the top edge, measured on the photos)
const Y = (fromTop) => TOP - fromTop;
const DP = [-24, Y(86)], ABXY = [24, Y(86)], STICK = [-22, Y(116)];
// round wells around the D-pad and the face buttons
for (const [x, y] of [DP, ABXY]) {
  const t = new THREE.TorusGeometry(13.2, 0.7, 10, 60); mk('Shell', t, recess, x, y, FZ + 0.05);
}
{ // D-pad
  const [cx, cy] = DP, a = 3.6, L = 10.5;
  const cross = (b) => { const s = new THREE.Shape(), A = a - b, M = L - b;
    s.moveTo(-A, M); s.lineTo(A, M); s.lineTo(A, A); s.lineTo(M, A); s.lineTo(M, -A); s.lineTo(A, -A); s.lineTo(A, -M); s.lineTo(-A, -M);
    s.lineTo(-A, -A); s.lineTo(-M, -A); s.lineTo(-M, A); s.lineTo(-A, A); s.lineTo(-A, M); return s; };
  mk('D-pad', slab(cross, FZ - 0.5, 2.6, 0.5), keys, cx, cy, 0);
  mk('D-pad', new THREE.SphereGeometry(2.2, 24, 12, 0, Math.PI * 2, 0, Math.PI / 2).rotateX(Math.PI / 2).scale(1, 1, -0.25), recess, cx, cy, FZ + 2.15);
}
const LETTERS = { smoke: { X: '#3b7bff', A: '#ff4b3e', B: '#ffcc1a', Y: '#2fd27a' }, white: { X: '#9aa0a8', A: '#9aa0a8', B: '#9aa0a8', Y: '#9aa0a8' }, blue: { X: '#c9ccff', A: '#c9ccff', B: '#c9ccff', Y: '#c9ccff' } };
const faceLabels = {};
[['X', 0, 7.6], ['A', 7.6, 0], ['B', 0, -7.6], ['Y', -7.6, 0]].forEach(([n, dx, dy]) => {
  const g = new THREE.CylinderGeometry(3.9, 4.1, 2.4, 40); g.rotateX(Math.PI / 2);
  const m = mk(n + ' button', g, keys, ABXY[0] + dx, ABXY[1] + dy, FZ + 0.9);
  const l = mk(n + ' button', new THREE.PlaneGeometry(6, 6), label(n, 6, 6, LETTERS.smoke[n], 150), ABXY[0] + dx, ABXY[1] + dy, FZ + 2.12);
  faceLabels[n] = l;
});
mk('Menu button', cyl(2.6, 1.8), keys, 0, Y(80), FZ + 0.6);
[['Select button', -6.5, 'SELECT'], ['Start button', 6.5, 'START']].forEach(([n, x, t]) => {
  const m = mk(n, slab((b) => rr(7.5 - 2 * b, 2.8 - 2 * b, 1.4 - b), FZ - 0.3, 1.6, 0.35), keys, x, Y(94), 0);
  m.rotation.z = 0.5; m.position.set(x, Y(94), 0);
  const l = mk(n, new THREE.PlaneGeometry(10, 2.5), label(t, 10, 2.5, '#8d929b', 70, '500'), x - 0.8, Y(98.4), FZ + 0.02);
  l.rotation.z = 0.5; l.userData.print = true;
});
{ // analog stick in a round well, with its RGB light ring
  const [x, y] = STICK;
  mk('Shell', new THREE.TorusGeometry(11.2, 0.8, 10, 60), recess, x, y, FZ + 0.05);
  var ring = mk('Stick light (RGB ring: effect, colour and brightness from the shelf\'s menu)', new THREE.TorusGeometry(9.6, 0.9, 14, 72), S(0x000000, { emissive: 0x5dcaa5, emissiveIntensity: 1.6, roughness: 0.3, transparent: true, opacity: 0.95 }), x, y, FZ + 0.3);
  var glow = new THREE.PointLight(0x5dcaa5, 0, 40, 2); glow.position.set(x, y, FZ + 4); root.add(glow);
  mk('Analog stick', cyl(4.2, 5), black, x, y, FZ + 2);
  mk('Analog stick', cyl(7.8, 2.2), keys, x, y, FZ + 5);
  mk('Analog stick', new THREE.TorusGeometry(7.2, 0.9, 12, 48), keys, x, y, FZ + 6.1);
}
// speaker: slanted slots in the bottom-right corner
for (let i = 0; i < 6; i++) {
  const g = new THREE.PlaneGeometry(1.1, 10); const m = mk('Speaker', g, hole, 25 + i * 2.6, Y(119) + i * 0.0, FZ + 0.03);
  m.rotation.z = 0.45;
}
// right edge: volume and power; left edge: the two microSD slots; bottom: ports
const side = (name, len, y, x, mat = keys, depth = 1.6) => {
  const m = mk(name, slab((b) => rr(2.4 - 2 * b, len - 2 * b, 1.1 - b), 0, depth, 0.4), mat, x, y, 0);
  m.rotation.y = x > 0 ? Math.PI / 2 : -Math.PI / 2; return m;
};
side('Volume +', 6, Y(16), W / 2 - 0.4); side('Volume −', 6, Y(25), W / 2 - 0.4); side('Power button', 7, Y(90), W / 2 - 0.4);
[['microSD TF1: Cartridge Shelf OS', Y(84)], ['microSD TF2: your games', Y(96)]].forEach(([n, y]) => {
  const g = new THREE.PlaneGeometry(1.6, 12); g.rotateY(-Math.PI / 2); mk(n, g, hole, -W / 2 - 0.05, y, -1);
});
[['USB-C (charging, data)', 6, 9, 3.2], ['mini-HDMI (TV out)', -12, 11, 3.6], ['Headphone jack', -30, 4, 4]].forEach(([n, x, w, h]) => {
  const g = new THREE.PlaneGeometry(w, h); g.rotateX(Math.PI / 2); mk(n, g, hole, x, -TOP - 0.05, -1);
});
root.rotation.x = -0.1;

// colours of the three models sold
const COLORS = [
  { name: 'Transparent black', swatch: '#3a3c44', shell: 0x15161a, op: 0.8, rough: 0.18, metal: 0, keys: 0x15161a, rec: 0x24262d, letters: 'smoke', inner: true, ring: true, env: 0.12 },
  { name: 'White', swatch: '#efede8', shell: 0xefede8, op: 1, rough: 0.45, metal: 0, keys: 0xf6f6f4, rec: 0xdedcd6, letters: 'white', inner: false, ring: false, env: 1 },
  { name: 'Indigo blue', swatch: '#3d40c8', shell: 0x15178f, op: 1, rough: 0.35, metal: 0.1, keys: 0x1a1ca0, rec: 0x101270, letters: 'blue', inner: false, ring: true, env: 0.3 },
];
function paint(c) {
  shell.color.setHex(c.shell); shell.opacity = c.op; shell.transparent = c.op < 1; shell.roughness = c.rough; shell.metalness = c.metal;
  keys.color.setHex(c.keys); recess.color.setHex(c.rec);
  for (const m of [shell, keys, recess]) m.envMapIntensity = c.env;
  for (const n in faceLabels) { const old = faceLabels[n].material; faceLabels[n].material = label(n, 6, 6, LETTERS[c.letters][n], 150); old.map.dispose(); old.dispose(); }
  inner.visible = c.inner;
  shell.needsUpdate = true;
}
// the stick light, the same choices as the console's MENU → Stick light
const LED_MODES = [['off', 'Off'], ['solid', 'Solid'], ['breathe', 'Breathe'], ['rainbow', 'Rainbow']];
const LED_COLORS = [['#20b4ff', 'Sky blue'], ['#ff2bd6', 'Pink'], ['#ff3030', 'Red'], ['#ff9a00', 'Orange'], ['#ffe600', 'Yellow'], ['#2bff5a', 'Green'], ['#8a4dff', 'Purple'], ['#ffffff', 'White']];
const led = { mode: 'rainbow', color: '#20b4ff' };
$('led-modes').innerHTML = LED_MODES.map(([k, n]) => `<button type="button" data-k="${k}" aria-pressed="${k === led.mode}">${n}</button>`).join('');
$('led-colors').innerHTML = LED_COLORS.map(([k, n]) => `<button type="button" data-k="${k}" aria-pressed="${k === led.color}" title="${n}" aria-label="${n}"><i style="background:${k};--glow:${k}"></i></button>`).join('');
for (const id of ['led-modes', 'led-colors']) $(id).addEventListener('click', (e) => {
  const b = e.target.closest('button'); if (!b) return;
  led[id === 'led-modes' ? 'mode' : 'color'] = b.dataset.k;
  if (id === 'led-colors' && (led.mode === 'off' || led.mode === 'rainbow')) { led.mode = 'solid'; for (const x of $('led-modes').children) x.setAttribute('aria-pressed', x.dataset.k === 'solid'); }
  for (const x of $(id).children) x.setAttribute('aria-pressed', x === b);
});
$('colors').innerHTML = COLORS.map((c, i) => `<button type="button" data-i="${i}" aria-pressed="${i === 0}"><i style="background:${c.swatch}"></i>${esc(c.name)}</button>`).join('');
$('colors').addEventListener('click', (e) => {
  const b = e.target.closest('button'); if (!b) return;
  paint(COLORS[+b.dataset.i]);
  for (const x of $('colors').children) x.setAttribute('aria-pressed', x === b);
});
paint(COLORS[0]);

// hover names
const ray = new THREE.Raycaster(), mouse = new THREE.Vector2();
renderer.domElement.addEventListener('pointermove', (e) => {
  const r = renderer.domElement.getBoundingClientRect();
  mouse.set(((e.clientX - r.left) / r.width) * 2 - 1, -((e.clientY - r.top) / r.height) * 2 + 1);
  ray.setFromCamera(mouse, camera);
  const hit = ray.intersectObjects(root.children, true).find((h) => h.object.visible && h.object.parent.visible && !h.object.userData.print);
  if (hit && hit.object.name !== 'Shell') { tip.textContent = hit.object.name; tip.style.display = 'block'; tip.style.left = (e.clientX - r.left + 14) + 'px'; tip.style.top = (e.clientY - r.top + 10) + 'px'; }
  else tip.style.display = 'none';
});
renderer.domElement.addEventListener('pointerleave', () => { tip.style.display = 'none'; });

function size() { const w = stage.clientWidth, h = stage.clientHeight; renderer.setSize(w, h, false); camera.aspect = w / h; camera.updateProjectionMatrix(); }
const ro = new ResizeObserver(size); ro.observe(stage); size();
const still = matchMedia('(prefers-reduced-motion: reduce)').matches;
let idle = 0, tick = 0; controls.addEventListener('start', () => { idle = -1; });
const hue = new THREE.Color();
renderer.setAnimationLoop(() => {
  tick += 1;
  if (!still && idle >= 0) { idle += 1; if (idle > 30) root.rotation.y = Math.sin(idle / 240) * 0.5; }
  if (led.mode === 'off') { ring.material.emissive.setHex(0xffffff); ring.material.emissiveIntensity = 0.12; glow.intensity = 0; }
  else {
    if (led.mode === 'rainbow') hue.setHSL(still ? 0.45 : (tick / 400) % 1, 0.85, 0.55); else hue.set(led.color);
    const k = led.mode === 'breathe' && !still ? 0.3 + 0.7 * (0.5 + 0.5 * Math.sin(tick / 45)) : 1;
    ring.material.emissive.copy(hue); ring.material.emissiveIntensity = 1.8 * k;
    glow.color.copy(hue); glow.intensity = 60 * k;
  }
  controls.update(); renderer.render(scene, camera);
});
}
