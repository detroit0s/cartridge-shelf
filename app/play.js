// Cartridge Shelf player: runs the built-in Game Boy / Color, NES and GBA cores (cores/ -> WebAssembly)
// and adds the comfort features: pause menu, save states, resume, screen / sound / control options.
import { powerOn } from '/poweron.js';
import { NetLink } from '/netplay.js';

const q = new URLSearchParams(location.search);
const SYSTEM = q.get('system');            // gb | gbc | nes | gba
const ROM_URL = q.get('rom');
const GAME_ID = q.get('id');
const TOKEN = q.get('token');
const NAME = q.get('name') || 'game';
const CORE_ID = { gb: 1, gbc: 1, nes: 2, gba: 3, nds: 4, sms: 5, gg: 6, pce: 7, ngp: 8, ws: 9, vb: 10, a26: 11, a78: 12, lynx: 13, md: 14, snes: 15, sfc: 15 }[SYSTEM];
const DS = SYSTEM === 'nds';
const ON_CONSOLE = (() => { try { return !!parent.__console; } catch { return false; } })(); // Raspberry Pi build
// console simulator: run this many times slower, like a Raspberry Pi CM5 would (0 = full speed)
const PI_SPEED = (() => { try { return +parent.__piSpeed || 0; } catch { return 0; } })();
function piWait(t0) {
  if (!PI_SPEED) return;
  const end = performance.now() + (performance.now() - t0) * (PI_SPEED - 1);
  while (performance.now() < end) { /* the Pi would still be busy */ }
}
if (DS) document.body.classList.add('ds'); // the mouse is the stylus: keep it visible
const BTN = { A: 1, B: 2, SELECT: 4, START: 8, RIGHT: 16, LEFT: 32, UP: 64, DOWN: 128, R: 256, L: 512, X: 1024, Y: 2048 };
const $ = (s) => document.querySelector(s);

// ======================================================================= settings
const ACTIONS = [
  ['UP', 'Up'], ['DOWN', 'Down'], ['LEFT', 'Left'], ['RIGHT', 'Right'],
  ['A', 'A button'], ['B', 'B button'], ['X', 'X button'], ['Y', 'Y button'], ['START', 'Start'], ['SELECT', 'Select'],
  ['L', 'L shoulder'], ['R', 'R shoulder'],
  ['MIC', 'Blow into the microphone (hold)'], ['LID', 'Close / open the lid'], ['SWAPSCR', 'Swap screens'],
  ['FF', 'Fast-forward'], ['REWIND', 'Rewind (hold)'], ['MENU', 'Open menu'], ['QSAVE', 'Quick save state'], ['QLOAD', 'Quick load state'], ['SHOT', 'Screenshot'],
].filter(([a]) => {
  if (['X', 'Y', 'MIC', 'LID', 'SWAPSCR'].includes(a)) return DS;
  if (a === 'L' || a === 'R') return DS || SYSTEM === 'gba';
  return true;
});
const GAME_BTNS = ['UP', 'DOWN', 'LEFT', 'RIGHT', 'A', 'B', 'START', 'SELECT', 'L', 'R', 'X', 'Y'];
const DEFAULT_KEYS = {
  UP: ['ArrowUp'], DOWN: ['ArrowDown'], LEFT: ['ArrowLeft'], RIGHT: ['ArrowRight'],
  A: ['KeyX'], B: ['KeyZ'], START: ['Enter'], SELECT: ['Backspace', 'ShiftRight'],
  L: DS ? ['KeyQ'] : ['KeyA'], R: DS ? ['KeyW'] : ['KeyS'], X: ['KeyS'], Y: ['KeyA'],
  MIC: ['KeyM'], LID: ['KeyC'], SWAPSCR: ['F2'],
  FF: ['Tab'], REWIND: ['Backquote'], MENU: ['Escape'], QSAVE: ['F5'], QLOAD: ['F8'], SHOT: ['F12'],
};
// standard gamepad layout; face buttons by position, so Nintendo-style A is the right button
const DEFAULT_PAD = {
  UP: [12], DOWN: [13], LEFT: [14], RIGHT: [15],
  A: DS ? [1] : [1, 3], B: DS ? [0] : [0, 2], X: [3], Y: [2], START: [9], SELECT: [8], L: [4], R: [5],
  MIC: [6], LID: [], SWAPSCR: [11],
  FF: [7], REWIND: [6], MENU: [16], QSAVE: [], QLOAD: [], SHOT: [],
};
const DEFAULTS = {
  volume: 80, muted: false, scale: 'fit', smooth: false, filter: 'none', showFps: false,
  ffSpeed: 3, ffMode: 'hold', pauseOnBlur: true, resume: 'ask', slot: 1, bootAnim: true,
  dsLayout: 'stacked', dsSwap: false,
  turbo: {},   // game buttons pressed every other frame while held, e.g. { A: true }
  padSkin: 'shelf',   // on-screen controls (Android): 'shelf' or 'console' (styled like the game's console)
};
let S = structuredClone(DEFAULTS);
let KEYS = structuredClone(DEFAULT_KEYS);
let PAD = structuredClone(DEFAULT_PAD);

const storeUrl = (area, name) => `/store/${TOKEN}/${area}/${name}`;
async function storeGet(area, name) {
  const r = await fetch(storeUrl(area, name), { cache: 'no-store' });
  return r.ok ? r : null;
}
async function storePut(area, name, body) {
  const r = await fetch(storeUrl(area, name), { method: 'POST', body });
  if (!r.ok) throw new Error('Could not write to the disk');
}
const api = (name, body) => fetch('/api/' + name, {
  method: 'POST', headers: { 'Content-Type': 'application/json', 'X-Launcher-Token': TOKEN }, body: JSON.stringify(body || {}),
}).then((r) => r.json());

async function loadSettings() {
  try {
    const r = await storeGet('player', 'settings.json');
    if (!r) return;
    const d = await r.json();
    Object.assign(S, d.options || {});
    for (const [a] of ACTIONS) {
      if (Array.isArray(d.keys?.[a])) KEYS[a] = d.keys[a];
      if (Array.isArray(d.pad?.[a])) PAD[a] = d.pad[a];
    }
  } catch { /* defaults */ }
}
let saveTimer = 0;
function saveSettings() {
  clearTimeout(saveTimer);
  saveTimer = setTimeout(() => {
    storePut('player', 'settings.json', JSON.stringify({ options: S, keys: KEYS, pad: PAD }, null, 1)).catch(() => {});
  }, 400);
}

// ======================================================================= small UI helpers
let toastTimer = 0;
function toast(text, ms = 2200) {
  const t = $('#toast');
  t.textContent = text;
  t.classList.add('show');
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => t.classList.remove('show'), ms);
}
const tell = (type, extra) => parent.postMessage(Object.assign({ type }, extra || {}), location.origin);
function fallback(reason) {
  console.warn('built-in core unavailable:', reason);
  tell('emu-fallback', { reason });
}
function ago(t) {
  const s = Math.round((Date.now() - t) / 1000);
  if (s < 60) return 'just now';
  const m = Math.round(s / 60);
  if (m < 60) return `${m} min ago`;
  const h = Math.round(m / 60);
  if (h < 48) return `${h} hour${h > 1 ? 's' : ''} ago`;
  return new Date(t).toLocaleDateString();
}
const KEY_NAMES = {
  ArrowUp: '↑', ArrowDown: '↓', ArrowLeft: '←', ArrowRight: '→', Escape: 'Esc', Backspace: 'Backspace',
  ShiftLeft: 'L-Shift', ShiftRight: 'R-Shift', ControlLeft: 'L-Ctrl', ControlRight: 'R-Ctrl', AltLeft: 'Alt', AltRight: 'AltGr',
  Space: 'Space', Enter: 'Enter', Tab: 'Tab',
};
const keyName = (c) => KEY_NAMES[c] || c.replace(/^Key/, '').replace(/^Digit/, '').replace(/^Numpad/, 'Num ');
const PAD_NAMES = ['Bottom (B)', 'Right (A)', 'Left (Y)', 'Top (X)', 'L', 'R', 'ZL', 'ZR', 'Select / −', 'Start / +',
  'L-stick click', 'R-stick click', 'D-pad ↑', 'D-pad ↓', 'D-pad ←', 'D-pad →', 'Home'];
const padName = (i) => PAD_NAMES[i] || `Button ${i}`;

// ======================================================================= emulator core
const canvas = $('#screen');
// what the launcher mirrors onto the 3D console while it zooms in: boot animation, then the game
window.__preview = () => window.__bootCanvas || (running ? canvas : null);
const ctx2d = canvas.getContext('2d');
let ex, romBytes, W, H, FPS, image, coreSig;

