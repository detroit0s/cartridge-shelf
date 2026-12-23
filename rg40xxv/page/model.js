// Cartridge Shelf OS on the RG35XX Pro: page content and the 3D model (Three.js r128). Units = mm.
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
  ['The console\'s own things', 'Battery in the corner, volume rocker, MENU + volume for brightness, sleep on the power button, screen off when idle, the stick\'s RGB ring on consoles that have one (effect, colour, brightness; the RG35XX Pro\'s sticks are unlit), mini-HDMI from the kernel, CPU and GPU kept at full clock.'],
  ['Updates from a card', 'Every build also makes an update folder: copy it to the games card, pick System update, restart. Checksums first; the previous system stays on the card for a rollback.'],
  ['PC game ports', 'MENU → Get ports reads PortMaster\'s catalogue (1500+ ports), downloads the one you pick over Wi-Fi with PortMaster\'s runtime, and it appears on the shelf as a PC port. Experimental: each port may or may not run on this OS.'],
  ['Try it before it arrives', 'A simulator with the RG35XX Pro\'s buttons and two sticks around the real shelf: on a PC, on a phone (tap the buttons), or as one offline HTML file that works from a double-click, with a pretend console behind it (sample games, Wi-Fi, ports, cheats). This page exists as an offline file too.'],
  ['Link cable over Wi-Fi', 'Host a link cable from a Game Boy game; a friend joins with their own game. Both Game Boys run on both consoles with the cable emulated between them, in step over Wi-Fi: trades, battles and two-player games, each side keeping its own save. The PC app can be one end.'],
  ['Sync saves with the PC', 'One device shows an address and a code, the other connects: saves, states, cheats and button maps go both ways, newer wins. Play on the PC, continue on the console.'],
  ['DS stylus, buttons, turbo, patches', 'The right stick is the DS stylus (R3 taps). Pause menu → Buttons remaps any button and makes it turbo, per game. An .ips or .bps next to a game patches it in memory. At 3% battery the game saves itself and closes.'],
  ['Screenshots, manuals, cheats online', 'MENU + X takes a screenshot; they show behind the shelf and can be the cover (a game without one shows its latest shot). A .txt or .pdf next to the game is its manual, read in the menu. Cheats are looked up by name in the libretro database.'],
  ['Updates over Wi-Fi, TV, shelf looks', 'System update fetches the latest build from GitHub with a token on the card. With HDMI plugged in the shelf scales to the TV. The plank comes in wood, oak, metal, black or holiday red.'],
  ['On your phone too', 'CartridgeShelf.apk (built on CI from the same branch) is the shelf as an Android app: ROMs in a ROMs folder or on the SD card, phone layout. Its player has caught up with the console\'s: cheats, rewind, turbo buttons, screenshots into the gallery, .ips/.bps patches, manuals, save sync with the console, DS touch screen under your finger, and on-screen controls on the shelf and in games (D-pad, A/B, X/Y, L/R, Start/Select, menu, rewind, fast-forward) that hide when a controller connects, in the shelf\'s style or looking like the game\'s own console (an option in the player). PlayStation, PSP, GameCube and the like open in an emulator app if installed. Console-only: the native player, the stick light, the link cable.'],
  ['Also', 'Stats & achievements of the shelf itself, factory reset from a file, SSH for development, and the web shelf kept as a fallback.'],
];
$('feats').innerHTML = FEATS.map(([t, d]) => `<div><b>${esc(t)}</b><span>${esc(d)}</span></div>`).join('');

