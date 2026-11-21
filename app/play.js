// Cartridge Shelf player: runs the built-in Game Boy / Color, NES and GBA cores (cores/ -> WebAssembly)
// and adds the comfort features: pause menu, save states, resume, screen / sound / control options.
import { powerOn } from '/poweron.js';

const q = new URLSearchParams(location.search);
const SYSTEM = q.get('system');            // gb | gbc | nes | gba
const ROM_URL = q.get('rom');
const GAME_ID = q.get('id');
const TOKEN = q.get('token');
const NAME = q.get('name') || 'game';
const CORE_ID = { gb: 1, gbc: 1, nes: 2, gba: 3, nds: 4 }[SYSTEM];
const DS = SYSTEM === 'nds';
if (DS) document.body.classList.add('ds'); // the mouse is the stylus: keep it visible
const BTN = { A: 1, B: 2, SELECT: 4, START: 8, RIGHT: 16, LEFT: 32, UP: 64, DOWN: 128, R: 256, L: 512, X: 1024, Y: 2048 };
const $ = (s) => document.querySelector(s);

// ======================================================================= settings
const ACTIONS = [
  ['UP', 'Up'], ['DOWN', 'Down'], ['LEFT', 'Left'], ['RIGHT', 'Right'],
  ['A', 'A button'], ['B', 'B button'], ['X', 'X button'], ['Y', 'Y button'], ['START', 'Start'], ['SELECT', 'Select'],
  ['L', 'L shoulder'], ['R', 'R shoulder'],
  ['MIC', 'Blow into the microphone (hold)'], ['LID', 'Close / open the lid'], ['SWAPSCR', 'Swap screens'],
  ['FF', 'Fast-forward'], ['MENU', 'Open menu'], ['QSAVE', 'Quick save state'], ['QLOAD', 'Quick load state'], ['SHOT', 'Screenshot'],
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
  FF: ['Tab'], MENU: ['Escape'], QSAVE: ['F5'], QLOAD: ['F8'], SHOT: ['F12'],
};
// standard gamepad layout; face buttons by position, so Nintendo-style A is the right button
const DEFAULT_PAD = {
  UP: [12], DOWN: [13], LEFT: [14], RIGHT: [15],
  A: DS ? [1] : [1, 3], B: DS ? [0] : [0, 2], X: [3], Y: [2], START: [9], SELECT: [8], L: [4], R: [5],
  MIC: [6], LID: [], SWAPSCR: [11],
  FF: [7], MENU: [16], QSAVE: [], QLOAD: [], SHOT: [],
};
const DEFAULTS = {
  volume: 80, muted: false, scale: 'fit', smooth: false, filter: 'none', showFps: false,
  ffSpeed: 3, ffMode: 'hold', pauseOnBlur: true, resume: 'ask', slot: 1, bootAnim: true,
  dsLayout: 'stacked', dsSwap: false,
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
    await storePut('screenshots', `${safe}-${stamp}.png`, blob);
    toast('Screenshot saved');
  } catch (e) { toast('Could not save the screenshot'); }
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
  const iw = innerWidth, ih = innerHeight;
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
  $('#fps').style.display = S.showFps ? 'block' : 'none';
}

// ======================================================================= DS extras
let lidClosed = false, micOn = false;
function toggleLid() {
  lidClosed = !lidClosed;
  ex.set_lid(lidClosed ? 1 : 0);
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
    ex.set_touch(t[0], t[1], 1);
  });
  canvas.addEventListener('pointermove', (e) => {
    if (!touching) return;
    const t = touchAt(e);
    if (t) ex.set_touch(t[0], t[1], 1);
  });
  const lift = () => { if (touching) { touching = false; ex.set_touch(0, 0, 0); } };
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
  for (const a of GAME_BTNS) if (active.has(a)) b |= BTN[a];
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
    if (mic !== micOn) { micOn = mic; ex.set_mic(mic ? 1 : 0); }
  }
  if (S.ffMode === 'toggle' && padOnly('FF')) { ffToggled = !ffToggled; }
  const fast = S.ffMode === 'toggle' ? ffToggled : active.has('FF');
  prevActions = active;
  return { b, fast };
}