const u8 = () => new Uint8Array(ex.memory.buffer);
function copyIn(bytes) {
  const ptr = ex.alloc(bytes.length);
  u8().set(bytes, ptr);
  return ptr;
}
function bootCore() {
  return ex.load(CORE_ID, copyIn(romBytes), romBytes.length);
}
// DS layouts: where the top (0) and bottom (1) screen go on the canvas, in DS pixels
let CW = 0, CH = 0;
function dsPlacement() {
  const [first, second] = S.dsSwap ? [1, 0] : [0, 1];
  switch (S.dsLayout) {
    case 'side': return { w: 512, h: 192, at: { [first]: [0, 0], [second]: [256, 0] } };
    case 'single': return { w: 256, h: 192, at: { [first]: [0, 0] } };
    default: return { w: 256, h: 384, at: { [first]: [0, 0], [second]: [0, 192] } };
  }
}
function layoutCanvas() {
  if (DS) { const p = dsPlacement(); CW = p.w; CH = p.h; } else { CW = W; CH = H; }
  canvas.width = CW; canvas.height = CH;
  image = ctx2d.createImageData(CW, CH);
}
function draw() {
  const src = new Uint8ClampedArray(ex.memory.buffer, ex.framebuffer(), W * H * 4);
  if (!DS) {
    image.data.set(src);
    ctx2d.putImageData(image, 0, 0);
    return;
  }
  const p = dsPlacement();
  const row = 256 * 4;
  for (const scr of [0, 1]) {
    const at = p.at[scr];
    if (!at) continue;
    for (let y = 0; y < 192; y++) {
      const from = (scr * 192 + y) * row;
      image.data.set(src.subarray(from, from + row), ((at[1] + y) * CW + at[0]) * 4);
    }
  }
  ctx2d.putImageData(image, 0, 0);
}
/** Canvas pixel -> DS touch-screen pixel, or null when outside the bottom screen. */
function toTouch(cx, cy) {
  const at = dsPlacement().at[1];
  if (!at) return null;
  const x = Math.floor(cx - at[0]), y = Math.floor(cy - at[1]);
  return x >= 0 && x < 256 && y >= 0 && y < 192 ? [x, y] : null;
}

// ---------------------------------------------------------------- battery saves (data/saves)
const toHex = (b) => Array.from(b, (x) => x.toString(16).padStart(2, '0')).join('');
const fromHex = (h) => Uint8Array.from(h.match(/../g) || [], (x) => parseInt(x, 16));
let lastSave = '';
function saveBytes() {
  const len = ex.save_len();
  return len ? u8().slice(ex.save_ptr(), ex.save_ptr() + len) : null;
}
async function flushSave() {
  if (net.guestGame) return; // while joined, the cartridge save belongs to the host's game
  const b = saveBytes();
  if (!b) return;
  const hex = toHex(b);
  if (hex === lastSave) return;
  lastSave = hex;
  try { await api('save-write', { id: GAME_ID, data: hex }); } catch (e) { console.warn('save failed', e); }
}

// ---------------------------------------------------------------- save states (data/states)
// A state is the whole WebAssembly memory of the core: every register, RAM and chip state.
const stateFile = (slot, ext) => `${GAME_ID}.s${slot}.${ext}`;
async function gzip(bytes) {
  return new Response(new Blob([bytes]).stream().pipeThrough(new CompressionStream('gzip'))).arrayBuffer();
}
async function gunzip(buf) {
  return new Response(new Blob([buf]).stream().pipeThrough(new DecompressionStream('gzip'))).arrayBuffer();
}
async function readMeta(slot) {
  const r = await storeGet('states', stateFile(slot, 'json')).catch(() => null);
  return r ? r.json().catch(() => null) : null;
}
let busyState = false;
async function saveState(slot, { quiet = false } = {}) {
  if (busyState) return false;
  busyState = true;
  try {
    const snap = makeSnap();
    const thumb = await new Promise((r) => canvas.toBlob(r, 'image/png'));
    const data = await gzip(snap.bytes);
    await storePut('states', stateFile(slot, 'gz'), data);
    if (thumb) await storePut('states', stateFile(slot, 'png'), thumb);
    await storePut('states', stateFile(slot, 'json'), JSON.stringify({ sig: coreSig, time: Date.now(), rp: snap.rp, rl: snap.rl, len: snap.len }));
    if (!quiet) toast(slot === 0 ? 'Progress saved' : `Saved to slot ${slot}`);
    return true;
  } catch (e) {
    toast('Could not save the state: ' + e.message, 4000);
    return false;
  } finally {
    busyState = false;
  }
}
let undoSnap = null;
// The cartridge ROM never changes, so it is left out of states (a DS ROM is 64-128 MB).
function makeSnap() {
  const m = u8();
  const rp = ex.rom_ptr ? ex.rom_ptr() : 0, rl = ex.rom_len ? ex.rom_len() : 0;
  if (!rl) return { bytes: m.slice(), rp: 0, rl: 0, len: m.length };
  const bytes = new Uint8Array(m.length - rl);
  bytes.set(m.subarray(0, rp), 0);
  bytes.set(m.subarray(rp + rl), rp);
  return { bytes, rp, rl, len: m.length };
}
function applySnap(s) {
  const mem = ex.memory;
  const need = s.len - mem.buffer.byteLength;
  if (need > 0) mem.grow(Math.ceil(need / 65536));
  const m = u8();
  if (!s.rl) { m.set(s.bytes); } else {
    m.set(s.bytes.subarray(0, s.rp), 0);
    m.set(s.bytes.subarray(s.rp), s.rp + s.rl);
  }
  clearAudio();
  draw();
}
async function loadState(slot, { quiet = false } = {}) {
  if (busyState) return false;
  if (net.on && !net.host) { toast('Only the host can load a state during online play'); return false; }
  busyState = true;
  try {
    const meta = await readMeta(slot);
    if (!meta) { if (!quiet) toast(`Slot ${slot} is empty`); return false; }
    if (meta.sig !== coreSig) { toast('That state was made by an older version of the emulator and can\'t be loaded', 4500); return false; }
    const r = await storeGet('states', stateFile(slot, 'gz'));
    if (!r) { toast('The state file is missing'); return false; }
    const rp = ex.rom_ptr ? ex.rom_ptr() : 0, rl = ex.rom_len ? ex.rom_len() : 0;
    if ((meta.rl || 0) !== rl || (rl && meta.rp !== rp)) { toast('That state doesn\'t match this cartridge', 4000); return false; }
    const bytes = new Uint8Array(await gunzip(await r.arrayBuffer()));
    undoSnap = makeSnap();
    applySnap({ bytes, rp: meta.rp || 0, rl: meta.rl || 0, len: meta.len || bytes.length });
    if (!quiet) toast(slot === 0 ? 'Continuing where you left off' : `Loaded slot ${slot}`);
    netResync();
    return true;
  } catch (e) {
    toast('Could not load the state: ' + e.message, 4000);
    return false;
  } finally {
    busyState = false;
  }
}

// ---------------------------------------------------------------- screenshots (data/screenshots)
async function screenshot() {
  const blob = await new Promise((r) => canvas.toBlob(r, 'image/png'));
  const safe = NAME.replace(/[^A-Za-z0-9]+/g, '-').replace(/^-|-$/g, '').slice(0, 60) || GAME_ID;
  const d = new Date();
  const stamp = `${d.getFullYear()}${String(d.getMonth() + 1).padStart(2, '0')}${String(d.getDate()).padStart(2, '0')}-` +
    `${String(d.getHours()).padStart(2, '0')}${String(d.getMinutes()).padStart(2, '0')}${String(d.getSeconds()).padStart(2, '0')}`;
  try {
    if (GAME_ID) {
      // the same gallery as the console's player: the shelf lists them and can make one the cover
      const png = await new Promise((r) => { const fr = new FileReader(); fr.onload = () => r(fr.result.split(',')[1]); fr.readAsDataURL(blob); });
      await api('shot-save', { id: GAME_ID, png });
    } else {
      await storePut('screenshots', `${safe}-${stamp}.png`, blob);
    }
    toast('Screenshot saved');
  } catch (e) { toast('Could not save the screenshot'); }
}

// ---------------------------------------------------------------- cheats (the shelf's list, applied by the core)
const CHEAT_SYSTEMS = ['gb', 'gbc', 'nes', 'gba', 'sms', 'gg', 'pce', 'ngp', 'ws', 'vb', 'a26', 'a78', 'lynx', 'md', 'snes'];
let cheats = [];                 // [{ on, name, code }] as the shelf keeps them
let cheatsOn = false;
function applyCheats() {
  if (!ex.cheats_set) return;
  const text = cheats.map((c) => `${c.on ? 'on' : 'off'}|${(c.name || c.code).replace(/\|/g, '/')}|${c.code}`).join('\n');
  const bytes = new TextEncoder().encode(text);
  ex.cheats_set(copyIn(bytes), bytes.length);
  cheatsOn = cheats.some((c) => c.on);
}
async function loadCheats() {
  if (!GAME_ID || !CHEAT_SYSTEMS.includes(SYSTEM)) return;
  try { const st = await api('cheats-list', { id: GAME_ID }); cheats = st.cheats || []; applyCheats(); } catch { cheats = []; }
}
async function saveCheats() {
  try { const st = await api('cheats-set', { id: GAME_ID, cheats }); cheats = st.cheats || cheats; } catch (e) { toast('Could not save the cheats'); }
  applyCheats();
}