const KEYS_SHELF = [['◀ ▶', 'slide along the shelf'], ['L1 / R1', 'jump five games'], ['A', 'open the cartridge: Play / Continue, Start over, Play online, link cable, Cheats, Manual, Screenshots, Remove'], ['▼', 'the consoles row: pick one to show only its games'], ['START or MENU', 'the main menu'], ['B', 'back'], ['Volume keys', 'volume; with MENU held, brightness'], ['Power', 'short press: sleep; 5 s: off']];
const KEYS_GAME = [['D-pad, A, B, X, Y, L1, R1, Start, Select', 'the game (A confirms, B cancels, as printed)'], ['Left stick', 'the D-pad as well, for games that want one; the right stick is free for ports'], ['Right stick + R3', 'DS: the stylus on the bottom screen, R3 taps'], ['MENU (tap)', 'pause menu: resume, save / load state, cheats, buttons (remap, turbo), screenshot, scaling, filter, overlay, quit'], ['L2 (hold)', 'rewind, 3x backwards'], ['MENU held + R1 / L1', 'quick save / quick load'], ['MENU held + X', 'screenshot'], ['R2 (hold)', 'fast-forward, 4×'], ['SELECT + START held 1 s', 'back to the shelf'], ['Volume keys', 'volume; with MENU held, brightness']];
$('keys-shelf').innerHTML = KEYS_SHELF.map(([k, v]) => `<tr><th>${esc(k)}</th><td>${esc(v)}</td></tr>`).join('');
$('keys-game').innerHTML = KEYS_GAME.map(([k, v]) => `<tr><th>${esc(k)}</th><td>${esc(v)}</td></tr>`).join('');
const KEYS_TOUCH = [['Shelf: L · MENU · R, D-pad, A, B', 'the same as the console\'s buttons; the shelf sits above the pad in portrait, the pad lies around it in landscape'], ['Game: ◀◀ · MENU · ▶▶, D-pad, A, B (+ X, Y on DS), L, R (GBA, DS), SELECT, START', 'rewind, pause menu and fast-forward on the top row; fingers slide between buttons, short taps count, a tiny vibration on each press'], ['Options → On-screen controls', 'Shelf style, or Like the original console: grey Game Boy with magenta A/B, purple Color, grey NES with red buttons, indigo Advance, white DS'], ['A controller connects', 'the touch pad hides by itself (Bluetooth or USB-C)'], ['DS', 'the bottom screen is touched directly; the pad is for the buttons']];
$('keys-touch').innerHTML = KEYS_TOUCH.map(([k, v]) => `<tr><th>${esc(k)}</th><td>${esc(v)}</td></tr>`).join('');