addEventListener('keydown', (e) => {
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
      { label: 'Save state', value: '▸', dim: true, act: () => push(() => slotsPage('save')) },
      { label: 'Load state', value: '▸', dim: true, act: () => push(() => slotsPage('load')) },
      { label: 'Take screenshot', act: async () => { closeMenu(); await new Promise(requestAnimationFrame); screenshot(); } },
      { label: 'Reset game', value: '▸', dim: true, act: () => push(resetPage) },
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
    items.push({ label: 'Undo last load', act: () => { const cur = makeSnap(); applySnap(undoSnap); undoSnap = cur; closeMenu(); toast('Went back to before the load'); } });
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

function optionsPage() {
  return {
    title: 'OPTIONS',
    items: [
      choice('Fast-forward speed', 'ffSpeed', [[2, '2×'], [3, '3×'], [4, '4×'], [6, '6×'], [8, '8×']]),
      choice('Fast-forward button', 'ffMode', [['hold', 'Hold'], ['toggle', 'Press to toggle']], () => { ffToggled = false; }),
      choice('Pause when in background', 'pauseOnBlur', onOff),
      choice('Power-on animation', 'bootAnim', onOff),
      choice('Continue where I left off', 'resume', [['ask', 'Ask'], ['always', 'Always'], ['never', 'Never']]),
      { label: 'Open screenshots folder', act: () => api('open-folder', { area: 'screenshots' }) },
      { label: 'Open save states folder', act: () => api('open-folder', { area: 'states' }) },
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

// ======================================================================= eject
let leaving = false;
let running = false;
let playedFrames = 0;   // only keep a resume point after some real play
async function eject() {
  if (leaving) return;
  leaving = true;
  closeMenu();
  if (running && playedFrames > 600) {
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
  // the power-on animation plays while the core and the cartridge load
  const boot = S.bootAnim ? powerOn(SYSTEM, { name: NAME.replace(/^THE /i, ''), volume: S.muted ? 0 : S.volume / 100 }) : null;
  if (boot) $('#loading').style.display = 'none';
  const [wasmBytes, romBuf] = await Promise.all([
    fetch('/vendor/retro-cores/retro_cores.wasm').then((r) => { if (!r.ok) throw new Error('core missing'); return r.arrayBuffer(); }),
    fetch(ROM_URL).then((r) => { if (!r.ok) throw new Error('ROM not found'); return r.arrayBuffer(); }),
  ]);
  romBytes = new Uint8Array(romBuf);
  // Classic NES Series GBA ports rely on hardware tricks this core does not cover yet
  if (SYSTEM === 'gba' && romBytes[0xAC] === 0x46) return fallback('Classic NES Series');
  let h = 0x811C9DC5;
  for (const b of new Uint8Array(wasmBytes)) h = Math.imul(h ^ b, 0x01000193) >>> 0;
  coreSig = h.toString(16);
  ({ instance: { exports: ex } } = await WebAssembly.instantiate(wasmBytes, {}));
  if (!bootCore()) return fallback('unsupported cartridge');

  try {
    const s = await api('save-read', { id: GAME_ID });
    if (s && s.data) {
      const b = fromHex(s.data);
      ex.load_save(copyIn(b), b.length);
      lastSave = s.data;
    }
  } catch { /* first time playing */ }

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
    } else if (menuOpen()) {
      menuPad(pad);
      prevActions = new Set();
    } else {
      const { b, fast } = gameInput(pad);
      ex.set_buttons(menuOpen() ? 0 : b);
      $('#ff').style.display = fast ? 'block' : 'none';
      $('#ff').textContent = `▶▶ ${S.ffSpeed}×`;
      acc += dt * FPS * (fast ? S.ffSpeed : 1);
      const n = Math.min(Math.floor(acc), fast ? S.ffSpeed * 2 : 3);
      acc -= Math.floor(acc);
      try {
        for (let i = 0; i < n; i++) {
          ex.run_frame();
          pumpAudio(fast);
        }
      } catch (e) {
        console.error(e);
        return fallback('core crashed: ' + e.message);
      }
      frames += n;
      playedFrames += n;
      if (n) draw();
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
    `${n('MENU')} = menu & settings   ${n('QSAVE')} / ${n('QLOAD')} = quick save / load   hold ${n('FF')} = fast-forward`;
  k.classList.add('show');
  setTimeout(() => k.classList.remove('show'), 6000);
}

main().catch((e) => fallback(e.message));