// ---------------------------------------------------------------- rewind (a core state every other frame, about 40 MB of them)
const rewind = { buf: [], bytes: 0, cap: 40 << 20, tick: 0 };
function rewindPush() {
  if (!ex.state_save || (++rewind.tick & 1)) return;
  const n = ex.state_save();
  if (!n) return;
  const st = u8().slice(ex.state_ptr(), ex.state_ptr() + n);
  rewind.buf.push(st); rewind.bytes += n;
  while (rewind.bytes > rewind.cap && rewind.buf.length > 1) rewind.bytes -= rewind.buf.shift().length;
}
/** Steps back: two states (four frames) back, one frame forward to draw it, so 3x backwards. */
function rewindStep() {
  if (rewind.buf.length < 2) return false;
  rewind.bytes -= rewind.buf.pop().length;
  const st = rewind.buf.pop(); rewind.bytes -= st.length;
  if (!ex.state_load(copyIn(st), st.length)) return false;
  ex.run_frame();
  if (cheatsOn) ex.cheats_frame();
  return true;
}

// ======================================================================= audio
let audio = null, node = null, gain = null;
async function startAudio() {
  try {
    audio = new AudioContext({ sampleRate: 48000, latencyHint: 'interactive' });
    await audio.audioWorklet.addModule('/play-audio.js');
    node = new AudioWorkletNode(audio, 'ring-player', { outputChannelCount: [2] });
    gain = audio.createGain();
    node.connect(gain).connect(audio.destination);
    applyAudio();
    const resume = () => audio.state !== 'running' && audio.resume();
    addEventListener('keydown', resume);
    addEventListener('pointerdown', resume);
    resume();
  } catch (e) { console.warn('no audio', e); audio = null; }
}
function applyAudio() {
  if (gain) gain.gain.value = S.muted ? 0 : (S.volume / 100) ** 1.5;
}
function clearAudio() {
  if (node) node.port.postMessage('clear');
  ex.audio_fill();
}
function pumpAudio(mute) {
  const n = ex.audio_fill();
  if (!n || !node || mute) return;
  node.port.postMessage(new Float32Array(ex.memory.buffer, ex.audio_ptr(), n).slice());
}

// ======================================================================= video
function applyVideo() {
  // with on-screen controls the screen sits above them: in portrait the pad takes the bottom, in landscape the sides
  const touch = document.body.classList.contains('touch');
  const padH = touch ? $('#tpad').getBoundingClientRect().height : 0;
  const iw = innerWidth, ih = touch && innerHeight > innerWidth ? innerHeight - padH - 12 : innerHeight;
  let w, h, px;
  if (S.scale === 'stretch') {
    w = iw; h = ih; px = Math.min(iw / CW, ih / CH);
  } else {
    const fit = Math.min(iw / CW, ih / CH);
    px = S.scale === 'integer' ? Math.max(1, Math.floor(fit)) : fit;
    w = Math.floor(CW * px); h = Math.floor(CH * px);
  }
  for (const el of [canvas, $('#fx')]) {
    el.style.width = w + 'px';
    el.style.height = h + 'px';
  }
  canvas.classList.toggle('pixel', !S.smooth);
  const fx = $('#fx');
  fx.className = px >= 2 ? S.filter : '';
  fx.style.setProperty('--px', px + 'px');
  fx.style.setProperty('--h1', px / 2 + 'px');
  fx.style.setProperty('--g', Math.max(1, px * 0.18) + 'px');
  $('#fps').style.display = S.showFps || PI_SPEED ? 'block' : 'none';
}

// ======================================================================= DS extras
let lidClosed = false, micOn = false;
// stylus / mic / lid go through one word so online play can send them with the buttons:
// bit 31 pen down, bits 8-15 x, 0-7 y, bit 30 mic, bit 29 lid closed
let touchWord = 0;
const extraWord = () => (touchWord | (micOn ? 1 << 30 : 0) | (lidClosed ? 1 << 29 : 0)) >>> 0;
function setTouch(x, y, down) {
  touchWord = down ? (0x80000000 | (x << 8) | y) >>> 0 : 0;
  if (!net.on) ex.set_touch(x, y, down);
}
let appliedExtra = 0;
function applyExtra(w) {
  if (w === appliedExtra) return;
  const was = appliedExtra;
  appliedExtra = w;
  if ((w & 0x80000000) || (was & 0x80000000)) ex.set_touch((w >> 8) & 255, w & 255, w & 0x80000000 ? 1 : 0);
  if ((w ^ was) & (1 << 30)) ex.set_mic(w & (1 << 30) ? 1 : 0);
  if ((w ^ was) & (1 << 29)) ex.set_lid(w & (1 << 29) ? 1 : 0);
}
function toggleLid() {
  lidClosed = !lidClosed;
  if (!net.on) ex.set_lid(lidClosed ? 1 : 0);
  canvas.style.filter = lidClosed ? 'brightness(0.25)' : '';
  toast(lidClosed ? 'Lid closed (press again to open)' : 'Lid opened');
}
function swapScreens() {
  S.dsSwap = !S.dsSwap;
  saveSettings();
  layoutCanvas();
  applyVideo();
  draw();
}
// the mouse is the stylus on the touch screen
let touching = false;
function touchAt(e) {
  const r = canvas.getBoundingClientRect();
  const cx = (e.clientX - r.left) * CW / r.width, cy = (e.clientY - r.top) * CH / r.height;
  return toTouch(cx, cy);
}
if (DS) {
  canvas.style.cursor = 'crosshair';
  canvas.addEventListener('pointerdown', (e) => {
    if (menuOpen() || !running) return;
    const t = touchAt(e);
    if (!t) return;
    touching = true;
    canvas.setPointerCapture(e.pointerId);
    setTouch(t[0], t[1], 1);
  });
  canvas.addEventListener('pointermove', (e) => {
    if (!touching) return;
    const t = touchAt(e);
    if (t) setTouch(t[0], t[1], 1);
  });
  const lift = () => { if (touching) { touching = false; setTouch(0, 0, 0); } };
  canvas.addEventListener('pointerup', lift);
  canvas.addEventListener('pointercancel', lift);
}

// ======================================================================= input
const heldKeys = new Set();
let ffToggled = false;
let capture = null;           // control being rebound
const boundTo = (map, action, v) => (map[action] || []).includes(v);
const actionsForKey = (code) => ACTIONS.map(([a]) => a).filter((a) => boundTo(KEYS, a, code));

function readPads() {
  const pressed = new Set();
  let ax = 0, ay = 0;
  const pads = [...(navigator.getGamepads ? navigator.getGamepads() : [])].filter((p) => p && p.connected);
  // NES with two controllers: the second one is player 2; otherwise every controller is player 1
  const two = SYSTEM === 'nes' && pads.length >= 2;
  for (const p of two ? pads.slice(0, 1) : pads) {
    p.buttons.forEach((b, i) => { if (b && b.pressed) pressed.add(i); });
    if (Math.abs(p.axes[0] || 0) > Math.abs(ax)) ax = p.axes[0];
    if (Math.abs(p.axes[1] || 0) > Math.abs(ay)) ay = p.axes[1];
  }
  let p2 = 0;
  if (two) {
    const p = pads[1];
    const on = new Set();
    p.buttons.forEach((b, i) => { if (b && b.pressed) on.add(i); });
    for (const a of GAME_BTNS) if ((PAD[a] || []).some((i) => on.has(i))) p2 |= BTN[a];
    if ((p.axes[0] || 0) < -0.5) p2 |= BTN.LEFT;
    if ((p.axes[0] || 0) > 0.5) p2 |= BTN.RIGHT;
    if ((p.axes[1] || 0) < -0.5) p2 |= BTN.UP;
    if ((p.axes[1] || 0) > 0.5) p2 |= BTN.DOWN;
  }
  return { pressed, ax, ay, p2, two };
}

let prevPad = new Set();
let twoPlayers = false;
let prevActions = new Set();
function gameInput(pad) {
  let b = 0;
  const active = new Set();
  for (const [a] of ACTIONS) {
    const on = (KEYS[a] || []).some((k) => heldKeys.has(k)) || (PAD[a] || []).some((i) => pad.pressed.has(i));
    if (on) active.add(a);
  }
  if (pad.ax < -0.5) active.add('LEFT');
  if (pad.ax > 0.5) active.add('RIGHT');
  if (pad.ay < -0.5) active.add('UP');
  if (pad.ay > 0.5) active.add('DOWN');
  for (const a of GAME_BTNS) if (active.has(a) && !(S.turbo[a] && (turboTick & 1))) b |= BTN[a];
  turboTick++;
  if (pad.two !== twoPlayers) { twoPlayers = pad.two; toast(twoPlayers ? 'Controller 2 is player 2' : 'One controller: player 1 only'); }
  b |= (pad.p2 || 0) << 16;
  // edges from the controller (keyboard edges are handled in keydown)
  const padOnly = (a) => (PAD[a] || []).some((i) => pad.pressed.has(i) && !prevPad.has(i));
  if (padOnly('MENU')) openMenu();
  if ((b & (BTN.SELECT | BTN.START)) === (BTN.SELECT | BTN.START) && !(prevActions.has('SELECT') && prevActions.has('START'))) openMenu();
  if (padOnly('QSAVE')) saveState(S.slot);
  if (padOnly('QLOAD')) loadState(S.slot);
  if (padOnly('SHOT')) screenshot();
  if (DS) {
    if (padOnly('LID')) toggleLid();
    if (padOnly('SWAPSCR')) swapScreens();
    const mic = active.has('MIC');
    if (mic !== micOn) { micOn = mic; if (!net.on) ex.set_mic(mic ? 1 : 0); }
  }
  if (S.ffMode === 'toggle' && padOnly('FF')) { ffToggled = !ffToggled; }
  const fast = S.ffMode === 'toggle' ? ffToggled : active.has('FF');
  const back = active.has('REWIND') && !fast;
  prevActions = active;
  return { b, fast, back };
}
let turboTick = 0;