const STATUS = [
  ['done', 'Card image builds automatically on GitHub (about 300 MB)'],
  ['done', 'GPU, joypad and screen drivers checked in every build'],
  ['done', 'Boots into the shelf with the Cartridge boot screen and chime (built, not yet run on the console)'],
  ['done', 'Built-in buttons and sticks work as a standard gamepad (tested with a virtual gamepad; the Pro\'s tree declares four stick axes)'],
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
  ['done', 'Stick light: the RGB ring (effect, colour, brightness), remembered across boots; for the RG40XX V, the Pro\'s sticks have no light'],
  ['done', 'Your own .glb console models (the PC app\'s models folder) on the native shelf: read from the card, turned, scaled and textured like on the PC'],
  ['done', 'Rewind (hold L2) and cheats (GameShark, Game Genie, CodeBreaker, raw), with a Cheats screen on the shelf and in the pause menu'],
  ['done', 'Handheld mode: compact 640×480 menus, lighter 3D (no shadows, plain materials, 30 fps idle), CPU/GPU tuning'],
  ['done', 'Simulator for a phone or a PC drawn as the RG35XX Pro (two draggable sticks), plus offline HTML copies of the simulator and this page in the repository'],
  ['done', 'Image 20261222-904298e built, tested in the cloud (cores, save states, cheat codes, controls, player, online play, achievements engine, shelf render): everything above is in it'],
  ['done', 'The console: an RG35XX Pro (same chip and screen resolution as the RG40XX V, ordered for 24 Dec after the V was cancelled). The image is built for it; the RG40XX V stays a build option'],
  ['done', 'This page and the simulator redrawn as the RG35XX Pro from product photos: body, screen, two sticks, side-by-side shoulders, three shell colours'],
  ['done', 'Thirteen more: low-battery save, per-game buttons and turbo, ROM patches, DS stylus, screenshots as covers, cheats from the libretro database, manuals, shelf looks, save sync with the PC, updates over Wi-Fi, link cable over Wi-Fi, TV mode (all tested in the simulator)'],
  ['done', 'Image 20261223-e5290fd for the RG35XX Pro, with everything above (the phone work included), built on CI (Pro device tree, poppler for PDF manuals, all tests green), checksums verified, downloaded and ready to flash. CI now builds the image only for console changes and keeps builds five days'],
  ['done', 'The same shelf as an Android app: CartridgeShelf.apk built on CI from this branch (web shelf + backend in a WebView), installed from the phone, ROMs from a folder or the SD card, emulator apps for the newer consoles'],
  ['done', 'The phone\'s player caught up with the console\'s: cheats, rewind, turbo buttons, screenshots into the gallery, ROM patches, manuals, save sync, DS touch (all tested in the simulator)'],
  ['done', 'Touch controls on the phone: a pad on the shelf (L, MENU, R, D-pad, A, B) and in games (plus rewind, fast-forward, X/Y on DS, L/R, Select/Start), in the shelf\'s style or looking like the game\'s own console, hidden when a controller connects. First try on a phone found the shelf pushed half off the screen; fixed, the APK rebuilt from e5290fd'],
  ['done', 'GitHub Actions storage cleaned up after the 2 GB alert: 211 old build artifacts deleted, the image built only for console changes from now on, builds kept five days (GitHub recounts usage within 12 hours; until then uploads are refused)'],
  ['now', 'The console is on its way: ordered 22 Dec at JustinGames, handed to PostNL on 23 Dec with the corrected address, expected Thursday 24 Dec between 08:00 and 21:30. First boot as soon as it arrives: the checklist is rg40xxv/FIRST-BOOT.md'],
  ['', 'On the console: speed, HDMI and TV mode, stick calibration (stock firmware snaps the sticks), the battery save at 3%, a real link cable trade between two devices, a PDF manual, the Wi-Fi update with a token. On the phone: a real game through the touch pad, the console-look skins, the DS touch screen, a Bluetooth controller hiding the pad'],
];
$('status').innerHTML = STATUS.map(([c, t]) => `<li class="${c}">${esc(t)}</li>`).join('');