addEventListener('keydown', (e) => {
  if (netPanelOpen()) { if (e.key === 'Escape') { e.preventDefault(); closeNetPanel(true); } return; } // typing a code
  if (e.key === 'F10') { e.preventDefault(); eject(); return; }
  if (capture) { e.preventDefault(); captureKey(e.code); return; }
  if (menuOpen()) { e.preventDefault(); menuKey(e.code); return; }
  const acts = actionsForKey(e.code);
  if (!acts.length) return;
  e.preventDefault();
  if (e.repeat) return;
  heldKeys.add(e.code);
  if (acts.includes('MENU')) openMenu();
  if (acts.includes('QSAVE')) saveState(S.slot);
  if (acts.includes('QLOAD')) loadState(S.slot);
  if (acts.includes('SHOT')) screenshot();
  if (DS && acts.includes('LID')) toggleLid();
  if (DS && acts.includes('SWAPSCR')) swapScreens();
  if (acts.includes('FF') && S.ffMode === 'toggle') ffToggled = !ffToggled;
}, true);
addEventListener('keyup', (e) => heldKeys.delete(e.code));
function pauseForBackground() {
  heldKeys.clear();
  if (net.on || netPanelOpen()) return; // pausing would freeze your friend's game too
  if (S.pauseOnBlur && running && !menuOpen() && !leaving) openMenu('Paused while the window is in the background');
}
addEventListener('blur', pauseForBackground);
document.addEventListener('visibilitychange', () => document.hidden && pauseForBackground());
addEventListener('mousemove', () => {
  document.body.classList.remove('hide-cursor');
  clearTimeout(window.__cur);
  window.__cur = setTimeout(() => !menuOpen() && document.body.classList.add('hide-cursor'), 1500);
});
addEventListener('message', (e) => {
  if (e.origin === location.origin && e.data && e.data.type === 'eject') eject();
});

// ======================================================================= menu
// A page is { title, sub, foot, items: [...] }. Item kinds: action (default), choice, slider.
const stack = [];
let menuNote = '';
const menuOpen = () => stack.length > 0;

function openMenu(note) {
  if (menuOpen() || !running || leaving) return;
  menuNote = typeof note === 'string' ? note : '';
  heldKeys.clear();
  clearAudio();
  netPaused(true);
  push(mainPage);
  $('#menu').classList.add('open');
  document.body.classList.remove('hide-cursor');
}
function closeMenu() {
  stack.length = 0;
  capture = null;
  $('#menu').classList.remove('open');
  document.body.classList.add('hide-cursor');
  heldKeys.clear();
  if (!netPanelOpen()) netPaused(false);
}
async function push(build) {
  const entry = { build, sel: 0, page: null };
  stack.push(entry);
  await refresh(entry);
}
async function refresh(entry = stack[stack.length - 1]) {
  if (!entry) return;
  entry.page = await entry.build();
  if (stack[stack.length - 1] !== entry) return;
  const n = entry.page.items.length;
  entry.sel = Math.min(entry.sel, n - 1);
  while (entry.page.items[entry.sel]?.disabled && entry.sel < n - 1) entry.sel++;
  render();
}
function back() {
  const top = stack[stack.length - 1];
  if (top?.page?.noBack) return;
  stack.pop();
  if (!stack.length) closeMenu(); else refresh();
}
// hover only follows real mouse movement, so a resting pointer doesn't steal the selection
let mouseLive = false;
let mouseAt = '';
addEventListener('mousemove', (e) => { const k = e.screenX + ',' + e.screenY; if (k !== mouseAt) { mouseLive = !!mouseAt; mouseAt = k; } });
addEventListener('keydown', () => { mouseLive = false; }, true);
function render() {
  const top = stack[stack.length - 1];
  const p = top.page;
  $('#m-title').textContent = p.title;
  $('#m-sub').innerHTML = p.sub || '';
  $('#m-foot').innerHTML = p.foot ?? '<kbd>↑↓</kbd> choose &nbsp; <kbd>←→</kbd> change &nbsp; <kbd>Enter</kbd> / (A) select &nbsp; <kbd>Esc</kbd> / (B) back';
  const ul = $('#m-items');
  ul.innerHTML = '';
  p.items.forEach((it, i) => {
    const li = document.createElement('li');
    li.className = 'item' + (i === top.sel ? ' sel' : '') + (it.cls ? ' ' + it.cls : '') + (it.disabled ? ' disabled' : '');
    if (it.html) {
      li.innerHTML = it.html;
    } else {
      li.innerHTML = '<span class="label"></span><span class="value"></span>';
      li.querySelector('.label').textContent = it.label;
      const v = typeof it.value === 'function' ? it.value() : it.value;
      const vs = li.querySelector('.value');
      if (v != null) {
        if (it.kind === 'slider') vs.innerHTML = `<span class="bar"><i style="width:${v}%"></i></span>${v}%`;
        else vs.textContent = v;
        if (it.kind === 'choice' || it.kind === 'slider') vs.classList.add('arrows');
        if (it.dim) vs.classList.add('dim');
      }
    }
    li.addEventListener('mousemove', () => { if (mouseLive && top.sel !== i && !it.disabled) { top.sel = i; mark(); } });
    li.addEventListener('click', () => { if (!it.disabled) { top.sel = i; activate(); } });
    li.addEventListener('wheel', (e) => {
      if (it.kind === 'choice' || it.kind === 'slider') { e.preventDefault(); top.sel = i; change(e.deltaY < 0 ? 1 : -1); }
    }, { passive: false });
    ul.appendChild(li);
  });
  mark();
}
function mark() {
  const top = stack[stack.length - 1];
  [...$('#m-items').children].forEach((li, i) => li.classList.toggle('sel', i === top.sel));
  $('#m-items').children[top.sel]?.scrollIntoView({ block: 'nearest' });
}
function move(d) {
  const top = stack[stack.length - 1];
  if (!top?.page) return;
  const items = top.page.items;
  let i = top.sel;
  for (let k = 0; k < items.length; k++) {
    i = (i + d + items.length) % items.length;
    if (!items[i].disabled) break;
  }
  top.sel = i;
  mark();
}
function change(d) {
  const top = stack[stack.length - 1];
  if (!top?.page) return;
  const it = top.page.items[top.sel];
  if (it?.change) { it.change(d); render(); }
}
function activate() {
  const top = stack[stack.length - 1];
  if (!top?.page) return;
  const it = top.page.items[top.sel];
  if (!it || it.disabled) return;
  if (it.kind === 'choice') change(1);
  else if (it.act) it.act();
}
function menuKey(code) {
  if (['ArrowUp', 'KeyW'].includes(code)) move(-1);
  else if (['ArrowDown', 'KeyS'].includes(code)) move(1);
  else if (['ArrowLeft', 'KeyA'].includes(code)) change(-1);
  else if (['ArrowRight', 'KeyD'].includes(code)) change(1);
  else if (['Enter', 'Space', 'NumpadEnter'].includes(code)) activate();
  else if (['Escape', 'Backspace'].includes(code)) back();
  else if (code === 'Delete') { const it = stack.at(-1)?.page?.items[stack.at(-1).sel]; it?.clear?.(); }
}
// controller navigation with key-repeat
let navHeld = '', navNext = 0;
function menuPad(pad) {
  let dir = '';
  if (pad.pressed.has(12) || pad.ay < -0.5) dir = 'up';
  else if (pad.pressed.has(13) || pad.ay > 0.5) dir = 'down';
  else if (pad.pressed.has(14) || pad.ax < -0.5) dir = 'left';
  else if (pad.pressed.has(15) || pad.ax > 0.5) dir = 'right';
  const now = performance.now();
  if (dir && (dir !== navHeld || now > navNext)) {
    navNext = now + (dir !== navHeld ? 400 : 110);
    if (dir === 'up') move(-1);
    if (dir === 'down') move(1);
    if (dir === 'left') change(-1);
    if (dir === 'right') change(1);
  }
  navHeld = dir;
  const edge = (i) => pad.pressed.has(i) && !prevPad.has(i);
  if (edge(1)) activate();
  else if (edge(0)) back();
  else if (edge(16) || edge(9)) { if (!stack.at(-1)?.page?.noBack) closeMenu(); }
}

const choice = (label, key, opts, after) => ({
  label, kind: 'choice',
  value: () => (opts.find((o) => o[0] === S[key]) || opts[0])[1],
  change: (d) => {
    let i = opts.findIndex((o) => o[0] === S[key]);
    i = (Math.max(0, i) + d + opts.length) % opts.length;
    S[key] = opts[i][0];
    after && after();
    saveSettings();
  },
});
const onOff = [[false, 'Off'], [true, 'On']];

function mainPage() {
  return {
    title: 'PAUSED',
    sub: menuNote || NAME,
    items: [
      { label: 'Resume', act: closeMenu },
      { label: 'Play online', value: net.on ? (net.host ? 'hosting' : 'joined') : '▸', dim: !net.on, act: () => push(onlinePage) },
      { label: 'Save state', value: '▸', dim: true, act: () => push(() => slotsPage('save')) },
      { label: 'Load state', value: '▸', dim: true, disabled: net.on && !net.host, act: () => push(() => slotsPage('load')) },
      ...(GAME_ID && CHEAT_SYSTEMS.includes(SYSTEM) && ex.cheats_set ? [{ label: 'Cheats', value: cheats.length ? `${cheats.filter((c) => c.on).length} of ${cheats.length} on` : 'none', disabled: net.on, act: () => push(cheatsPage) }] : []),
      { label: 'Take screenshot', act: async () => { closeMenu(); await new Promise(requestAnimationFrame); screenshot(); } },
      { label: 'Reset game', value: '▸', dim: true, disabled: net.on && !net.host, act: () => push(resetPage) },
      { label: 'Screen', value: '▸', dim: true, act: () => push(videoPage) },
      { label: 'Sound', value: '▸', dim: true, act: () => push(soundPage) },
      { label: 'Controls', value: '▸', dim: true, act: () => push(controlsPage) },
      { label: 'Options', value: '▸', dim: true, act: () => push(optionsPage) },
      { label: 'Eject cartridge', cls: 'danger', act: eject },
    ],
  };
}

async function slotsPage(mode) {
  const slots = mode === 'load' ? [0, 1, 2, 3, 4] : [1, 2, 3, 4];
  const metas = await Promise.all(slots.map(readMeta));
  const items = slots.map((slot, k) => {
    const m = metas[k];
    const name = slot === 0 ? 'Last session (auto)' : `Slot ${slot}${slot === S.slot ? '  ★' : ''}`;
    const ok = m && m.sig === coreSig;
    const pic = m ? `<img src="${storeUrl('states', stateFile(slot, 'png'))}?t=${m.time}" alt="">` : '<div class="empty">EMPTY</div>';
    const when = m ? (ok ? ago(m.time) : 'old emulator version') : (mode === 'save' ? 'empty' : '');
    return {
      cls: 'slot',
      disabled: mode === 'load' && !ok,
      html: `${pic}<span class="label">${name}<span class="when">${when}</span></span>`,
      act: async () => {
        S.slot = slot || S.slot;
        saveSettings();
        closeMenu();
        if (mode === 'save') await saveState(slot); else await loadState(slot);
      },
    };
  });
  if (mode === 'load' && undoSnap) {
    items.push({ label: 'Undo last load', act: () => { const cur = makeSnap(); applySnap(undoSnap); undoSnap = cur; closeMenu(); toast('Went back to before the load'); netResync(); } });
  }
  return {
    title: mode === 'save' ? 'SAVE STATE' : 'LOAD STATE',
    sub: mode === 'save'
      ? 'Saves the exact moment. <kbd>' + (KEYS.QSAVE.map(keyName).join('/') || '-') + '</kbd> quick-saves to the ★ slot.'
      : 'Jump back to a saved moment. <kbd>' + (KEYS.QLOAD.map(keyName).join('/') || '-') + '</kbd> quick-loads the ★ slot.',
    items,
  };
}

function resetPage() {
  return {
    title: 'RESET GAME?',
    sub: 'Like pressing the console’s reset button. In-game saves are kept; anything since your last in-game save is lost.',
    items: [
      { label: 'No, go back', act: back },
      { label: 'Yes, reset', cls: 'danger', act: () => {
          const bat = saveBytes();
          bootCore();
          if (bat) ex.load_save(copyIn(bat), bat.length);
          clearAudio();
          closeMenu();
          toast('Game reset');
          netResync();
        } },
    ],
  };
}

function videoPage() {
  return {
    title: 'SCREEN',
    items: [
      choice('Screen size', 'scale', [['fit', 'Fill window'], ['integer', 'Pixel-perfect'], ['stretch', 'Stretch']], applyVideo),
      choice('Smooth pixels', 'smooth', onOff, applyVideo),
      choice('Filter', 'filter', [['none', 'None'], ['scanlines', 'Scanlines (TV)'], ['lcd', 'LCD grid (handheld)']], applyVideo),
      choice('Show FPS', 'showFps', onOff, applyVideo),
      ...(DS ? [
        choice('DS screens', 'dsLayout', [['stacked', 'Stacked'], ['side', 'Side by side'], ['single', 'One screen (swap to switch)']], () => { layoutCanvas(); applyVideo(); draw(); }),
        choice('Swap screens', 'dsSwap', onOff, () => { layoutCanvas(); applyVideo(); draw(); }),
      ] : []),
    ],
  };
}

function soundPage() {
  return {
    title: 'SOUND',
    items: [
      { label: 'Volume', kind: 'slider', value: () => S.volume,
        change: (d) => { S.volume = Math.max(0, Math.min(100, S.volume + d * 10)); if (S.volume) S.muted = false; applyAudio(); saveSettings(); } },
      choice('Mute', 'muted', onOff, applyAudio),
    ],
  };
}

function bindingText(a) {
  const k = (KEYS[a] || []).map(keyName);
  const p = (PAD[a] || []).map(padName);
  return [k.join(' / ') || '–', p.join(' / ') || '–'].join('  ·  ');
}
function controlsPage() {
  const items = ACTIONS.map(([a, label]) => ({
    label,
    value: () => (capture === a ? 'press a key or button…' : bindingText(a)),
    act: () => { capture = a; render(); },
    clear: () => { KEYS[a] = []; PAD[a] = []; saveSettings(); render(); },
  }));
  items.push({ label: 'Reset all controls to default', cls: 'danger', act: () => {
    KEYS = structuredClone(DEFAULT_KEYS); PAD = structuredClone(DEFAULT_PAD); saveSettings(); render(); toast('Controls reset');
  } });
  return {
    title: 'CONTROLS',
    sub: 'Keyboard  ·  controller. Select a control, then press the new key or controller button.',
    foot: '<kbd>Enter</kbd> rebind &nbsp; <kbd>Delete</kbd> clear &nbsp; <kbd>Esc</kbd> back (or cancel while rebinding)',
    items,
  };
}
function captureKey(code) {
  const a = capture;
  capture = null;
  if (code === 'Escape' && a !== 'MENU') { render(); return; }
  for (const [o] of ACTIONS) KEYS[o] = (KEYS[o] || []).filter((c) => c !== code);
  KEYS[a] = [code];
  saveSettings();
  render();
  toast(`${keyName(code)} → ${ACTIONS.find((x) => x[0] === a)[1]}`);
}
function capturePad(i) {
  const a = capture;
  capture = null;
  for (const [o] of ACTIONS) PAD[o] = (PAD[o] || []).filter((c) => c !== i);
  PAD[a] = [i];
  saveSettings();
  render();
  toast(`${padName(i)} → ${ACTIONS.find((x) => x[0] === a)[1]}`);
}

function cheatsPage() {
  const items = cheats.map((c, i) => ({
    label: c.name || c.code, value: () => (c.on ? 'ON' : 'off'),
    act: () => { cheats[i].on = !cheats[i].on; saveCheats(); render(); },
    clear: () => { cheats.splice(i, 1); saveCheats(); refresh(); },
  }));
  if (!items.length) items.push({ label: 'No cheats for this game yet', value: 'add codes on the shelf', disabled: true });
  return { title: 'CHEATS', sub: 'From the cartridge menu on the shelf (codes, or Find cheats online). Cheats are off in online play.', foot: '<kbd>Enter</kbd> on / off &nbsp; <kbd>Delete</kbd> remove', items };
}
function turboPage() {
  const items = GAME_BTNS.filter((a) => ACTIONS.some(([x]) => x === a)).map((a) => ({
    label: ACTIONS.find(([x]) => x === a)[1], value: () => (S.turbo[a] ? 'turbo' : 'normal'),
    act: () => { S.turbo[a] = !S.turbo[a]; saveSettings(); render(); },
  }));
  return { title: 'TURBO BUTTONS', sub: 'A turbo button is pressed and released every other frame while you hold it.', items };
}
function optionsPage() {
  return {
    title: 'OPTIONS',
    items: [
      { label: 'Turbo buttons', value: '▸', dim: true, act: () => push(turboPage) },
      ...(window.__touchPad ? [choice('On-screen controls', 'padSkin', [['shelf', 'Shelf style'], ['console', 'Like the original console']], () => window.__touchPad.setSkin(S.padSkin))] : []),
      choice('Fast-forward speed', 'ffSpeed', [[2, '2×'], [3, '3×'], [4, '4×'], [6, '6×'], [8, '8×']]),
      choice('Fast-forward button', 'ffMode', [['hold', 'Hold'], ['toggle', 'Press to toggle']], () => { ffToggled = false; }),
      choice('Pause when in background', 'pauseOnBlur', onOff),
      choice('Power-on animation', 'bootAnim', onOff),
      choice('Continue where I left off', 'resume', [['ask', 'Ask'], ['always', 'Always'], ['never', 'Never']]),
      ...(ON_CONSOLE ? [] : [
        { label: 'Open screenshots folder', act: () => api('open-folder', { area: 'screenshots' }) },
        { label: 'Open save states folder', act: () => api('open-folder', { area: 'states' }) },
      ]),
    ],
  };
}