const BOOT_PREP = [
  'Flash cartridge-shelf-rg40xxv.img.xz (build 20261223-e5290fd, downloaded) to the system card with Raspberry Pi Imager or balenaEtcher: 16 GB or more. Keep the stock card as it is, so the stock firmware stays a fallback.',
  'With the flashed card still in the PC, on its CARTRIDGE drive, optional and read once: wifi.txt (network name, then password), sgdb.txt (the SteamGridDB key), authorized_keys (an SSH public key), github.txt (a GitHub token for updates over Wi-Fi).',
  'Games card, FAT32 or exFAT: a few ROMs, ideally one per system (GB, GBC, NES, GBA, DS), and the cartridge-update folder from the same build at its root, for the card update test later.',
  'Charge the console first; the stock firmware boots once to check the hardware works at all.',
];
const BOOT_STEPS = [
  ['System card in TF1, games card in TF2, hold power', 'Boot screen, then the chime', 'Nothing on screen: swap the slot order; an unlit screen with the charge light on means U-Boot or the kernel did not start (reflash, try another card)'],
  ['First start', 'Longer than later ones: storage grows to fill the card', 'Black for more than 2 minutes: power off, reinsert, try again; still nothing → SSH, or a photo of what the screen shows'],
  ['The shelf', 'The room with the games from the games card, drawn natively', 'A web shelf instead: the native shelf failed and the fallback took over; the log says why'],
  ['D-pad, A, B, MENU', 'Slide, open a cartridge, back, main menu', 'Nothing: the controls bridge did not find the buttons. Sticks only snapping to the edges: calibration, expected'],
  ['Volume rocker; MENU + volume', 'Volume; brightness', ''],
  ['A Game Boy game', 'Full screen, sound, 60 fps', 'Slow or choppy: the speed check over SSH (cartridge-play --bench 600)'],
  ['MENU in the game', 'Pause menu: save state, cheats, buttons, scaling…', ''],
  ['SELECT + START held 1 s', 'Back to the shelf, Continue offered', ''],
  ['Power button, short press', 'Sleep; press again to wake', ''],
];
const BOOT_LATER = [
  'Wi-Fi: MENU → Wi-Fi (or wifi.txt); covers then appear by themselves if sgdb.txt was given.',
  'Battery percentage in the corner; let it reach 3% once in a game to see the automatic save.',
  'Save states, rewind (hold L2), fast-forward (hold R2), cheats, a screenshot (MENU + X), a manual.',
  'DS: a game, the right stick as the stylus, R3 taps.',
  'Bluetooth: a controller, then headphones.',
  'mini-HDMI to a TV: the shelf scales to it.',
  'Card update: MENU → System update with cartridge-update on the games card; then the rollback.',
  'Wi-Fi update with github.txt; copy games over Wi-Fi from the phone; Sync saves with the phone app.',
  'Online play and the link cable need a second device: the PC app or the phone is the other end.',
  'Over SSH (ssh root@ the address in MENU → Wi-Fi): systemctl status cartridge-shelf cartridge-kiosk; journalctl -u cartridge-shelf -u cartridge-kiosk -b. A factory reset is an empty file reset-system on CARTRIDGE.',
];
$('boot-prep').innerHTML = BOOT_PREP.map(t => `<li>${esc(t)}</li>`).join('');
$('boot-later').innerHTML = BOOT_LATER.map(t => `<li>${esc(t)}</li>`).join('');
$('boot-steps').innerHTML = '<tr><th>Step</th><th>Expect</th><th>If not</th></tr>' + BOOT_STEPS.map(([a, b, c]) => `<tr><th>${esc(a)}</th><td>${esc(b)}</td><td>${esc(c)}</td></tr>`).join('');

const SPECS = [
  ['Processor', 'Allwinner H700, 4 × Cortex-A53 at 1.5 GHz'], ['Graphics', 'Mali-G31 MP2 (open Panfrost driver)'],
  ['Memory', '1 GB LPDDR4'], ['Screen', '3.5" IPS, 640 × 480, laminated'], ['Storage', '2 microSD slots, no internal memory'],
  ['Wireless', 'Wi-Fi 5 (2.4/5 GHz), Bluetooth 4.2'], ['Video out', 'mini-HDMI'], ['Controls', 'D-pad, A/B/X/Y, L1/R1/L2/R2, Start, Select, Menu, 2 sticks (unlit), vibration'],
  ['Battery', '3200 mAh, about 7 h'], ['Size', '128 × 81 × 22 mm (a Game Boy Color footprint), 191 g'], ['Colours', 'Transparent teal, white, black'],
];
$('specs').innerHTML = SPECS.map(([k, v]) => `<tr><th>${esc(k)}</th><td>${esc(v)}</td></tr>`).join('');

const SPEED = [['Game Boy / Color', 100], ['NES', 100], ['Game Boy Advance', 100], ['SNES', 100], ['PlayStation', 80], ['Nintendo DS', 45]];
$('speed').innerHTML = SPEED.map(([n, p]) => `<div style="margin:8px 0"><div style="display:flex;justify-content:space-between;font-size:15px"><span>${esc(n)}</span><span style="color:var(--dim)">${p === 100 ? 'full speed' : p >= 70 ? 'most games' : 'light games'}</span></div><div style="height:8px;border-radius:4px;background:var(--line)"><div style="height:8px;border-radius:4px;width:${p}%;background:${p === 100 ? 'var(--acc)' : 'var(--warm)'}"></div></div></div>`).join('');