async function resumePage() {
  const m = await readMeta(0);
  return {
    title: 'CONTINUE?',
    noBack: true,
    sub: `<div style="text-align:center"><img style="width:240px;max-width:70%;image-rendering:pixelated;border:2px solid #333;margin:8px 0 2px" ` +
         `src="${storeUrl('states', stateFile(0, 'png'))}?t=${m?.time}" alt=""><br>You last played ${m ? ago(m.time) : 'recently'}.</div>`,
    foot: '<kbd>↑↓</kbd> choose &nbsp; <kbd>Enter</kbd> / (A) select',
    items: [
      { label: 'Continue where I left off', act: async () => { closeMenu(); await loadState(0); } },
      { label: 'Start from the title screen', act: closeMenu },
      { label: 'Always continue (don’t ask again)', act: async () => { S.resume = 'always'; saveSettings(); closeMenu(); await loadState(0); } },
    ],
  };
}

// ======================================================================= online play
// Lockstep: both PCs run exactly the same frames with exactly the same inputs. Each side sends
// its input a few frames ahead (the input delay); a frame only runs once both inputs for it are in.
// The host sends its whole game state at the start, so the friend doesn't need a matching save.
const NES2P = SYSTEM === 'nes';
const net = {
  on: false, host: false, link: null, ready: false, epoch: 0,
  f: 0, sent: 0, D: 3, acc: 0,
  local: new Map(), remote: new Map(), myHash: new Map(), theirHash: new Map(),
  waitSince: 0, remotePaused: false, guestGame: false, rx: null, rtts: [], pauseSent: false,
};
let romHashCache = '';
function romHash() {
  if (romHashCache) return romHashCache;
  let h = 0x811C9DC5;
  const step = romBytes.length > 8e6 ? 7 : 1; // big DS ROMs: sample every 7th byte (plus the length)
  for (let i = 0; i < romBytes.length; i += step) h = Math.imul(h ^ romBytes[i], 0x01000193) >>> 0;
  return (romHashCache = `${romBytes.length.toString(16)}-${h.toString(16)}`);
}
function fbHash() {
  const fb = new Uint8Array(ex.memory.buffer, ex.framebuffer(), W * H * 4);
  let h = 0x811C9DC5;
  for (let i = 0; i < fb.length; i++) h = Math.imul(h ^ fb[i], 0x01000193) >>> 0;
  return h;
}
const netStatusEl = () => $('#net-status');
function netStatus(text) {
  const el = netStatusEl();
  if (el.textContent !== text) el.textContent = text;
  el.classList.toggle('show', !!text);
}
function netBadge() {
  const b = $('#net-badge');
  b.textContent = net.on ? `ONLINE · ${net.host ? 'HOST' : 'GUEST'}${NES2P ? ` · PLAYER ${net.host ? 1 : 2}` : ' · SHARED CONTROLS'} · DELAY ${net.D}` : '';
  b.classList.toggle('show', net.on);
}
function netResetQueues() {
  net.local.clear(); net.remote.clear(); net.myHash.clear(); net.theirHash.clear();
  for (let k = net.f; k < net.f + net.D; k++) { net.local.set(k, [0, 0]); net.remote.set(k, [0, 0]); }
  net.sent = net.f + net.D;
  net.acc = 0;
  net.waitSince = 0;
}
function netSendInput(f, b, x) {
  net.link?.sendBinary(new Uint32Array([1 | ((net.epoch & 0xFFFFFF) << 8), f, b >>> 0, x >>> 0]).buffer);
}
/** Run as many lockstep frames as are due and ready. Returns how many ran. */
function netStep(dt, b) {
  if (!net.ready) {
    netStatus(net.rx ? `Receiving the game… ${Math.floor(100 * net.rx.got / Math.max(1, net.rx.meta.size))}%` : (net.host ? 'Your friend is joining…' : 'Waiting for the host…'));
    return 0;
  }
  net.acc = Math.min(net.acc + dt * FPS, 4);
  const extra = extraWord();
  let ran = 0;
  while (net.acc >= 1 && ran < 3) {
    while (net.sent <= net.f + net.D) {
      net.local.set(net.sent, [b, extra]);
      netSendInput(net.sent, b, extra);
      net.sent++;
    }
    const r = net.remote.get(net.f);
    if (!r) break;
    const l = net.local.get(net.f) || [0, 0];
    const [p1, p2] = net.host ? [l, r] : [r, l];
    // NES: the friend is controller 2. Other consoles: both control the game together.
    const buttons = NES2P ? (p1[0] & 0xFFFF | ((p2[0] & 0xFFFF) << 16)) >>> 0 : (p1[0] | p2[0]) >>> 0;
    const pen = p1[1] & 0x80000000 ? p1[1] : (p2[1] & 0x80000000 ? p2[1] : 0);
    ex.set_buttons(buttons);
    applyExtra((pen & 0x8000FFFF | ((p1[1] | p2[1]) & (3 << 29))) >>> 0);
    ex.run_frame();
    pumpAudio(false);
    net.local.delete(net.f);
    net.remote.delete(net.f);
    if (net.f % 120 === 0) netCheckHash(net.f);
    net.f++;
    net.acc -= 1;
    ran++;
  }
  if (ran) { net.waitSince = 0; netStatus(''); }
  else if (net.acc >= 1) {
    if (!net.waitSince) net.waitSince = performance.now();
    if (performance.now() - net.waitSince > 400) netStatus(net.remotePaused ? 'Your friend opened their menu…' : 'Waiting for your friend…');
  }
  return ran;
}
function netCheckHash(f) {
  const h = fbHash();
  net.myHash.set(f, h);
  net.link?.send({ t: 'hash', e: net.epoch, f, h });
  netCompare(f);
  for (const k of net.myHash.keys()) if (k < f - 1200) net.myHash.delete(k);
  for (const k of net.theirHash.keys()) if (k < f - 1200) net.theirHash.delete(k);
}
function netCompare(f) {
  if (!net.myHash.has(f) || !net.theirHash.has(f)) return;
  const same = net.myHash.get(f) === net.theirHash.get(f);
  net.myHash.delete(f); net.theirHash.delete(f);
  if (same) return;
  toast('The two games drifted apart. Syncing again…');
  if (net.host) netSendState(); else net.link?.send({ t: 'resync' });
}
async function netSendState() {
  if (!net.on || !net.host || !net.link) return;
  net.ready = false;
  net.epoch++;
  const snap = makeSnap();
  const data = new Uint8Array(await gzip(snap.bytes));
  const link = net.link;
  if (!link) return;
  link.send({ t: 'state', e: net.epoch, f: net.f, D: net.D, rp: snap.rp, rl: snap.rl, len: snap.len, size: data.length, extra: appliedExtra });
  const CH = 60000;
  for (let o = 0; o < data.length; o += CH) {
    await link.drain();
    const part = data.subarray(o, o + CH);
    const buf = new Uint8Array(part.length + 1);
    buf[0] = 2;
    buf.set(part, 1);
    link.sendBinary(buf.buffer);
  }
  netResetQueues();
}
function netResync() { if (net.on && net.host && net.ready) netSendState(); }
async function netReceiveState() {
  const { meta: m, parts } = net.rx;
  const all = new Uint8Array(m.size);
  let o = 0;
  for (const p of parts) { all.set(p, o); o += p.length; }
  const bytes = new Uint8Array(await gunzip(all));
  const rp = ex.rom_ptr ? ex.rom_ptr() : 0, rl = ex.rom_len ? ex.rom_len() : 0;
  if ((m.rl || 0) !== rl) { netLeave('The cartridges don\'t match, so the game can\'t be shared.'); return; }
  // our own copy of the cartridge goes where the host's core keeps it
  const rom = rl ? u8().slice(rp, rp + rl) : null;
  applySnap({ bytes, rp: m.rp || 0, rl: m.rl || 0, len: m.len });
  if (rom) u8().set(rom, m.rp);
  net.guestGame = true;
  net.epoch = m.e;
  net.f = m.f;
  net.D = m.D;
  appliedExtra = m.extra >>> 0;
  net.rx = null;
  netResetQueues();
  net.ready = true;
  netBadge();
  net.link?.send({ t: 'ready', e: m.e });
}
function netPaused(on) {
  if (!net.on || net.pauseSent === on) return;
  net.pauseSent = on;
  net.link?.send({ t: 'pause', on });
}