// ------------------------------------------------------------------ 3D model
// Proportions and layout taken from product photos of the RG35XX Pro (128 × 81 × 22 mm); no logos.
// Origin = centre of the front body, x right, y up, z towards the viewer. The front body is 16 mm
// thick, the grip on the lower half of the back adds 6 mm.
const stage = $('stage'), tip = $('tip');
const W = 81, H = 128, D = 16, TOP = H / 2, FZ = D / 2;   // FZ = front surface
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

// ---- body: square top corners, round bottom corners (a Game Boy Color footprint)
const outline = (b) => rr(W - 2 * b, H - 2 * b, [9, 9, 4, 4].map((r) => Math.max(1, r - b)));
mk('Shell', slab(outline, -FZ, D, 2.4), shell);
// grip on the lower half of the back, with the shoulder buttons side by side on its top edge
const GRIP_TOP = 0, GRIP_D = 6;
const gripShape = (b) => rr(W - 6 - 2 * b, TOP + GRIP_TOP - 1 - 2 * b, [8, 8, 3, 3].map((r) => Math.max(1, r - b)), 0, (GRIP_TOP - TOP + 1) / 2);
mk('Shell', slab(gripShape, -FZ - GRIP_D, GRIP_D + 1, 2.2), shell);
[['L2 trigger', -30], ['L1 shoulder button', -18], ['R1 shoulder button', 18], ['R2 trigger', 30]].forEach(([n, x]) =>
  mk(n, slab((b) => rr(10.5 - 2 * b, 3.4 - 2 * b, 0.9), 0, 3.2, 0.7).rotateX(-Math.PI / 2), keys, x, GRIP_TOP - 1, -FZ - 3));
[[-34, 57], [34, 57], [-34, -57], [34, -57]].forEach(([x, y]) => mk('Screw', cyl(1.3, 0.6, 16), metal, x, y, -FZ - (y < 0 ? GRIP_D : 0) - 0.05));

// ---- inside, visible through the transparent shell: the board, the battery, the speaker
const inner = new THREE.Group(); root.add(inner);
mk('Main board (Allwinner H700, 1 GB)', new THREE.BoxGeometry(74, 118, 1.2), S(0x1a2621, { roughness: 0.7 }), 0, 0, -1.5, inner);
[[0, 30, 14, 14, 'H700'], [16, 30, 10, 7, ''], [-18, 22, 12, 9, ''], [22, 6, 8, 8, '']].forEach(([x, y, w, h]) =>
  mk('Main board (Allwinner H700, 1 GB)', new THREE.BoxGeometry(w, h, 1.4), S(0x101113, { roughness: 0.5 }), x, y, -0.4, inner));
mk('Battery (3200 mAh)', new THREE.BoxGeometry(62, 46, 6), S(0x2b2d33, { roughness: 0.6 }), 0, -34, -FZ - 2, inner);
mk('Speaker', cyl(7, 3), S(0x1b1c20, { roughness: 0.4 }), 27, -50, 2.5, inner);

// ---- screen: glass across the top, the 3.5" 640 x 480 panel inside it
const GLASS_H = 62, GY = TOP - 1.5 - GLASS_H / 2;
mk('Screen glass', slab((b) => rr(W - 3 - 2 * b, GLASS_H - 2 * b, 2.5), FZ - 0.3, 0.9, 0.3), glass, 0, GY, 0);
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
  mk('Screen: the native Cartridge Shelf (3.5" IPS, 640 × 480)', new THREE.PlaneGeometry(71, 53.25), screenMat, 0, GY + 0.5, FZ + 0.62);
  // a real frame of the native shelf (screen.png, rendered by the program itself) replaces the drawing once loaded
  new THREE.TextureLoader().load('screen.png', (t) => { t.encoding = THREE.sRGBEncoding; t.anisotropy = 8; screenMat.map = t; screenMat.needsUpdate = true; });
}