function makeLink() {
  const link = new NetLink({
    onOpen: () => { if (net.link === link) netOpened(); },
    onJson: (m) => { if (net.link === link) netJson(m); },
    onBinary: (b) => { if (net.link === link) netBinary(b); },
    onClose: () => { if (net.link === link) { net.link = null; netEnded(net.byeWhy || 'Your friend left the online game.'); } },
    onFail: () => { if (net.link === link) { net.link = null; panelMsg('Could not connect. One of your networks may block direct connections; trying from another network (or a phone hotspot) often helps.', true); } },
  });
  return link;
}
function netOpened() {
  net.on = true;
  net.ready = false;
  net.remotePaused = false;
  net.pauseSent = false;
  net.byeWhy = '';
  closeNetPanel();
  netBadge();
  if (!net.host) net.link.send({ t: 'hello', rom: romHash(), sig: coreSig, sys: SYSTEM });
}
function netJson(m) {
  switch (m.t) {
    case 'hello': {
      if (!net.host) return;
      let why = '';
      if (m.sys !== SYSTEM) why = 'Your friend opened a game for a different console.';
      else if (m.rom !== romHash()) why = 'Your friend has a different version of this game (the ROM files don\'t match).';
      else if (m.sig !== coreSig) why = 'You have different versions of Cartridge Shelf. Update both and try again.';
      if (why) { net.link.send({ t: 'bye', why }); setTimeout(() => netLeave(why), 300); return; }
      net.rtts = [];
      net.link.send({ t: 'ping', at: performance.now() });
      break;
    }
    case 'ping': net.link.send({ t: 'pong', at: m.at }); break;
    case 'pong': {
      net.rtts.push(performance.now() - m.at);
      if (net.rtts.length < 4) { net.link.send({ t: 'ping', at: performance.now() }); break; }
      const rtt = net.rtts.sort((a, b) => a - b)[1];
      net.D = Math.max(2, Math.min(8, Math.ceil(rtt / 2 / (1000 / FPS)) + 1));
      netBadge();
      netSendState();
      break;
    }
    case 'state':
      net.ready = false;
      net.rx = { meta: m, parts: [], got: 0 };
      break;
    case 'ready':
      if (net.host && m.e === net.epoch) {
        net.ready = true;
        netStatus('');
        toast(NES2P ? 'Your friend joined as player 2!' : 'Your friend joined! You both control the game.', 3500);
      }
      break;
    case 'pause': net.remotePaused = !!m.on; break;
    case 'hash':
      if (m.e !== net.epoch) break;
      net.theirHash.set(m.f, m.h);
      netCompare(m.f);
      break;
    case 'resync': if (net.host && net.ready) netSendState(); break;
    case 'bye': net.byeWhy = m.why || ''; break;
  }
}
function netBinary(buf) {
  const head = new Uint8Array(buf, 0, 1)[0];
  if (head === 1) {
    const a = new Uint32Array(buf);
    if ((a[0] >>> 8) !== (net.epoch & 0xFFFFFF) || !net.ready) return;
    if (a[1] >= net.f) net.remote.set(a[1], [a[2], a[3]]);
  } else if (head === 2 && net.rx) {
    const part = new Uint8Array(buf, 1);
    net.rx.parts.push(part);
    net.rx.got += part.length;
    if (net.rx.got >= net.rx.meta.size) netReceiveState().catch((e) => netLeave('Could not receive the game: ' + e.message));
  }
}
/** Leave on purpose (menu, eject) or because something went wrong (`why` is shown). */
function netLeave(why) {
  const link = net.link;
  net.link = null;
  if (link) { link.send({ t: 'bye', why: why && why !== 'left' ? why : 'Your friend left the online game.' }); setTimeout(() => link.close(), 200); }
  netEnded(why === 'left' ? '' : why);
}
async function netEnded(msg) {
  const wasOn = net.on, wasGuest = net.guestGame;
  Object.assign(net, { on: false, ready: false, rx: null, remotePaused: false, pauseSent: false });
  netStatus('');
  netBadge();
  // hand the stylus / mic / lid back to this PC
  appliedExtra = 0;
  if (ex) { if (DS) { ex.set_touch(0, 0, 0); ex.set_mic(micOn ? 1 : 0); ex.set_lid(lidClosed ? 1 : 0); } }
  if (msg && wasOn) toast(msg, 5000);
  if (wasGuest && !leaving) {
    // back to your own game and your own save
    bootCore();
    try {
      const s = await api('save-read', { id: GAME_ID });
      if (s && s.data) { const b = fromHex(s.data); ex.load_save(copyIn(b), b.length); lastSave = s.data; }
    } catch { /* no save yet */ }
    clearAudio();
    net.guestGame = false;
    setTimeout(() => toast('Back to your own game'), msg ? 2500 : 0);
  }
}

// ---------------------------------------------------------------- online menu and code panel
function onlinePage() {
  if (net.on) {
    return {
      title: 'PLAY ONLINE',
      sub: net.ready ? `Connected. ${NES2P ? `You are player ${net.host ? 1 : 2}.` : 'You both control the game.'}` : 'Connecting…',
      items: [
        { label: 'Input delay', value: `${net.D} frames`, dim: true, disabled: true },
        net.host && { label: 'Sync again', act: () => { closeMenu(); netSendState(); } },
        { label: 'Leave online game', cls: 'danger', act: () => { closeMenu(); netLeave('left'); toast('You left the online game'); } },
      ].filter(Boolean),
    };
  }
  return {
    title: 'PLAY ONLINE',
    sub: (NES2P
      ? 'Play with a friend over the internet. Your friend is player 2.'
      : 'Play with a friend over the internet. You both control the game (great for taking turns or helping out).')
      + ' They need the same game on their own shelf. You swap two codes (over Discord, WhatsApp...), no account needed.',
    items: [
      { label: 'Host: invite a friend', act: () => openNetPanel('host') },
      { label: 'Join a friend\'s game', act: () => openNetPanel('join') },
    ],
  };
}
let netPanelMode = '';
const netPanelOpen = () => !!netPanelMode;
function panelMsg(text, err = false) {
  const p = $('#n-msg');
  if (!p) return;
  p.textContent = text;
  p.className = err ? 'err' : 'dim';
}
async function copyText(ta) {
  try { await navigator.clipboard.writeText(ta.value); }
  catch { ta.focus(); ta.select(); document.execCommand('copy'); }
  panelMsg('Copied! Paste it to your friend.');
}
function el(tag, props = {}, ...kids) {
  const e = document.createElement(tag);
  Object.assign(e, props);
  e.append(...kids);
  return e;
}
function closeNetPanel(cancel = false) {
  if (!netPanelMode) return;
  netPanelMode = '';
  $('#net').classList.remove('open');
  document.body.classList.add('hide-cursor');
  if (cancel && net.link && !net.on) { const l = net.link; net.link = null; l.close(); }
  if (!net.on) netPaused(false);
}
async function openNetPanel(mode) {
  netPanelMode = mode;
  stack.length = 0;
  $('#menu').classList.remove('open');
  $('#net').classList.add('open');
  document.body.classList.remove('hide-cursor');
  const body = $('#n-body');
  const cancel = el('button', { textContent: 'Cancel', onclick: () => closeNetPanel(true) });
  const msg = el('p', { id: 'n-msg', className: 'dim' });
  if (net.link) { const l = net.link; net.link = null; l.close(); }
  net.host = mode === 'host';
  net.link = makeLink();
  const link = net.link;
  if (mode === 'host') {
    $('#n-title').textContent = 'INVITE A FRIEND';
    body.replaceChildren(el('p', { textContent: 'Making your invite code…' }), el('div', { className: 'row' }, cancel));
    let code;
    try { code = await link.invite({ sys: SYSTEM }); } catch (e) { body.replaceChildren(el('p', { className: 'err', textContent: 'Could not start: ' + e.message }), el('div', { className: 'row' }, cancel)); return; }
    if (net.link !== link) return;
    const inv = el('textarea', { readOnly: true, value: code, id: 'n-invite' });
    const rep = el('textarea', { placeholder: 'Paste your friend\'s reply code here', id: 'n-reply' });
    const go = el('button', { className: 'main', textContent: 'Connect', id: 'n-connect', onclick: async () => {
      try { await link.accept(rep.value); panelMsg('Connecting…'); setTimeout(() => { if (net.link === link && !net.on) panelMsg('Still connecting… If nothing happens, check that your friend pasted your newest invite.', true); }, 15000); }
      catch (e) { panelMsg(e.message, true); }
    } });
    body.replaceChildren(
      el('div', { className: 'step', textContent: '1. SEND THIS INVITE TO YOUR FRIEND' }), inv,
      el('div', { className: 'row' }, el('button', { className: 'main', textContent: 'Copy invite', onclick: () => copyText(inv) })),
      el('div', { className: 'step', textContent: '2. PASTE THE REPLY THEY SEND BACK' }), rep,
      el('div', { className: 'row' }, go, cancel), msg,
      el('p', { className: 'dim', textContent: 'Your friend opens the same game on their shelf, then Menu → Play online → Join. The codes only work once, for this session.' }),
    );
    inv.focus(); inv.select();
  } else {
    $('#n-title').textContent = 'JOIN A FRIEND';
    const inv = el('textarea', { placeholder: 'Paste the invite code from your friend here', id: 'n-invite' });
    const make = el('button', { className: 'main', textContent: 'Make my reply', id: 'n-make', onclick: async () => {
      make.disabled = true;
      panelMsg('Making your reply code…');
      try {
        const r = await link.reply(inv.value, {});
        if (net.link !== link) return;
        if (r.invite.sys && r.invite.sys !== SYSTEM) { panelMsg('That invite is for a game on another console. Open the same game your friend is playing.', true); make.disabled = false; return; }
        const rep = el('textarea', { readOnly: true, value: r.code, id: 'n-reply' });
        body.replaceChildren(
          el('div', { className: 'step', textContent: '2. SEND THIS REPLY BACK TO YOUR FRIEND' }), rep,
          el('div', { className: 'row' }, el('button', { className: 'main', textContent: 'Copy reply', onclick: () => copyText(rep) }), cancel),
          msg,
          el('p', { className: 'dim', textContent: 'The game starts by itself as soon as your friend pastes it. Their game replaces yours while you play together; your own save is not touched.' }),
        );
        rep.focus(); rep.select();
      } catch (e) { panelMsg(e.message, true); make.disabled = false; }
    } });
    body.replaceChildren(
      el('div', { className: 'step', textContent: '1. PASTE YOUR FRIEND\'S INVITE' }), inv,
      el('div', { className: 'row' }, make, cancel), msg,
    );
    inv.focus();
  }
}
// used by the two-player test page (nettest.html)
window.__netOpen = openNetPanel;
window.__netState = () => ({ on: net.on, ready: net.ready, host: net.host, f: net.f, D: net.D, hash: ex ? fbHash() : 0, guestGame: net.guestGame });
window.__netTest = { leave: () => netLeave('left'), extraFrame: () => ex.run_frame() /* forces a drift */ };