// ---- controls (positions in mm from the top edge, measured on the photos)
const Y = (fromTop) => TOP - fromTop;
const DP = [-22, Y(80)], ABXY = [23, Y(80)], STICKS = [[-21.5, Y(106)], [21.5, Y(106)]];
// round wells around the D-pad and the face buttons
for (const [x, y] of [DP, ABXY]) {
  const t = new THREE.TorusGeometry(12, 0.7, 10, 60); mk('Shell', t, recess, x, y, FZ + 0.05);
}
{ // D-pad
  const [cx, cy] = DP, a = 3.3, L = 9.5;
  const cross = (b) => { const s = new THREE.Shape(), A = a - b, M = L - b;
    s.moveTo(-A, M); s.lineTo(A, M); s.lineTo(A, A); s.lineTo(M, A); s.lineTo(M, -A); s.lineTo(A, -A); s.lineTo(A, -M); s.lineTo(-A, -M);
    s.lineTo(-A, -A); s.lineTo(-M, -A); s.lineTo(-M, A); s.lineTo(-A, A); s.lineTo(-A, M); return s; };
  mk('D-pad', slab(cross, FZ - 0.5, 2.6, 0.5), keys, cx, cy, 0);
  mk('D-pad', new THREE.SphereGeometry(2.2, 24, 12, 0, Math.PI * 2, 0, Math.PI / 2).rotateX(Math.PI / 2).scale(1, 1, -0.25), recess, cx, cy, FZ + 2.15);
}
// the face buttons carry coloured letters on every shell colour sold
const LETTERS = { color: { X: '#3b7bff', A: '#ff4b3e', B: '#ffcc1a', Y: '#2fd27a' } };
const faceLabels = {};
[['X', 0, 7], ['A', 7, 0], ['B', 0, -7], ['Y', -7, 0]].forEach(([n, dx, dy]) => {
  const g = new THREE.CylinderGeometry(3.6, 3.8, 2.4, 40); g.rotateX(Math.PI / 2);
  const m = mk(n + ' button', g, keys, ABXY[0] + dx, ABXY[1] + dy, FZ + 0.9);
  const l = mk(n + ' button', new THREE.PlaneGeometry(5.6, 5.6), label(n, 6, 6, LETTERS.color[n], 150), ABXY[0] + dx, ABXY[1] + dy, FZ + 2.12);
  faceLabels[n] = l;
});
mk('Menu button', cyl(2.4, 1.8), keys, 0, Y(72), FZ + 0.6);
[['Select button', -6.5], ['Start button', 6.5]].forEach(([n, x]) => {
  const m = mk(n, slab((b) => rr(7 - 2 * b, 2.8 - 2 * b, 1.4 - b), FZ - 0.3, 1.6, 0.35), keys, x, Y(91), 0);
  m.rotation.z = 0.5; m.position.set(x, Y(91), 0);
});
// two analog sticks in round wells, under the D-pad and the face buttons (no light ring on this model)
for (const [i, [x, y]] of STICKS.entries()) {
  const n = (i ? 'Right' : 'Left') + ' analog stick';
  mk('Shell', new THREE.TorusGeometry(11, 0.8, 10, 60), recess, x, y, FZ + 0.05);
  mk(n, cyl(10.2, 0.6), black, x, y, FZ + 0.3);
  mk(n, cyl(4.2, 5), black, x, y, FZ + 2);
  mk(n, cyl(7.2, 2.2), keys, x, y, FZ + 5);
  mk(n, new THREE.TorusGeometry(6.6, 0.9, 12, 48), keys, x, y, FZ + 6.1);
}
// speaker: slanted slots in the bottom-right corner
for (let i = 0; i < 5; i++) {
  const g = new THREE.PlaneGeometry(1, 8); const m = mk('Speaker', g, hole, 27 + i * 2.2, Y(121), FZ + 0.03);
  m.rotation.z = 0.45;
}
// left edge: volume rocker (top) and the two microSD slots; right edge: power and reset; top and bottom: ports
const side = (name, len, y, x, mat = keys, depth = 1.6) => {
  const m = mk(name, slab((b) => rr(2.4 - 2 * b, len - 2 * b, 1.1 - b), 0, depth, 0.4), mat, x, y, 0);
  m.rotation.y = x > 0 ? Math.PI / 2 : -Math.PI / 2; return m;
};
side('Volume +', 5, Y(10), -W / 2 + 0.4); side('Volume −', 5, Y(17), -W / 2 + 0.4);
side('Power button', 6, Y(10), W / 2 - 0.4);
{ const g = new THREE.PlaneGeometry(1.2, 1.2); g.rotateY(Math.PI / 2); mk('Reset (pinhole)', g, hole, W / 2 + 0.05, Y(19), 0); }
[['microSD TF1: Cartridge Shelf OS', Y(78)], ['microSD TF2: your games', Y(90)]].forEach(([n, y]) => {
  const g = new THREE.PlaneGeometry(1.6, 12); g.rotateY(-Math.PI / 2); mk(n, g, hole, -W / 2 - 0.05, y, -1);
});
[['Headphone jack', -24, 4, 4], ['mini-HDMI (TV out)', -10, 7, 3], ['USB-C (OTG: controllers, data)', 12, 9, 3.2], ['Charge light', 27, 1.2, 1.2], ['Power light', 31, 1.2, 1.2]].forEach(([n, x, w, h]) => {
  const g = new THREE.PlaneGeometry(w, h); g.rotateX(-Math.PI / 2); mk(n, g, hole, x, TOP + 0.05, -1);
});
{ const g = new THREE.PlaneGeometry(9, 3.2); g.rotateX(Math.PI / 2); mk('USB-C (charging)', g, hole, 0, -TOP - 0.05, -1); }
root.rotation.x = -0.1;