// ======================================================================= eject
let leaving = false;
let running = false;
let playedFrames = 0;   // only keep a resume point after some real play
async function eject() {
  if (leaving) return;
  leaving = true;
  closeMenu();
  netLeave('left');
  if (running && playedFrames > 600 && !net.guestGame) {
    toast('Saving your progress…', 10000);
    await Promise.all([flushSave(), saveState(0, { quiet: true })]);
  }
  try { audio && audio.close(); } catch { /* ignore */ }
  tell('emu-exit');
}

// ======================================================================= main loop
async function main() {
  if (!CORE_ID) return fallback('unknown system');
  await loadSettings();
  if (window.__touchPad) window.__touchPad.setSkin(S.padSkin);
  // the power-on animation plays while the core and the cartridge load
  const boot = S.bootAnim ? powerOn(SYSTEM, { name: NAME.replace(/^THE /i, ''), volume: S.muted ? 0 : S.volume / 100 }) : null;
  if (boot) $('#loading').style.display = 'none';
  // a patch next to the game (translation, hack) is applied in memory: /rom/<token>/<id>/… -> /rom-patch/<token>/<id>
  const patchUrl = GAME_ID && ROM_URL.startsWith('/rom/') ? ROM_URL.replace('/rom/', '/rom-patch/').split('/').slice(0, 4).join('/') : null;
  const [wasmBytes, romBuf, patchBuf] = await Promise.all([
    fetch('/vendor/retro-cores/retro_cores.wasm').then((r) => { if (!r.ok) throw new Error('core missing'); return r.arrayBuffer(); }),
    fetch(ROM_URL).then((r) => { if (!r.ok) throw new Error('ROM not found'); return r.arrayBuffer(); }),
    patchUrl ? fetch(patchUrl).then((r) => (r.ok ? r.arrayBuffer() : null)).catch(() => null) : null,
  ]);
  romBytes = new Uint8Array(romBuf);
  // Classic NES Series GBA ports rely on hardware tricks this core does not cover yet
  if (SYSTEM === 'gba' && romBytes[0xAC] === 0x46) return fallback('Classic NES Series');
  let h = 0x811C9DC5;
  for (const b of new Uint8Array(wasmBytes)) h = Math.imul(h ^ b, 0x01000193) >>> 0;
  coreSig = h.toString(16);
  ({ instance: { exports: ex } } = await WebAssembly.instantiate(wasmBytes, {}));
  if (patchBuf && ex.patch_rom) {
    const pb = new Uint8Array(patchBuf);
    const n = ex.patch_rom(copyIn(romBytes), romBytes.length, copyIn(pb), pb.length);
    if (n) { romBytes = u8().slice(ex.patched_ptr(), ex.patched_ptr() + n); toast('Patch applied'); } else toast('The patch next to the game did not apply');
  }
  if (!bootCore()) return fallback(SYSTEM === 'snes' ? 'a cartridge with a coprocessor (SA-1, Super FX, DSP, Cx4, S-DD1, SPC7110)' : 'unsupported cartridge');

  try {
    const s = await api('save-read', { id: GAME_ID });
    if (s && s.data) {
      const b = fromHex(s.data);
      ex.load_save(copyIn(b), b.length);
      lastSave = s.data;
    }
  } catch { /* first time playing */ }
  await loadCheats();

  W = ex.width(); H = ex.height(); FPS = ex.fps();
  layoutCanvas();
  if (ex.set_time) {
    const now = new Date();
    ex.set_time((now.getTime() - now.getTimezoneOffset() * 60000 - Date.UTC(2000, 0, 1)) / 1000);
  }
  applyVideo();
  addEventListener('resize', applyVideo);
  await startAudio();
  if (boot) await boot;
  $('#loading').remove();
  running = true;
  setInterval(flushSave, 5000);

  // pick up where the last session ended
  const auto = S.resume !== 'never' ? await readMeta(0) : null;
  if (auto && auto.sig === coreSig) {
    if (S.resume === 'always') await loadState(0);
    else {
      stack.length = 0;
      await push(resumePage);
      $('#menu').classList.add('open');
      document.body.classList.remove('hide-cursor');
    }
  }
  showKeys();

  let last = performance.now(), acc = 0, frames = 0, fpsAt = last;
  function frame(now) {
    if (leaving) return;
    const dt = Math.min(0.1, (now - last) / 1000);
    last = now;
    const pad = readPads();
    if (capture) {
      for (const i of pad.pressed) if (!prevPad.has(i)) { capturePad(i); break; }
    } else if (menuOpen() || netPanelOpen()) {
      if (menuOpen()) menuPad(pad);
      prevActions = new Set();
    } else if (net.on) {
      const { b } = gameInput(pad);
      $('#ff').style.display = 'none';
      let n = 0;
      const tn = performance.now();
      try { n = netStep(dt, b); piWait(tn); } catch (e) { console.error(e); return fallback('core crashed: ' + e.message); }
      frames += n;
      playedFrames += n;
      if (n) draw();
    } else {
      const { b, fast, back } = gameInput(pad);
      ex.set_buttons(menuOpen() ? 0 : b);
      $('#ff').style.display = fast || back ? 'block' : 'none';
      $('#ff').textContent = back ? '◀◀ rewind' : `▶▶ ${S.ffSpeed}×`;
      if (back) {
        // rewind: one step back per screen frame, no sound
        acc = 0;
        try { if (rewindStep()) { draw(); clearAudio(); } } catch (e) { console.error(e); return fallback('core crashed: ' + e.message); }
      } else {
      acc += dt * FPS * (fast ? S.ffSpeed : 1);
      const n = Math.min(Math.floor(acc), fast ? S.ffSpeed * 2 : 3);
      acc -= Math.floor(acc);
      const t0 = performance.now();
      try {
        for (let i = 0; i < n; i++) {
          ex.run_frame();
          if (cheatsOn) ex.cheats_frame();
          pumpAudio(fast);
          rewindPush();
        }
        piWait(t0);
      } catch (e) {
        console.error(e);
        return fallback('core crashed: ' + e.message);
      }
      frames += n;
      playedFrames += n;
      if (n) draw();
      }
    }
    prevPad = pad.pressed;
    if (now - fpsAt >= 1000) {
      $('#fps').textContent = `${Math.round(frames * 1000 / (now - fpsAt))} FPS`;
      frames = 0;
      fpsAt = now;
    }
    requestAnimationFrame(frame);
  }
  requestAnimationFrame(frame);
}

function showKeys() {
  const k = $('#keys');
  const n = (a) => (KEYS[a] || []).map(keyName)[0] || '–';
  const lr = SYSTEM === 'gba' || DS ? `   ${n('L')} / ${n('R')} = L / R` : '';
  if (DS) {
    k.textContent = `A `+n('A')+`  B `+n('B')+`  X `+n('X')+`  Y `+n('Y')+`  L/R `+n('L')+`/`+n('R')+`  Start `+n('START')+`  Select `+n('SELECT')+`\n` +
      `Mouse = stylus   hold `+n('MIC')+` = blow into mic   `+n('LID')+` = close lid   `+n('SWAPSCR')+` = swap screens   `+n('MENU')+` = menu`;
    k.classList.add('show');
    setTimeout(() => k.classList.remove('show'), 7000);
    return;
  }
  k.textContent = `${n('A')} = A   ${n('B')} = B   ${n('START')} = Start   ${n('SELECT')} = Select   arrows = D-pad${lr}\n` +
    `${n('MENU')} = menu & settings   ${n('QSAVE')} / ${n('QLOAD')} = quick save / load   hold ${n('FF')} = fast-forward   hold ${n('REWIND')} = rewind`;
  k.classList.add('show');
  setTimeout(() => k.classList.remove('show'), 6000);
}

main().catch((e) => fallback(e.message));