// colours of the three models sold
const COLORS = [
  { name: 'Transparent teal', swatch: '#1c8f84', shell: 0x0d6b63, op: 0.78, rough: 0.18, metal: 0, keys: 0x101418, rec: 0x0a5048, letters: 'color', inner: true, env: 0.2 },
  { name: 'White', swatch: '#efede8', shell: 0xefede8, op: 1, rough: 0.45, metal: 0, keys: 0xf6f6f4, rec: 0xdedcd6, letters: 'color', inner: false, env: 1 },
  { name: 'Black', swatch: '#1b1c20', shell: 0x15161a, op: 1, rough: 0.4, metal: 0, keys: 0x101113, rec: 0x24262d, letters: 'color', inner: false, env: 0.25 },
];
function paint(c) {
  shell.color.setHex(c.shell); shell.opacity = c.op; shell.transparent = c.op < 1; shell.roughness = c.rough; shell.metalness = c.metal;
  keys.color.setHex(c.keys); recess.color.setHex(c.rec);
  for (const m of [shell, keys, recess]) m.envMapIntensity = c.env;
  for (const n in faceLabels) { const old = faceLabels[n].material; faceLabels[n].material = label(n, 6, 6, LETTERS[c.letters][n], 150); old.map.dispose(); old.dispose(); }
  inner.visible = c.inner;
  shell.needsUpdate = true;
}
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
let idle = 0; controls.addEventListener('start', () => { idle = -1; });
renderer.setAnimationLoop(() => {
  if (!still && idle >= 0) { idle += 1; if (idle > 30) root.rotation.y = Math.sin(idle / 240) * 0.5; }
  controls.update(); renderer.render(scene, camera);
});
}
