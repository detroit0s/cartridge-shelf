import { createGfx } from './gfx.js';

(() => {
  'use strict';

  const TOKEN = window.LAUNCHER_TOKEN;
  const $ = (s) => document.querySelector(s);
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const clamp = (v, a, b) => Math.max(a, Math.min(b, v));

  // ------------------------------------------------------------------ cartridge plastics
  const SHELLS = {
    grey:     { name: 'Classic grey',  base: '#9b9aa0', hi: '#c9c8ce', lo: '#5c5b62', side: '#7a7980' },
    lightgrey:{ name: 'Light grey',    base: '#c3c2c9', hi: '#e8e7ec', lo: '#86858d', side: '#a6a5ac' },
    charcoal: { name: 'Charcoal',      base: '#35363b', hi: '#5a5b62', lo: '#18191c', side: '#27282c' },
    red:      { name: 'Cherry red',    base: '#b8302d', hi: '#e45f58', lo: '#6a1513', side: '#8d2321' },
    blue:     { name: 'Cobalt blue',   base: '#2e5db6', hi: '#5e8ce2', lo: '#16316b', side: '#23478d' },
    green:    { name: 'Moss green',    base: '#3d8a48', hi: '#6dbb76', lo: '#1d4a24', side: '#2f6b38' },
    gold:     { name: 'Gold edition',  base: '#c9a23a', hi: '#f3dc84', lo: '#7a5d16', side: '#a3832a' },
    white:    { name: 'Bone white',    base: '#e2dfd6', hi: '#ffffff', lo: '#a3a096', side: '#c4c1b7' },
    smoke:    { name: 'Clear smoke',   base: 'rgba(55,55,70,.72)',   hi: 'rgba(150,150,170,.75)', lo: 'rgba(15,15,25,.85)', side: 'rgba(40,40,55,.8)' },
    grape:    { name: 'Clear grape',   base: 'rgba(118,72,190,.72)', hi: 'rgba(190,150,250,.75)', lo: 'rgba(50,25,95,.85)', side: 'rgba(90,55,150,.8)' },
    lime:     { name: 'Clear lime',    base: 'rgba(90,190,70,.70)',  hi: 'rgba(180,240,150,.75)', lo: 'rgba(30,90,25,.85)', side: 'rgba(70,150,55,.8)' },
  };
  const SOLID = ['grey', 'charcoal', 'red', 'blue', 'green', 'gold', 'white'];
  const SORTS = { az: 'A to Z', recent: 'Recently played', added: 'Recently added', played: 'Most played' };
  const THEMES = { neon: 'Neon', bedroom: 'Bedroom', arcade: 'Arcade', night: 'Night' };
  const SHELVES = { wood: 'Dark wood', oak: 'Light oak', metal: 'Brushed metal', black: 'Black', holiday: 'Holiday red' };
  let githubToken = false;

  // ------------------------------------------------------------------ state
  let lib = { settings: { sort: 'az', sound: true }, games: [] };
  let sgdb = false;
  let view = [];      // games in display order
  const gfx = createGfx({ canvas: document.getElementById('gl'), carts: CARTS, systems: SYSTEMS, shells: SHELLS });
  if (location.search.includes('debug')) window.__gfx = { gfx, get target() { return target; } };
  let pos = 0;        // animated carousel position (float)
  let target = 0;     // selected index
  let busy = false;
  let overlay = null;
  let drag = null;

  let romFolders = [];
  let backupFolder = '', pocketFolder = '';
  // the Raspberry Pi console build (the backend says so; ?console=1 also lowers the 3D quality)
  let CONSOLE = new URLSearchParams(location.search).has('console');
  // a handheld (RG35XX Pro, RG40XX V): small screen, small GPU: compact layout and lighter, paced rendering
  const HANDHELD = new URLSearchParams(location.search).has('handheld');
  if (HANDHELD) document.documentElement.classList.add('handheld');
  let SIM = new URLSearchParams(location.search).has('sim'); // the console simulator on a PC
  let NATIVE = []; // systems a native player runs on this console (Linux handhelds), instead of play.html
  let simSticks = [];
  if (new URLSearchParams(location.search).has('android')) document.body.classList.add('pad'); // handhelds: controller hints
  let usbDrives = [];
  let emuOpen = false;
  let previewing = false; // emulator running on the 3D console's screen, before the zoom

  // ------------------------------------------------------------------ backend
  async function api(name, body) {
    const r = await fetch('/api/' + name, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json', 'X-Launcher-Token': TOKEN },
      body: JSON.stringify(body || {}),
    });
    let j = {};
    try { j = await r.json(); } catch { /* empty */ }
    if (!r.ok || j.error) throw new Error(j.error || 'Backend error ' + r.status);
    return j;
  }

  // ------------------------------------------------------------------ chiptune sfx
  const Sfx = {
    ctx: null,
    get on() { return lib.settings.sound !== false; },
    init() {
      if (!this.ctx) { try { this.ctx = new AudioContext(); } catch { return; } }
      if (this.ctx.state === 'suspended') this.ctx.resume();
    },
    tone(f, d, { type = 'square', vol = 0.045, at = 0, to = null } = {}) {
      if (!this.on) return;
      this.init();
      const c = this.ctx; if (!c) return;
      const t = c.currentTime + at;
      const o = c.createOscillator(), g = c.createGain();
      o.type = type;
      o.frequency.setValueAtTime(f, t);
      if (to) o.frequency.exponentialRampToValueAtTime(to, t + d);
      g.gain.setValueAtTime(vol, t);
      g.gain.exponentialRampToValueAtTime(0.0001, t + d);
      o.connect(g).connect(c.destination);
      o.start(t); o.stop(t + d + 0.02);
    },
    move()   { this.tone(880, 0.04, { vol: 0.03 }); },
    bump()   { this.tone(130, 0.09, { type: 'triangle', vol: 0.08 }); },
    open()   { this.tone(523, 0.05); this.tone(784, 0.07, { at: 0.05 }); },
    close()  { this.tone(784, 0.05); this.tone(523, 0.07, { at: 0.05 }); },
    select() { this.tone(988, 0.04); this.tone(1319, 0.08, { at: 0.04 }); },
    error()  { this.tone(196, 0.12, { type: 'sawtooth' }); this.tone(147, 0.2, { type: 'sawtooth', at: 0.12 }); },
    launch() {
      [523, 659, 784, 1047, 1319].forEach((f, i) => this.tone(f, 0.08, { at: i * 0.065 }));
      this.tone(110, 0.55, { type: 'sawtooth', to: 900, vol: 0.025, at: 0.35 });
    },
    off()    { this.tone(1400, 0.4, { type: 'sine', to: 50, vol: 0.06 }); },
    clunk()  { this.tone(90, 0.12, { type: 'square', to: 40, vol: 0.09 }); this.tone(1800, 0.02, { vol: 0.03 }); },
    power()  { this.tone(60, 0.5, { type: 'sawtooth', vol: 0.03 }); this.tone(1760, 0.08, { type: 'sine', vol: 0.04, at: 0.05 }); },
    eject()  { this.tone(300, 0.08, { type: 'triangle', to: 600, vol: 0.06 }); },
    boot()   { [392, 523, 659, 784].forEach((f, i) => this.tone(f, 0.09, { at: 0.1 + i * 0.08, vol: 0.035 })); },
  };

  // ------------------------------------------------------------------ helpers
  function hash(s) { let h = 7; for (const ch of s) h = (h * 31 + ch.codePointAt(0)) | 0; return Math.abs(h); }
  function sysOf(g) { return g.type === 'rom' ? g.system : g.type === 'app' ? 'apps' : (g.type === 'steam' ? 'steam' : 'pc'); }
  function shellKey(g) {
    if (SHELLS[g.color]) return g.color;
    const def = SYSTEMS[sysOf(g)]?.shell;
    return def || SOLID[hash(g.name) % SOLID.length];
  }
  function applyShell(el, key) {
    const s = SHELLS[key];
    for (const k of ['base', 'hi', 'lo', 'side']) el.style.setProperty('--' + k, s[k]);
  }
  function coverUrl(file) { return '/covers/' + encodeURIComponent(file); }
  function ago(iso) {
    const s = (Date.now() - new Date(iso).getTime()) / 1000;
    if (s < 90) return 'JUST NOW';
    if (s < 3600) return Math.round(s / 60) + ' MIN AGO';
    if (s < 86400) return Math.round(s / 3600) + ' HR AGO';
    const d = Math.round(s / 86400);
    return d === 1 ? 'YESTERDAY' : d + ' DAYS AGO';
  }

  let toastTimer;
  const tr = (s) => (window.LANG ? window.LANG.tr(s) : s);   // the shelf's language (lang.js)
  function toast(msg, err = false) {
    const t = $('#toast');
    t.textContent = tr(msg);
    t.classList.toggle('err', err);
    t.classList.add('show');
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => t.classList.remove('show'), err ? 5000 : 3000);
  }

  let busyTimer;
  function showBusy(text) {
    clearTimeout(busyTimer);
    busyTimer = setTimeout(() => { $('#busy span').textContent = text; $('#busy').hidden = false; }, 250);
  }
  function hideBusy() { clearTimeout(busyTimer); $('#busy').hidden = true; }

  // ------------------------------------------------------------------ building the shelf
  let search = '';   // MENU > Search: only the games whose name contains this
  // the system apps: cases on a shelf of their own, the first entry of the consoles row
  const APPS = [['music', 'Music'], ['video', 'Videos'], ['pictures', 'Pictures'], ['books', 'Books'], ['files', 'Files']];
  const appGames = () => APPS.map(([k, name]) => ({ id: `app:${k}`, type: 'app', name: tr(name), system: 'apps', path: '', cover: null, hero: null, plays: 0, playtime: 0, lastPlayed: null }));
  function sortGames() {
    if ((lib.settings.filter || 'all') === 'apps') return appGames();
    const arr = lib.games.filter((g) => !g.offline); // games on an unplugged USB stick
    const byName = (a, b) => a.name.localeCompare(b.name, undefined, { sensitivity: 'base', numeric: true });
    const s = lib.settings.sort;
    if (s === 'recent') arr.sort((a, b) => (b.lastPlayed || '').localeCompare(a.lastPlayed || '') || byName(a, b));
    else if (s === 'added') arr.sort((a, b) => (b.added || '').localeCompare(a.added || '') || byName(a, b));
    else if (s === 'played') arr.sort((a, b) => (b.playtime || 0) - (a.playtime || 0) || (b.plays || 0) - (a.plays || 0) || byName(a, b));
    else arr.sort(byName);
    const f = lib.settings.filter || 'all';
    let out = f === 'all' ? arr : f === 'fav' ? arr.filter((g) => g.favorite) : f === 'pc' ? arr.filter((g) => g.type !== 'rom') : arr.filter((g) => g.type === 'rom' && g.system === f);
    if (search) { const q = search.toLowerCase(); out = out.filter((g) => g.name.toLowerCase().includes(q)); }
    return out;
  }

  function makeCart(g, i) {
    return { game: g, sys: sysOf(g), shell: shellKey(g), i };
  }

  function setLibrary(state, keepId) {
    lib = state.library;
    window.LANG?.set(lib.settings.lang);
    sgdb = !!state.sgdb;
    githubToken = !!state.githubToken;
    romFolders = state.romFolders || [];
    emulators = state.emulators || emulators;
    backupFolder = state.backupFolder || '';
    pocketFolder = state.pocketFolder || '';
    if (state.console) CONSOLE = true;
    if (state.nativePlayer) NATIVE = state.nativePlayer;
    if (state.usbDrives) usbDrives = state.usbDrives;
    if (state.sim) SIM = true;
    simSticks = state.simSticks || simSticks;
    window.__console = CONSOLE;
    // simulator: the player slows the emulators down to Raspberry Pi (CM5) speed
    window.__piSpeed = SIM && lib.settings.piSpeed !== false ? PI_SLOWDOWN : 0;
    document.body.classList.toggle('console', CONSOLE);
    const theme = THEMES[lib.settings.theme] ? lib.settings.theme : 'neon';
    if (document.body.dataset.theme !== theme) { document.body.dataset.theme = theme; gfx.setTheme(theme); }
    if (gfx.setShelf && document.body.dataset.shelf !== (lib.settings.shelf || 'wood')) { document.body.dataset.shelf = lib.settings.shelf || 'wood'; gfx.setShelf(lib.settings.shelf || 'wood'); }
    const cur = keepId ?? view[target]?.id;
    view = sortGames();

    gfx.setGames(view.map(makeCart));
    syncConsoles();

    let idx = view.findIndex((g) => g.id === cur);
    if (idx < 0) idx = clamp(target, 0, Math.max(0, view.length - 1));
    target = idx;
    pos = idx;
    activeIdx = -1;

    const empty = view.length === 0;
    $('#empty').hidden = !empty;
    $('#info').hidden = empty;
    $('#hints').hidden = empty;
    const f = lib.settings.filter || 'all';
    const label = (f === 'all' ? '' : ` · ${f === 'pc' ? 'PC' : f === 'fav' ? tr('Favourites').toUpperCase() : f === 'apps' ? tr('System apps').toUpperCase() : SYSTEMS[f]?.name.toUpperCase()}`) + (search ? ` · "${search}"` : '');
    $('#count').textContent = empty && f === 'all' ? '' : `${view.length} CARTRIDGE${view.length === 1 ? '' : 'S'}${label}`;
    if (empty && f !== 'all') {
      $('#empty h1').textContent = 'NOTHING HERE';
      $('#empty p').textContent = 'No cartridges for this console. Press Esc and change "Show".';
    } else {
      $('#empty h1').textContent = 'NO CARTRIDGES';
      $('#empty p').textContent = new URLSearchParams(location.search).has('android')
        ? 'Your shelf is empty. Put your games (ROM files, any folders) in the ROMs folder or on the SD card.'
        : CONSOLE
        ? 'Your shelf is empty. Plug in a USB stick with your games (ROM files, any folders).'
        : 'Your shelf is empty. Pull in your Steam games, add a PC game, or add a ROM folder.';
    }
    updateInfo(true);
    queueArt();
    checkAchievements();
  }

  // replace a single game (e.g. after its box art arrived) without rebuilding the shelf
  function patchGame(g) {
    const li = lib.games.findIndex((x) => x.id === g.id);
    if (li >= 0) lib.games[li] = g;
    const vi = view.findIndex((x) => x.id === g.id);
    if (vi < 0) return;
    view[vi] = g;
    gfx.refreshCart(vi, makeCart(g, vi));
    if (vi === target) updateInfo(true);
  }

  // box art for ROMs is fetched one at a time in the background
  const artQueue = [];
  let artRunning = false;
  function queueArt() {
    for (const g of lib.games) if (g.type === 'rom' && !g.artTried && !artQueue.includes(g.id)) artQueue.push(g.id);
    runArt();
  }
  async function runArt() {
    if (artRunning) return;
    artRunning = true;
    while (artQueue.length) {
      const id = artQueue.shift();
      if (!lib.games.some((g) => g.id === id)) continue;
      try { const r = await api('rom-art', { id }); if (r.game) patchGame(r.game); } catch { /* skip */ }
    }
    artRunning = false;
  }

  // ------------------------------------------------------------------ animation loop (3D)
  let activeIdx = -1;
  let last = performance.now();
  let lastDraw = 0, lastInput = 0;
  function frame(t) {
    const dt = Math.min(0.05, (t - last) / 1000);
    last = t;
    if (!drag) {
      const d = target - pos;
      if (Math.abs(d) > 0.0005) pos += d * (1 - Math.exp(-dt * 11));
      else pos = target;
    }
    const settled = !drag && Math.abs(pos - target) < 0.04;
    activeIdx = settled ? target : -1;
    document.body.classList.toggle('moving', !settled);
    // on a handheld: no 3D while a native game has the screen, and 30 fps once the shelf has settled
    const nativeGame = HANDHELD && externalCtx?.native;
    const idle = HANDHELD && settled && !busy && t - lastInput > 1500;
    if (!nativeGame && (!idle || t - lastDraw >= 33) && (!emuOpen || previewing)) { gfx.frame(pos, activeIdx, dt, t); lastDraw = t; }
    pollGamepad(t);
    requestAnimationFrame(frame);
  }

  // ------------------------------------------------------------------ selection + info
  function select(i, sound = true) {
    if (!view.length) return;
    const n = clamp(i, 0, view.length - 1);
    if (n === target) { if (sound && i !== n) Sfx.bump(); return; }
    target = n;
    if (sound) Sfx.move();
    updateInfo();
  }
  const move = (d) => select(target + d);

  function jumpLetter(ch) {
    ch = ch.toLowerCase();
    for (let k = 1; k <= view.length; k++) {
      const i = (target + k) % view.length;
      if (view[i].name.toLowerCase().startsWith(ch)) { select(i); return; }
    }
    Sfx.bump();
  }

  let heroTimer, heroUrl = null, heroFront = 'a';
  function setHero(g) {
    const file = g ? (g.hero || g.cover) : null;
    const url = file ? coverUrl(file) : null;
    if (url === heroUrl) return;
    heroUrl = url;
    const cur = $('#hero-' + heroFront);
    const nextKey = heroFront === 'a' ? 'b' : 'a';
    const next = $('#hero-' + nextKey);
    if (!url) { cur.classList.remove('show'); return; }
    const img = new Image();
    img.onload = () => {
      if (heroUrl !== url) return;
      next.style.backgroundImage = `url("${url}")`;
      next.classList.add('show');
      cur.classList.remove('show');
      heroFront = nextKey;
    };
    img.src = url;
  }

  function updateInfo(now = false) {
    const g = view[target];
    if (!g) { setHero(null); return; }
    $('#title').textContent = g.name;
    const meta = $('#meta');
    meta.replaceChildren();
    const src = document.createElement('span');
    src.className = 'src';
    src.textContent = (g.type === 'app' ? tr('System') : SYSTEMS[sysOf(g)]?.name || 'PC').toUpperCase();
    meta.append(src, g.type === 'app' ? ` · ${target + 1}/${view.length}` : ` · ${g.lastPlayed ? 'PLAYED ' + ago(g.lastPlayed) : 'NEVER PLAYED'} · ${target + 1}/${view.length}`);
    clearTimeout(heroTimer);
    heroTimer = setTimeout(() => setHero(view[target]), now ? 0 : 280);
  }

  // ------------------------------------------------------------------ overlay menus
  function openMenu(o) {
    const items = o.items.filter(Boolean);
    const sel = typeof o.sel === 'string' ? Math.max(0, items.findIndex((it) => it.label === o.sel)) : (o.sel ?? 0);
    overlay = { items, sel, onCancel: o.onCancel };
    const ov = $('#overlay');
    ov.hidden = false;
    ov.classList.toggle('docked', !!o.side);
    ov.classList.toggle('wide', !!o.wide);
    $('#panel-title').textContent = tr(o.title || '');
    $('#panel-extra').replaceChildren(...(o.content ? [o.content] : []));
    const pt = $('#panel-text');
    pt.hidden = !o.text;
    pt.textContent = tr(o.text || '');
    const inp = $('#panel-input');
    inp.hidden = o.input == null;
    if (o.input != null) {
      inp.value = o.input;
      inp.placeholder = o.placeholder || '';
      setTimeout(() => { inp.focus(); inp.select(); }, 0);
    }
    const ul = $('#panel-list');
    ul.replaceChildren();
    overlay.items.forEach((it, i) => {
      const li = document.createElement('li');
      if (it.swatch) {
        const sw = document.createElement('span');
        sw.className = 'swatch';
        applyShell(sw, it.swatch);
        li.append(sw);
      }
      li.append(document.createTextNode(tr(it.label)));
      if (it.note) {
        const n = document.createElement('span');
        n.className = 'note';
        n.textContent = tr(it.note);
        li.append(n);
      }
      if (it.disabled) li.classList.add('disabled');
      if (it.play) li.classList.add('play');
      li.addEventListener('mouseenter', () => selMenu(i, false));
      li.addEventListener('click', () => activate(i));
      ul.append(li);
    });
    selMenu(clamp(overlay.sel, 0, overlay.items.length - 1), false);
  }

  function selMenu(i, sound = true) {
    if (!overlay) return;
    overlay.sel = i;
    const lis = $('#panel-list').children;
    for (let j = 0; j < lis.length; j++) lis[j].classList.toggle('sel', j === i);
    lis[i]?.scrollIntoView({ block: 'nearest' });
    overlay.items[i]?.hover?.();
    if (sound) Sfx.move();
  }

  function stepMenu(d) {
    if (!overlay) return;
    const n = overlay.items.length;
    let i = overlay.sel;
    for (let k = 0; k < n; k++) { i = (i + d + n) % n; if (!overlay.items[i].disabled) break; }
    selMenu(i);
  }

  function activate(i) {
    const it = overlay?.items[i];
    if (!it || it.disabled) { Sfx.bump(); return; }
    Sfx.select();
    it.act?.();
  }

  function closeMenu(cancel = false) {
    if (!overlay) return;
    const o = overlay;
    overlay = null;
    $('#overlay').hidden = true;
    $('#panel-input').blur();
    if (cancel) { Sfx.close(); o.onCancel?.(); }
  }

  function askText(title, value, { text, placeholder } = {}) {
    return new Promise((res) => {
      openMenu({
        title, text, placeholder, input: value,
        items: [
          { label: 'OK', act: () => { const v = $('#panel-input').value; closeMenu(); res(v); } },
          { label: 'Cancel', act: () => { closeMenu(); res(null); } },
        ],
        onCancel: () => res(null),
      });
    });
  }

  function askYesNo(title, text) {
    return new Promise((res) => {
      openMenu({
        title, text,
        items: [
          { label: 'Yes', act: () => { closeMenu(); res(true); } },
          { label: 'No', act: () => { closeMenu(); res(false); } },
        ],
        onCancel: () => res(false),
      });
    });
  }

  // ------------------------------------------------------------------ on-screen keyboard
  // Consoles have no keyboard: D-pad to move, A to type, B to delete, X for capitals, Y for a space,
  // START when done, SELECT to cancel. A real keyboard works too.
  const OSK_ROWS = {
    abc: ['1234567890', 'qwertyuiop', 'asdfghjkl@', 'zxcvbnm-_.'],
    sym: ['!?#$%&*()/', '~`|\\{}[]<>', '=+;:\'",^@ ', '€£°§¿¡«» '],
  };
  const OSK_KEYS = [['shift', 'Aa'], ['sym', '#+='], ['space', 'space'], ['del', '⌫'], ['ok', 'OK']];
  let osk = null;

  function askKeyboard(title, { text, value = '', min = 0 } = {}) {
    return new Promise((res) => {
      const el = document.createElement('div');
      el.className = 'osk';
      osk = { el, value, x: 0, y: 1, layer: 'abc', shift: false, min, res };
      openMenu({ title, text, content: el, items: [], onCancel: () => oskDone(null) });
      oskDraw();
    });
  }
  function oskRows() {
    const rows = OSK_ROWS[osk.layer].map((r) => [...r].map((c) => [c, osk.shift ? c.toUpperCase() : c]));
    return [...rows, OSK_KEYS];
  }
  function oskDraw() {
    const rows = oskRows();
    osk.y = clamp(osk.y, 0, rows.length - 1);
    osk.x = clamp(osk.x, 0, rows[osk.y].length - 1);
    const field = document.createElement('div');
    field.className = 'osk-field';
    field.textContent = osk.value;
    const caret = document.createElement('span');
    caret.className = 'osk-caret';
    field.append(caret);
    const grid = document.createElement('div');
    grid.className = 'osk-grid';
    rows.forEach((row, y) => {
      const r = document.createElement('div');
      r.className = 'osk-row' + (y === rows.length - 1 ? ' osk-actions' : '');
      row.forEach(([k, shown], x) => {
        const b = document.createElement('button');
        b.type = 'button';
        b.textContent = shown === ' ' ? '␣' : shown;
        if (x === osk.x && y === osk.y) b.classList.add('sel');
        if ((k === 'shift' && osk.shift) || (k === 'sym' && osk.layer === 'sym')) b.classList.add('on');
        b.addEventListener('click', () => { osk.x = x; osk.y = y; oskPress(); });
        r.append(b);
      });
      grid.append(r);
    });
    const help = document.createElement('div');
    help.className = 'osk-help';
    help.textContent = `A type · B delete · X capitals · Y space · START done · SELECT cancel · ${osk.value.length} characters`;
    osk.el.replaceChildren(field, grid, help);
  }
  function oskType(c) { if (osk.value.length < 63) osk.value += c; Sfx.move(); oskDraw(); }
  function oskPress() {
    const [k, shown] = oskRows()[osk.y][osk.x];
    if (osk.y < oskRows().length - 1) { oskType(shown); return; }
    if (k === 'shift') osk.shift = !osk.shift;
    else if (k === 'sym') osk.layer = osk.layer === 'abc' ? 'sym' : 'abc';
    else if (k === 'space') { oskType(' '); return; }
    else if (k === 'del') osk.value = osk.value.slice(0, -1);
    else if (k === 'ok') { oskOk(); return; }
    Sfx.select();
    oskDraw();
  }
  function oskOk() {
    if (osk.value.length < osk.min) { Sfx.bump(); toast(`At least ${osk.min} characters`, true); return; }
    oskDone(osk.value);
  }
  function oskDone(v) {
    if (!osk) return;
    const r = osk.res;
    osk = null;
    closeMenu();
    r(v);
  }
  function oskMove(dx, dy) {
    const rows = oskRows();
    if (dy) {
      // keep roughly the same horizontal place when moving between the letter rows and the action row
      const frac = (osk.x + 0.5) / rows[osk.y].length;
      osk.y = (osk.y + dy + rows.length) % rows.length;
      osk.x = Math.floor(frac * rows[osk.y].length);
    } else {
      osk.x = (osk.x + dx + rows[osk.y].length) % rows[osk.y].length;
    }
    Sfx.move();
    oskDraw();
  }
  function oskPad(k) {
    if (k === 'left') oskMove(-1, 0);
    else if (k === 'right') oskMove(1, 0);
    else if (k === 'up') oskMove(0, -1);
    else if (k === 'down') oskMove(0, 1);
    else if (k === 'a') oskPress();
    else if (k === 'b') { osk.value = osk.value.slice(0, -1); Sfx.close(); oskDraw(); }
    else if (k === 'x') { osk.shift = !osk.shift; Sfx.select(); oskDraw(); }
    else if (k === 'y') oskType(' ');
    else if (k === 'start') oskOk();
    else if (k === 'back') { Sfx.close(); oskDone(null); }
  }
  function oskKey(e) {
    const map = { ArrowLeft: 'left', ArrowRight: 'right', ArrowUp: 'up', ArrowDown: 'down' };
    if (map[e.key]) oskPad(map[e.key]);
    else if (e.key === 'Enter') oskOk();
    else if (e.key === 'Escape') { Sfx.close(); oskDone(null); }
    else if (e.key === 'Backspace') oskPad('b');
    else if (e.key.length === 1 && !e.ctrlKey && !e.metaKey) oskType(e.key);
    else return;
    e.preventDefault();
  }

  // ------------------------------------------------------------------ battery, brightness, volume (handhelds)
  let hw = null, hwNoteSeq = 0;
  function showHw(h) {
    hw = h;
    const el = $('#battery');
    if (!el) return;
    const p = h?.battery?.percent ?? h?.percent;
    if (p == null || p < 0) { el.hidden = true; return; }
    el.hidden = false;
    const charging = h.battery?.charging ?? h.charging;
    el.textContent = `${charging ? '⚡' : ''}${p}%`;
    el.classList.toggle('low', !charging && p <= 15);
    el.title = charging ? 'Charging' : 'Battery';
  }
  addEventListener('hwstate', (e) => {
    const h = e.detail;
    showHw(h);
    if (h.noteSeq && h.noteSeq !== hwNoteSeq) { hwNoteSeq = h.noteSeq; if (h.note) toast(h.note); }
  });
  async function hwPoll() {
    if (!CONSOLE) return;
    try { showHw(await api('hw-status')); } catch { /* not a handheld */ }
  }
  const BRIGHTNESS_STEPS = [20, 40, 60, 80, 100];
  async function setBrightness(v) {
    try { showHw(await api('hw-set', { brightness: v })); } catch (e) { toast(e.message, true); }
  }

  // ------------------------------------------------------------------ system updates (handhelds)
  // ------------------------------------------------------------------ Bluetooth (handhelds)
  async function btMenu(sel = 0) {
    closeMenu();
    showBusy('Looking for Bluetooth devices');
    let st;
    try { st = await api('bt-list'); } catch (e) { Sfx.error(); toast(e.message, true); return; } finally { hideBusy(); }
    if (!st.available) {
      openMenu({ title: 'BLUETOOTH', text: st.message || 'No Bluetooth on this console.', items: [{ label: 'Back', act: () => mainMenu('Bluetooth') }], onCancel: () => mainMenu('Bluetooth') });
      return;
    }
    const devs = st.devices || [];
    openMenu({
      title: 'BLUETOOTH', sel,
      text: devs.length ? 'Controllers and headphones nearby. Put a new device in pairing mode first.' : 'Nothing found. Put the controller or headphones in pairing mode and search again.',
      items: [
        ...devs.map((d) => ({ label: d.name, note: `${d.kind === 'controller' ? 'controller · ' : d.kind === 'audio' ? 'audio · ' : ''}${d.connected ? 'connected' : d.paired ? 'paired' : 'new'}`, act: () => btDevice(d) })),
        { label: 'Search again', act: () => btMenu(devs.length) },
        { label: 'Back', act: () => mainMenu('Bluetooth') },
      ],
      onCancel: () => mainMenu('Bluetooth'),
    });
  }
  function btDevice(d) {
    openMenu({
      title: d.name.toUpperCase(),
      text: d.kind === 'controller' ? 'A controller: once connected it works in the shelf and in games.' : d.kind === 'audio' ? 'Headphones or a speaker: sound goes there while connected.' : '',
      items: [
        !d.connected && { label: d.paired ? 'Connect' : 'Pair and connect', act: async () => { await run('bt-connect', { mac: d.mac }, 'Pairing and connecting'); btMenu(); } },
        d.connected && { label: 'Disconnect', act: async () => { await run('bt-disconnect', { mac: d.mac }, 'Disconnecting'); btMenu(); } },
        d.paired && { label: 'Forget this device', act: async () => { await run('bt-forget', { mac: d.mac }, 'Forgetting'); btMenu(); } },
        { label: 'Back', act: () => btMenu() },
      ],
      onCancel: () => btMenu(),
    });
  }

  // ------------------------------------------------------------------ copy games over Wi-Fi (handhelds)
  let uploadTimer = null;
  async function uploadMenu() {
    closeMenu();
    let st;
    try { st = await api('upload-start'); } catch (e) { Sfx.error(); toast(e.message, true); return; }
    const show = (s) => openMenu({
      title: 'COPY GAMES OVER WI-FI',
      text: s.on ? `On a phone or PC on the same Wi-Fi, open\n${s.address}\nand type the code  ${s.code}\nDrop ROM files on the page: they appear here by themselves.` : 'The page could not start. Is Wi-Fi connected?',
      items: [{ label: 'Done', act: stop }], onCancel: stop,
    });
    const stop = async () => { clearInterval(uploadTimer); uploadTimer = null; closeMenu(); api('upload-stop').catch(() => {}); await rescanConsole(true).catch(() => {}); mainMenu('Copy games over Wi-Fi'); };
    show(st);
    clearInterval(uploadTimer);
    uploadTimer = setInterval(async () => { try { const s = await api('upload-status'); if (overlay && $('#panel-title').textContent === 'COPY GAMES OVER WI-FI') show(s); } catch { /* ignore */ } }, 3000);
  }

  // ------------------------------------------------------------------ online play nearby (handhelds)
  // `link`: a Game Boy game joining a friend's link cable with its own game (both run on both sides)
  async function lanMenu(link = null) {
    closeMenu();
    showBusy(link ? 'Looking for a link cable nearby' : 'Looking for games nearby');
    let st;
    try { st = await api('lan-hosts'); } catch (e) { Sfx.error(); toast(e.message, true); return; } finally { hideBusy(); }
    const hosts = (st.hosts || []).filter((h) => String(h.system).endsWith('+link') === !!link);
    const back = () => (link ? cartMenu() : mainMenu('Join a game nearby'));
    const text = link
      ? (hosts.length ? 'Plug your game into theirs: both Game Boys run on both consoles, like two consoles on one cable. Trades, battles and two-player games work; each side keeps its own save.' : 'Nobody is holding out a link cable nearby. On the other console, open their game\'s menu and pick Link cable: host.')
      : (hosts.length ? 'Games friends are hosting on this network. You get the game from them; NES: you are controller 2.' : 'No game is being hosted nearby. On the other console, open a game\'s menu and pick Play online.');
    openMenu({
      title: link ? 'LINK CABLE' : 'JOIN A GAME NEARBY',
      text,
      items: [
        ...hosts.map((h) => ({ label: `${h.game} on ${h.name}`, note: (SYSTEMS[h.system.replace('+link', '')]?.name || h.system) + (link ? ' · link cable' : ''), act: async () => {
          const r = await run('lan-join', { address: h.address, id: link ? link.id : '' }, link ? 'Plugging in' : 'Joining');
          if (r && !r.fake) { externalCtx = { g: link || { id: '', name: h.game, system: h.system }, start: Date.now(), native: true }; document.body.classList.add('playing'); }
          else if (r) toast('Joining works on the console (the game comes from the host)');
        } })),
        { label: 'Search again', act: () => lanMenu(link) },
        { label: 'Back', act: back },
      ],
      onCancel: back,
    });
  }

  // ------------------------------------------------------------------ cheats (handhelds): codes per game, read by the native player
  async function cheatsMenu(g, sel = 0, st = null) {
    closeMenu();
    if (!st) { try { st = await api('cheats-list', { id: g.id }); } catch (e) { Sfx.error(); toast(e.message, true); return; } }
    const list = st.cheats || [];
    const save = async (cheats, i) => { try { cheatsMenu(g, i, await api('cheats-set', { id: g.id, cheats })); } catch (e) { Sfx.error(); toast(e.message, true); cheatsMenu(g, i, st); } };
    const pick = (i) => {
      const c = list[i];
      openMenu({
        title: c.name.toUpperCase(), text: `${c.code}\n${c.on ? 'On: applied while the game runs. Achievements pause while any cheat is on.' : 'Off.'}`,
        items: [
          { label: c.on ? 'Switch off' : 'Switch on', act: () => save(list.map((x, k) => (k === i ? { ...x, on: !x.on } : x)), i) },
          { label: 'Remove', act: () => save(list.filter((_, k) => k !== i), 0) },
          { label: 'Back', act: () => cheatsMenu(g, i, st) },
        ],
        onCancel: () => cheatsMenu(g, i, st),
      });
    };
    openMenu({
      title: 'CHEATS', sel,
      text: `${st.formats || ''}\nCheats pause achievements and are off in online play. Rewind: hold L2 in the game.`,
      items: [
        ...list.map((c, i) => ({ label: c.name, note: c.on ? 'ON' : 'off', act: () => pick(i) })),
        { label: 'Add a code…', act: async () => {
            closeMenu();
            const code = await askKeyboard('CHEAT CODE', { min: 3 });
            if (code == null) return cheatsMenu(g, list.length, st);
            const name = await askKeyboard('NAME (OPTIONAL)', { min: 0 });
            save([...list, { on: true, name: name || '', code }], list.length);
          } },
        { label: 'Find cheats online', note: 'libretro database', act: async () => {
            const found = await run('cheats-find', { id: g.id }, 'Looking the game up', { keepMenu: true });
            if (!found) return;
            const have = new Set(list.map((c) => c.code));
            const text = found.found.length ? `From ${found.file}. Pick one to add it, switched on.${found.skipped ? ` ${found.skipped} code${found.skipped > 1 ? 's' : ''} this player can't use left out.` : ''}`
              : found.file ? `The database has ${found.file}, but none of its codes are in a form this player can use.`
              : found.candidates?.length ? `No exact match. Names nearby: ${found.candidates.join(', ')}` : "Nothing in the database under this game's name.";
            openMenu({
              title: 'CHEATS FOUND', text,
              items: [
                ...found.found.map((c) => ({ label: c.name, note: have.has(c.code) ? 'added' : c.code, act: () => { if (!have.has(c.code)) list.push({ on: true, name: c.name, code: c.code }); save(list, list.length - 1); } })),
                found.found.length > 1 && { label: 'Add them all (switched off)', act: () => save([...list, ...found.found.filter((c) => !have.has(c.code)).map((c) => ({ on: false, name: c.name, code: c.code }))], 0) },
                { label: 'Back', act: () => cheatsMenu(g, 0, st) },
              ],
              onCancel: () => cheatsMenu(g, 0, st),
            });
          } },
        { label: 'Back', act: () => cartMenu(g) },
      ],
      onCancel: () => cartMenu(g),
    });
  }

  // ------------------------------------------------------------------ search, media and files (the stock firmware's extras)
  async function searchGames() {
    const v = await askText('SEARCH GAMES', search, { text: 'Type part of a name. An empty search shows everything again.' });
    if (v == null) return mainMenu('Search');
    search = v.trim();
    await run('settings', {}, 'Searching');
    select(0, false);
    toast(search ? `${view.length} ${view.length === 1 ? 'game' : 'games'} for "${search}"` : 'Search cleared');
  }
  function openApp(g) {
    const k = g.id.slice(4);
    const ki = MEDIA_KINDS.findIndex((m) => m[0] === k);
    if (ki >= 0) return mediaList(k, ki, 0);
    if (k === 'files') return filesMenu('');
  }
  const MEDIA_KINDS = [['music', 'Music', 'mp3, flac, ogg…'], ['video', 'Videos', 'mp4, mkv, avi…'], ['pictures', 'Pictures', 'jpg, png…'], ['books', 'Books', 'txt, pdf']];
  function mediaMenu(sel = 0) {
    openMenu({
      title: 'MEDIA', sel,
      text: 'Files from the games card, in folders named music, videos, pictures and books (any subfolders). Music and videos play on top of the shelf: A pauses, left and right seek, L and R change track, up and down set the volume, B or START leaves.',
      items: [
        ...MEDIA_KINDS.map(([k, label, note], i) => ({ label, note, act: () => mediaList(k, i, 0) })),
        { label: 'Back', act: () => closeMenu() },
      ],
      onCancel: () => closeMenu(),
    });
  }
  async function mediaList(kind, ki, sel = 0) {
    const st = await run('media-list', { kind }, 'Looking on the cards', { keepMenu: true });
    if (!st) return mediaMenu(ki);
    const items = st.items || [];
    const size = (n) => (n >= 1 << 20 ? `${n >> 20} MB` : `${Math.max(1, n >> 10)} KB`);
    const folder = { music: 'music', video: 'videos', pictures: 'pictures', books: 'books' }[kind];
    openMenu({
      title: MEDIA_KINDS[ki][1].toUpperCase(), sel,
      text: items.length ? `${items.length} files` : `Nothing found. Put the files in a folder named ${folder} on the games card.`,
      items: [
        ...items.map((f, i) => ({ label: f.name, note: `${f.dir} · ${size(f.size)}`, act: () =>
          kind === 'pictures' ? pictureView(items, i, ki) : kind === 'books' ? bookMenu(f, 0, ki, i) : playMedia(kind, f, ki, i) })),
        { label: 'Back', act: () => mediaMenu(ki) },
      ],
      onCancel: () => mediaMenu(ki),
    });
  }
  async function playMedia(kind, f, ki, i) {
    closeMenu();
    const st = await run('media-play', { kind, path: f.path }, 'Starting');
    if (st) toast(st.fake ? `Pretend playing ${f.name} (the console plays it with mpv)` : `Playing ${f.name}`);
  }
  async function pictureView(items, i, ki) {
    const f = items[i];
    const st = await run('media-pic', { path: f.path }, '', { keepMenu: true });
    if (!st) return mediaList('pictures', ki, i);
    const img = document.createElement('img');
    img.src = `/covers/${st.file}`;
    img.style.cssText = 'max-width:100%;max-height:52vh;display:block;margin:0 auto 8px;border-radius:4px';
    openMenu({
      title: f.name.toUpperCase(), wide: true, content: img,
      items: [
        i + 1 < items.length && { label: 'Next', note: `${i + 2} of ${items.length}`, act: () => pictureView(items, i + 1, ki) },
        i > 0 && { label: 'Previous', note: `${i} of ${items.length}`, act: () => pictureView(items, i - 1, ki) },
        { label: 'Back', act: () => mediaList('pictures', ki, i) },
      ],
      onCancel: () => mediaList('pictures', ki, i),
    });
  }
  async function bookMenu(f, page, ki, i) {
    const st = await run('read', { path: f.path, page }, page === 0 ? 'Opening' : '', { keepMenu: true });
    if (!st) return mediaList('books', ki, i);
    openMenu({
      title: `${(st.file || f.name).toUpperCase()} · PAGE ${st.page + 1}/${st.pages}`, text: st.text,
      items: [
        st.page + 1 < st.pages && { label: 'Next page', note: `${st.page + 2} of ${st.pages}`, act: () => bookMenu(f, st.page + 1, ki, i) },
        st.page > 0 && { label: 'Previous page', note: `${st.page} of ${st.pages}`, act: () => bookMenu(f, st.page - 1, ki, i) },
        { label: 'Close', act: () => mediaList('books', ki, i) },
      ],
      onCancel: () => mediaList('books', ki, i),
    });
  }
  async function filesMenu(path, sel = 0) {
    const st = await run('files-list', { path }, '', { keepMenu: true });
    if (!st) return closeMenu();
    const items = st.items || [];
    const size = (n) => (n >= 1 << 20 ? `${n >> 20} MB` : `${Math.max(1, n >> 10)} KB`);
    const back = () => (path ? filesMenu('') : closeMenu());
    openMenu({
      title: path ? path.split('/').pop().toUpperCase() : 'FILES', sel,
      text: path ? `${path} · ${items.length} items` : 'The games cards. Pick one to browse it; on a file or folder, A offers to open, move or delete it.',
      items: [
        st.parent != null && { label: '..', note: 'up', act: () => filesMenu(st.parent) },
        ...items.map((f) => ({ label: f.name, note: f.dir ? 'folder' : size(f.size), act: () => (!path || f.root ? filesMenu(f.path) : fileMenu(f, path)) })),
        path && { label: 'New folder…', act: async () => {
            const v = await askText('NEW FOLDER', '');
            if (v && v.trim()) { if (await run('file-mkdir', { path, name: v.trim() }, '')) toast('Done'); }
            filesMenu(path);
          } },
        { label: 'Back', act: back },
      ],
      onCancel: back,
    });
  }
  function fileMenu(f, dir) {
    openMenu({
      title: f.name.toUpperCase(), side: true,
      items: [
        f.dir && { label: 'Open', act: () => filesMenu(f.path) },
        { label: 'Move to…', note: 'a folder of this card', act: async () => {
            const st = await run('file-dests', { path: f.path }, '', { keepMenu: true });
            if (!st) return filesMenu(dir);
            openMenu({
              title: 'MOVE TO', text: `Where should "${f.name}" go?`,
              items: [
                ...(st.dests || []).map((d) => ({ label: d.name, act: async () => { if (await run('file-move', { path: f.path, to: d.path }, 'Moving')) toast('Done'); filesMenu(dir); } })),
                { label: 'Back', act: () => filesMenu(dir) },
              ],
              onCancel: () => filesMenu(dir),
            });
          } },
        { label: 'Delete', act: async () => {
            if (await askYesNo('DELETE?', `Delete "${f.name}" from the card? This cannot be undone.${f.dir ? ' Only an empty folder can be deleted.' : ''}`)) { if (await run('file-delete', { path: f.path }, 'Deleting')) toast('Done'); }
            filesMenu(dir);
          } },
        { label: 'Back', act: () => filesMenu(dir) },
      ],
      onCancel: () => filesMenu(dir),
    });
  }

  // ------------------------------------------------------------------ manuals and screenshots (handhelds)
  async function manualMenu(g, page) {
    const st = await run('manual', { id: g.id, page }, page === 0 ? 'Opening the manual' : '', { keepMenu: true });
    if (!st) return cartMenu();
    openMenu({
      title: `${g.name.toUpperCase()} · PAGE ${st.page + 1}/${st.pages}`, text: st.text,
      items: [
        st.page + 1 < st.pages && { label: 'Next page', note: `${st.page + 2} of ${st.pages}`, act: () => manualMenu(g, st.page + 1) },
        st.page > 0 && { label: 'Previous page', note: `${st.page} of ${st.pages}`, act: () => manualMenu(g, st.page - 1) },
        { label: 'Close', act: () => cartMenu() },
      ],
      onCancel: () => cartMenu(),
    });
  }
  async function shotsMenu(g, sel = 0) {
    const st = await run('shots-list', { id: g.id }, '', { keepMenu: true });
    if (!st) return cartMenu();
    const shots = st.shots || [];
    openMenu({
      title: 'SCREENSHOTS', sel,
      text: shots.length ? 'A screenshot can be the cover of a game that has none.' : 'No screenshots yet. In a game: MENU + X, or Screenshot in the pause menu.',
      items: [
        ...shots.map((f, i) => ({ label: `Screenshot ${f.replace('.png', '')}`, act: () => openMenu({
            title: `SCREENSHOT ${f.replace('.png', '')}`, text: '', wide: true, content: (() => {
              const img = Object.assign(document.createElement('img'), { alt: 'screenshot', style: 'display:block;width:100%;max-height:260px;object-fit:contain;image-rendering:pixelated;margin:6px 0 10px' });
              fetch(`covers/shots/${g.id}/${f}`).then((r) => r.blob()).then((b) => { img.src = URL.createObjectURL(b); }).catch(() => {});
              return img;
            })(),
            items: [
              { label: 'Use as the cover', act: async () => { if (await run('shot-cover', { id: g.id, file: f }, 'Setting the cover')) toast('Screenshot set as the cover'); cartMenu(); } },
              { label: 'Delete', act: async () => { await run('shot-delete', { id: g.id, file: f }, 'Deleting'); shotsMenu(g, Math.max(0, i - 1)); } },
              { label: 'Back', act: () => shotsMenu(g, i) },
            ],
            onCancel: () => shotsMenu(g, i),
          }) })),
        { label: 'Back', act: () => cartMenu() },
      ],
      onCancel: () => cartMenu(),
    });
  }

  // ------------------------------------------------------------------ save sync with another shelf on the network
  async function syncMenu() {
    openMenu({
      title: 'SYNC SAVES',
      text: 'Saves, auto and quick states, cheats and button maps go both ways between this shelf and the console (or another PC) on the same network: the newer copy wins. Games match by console and name.',
      items: [
        { label: 'Let the other device connect', note: 'shows an address and a code', act: async () => {
            const st = await run('sync-start', {}, 'Opening', { keepMenu: true });
            if (!st) return syncMenu();
            openMenu({
              title: 'SYNC SAVES',
              text: st.on ? `On the other device, pick MENU > Sync saves > Connect to the other device, and type\n${st.address}\nand the code  ${st.code}` : 'The sync page could not start.',
              items: [{ label: 'Done', act: async () => { await api('sync-stop'); syncMenu(); } }],
              onCancel: async () => { await api('sync-stop'); syncMenu(); },
            });
          } },
        { label: 'Connect to the other device…', note: 'type its address and code', act: async () => {
            closeMenu();
            const address = await askText('ADDRESS SHOWN ON THE OTHER DEVICE', '', { placeholder: '192.168.1.20:47904' });
            if (!address) return syncMenu();
            const code = await askKeyboard('ITS 4-DIGIT CODE', { min: 4 });
            if (code == null) return syncMenu();
            const r = await run('sync-run', { address, code }, 'Comparing saves');
            if (!r) return syncMenu();
            const text = r.matched === 0 ? `No game in common with that device (it has ${r.remoteGames} games with saves). Games match by console and name.`
              : `${r.matched} games in common.\n${r.pulled} newer files copied here, ${r.pushed} sent over.${r.pulled + r.pushed === 0 ? ' Everything was already the same.' : ''}`;
            openMenu({ title: 'SAVES SYNCED', text, items: [{ label: 'OK', act: () => mainMenu('Sync saves') }], onCancel: () => mainMenu('Sync saves') });
          } },
        { label: 'Back', act: () => mainMenu('Sync saves') },
      ],
      onCancel: () => mainMenu('Sync saves'),
    });
  }

  // ------------------------------------------------------------------ stick light (handhelds): the RGB ring around the left stick
  const LED_MODES = [['off', 'Off'], ['solid', 'Solid'], ['breathe', 'Breathe'], ['rainbow', 'Rainbow']];
  const LED_COLORS = [['#20b4ff', 'Sky blue'], ['#ff2bd6', 'Pink'], ['#ff3030', 'Red'], ['#ff9a00', 'Orange'], ['#ffe600', 'Yellow'], ['#2bff5a', 'Green'], ['#8a4dff', 'Purple'], ['#ffffff', 'White']];
  async function ledMenu(sel = 0, st = null) {
    closeMenu();
    if (!st) { try { st = await api('led-status'); } catch (e) { Sfx.error(); toast(e.message, true); return; } }
    if (st.error) toast(st.error, true);
    if (st.available === false) { toast('This console has no stick light', true); mainMenu('Stick light'); return; }
    const s = st.setting || {};
    const mode = s.mode || 'solid', color = (s.color || '#20b4ff').toLowerCase(), bright = s.brightness ?? 60;
    const next = (list, cur) => list[(Math.max(0, list.findIndex((x) => x[0] === cur)) + 1) % list.length][0];
    const set = async (body, i) => { try { ledMenu(i, await api('led-set', body)); } catch (e) { Sfx.error(); toast(e.message, true); } };
    window.dispatchEvent(new CustomEvent('sticklight', { detail: s }));
    openMenu({
      title: 'STICK LIGHT', sel,
      text: st.fake ? 'The light ring around the left stick. On a PC this only remembers the setting.' : 'The light ring around the left stick. Remembered, and set again at every start.',
      items: [
        { label: 'Effect', note: (LED_MODES.find((m) => m[0] === mode) || LED_MODES[1])[1], act: () => set({ mode: next(LED_MODES, mode) }, 0) },
        { label: 'Colour', note: (LED_COLORS.find((c) => c[0] === color) || [color, color])[1], act: () => set({ color: next(LED_COLORS, color) }, 1) },
        { label: 'Brightness', note: `${bright}%`, act: () => set({ brightness: BRIGHTNESS_STEPS.find((x) => x > bright) ?? BRIGHTNESS_STEPS[0] }, 2) },
        { label: 'Back', act: () => mainMenu('Stick light') },
      ],
      onCancel: () => mainMenu('Stick light'),
    });
  }

  // ------------------------------------------------------------------ get ports (handhelds): PortMaster's catalogue
  let portsQ = { query: '', rtr: true, offset: 0 };
  async function portsMenu(q = portsQ) {
    portsQ = q;
    closeMenu();
    showBusy('Reading PortMaster\'s catalogue');
    let st;
    try { st = await api('ports-list', q); } catch (e) { Sfx.error(); toast(e.message, true); return; } finally { hideBusy(); }
    const ports = st.ports || [];
    openMenu({
      title: 'GET PORTS', sel: 2,
      text: `${st.total} ports from PortMaster, downloaded over Wi-Fi into the ports folder. Ready-to-run ones need nothing else; the others need the game's own files. Experimental: whether a port runs depends on the port.`,
      items: [
        { label: q.query ? 'Search again…' : 'Search…', note: q.query, act: async () => { closeMenu(); const s = await askKeyboard('SEARCH PORTS', { min: 1 }); portsMenu(s == null ? q : { query: s, rtr: false, offset: 0 }); } },
        { label: q.rtr ? 'Showing: ready to run' : 'Showing: all ports', note: q.rtr ? 'A: show all' : 'A: ready-to-run only', act: () => portsMenu({ ...q, rtr: !q.rtr, offset: 0 }) },
        ...ports.map((p) => ({ label: p.title, note: `${p.rtr ? '' : 'needs game files · '}${Math.round(p.size / 1e6)} MB`, act: () => portMenu(p) })),
        q.offset + ports.length < st.total && { label: 'More…', note: `${q.offset + ports.length} of ${st.total}`, act: () => portsMenu({ ...q, offset: q.offset + 60 }) },
        q.offset > 0 && { label: 'Previous page', act: () => portsMenu({ ...q, offset: Math.max(0, q.offset - 60) }) },
        { label: 'Back', act: () => mainMenu('Get ports') },
      ],
      onCancel: () => mainMenu('Get ports'),
    });
  }
  function portMenu(p) {
    const text = `${(p.desc || '').slice(0, 260)}${(p.desc || '').length > 260 ? '…' : ''}\n${Math.round(p.size / 1e6)} MB · ${(p.genres || []).join(', ')} · by ${(p.porter || []).join(', ')}` + (p.rtr ? '' : `\nNeeds game files: ${p.inst || 'see the port\'s notes'}`);
    openMenu({
      title: p.title.toUpperCase(), text,
      items: [{ label: 'Install', act: () => installPort(p) }, { label: 'Back', act: () => portsMenu() }],
      onCancel: () => portsMenu(),
    });
  }
  async function installPort(p) {
    closeMenu();
    try { await api('ports-install', { name: p.name }); } catch (e) { Sfx.error(); toast(e.message, true); return; }
    showBusy('Starting the download');
    for (;;) {
      await sleep(700);
      let st;
      try { st = await api('ports-status'); } catch { continue; }
      if (st.done) {
        hideBusy();
        if (st.error) { Sfx.error(); toast(`${p.title}: ${st.error}`, true); }
        else { toast(`${p.title} installed: it is on the shelf as a PC port`); await rescanConsole(true).catch(() => {}); }
        portsMenu();
        return;
      }
      showBusy(st.total ? `${st.step}: ${Math.round(st.got / 1e6)} of ${Math.round(st.total / 1e6)} MB` : st.step);
    }
  }

  // ------------------------------------------------------------------ RetroAchievements (handhelds)
  async function raMenu() {
    closeMenu();
    let st = {};
    try { st = await api('ra-status'); } catch { /* not a handheld */ }
    const user = st.user;
    openMenu({
      title: 'RETROACHIEVEMENTS',
      text: user ? `Logged in as ${user}. Achievements are checked while you play (softcore, as save states are allowed) and a banner shows each unlock; they count on retroachievements.org.`
        : 'Earn the achievements of retroachievements.org while you play Game Boy, Game Boy Color, NES and Game Boy Advance games (free account at retroachievements.org).',
      items: [
        !user && { label: 'Log in', act: async () => {
          closeMenu();
          const u = await askKeyboard('RETROACHIEVEMENTS USER NAME', { min: 1 });
          if (u == null) { raMenu(); return; }
          const p = await askKeyboard(`PASSWORD FOR ${u.toUpperCase()}`, { min: 1 });
          if (p == null) { raMenu(); return; }
          const r = await run('ra-login', { user: u, password: p }, 'Logging in');
          if (r) toast(`Logged in as ${r.user}: achievements count from the next game`);
          raMenu();
        } },
        user && { label: 'Log out', act: async () => { await run('ra-logout', {}, 'Logging out'); raMenu(); } },
        { label: 'Back', act: () => mainMenu('RetroAchievements') },
      ],
      onCancel: () => mainMenu('RetroAchievements'),
    });
  }

  async function updateMenu() {
    closeMenu();
    showBusy('Looking for updates');
    let st;
    try { st = await api('update-check'); } catch (e) { Sfx.error(); toast(e.message, true); return; } finally { hideBusy(); }
    const found = (st.found || []).filter((u) => !u.same);
    const text = `This console: ${st.current}` + (st.staged ? '\n\nAn update is ready and installs at the next restart.'
      : found.length ? `\n\nUpdate found on a card: ${found[0].version}` : '\n\nNo update on the cards. Put the "cartridge-update" folder from a new build on the games card.');
    openMenu({
      title: 'SYSTEM UPDATE',
      text,
      items: [
        st.staged && { label: 'Restart now and install', act: () => power('reboot') },
        ...found.map((u) => ({ label: `Install ${u.version}`, act: async () => {
            const r = await run('update-apply', { path: u.path }, 'Copying the update to the system card');
            if (!r) { updateMenu(); return; }
            openMenu({ title: 'SYSTEM UPDATE', text: `${r.staged} is ready. The console installs it while restarting (about a minute); your games, saves and settings stay.`,
              items: [{ label: 'Restart now', act: () => power('reboot') }, { label: 'Later', act: () => mainMenu('System update') }], onCancel: () => mainMenu('System update') });
          } })),
        { label: 'Download the latest build', note: githubToken ? 'over Wi-Fi' : 'needs github.txt on the card', act: async () => {
            closeMenu();
            if (!(await run('update-online-start', {}, 'Looking for the latest build'))) { updateMenu(); return; }
            showBusy('Downloading');
            let r;
            for (;;) {
              await new Promise((res) => setTimeout(res, 700));
              try { r = await api('update-online-status'); } catch (e) { hideBusy(); toast(e.message, true); updateMenu(); return; }
              if (r.done) break;
              showBusy(r.total ? `${r.step}: ${Math.round(r.got / 1e6)} of ${Math.round(r.total / 1e6)} MB` : r.step);
            }
            hideBusy();
            if (r.error) { toast(r.error, true); updateMenu(); return; }
            openMenu({ title: 'UPDATE DOWNLOADED', text: `${r.version} is downloaded and checked. Installing stages it for the next restart; your games, saves and settings stay.`,
              items: [
                { label: `Install ${r.version}`, act: async () => {
                    const a = await run('update-online-apply', {}, 'Copying the update to the system card');
                    if (!a) { updateMenu(); return; }
                    openMenu({ title: 'SYSTEM UPDATE', text: `${a.staged} is ready. The console installs it while restarting (about a minute); your games, saves and settings stay.`,
                      items: [{ label: 'Restart now', act: () => power('reboot') }, { label: 'Later', act: () => mainMenu('System update') }], onCancel: () => mainMenu('System update') });
                  } },
                { label: 'Not now', act: () => mainMenu('System update') },
              ], onCancel: () => mainMenu('System update') });
          } },
        { label: 'Check again', act: () => updateMenu() },
        { label: 'Back', act: () => mainMenu('System update') },
      ],
      onCancel: () => mainMenu('System update'),
    });
  }

  // ------------------------------------------------------------------ Wi-Fi (handhelds)
  const BARS = ['▂', '▂▄', '▂▄▆', '▂▄▆█'];
  async function wifiMenu(sel = 0) {
    closeMenu();
    showBusy('Looking for Wi-Fi networks');
    let st;
    try { st = await api('wifi-list'); } catch (e) { Sfx.error(); toast(e.message, true); return; } finally { hideBusy(); }
    if (!st.available) {
      openMenu({ title: 'WI-FI', text: st.message || 'No Wi-Fi on this console.', items: [{ label: 'Back', act: () => mainMenu('Wi-Fi') }], onCancel: () => mainMenu('Wi-Fi') });
      return;
    }
    const nets = st.networks || [];
    openMenu({
      title: 'WI-FI',
      sel,
      text: st.connected ? `Connected to ${st.connected}${st.ip ? ` · address ${st.ip}` : ''}` : (nets.length ? 'Not connected. Pick your network:' : 'No networks found nearby.'),
      items: [
        ...nets.map((n) => ({
          label: n.name,
          note: n.connected ? 'connected' : `${n.known ? 'saved · ' : ''}${n.security === 'open' ? 'open · ' : ''}${BARS[clamp(n.bars - 1, 0, 3)]}`,
          act: () => wifiNetwork(n, st),
        })),
        { label: 'Search again', act: () => wifiMenu(nets.length) },
        { label: 'Back', act: () => mainMenu('Wi-Fi') },
      ],
      onCancel: () => mainMenu('Wi-Fi'),
    });
  }
  async function wifiNetwork(n, st) {
    if (n.connected || n.known) {
      openMenu({
        title: n.name.toUpperCase(),
        text: n.connected ? `Connected${st.ip ? `. Address: ${st.ip}` : ''}` : 'Saved network.',
        items: [
          !n.connected && { label: 'Connect', act: () => wifiConnect(n.name) },
          n.connected && { label: 'Disconnect', act: async () => { await run('wifi-disconnect', {}, 'Disconnecting'); wifiMenu(); } },
          { label: 'Forget this network', act: async () => {
              if (await askYesNo('FORGET NETWORK?', `${n.name} and its password will be removed from this console.`)) {
                await run('wifi-forget', { name: n.name }, 'Forgetting');
              }
              wifiMenu();
            } },
          { label: 'Back', act: () => wifiMenu() },
        ],
        onCancel: () => wifiMenu(),
      });
      return;
    }
    if (n.security === 'open') { wifiConnect(n.name); return; }
    if (n.security !== 'psk') { toast('Work and school networks (802.1X) are not supported yet.', true); return; }
    closeMenu();
    const pass = await askKeyboard(`PASSWORD FOR ${n.name.toUpperCase()}`, { min: 8 });
    if (pass == null) { wifiMenu(); return; }
    wifiConnect(n.name, pass);
  }
  async function wifiConnect(name, passphrase) {
    const st = await run('wifi-connect', { name, passphrase }, `Connecting to ${name}`);
    if (st) Sfx.select();
    wifiMenu();
  }

  // ------------------------------------------------------------------ actions
  async function run(name, body, busyText, { keepMenu = false } = {}) {
    if (!keepMenu) closeMenu();
    showBusy(busyText || 'Working');
    try {
      const st = await api(name, body);
      if (!st.cancelled && st.library) setLibrary(st, st.gameId ?? body?.id);
      if (st.message) toast(st.message);
      return st;
    } catch (e) {
      Sfx.error();
      toast(e.message, true);
      return null;
    } finally {
      hideBusy();
    }
  }

  async function play(opts = {}) {
    const g = view[target];
    if (!g || busy) return;
    if (g.type === 'rom') { playRom(g, opts); return; }
    busy = true;
    document.body.classList.add('playing');
    $('#scene-name').textContent = g.name;
    await gfx.playOpen(target, Sfx).catch(() => {});
    Sfx.launch();
    await sleep(700);
    document.body.classList.add('power-off');
    await sleep(450);
    $('#loading-name').textContent = g.name;
    $('#loading').hidden = false;

    let err = null, st = null;
    try { st = await api('launch', { id: g.id }); } catch (e) { err = e; }
    await sleep(err ? 300 : 2600);

    $('#loading').hidden = true;
    document.body.classList.remove('power-off');
    document.body.classList.add('power-on');
    setTimeout(() => document.body.classList.remove('power-on'), 520);
    if (err) { Sfx.error(); toast(err.message, true); }
    await gfx.playEject(Sfx).catch(() => {});
    document.body.classList.remove('playing');
    if (st) setLibrary(st, g.id);
    busy = false;
  }

  async function addGame() {
    const st = await run('add-game', {}, 'Pick a game in the window that just opened');
    if (st && !st.cancelled) {
      const g = view[target];
      toast(`Added ${g?.name || 'game'}! Press ▲ to rename or change its cover`);
    }
  }

  async function scanSteam() {
    const st = await run('import-steam', {}, 'Scanning Steam library');
    if (st?.result) {
      const r = st.result;
      if (!r.found) toast('No installed Steam games found', true);
      else toast(`Steam scan: ${r.added} new, ${r.removed} removed`);
    }
  }

  async function sgdbSetup() {
    const key = await askText('STEAMGRIDDB SETUP', '', {
      text: 'Free, nicer cover art for every game:\n1. Log in at steamgriddb.com\n2. Open Preferences → API\n3. Generate a key and paste it below',
      placeholder: 'paste your API key',
    });
    if (key == null) return;
    const st = await run('set-key', { key }, 'Checking key');
    if (st && st.sgdb) {
      toast('SteamGridDB connected!');
      if (view.length && await askYesNo('FETCH COVERS?', 'Download SteamGridDB covers for every game on your shelf now?')) {
        await run('refresh-covers', {}, 'Fetching covers from SteamGridDB');
      }
    }
  }

  function onlineArt(g, kind) {
    if (!sgdb) { sgdbSetup(); return; }
    run(kind, { id: g.id }, 'Searching SteamGridDB', { keepMenu: true });
  }

  function colorMenu(g) {
    const original = shellKey(g);
    const idx = target;
    const keys = Object.keys(SHELLS);
    openMenu({
      title: 'CARTRIDGE COLOR',
      side: true,
      sel: keys.indexOf(original),
      items: keys.map((k) => ({
        label: SHELLS[k].name,
        swatch: k,
        hover: () => gfx.previewShell(idx, k),
        act: () => run('update', { id: g.id, color: k }, 'Saving'),
      })),
      onCancel: () => gfx.previewShell(idx, original),
    });
  }

  // ------------------------------------------------------------------ game info panel
  function fmtTime(mins) {
    if (mins == null) return '—';
    if (mins < 1) return 'under a minute';
    if (mins < 60) return `${Math.round(mins)} min`;
    const h = Math.floor(mins / 60), m = Math.round(mins % 60);
    return m ? `${h} h ${m} min` : `${h} h`;
  }
  function fmtDate(iso) {
    if (!iso) return '—';
    const d = new Date(iso);
    return isNaN(d) ? '—' : d.toLocaleDateString(undefined, { day: 'numeric', month: 'short', year: 'numeric' });
  }

  function detailsContent(g) {
    const wrap = document.createElement('div');
    wrap.className = 'details';
    const banner = document.createElement('div');
    banner.className = 'd-banner';
    const art = g.hero || g.cover;
    if (art) banner.style.backgroundImage = `url("${coverUrl(art)}")`;
    const tag = document.createElement('span');
    tag.className = 'd-sys';
    tag.textContent = (SYSTEMS[sysOf(g)]?.name || 'PC').toUpperCase();
    banner.append(tag);
    const stats = document.createElement('div');
    stats.className = 'd-stats';
    const cell = (label, value) => {
      const c = document.createElement('div');
      const b = document.createElement('b'); b.textContent = label;
      const v = document.createElement('span'); v.textContent = value;
      c.append(b, v);
      stats.append(c);
      return v;
    };
    const plays = g.plays || 0;
    cell('LAUNCHED', plays ? `${plays} time${plays === 1 ? '' : 's'}` : 'never');
    const timeEl = cell('PLAY TIME', g.type === 'rom' ? fmtTime((g.playtime || 0) / 60) : g.type === 'steam' ? '…' : 'not tracked');
    const lastEl = cell('LAST PLAYED', g.lastPlayed ? ago(g.lastPlayed).toLowerCase() : 'never');
    cell('ADDED', fmtDate(g.added));
    wrap.append(banner, stats);
    if (g.type === 'steam') {
      // Steam's own numbers include play sessions started outside the launcher
      api('details', { id: g.id }).then((d) => {
        timeEl.textContent = d.steamMinutes != null ? fmtTime(d.steamMinutes) : '—';
        const ours = g.lastPlayed ? new Date(g.lastPlayed).getTime() : 0;
        const steams = d.steamLastPlayed ? d.steamLastPlayed * 1000 : 0;
        const best = Math.max(ours, steams);
        lastEl.textContent = best ? ago(new Date(best).toISOString()).toLowerCase() : 'never';
      }).catch(() => { timeEl.textContent = '—'; });
    }
    return wrap;
  }

  async function cartMenu() {
    const g = view[target];
    if (!g || busy) return;
    Sfx.open();
    if (g.type === 'app') return openApp(g);
    if (NATIVE.includes(g.system) || g.type === 'rom') {
      // the auto state is the native player's; manuals and screenshots belong to any ROM game
      try { const st = await api('native-state', { id: g.id }); g.__auto = NATIVE.includes(g.system) && !!st.auto; g.__manual = !!st.manual; g.__shots = st.shots || 0; } catch { g.__auto = false; }
    }
    openMenu({
      title: g.name.toUpperCase(),
      side: true,
      wide: true,
      content: detailsContent(g),
      items: [
        { label: NATIVE.includes(g.system) && g.__auto ? '▶ Continue' : '▶ Play', play: true, act: () => { closeMenu(); play(); } },
        NATIVE.includes(g.system) && g.__auto && { label: 'Start over', note: 'from the title', act: () => { closeMenu(); play({ fresh: true }); } },
        NATIVE.includes(g.system) && g.system !== 'ports' && { label: 'Play online', note: 'host, friends join nearby', act: () => { closeMenu(); toast(`Hosting ${g.name}: a friend can join from their shelf`); play({ host: true }); } },
        NATIVE.includes(g.system) && ['gb', 'gbc'].includes(g.system) && { label: 'Host a link cable', note: 'trade, battle, 2 players', act: () => { closeMenu(); toast(`Link cable: ${g.name} waits for a friend (their game's menu: Link cable, join)`); play({ host: true, link: true }); } },
        NATIVE.includes(g.system) && ['gb', 'gbc'].includes(g.system) && { label: 'Join a link cable…', note: 'with this game', act: () => lanMenu(g) },
        (['gb', 'gbc', 'nes', 'gba', 'sms', 'gg', 'pce', 'ngp', 'ws', 'vb', 'a26', 'a78', 'lynx', 'md', 'snes'].includes(g.system) || (NATIVE.includes(g.system) && !['nds', 'ports'].includes(g.system))) && { label: 'Cheats', note: 'codes', act: () => cheatsMenu(g) },
        g.__manual && { label: 'Manual', note: 'read it here', act: () => manualMenu(g, 0) },
        g.__shots > 0 && { label: 'Screenshots', note: String(g.__shots), act: () => shotsMenu(g) },
        { label: 'Browse covers…', note: sgdb ? 'SteamGridDB' : 'set up', act: () => openGallery(g, 'grids') },
        { label: 'Browse backgrounds…', note: sgdb ? 'SteamGridDB' : 'set up', act: () => openGallery(g, 'heroes') },
        !CONSOLE && { label: 'Cover from file…', act: () => run('set-cover', { id: g.id }, 'Pick an image in the window that just opened') },
        { label: 'Cartridge color…', act: () => colorMenu(g) },
        { label: g.favorite ? 'Remove from favourites' : 'Add to favourites', note: '★', act: () => run('update', { id: g.id, favorite: !g.favorite }, 'Saving') },
        { label: 'Rename…', act: async () => {
            const v = await askText('RENAME', g.name);
            if (v && v.trim() && v.trim() !== g.name) run('update', { id: g.id, name: v.trim() }, 'Saving');
          } },
        { label: 'Remove from shelf', act: async () => {
            if (await askYesNo('REMOVE CARTRIDGE?', `Take "${g.name}" off the shelf? (The game itself stays installed.)`)) run('remove', { id: g.id }, 'Removing');
          } },
      ],
    });
  }

  function mainMenu(sel = 0) {
    if (busy) return;
    if (sel === 0) Sfx.open();
    const s = lib.settings;
    openMenu({
      title: 'MENU',
      sel,
      items: [
        { label: 'Search', note: search || 'find a game by name', act: searchGames },
        // the console has no PC games or folder pickers: games come from ~/roms and USB sticks
        // (three items either way, so the menu positions below stay the same)
        ...(CONSOLE ? [
          { label: 'Look for new games', act: rescanConsole },
          { label: 'Where do games go?', act: () => openMenu({
              title: 'ADDING GAMES',
              text: (new URLSearchParams(location.search).has('android')
                ? 'Copy your ROMs into the "ROMs" folder of this device (any subfolders), or put them on an SD card or USB stick. '
                : 'Plug in a USB stick with your ROMs (any folders), or copy them into the "roms" folder of the console over the network. ') +
                'Games appear by themselves. Games on a stick hide again when you unplug it; their play time and art are kept.' +
                (usbDrives.length ? `\n\nUSB sticks plugged in: ${usbDrives.length}` : '\n\nNo USB stick plugged in right now.'),
              items: [{ label: 'OK', act: () => mainMenu(2) }],
            }) },
          { label: 'Restart console', act: () => power('reboot') },
        ] : [
          { label: 'Add PC game…', act: addGame },
          { label: 'ROM folders…', note: romFolders.length ? String(romFolders.length) : 'none', act: () => romMenu() },
          { label: 'Scan Steam library', act: scanSteam },
        ]),
        { label: 'Show', note: filterName(s.filter), act: async () => {
            const opts = filterOptions();
            const next = opts[(opts.indexOf(s.filter || 'all') + 1) % opts.length];
            await run('settings', { filter: next }, 'Saving', { keepMenu: true });
            mainMenu(4);
          } },
        { label: 'Sort', note: SORTS[s.sort] || SORTS.az, act: async () => {
            const keys = Object.keys(SORTS);
            const next = keys[(keys.indexOf(s.sort) + 1) % keys.length];
            await run('settings', { sort: next }, 'Saving', { keepMenu: true });
            mainMenu(5);
          } },
        { label: 'Sound', note: s.sound === false ? 'OFF' : 'ON', act: async () => {
            await run('settings', { sound: s.sound === false }, 'Saving', { keepMenu: true });
            mainMenu(6);
          } },
        { label: 'Clean shelf', note: CLEAN[s.clean ?? '20'] || CLEAN[20], act: async () => {
            const keys = Object.keys(CLEAN);
            const next = keys[(keys.indexOf(String(s.clean ?? '20')) + 1) % keys.length];
            await run('settings', { clean: next }, 'Saving', { keepMenu: true });
            armClean();
            mainMenu(7);
          } },
        { label: 'Room', note: THEMES[s.theme] || THEMES.neon, act: async () => {
            const keys = Object.keys(THEMES);
            const next = keys[(keys.indexOf(s.theme || 'neon') + 1) % keys.length];
            await run('settings', { theme: next }, 'Redecorating', { keepMenu: true });
            unlock('decorator');
            mainMenu(8);
          } },
        { label: 'Shelf', note: SHELVES[s.shelf] || SHELVES.wood, act: async () => {
            const keys = Object.keys(SHELVES);
            const next = keys[(keys.indexOf(s.shelf || 'wood') + 1) % keys.length];
            await run('settings', { shelf: next }, 'Changing the shelf', { keepMenu: true });
            mainMenu('Shelf');
          } },
        { label: 'Language', note: window.LANG?.name() || 'English', act: async () => {
            const next = window.LANG.next();
            await run('settings', { lang: next }, 'Saving', { keepMenu: true });
            window.LANG.set(next);
            mainMenu('Language');
          } },
        { label: 'Stats & achievements', note: `${unlockedCount()}/${ACHIEVEMENTS.length}`, act: statsMenu },
        { label: 'Sync saves', note: 'with the console', act: () => syncMenu() },
        { label: 'Back up saves', note: backupFolder ? 'now' : 'pick folder', act: () => folderMenu('BACK UP SAVES', backupFolder, 'Back up now', backupSaves) },
        { label: 'Send to handheld', note: pocketFolder ? 'SD card' : 'pick SD card', act: () => folderMenu('SEND TO HANDHELD', pocketFolder, 'Sync now', sendToPocket) },
        { label: 'SteamGridDB', note: sgdb ? 'connected' : 'set up', act: sgdbSetup },
        sgdb && { label: 'Refresh all covers', note: 'SteamGridDB', act: () => run('refresh-covers', {}, 'Fetching covers from SteamGridDB') },
        { label: 'Download all art', note: 'for offline', act: downloadAllArt },
        SIM && { label: 'Simulator…', note: 'PC only', act: () => simMenu() },
        (NATIVE.length || SIM) && { label: 'Wi-Fi', note: 'networks', act: () => wifiMenu() },
        (NATIVE.length || SIM) && hw?.brightness != null && { label: 'Brightness', note: `${hw.brightness}%`, act: async () => {
            const next = BRIGHTNESS_STEPS.find((x) => x > hw.brightness) ?? BRIGHTNESS_STEPS[0];
            await setBrightness(next);
            mainMenu('Brightness');
          } },
        (NATIVE.length || SIM) && { label: 'Stick light', note: 'colour, effect', act: () => ledMenu() },
        (NATIVE.length || SIM) && { label: 'Sleep', note: 'power button wakes', act: () => power('suspend') },
        (NATIVE.length || SIM) && { label: 'System update', note: 'from a card', act: () => updateMenu() },
        (NATIVE.length || SIM) && { label: 'Get ports', note: 'PortMaster catalogue', act: () => portsMenu() },
        (NATIVE.length || SIM) && { label: 'Join a game nearby', note: 'online play', act: () => lanMenu() },
        (NATIVE.length || SIM) && { label: 'RetroAchievements', note: 'log in', act: () => raMenu() },
        (NATIVE.length || SIM) && { label: 'Bluetooth', note: 'controllers, audio', act: () => btMenu() },
        (NATIVE.length || SIM) && { label: 'Copy games over Wi-Fi', note: 'from any browser', act: () => uploadMenu() },
        { label: CONSOLE ? 'Turn off console' : 'Turn off', act: CONSOLE ? () => power('poweroff') : quit },
      ],
    });
  }

  // ------------------------------------------------------------------ achievements (original, for the shelf itself)
  const ACHIEVEMENTS = [
    { id: 'first', icon: '▶', name: 'Press Start', desc: 'Play any game', test: (x) => x.played >= 1 },
    { id: 'variety', icon: '✦', name: 'Variety Pack', desc: 'Play 5 different games', test: (x) => x.played >= 5 },
    { id: 'hopper', icon: '⇄', name: 'Console Hopper', desc: 'Play games on 3 different consoles', test: (x) => x.systems >= 3 },
    { id: 'hour', icon: '◷', name: 'Settling In', desc: 'Play for 1 hour in total', test: (x) => x.total >= 3600 },
    { id: 'tenhours', icon: '◉', name: 'Dedicated', desc: 'Play for 10 hours in total', test: (x) => x.total >= 36000 },
    { id: 'marathon', icon: '⚑', name: 'Marathon', desc: 'Spend 3 hours in one game', test: (x) => x.best >= 10800 },
    { id: 'regular', icon: '♥', name: 'Regular', desc: 'Launch the same game 10 times', test: (x) => x.mostLaunches >= 10 },
    { id: 'eightbit', icon: '■', name: '8-bit Heart', desc: 'Play an NES game', test: (x) => x.sys.has('nes') },
    { id: 'twoscreens', icon: '▤', name: 'Two Screens', desc: 'Play a DS game', test: (x) => x.sys.has('nds') },
    { id: 'collector', icon: '▦', name: 'Collector', desc: 'Have 25 games on the shelf', test: (x) => x.count >= 25 },
    { id: 'archivist', icon: '▩', name: 'Archivist', desc: 'Have 100 games on the shelf', test: (x) => x.count >= 100 },
    { id: 'painter', icon: '✎', name: 'Custom Paint', desc: 'Change a cartridge colour', test: (x) => x.painted },
    { id: 'decorator', icon: '☾', name: 'Interior Designer', desc: 'Change the room', test: () => false },
    { id: 'safe', icon: '⛨', name: 'Safe Keeping', desc: 'Back up your saves', test: () => false },
    { id: 'pocket', icon: '➜', name: 'Take It With You', desc: 'Send games to the handheld', test: () => false },
  ];
  function libStats() {
    const gs = lib.games || [];
    const played = gs.filter((g) => (g.plays || 0) > 0 || (g.playtime || 0) > 0);
    return {
      count: gs.length,
      played: played.length,
      systems: new Set(played.map(sysOf)).size,
      sys: new Set(played.map(sysOf)),
      total: gs.reduce((a, g) => a + (g.playtime || 0), 0),
      best: Math.max(0, ...gs.map((g) => g.playtime || 0)),
      mostLaunches: Math.max(0, ...gs.map((g) => g.plays || 0)),
      painted: gs.some((g) => g.color && SHELLS[g.color]),
    };
  }
  const achSeen = {}; // unlocked this session, in case an older copy of the library arrives before the save lands
  const achMap = () => ({ ...(lib.settings.achievements || {}), ...achSeen });
  function unlockedCount() { return ACHIEVEMENTS.filter((a) => achMap()[a.id]).length; }
  let achSaving = Promise.resolve();
  function celebrate(list) {
    const a = list[0];
    const el = $('#achievement');
    el.querySelector('i').textContent = a.icon;
    el.querySelector('b').textContent = list.length > 1 ? `${list.length} ACHIEVEMENTS UNLOCKED` : 'ACHIEVEMENT UNLOCKED';
    el.querySelector('span').textContent = list.map((x) => x.name).join(' · ');
    el.classList.remove('show'); void el.offsetWidth; el.classList.add('show');
    [659, 784, 988, 1319].forEach((f, i) => Sfx.tone(f, 0.1, { at: i * 0.08, vol: 0.04 }));
    Sfx.tone(1568, 0.3, { at: 0.34, vol: 0.035, type: 'triangle' });
  }
  function grant(ids) {
    const have = achMap();
    const fresh = ids.filter((id) => !have[id]);
    if (!fresh.length) return;
    const now = new Date().toISOString();
    fresh.forEach((id) => { have[id] = now; achSeen[id] = now; });
    lib.settings.achievements = have;
    celebrate(fresh.map((id) => ACHIEVEMENTS.find((a) => a.id === id)));
    achSaving = achSaving.then(() => api('settings', { achievements: have })).catch(() => {});
  }
  function checkAchievements() {
    if (!lib.games) return;
    const x = libStats();
    grant(ACHIEVEMENTS.filter((a) => a.test(x)).map((a) => a.id));
  }
  function unlock(id) { grant([id]); }

  function statsMenu() {
    const x = libStats();
    const wrap = document.createElement('div');
    wrap.className = 'stats';
    const top = document.createElement('div');
    top.className = 'd-stats';
    const cell = (label, value) => {
      const c = document.createElement('div');
      const b = document.createElement('b'); b.textContent = label;
      const v = document.createElement('span'); v.textContent = value;
      c.append(b, v); top.append(c);
    };
    cell('PLAY TIME', fmtTime(x.total / 60));
    cell('GAMES PLAYED', `${x.played} of ${x.count}`);
    cell('CONSOLES', String(x.systems));
    cell('ACHIEVEMENTS', `${unlockedCount()} / ${ACHIEVEMENTS.length}`);
    const most = [...lib.games].filter((g) => g.playtime > 0).sort((a, b) => b.playtime - a.playtime).slice(0, 5);
    const h1 = document.createElement('h3'); h1.textContent = 'MOST PLAYED';
    const ol = document.createElement('ol'); ol.className = 'top';
    if (!most.length) { const li = document.createElement('li'); li.textContent = 'Nothing yet. Play something!'; ol.append(li); }
    const max = most[0]?.playtime || 1;
    for (const g of most) {
      const li = document.createElement('li');
      const n = document.createElement('span'); n.textContent = g.name;
      const t = document.createElement('em'); t.textContent = fmtTime(g.playtime / 60);
      const bar = document.createElement('i'); bar.style.width = `${Math.max(4, (g.playtime / max) * 100)}%`;
      li.append(n, t, bar); ol.append(li);
    }
    const h2 = document.createElement('h3'); h2.textContent = 'ACHIEVEMENTS';
    const grid = document.createElement('div'); grid.className = 'ach-grid';
    for (const a of ACHIEVEMENTS) {
      const got = achMap()[a.id];
      const d = document.createElement('div');
      d.className = got ? 'got' : '';
      const i = document.createElement('i'); i.textContent = got ? a.icon : '?';
      const b = document.createElement('b'); b.textContent = a.name;
      const s = document.createElement('span'); s.textContent = got ? `${a.desc} · ${fmtDate(got)}` : a.desc;
      d.append(i, b, s); grid.append(d);
    }
    const note = document.createElement('p'); note.className = 'fine';
    note.textContent = 'Play time counts games played with the built-in emulators and external emulators. Steam keeps its own clock (see each game).';
    wrap.append(top, h1, ol, h2, grid, note);
    openMenu({ title: 'STATS', wide: true, content: wrap, items: [{ label: 'Back', act: () => mainMenu(8) }], onCancel: () => {} });
  }

  // ------------------------------------------------------------------ backups and the handheld
  function folderMenu(title, folder, now, fn) {
    if (!folder) { fn(false, true); return; }
    openMenu({ title, text: 'Folder: ' + folder, items: [
      { label: now, act: () => fn(false, false) },
      { label: 'Change folder…', act: () => fn(false, true) },
      { label: 'Back', act: () => mainMenu(0) },
    ] });
  }
  async function backupSaves(auto, choose = false) {
    if (!auto) { closeMenu(); showBusy('Backing up your saves'); }
    try {
      const r = await api('backup-saves', auto ? { auto: '1' } : choose ? { choose: '1' } : {});
      if (r.cancelled || r.skipped) return;
      backupFolder = r.base;
      if (!auto) toast(`Backed up ${r.files} file${r.files === 1 ? '' : 's'} to ${r.folder}`);
      unlock('safe');
    } catch (e) { if (!auto) { Sfx.error(); toast(e.message, true); } }
    finally { if (!auto) hideBusy(); }
  }

  // 24-bit BMP (bottom-up rows padded to 4 bytes) of a cover, as hex, for the Pocket's game list
  function bmpHex(img, W = 60, H = 50) {
    const cv = document.createElement('canvas'); cv.width = W; cv.height = H;
    const c = cv.getContext('2d');
    const r = Math.max(W / img.width, H / img.height);
    c.imageSmoothingQuality = 'high';
    c.drawImage(img, (W - img.width * r) / 2, (H - img.height * r) / 2, img.width * r, img.height * r);
    const px = c.getImageData(0, 0, W, H).data;
    const row = (W * 3 + 3) & ~3, size = 54 + row * H;
    const b = new Uint8Array(size), dv = new DataView(b.buffer);
    b[0] = 0x42; b[1] = 0x4d; dv.setUint32(2, size, true); dv.setUint32(10, 54, true);
    dv.setUint32(14, 40, true); dv.setInt32(18, W, true); dv.setInt32(22, H, true);
    dv.setUint16(26, 1, true); dv.setUint16(28, 24, true); dv.setUint32(34, row * H, true);
    for (let y = 0; y < H; y++) {
      for (let x = 0; x < W; x++) {
        const s = ((H - 1 - y) * W + x) * 4, d = 54 + y * row + x * 3;
        b[d] = px[s + 2]; b[d + 1] = px[s + 1]; b[d + 2] = px[s];
      }
    }
    let hex = '';
    for (const v of b) hex += (v < 16 ? '0' : '') + v.toString(16);
    return hex;
  }
  const loadImage = (src) => new Promise((res) => { const i = new Image(); i.onload = () => res(i); i.onerror = () => res(null); i.src = src; });

  async function sendToPocket(_auto, choose = false) {
    const games = lib.games.filter((g) => g.type === 'rom' && ['gb', 'gbc', 'nes'].includes(g.system));
    if (!games.length) { toast('No Game Boy, Game Boy Color or NES games to send.', true); return; }
    closeMenu();
    showBusy(`Preparing ${games.length} label${games.length === 1 ? '' : 's'}`);
    try {
      const labels = {};
      for (const g of games) {
        if (!g.cover) continue;
        const img = await loadImage(coverUrl(g.cover));
        if (img) labels[g.id] = bmpHex(img);
      }
      showBusy('Copying to the SD card');
      const r = await api('pocket-sync', { labels, ...(choose ? { choose: '1' } : {}) });
      if (r.cancelled) return;
      pocketFolder = r.folder;
      const parts = [`${r.copied} new game${r.copied === 1 ? '' : 's'}`];
      if (r.savesToSd) parts.push(`${r.savesToSd} save${r.savesToSd === 1 ? '' : 's'} to the SD card`);
      if (r.savesToPc) parts.push(`${r.savesToPc} save${r.savesToPc === 1 ? '' : 's'} from the handheld`);
      if (r.missing) parts.push(`${r.missing} ROM file${r.missing === 1 ? '' : 's'} not found`);
      toast(`Handheld synced: ${parts.join(', ')}.`);
      unlock('pocket');
    } catch (e) { Sfx.error(); toast(e.message, true); }
    finally { hideBusy(); }
  }

  // ------------------------------------------------------------------ SteamGridDB gallery
  let gallery = null; // { g, kind, items, sel }

  async function openGallery(g, kind = 'grids') {
    if (!sgdb) { sgdbSetup(); return; }
    closeMenu();
    gallery = { g, kind, items: [], sel: 0, loading: true };
    $('#gallery').hidden = false;
    $('#g-title').textContent = g.name.toUpperCase();
    renderGallery();
    try {
      const r = await api('sgdb-list', { id: g.id, kind });
      if (!gallery || gallery.g.id !== g.id || gallery.kind !== kind) return;
      gallery.items = r.items || [];
    } catch (e) {
      if (gallery) gallery.error = e.message;
    }
    if (!gallery) return;
    gallery.loading = false;
    renderGallery();
  }

  function renderGallery() {
    const gg = gallery, grid = $('#g-grid');
    document.querySelectorAll('.g-tabs button').forEach((b) => b.classList.toggle('on', b.dataset.kind === gg.kind));
    grid.classList.toggle('wide', gg.kind === 'heroes');
    grid.replaceChildren();
    $('#g-count').textContent = gg.loading ? '' : `${gg.items.length} ${gg.kind === 'heroes' ? 'BACKGROUNDS' : 'COVERS'}`;
    const msg = (t) => { const d = document.createElement('div'); d.className = 'g-msg'; d.textContent = t; grid.append(d); };
    if (gg.loading) return msg('Asking SteamGridDB…');
    if (gg.error) return msg(gg.error);
    if (!gg.items.length) return msg('SteamGridDB has nothing here. Try renaming the game.');
    gg.items.forEach((it, i) => {
      const t = document.createElement('div');
      t.className = 'g-tile';
      const img = new Image();
      img.loading = 'lazy'; img.decoding = 'async'; img.alt = ''; img.draggable = false;
      img.src = it.thumb;
      const by = document.createElement('div');
      by.className = 'by';
      by.textContent = `${it.w || '?'}×${it.h || '?'}${it.author ? ' · ' + it.author : ''}`;
      t.append(img, by);
      t.addEventListener('mouseenter', () => selGallery(i, false));
      t.addEventListener('click', () => pickGallery(i));
      grid.append(t);
    });
    selGallery(gg.sel, false);
  }

  function galleryCols() {
    const tiles = $('#g-grid').children;
    if (tiles.length < 2) return 1;
    const top = tiles[0].offsetTop;
    let n = 0;
    while (n < tiles.length && tiles[n].offsetTop === top) n++;
    return Math.max(1, n);
  }

  function selGallery(i, sound = true) {
    if (!gallery || !gallery.items.length) return;
    gallery.sel = clamp(i, 0, gallery.items.length - 1);
    const tiles = $('#g-grid').children;
    for (let j = 0; j < tiles.length; j++) tiles[j].classList.toggle('sel', j === gallery.sel);
    tiles[gallery.sel]?.scrollIntoView({ block: 'nearest', behavior: 'smooth' });
    if (sound) Sfx.move();
  }

  async function pickGallery(i) {
    const gg = gallery;
    const it = gg?.items[i];
    if (!it) return;
    Sfx.select();
    closeGallery();
    const st = await run('sgdb-pick', { id: gg.g.id, kind: gg.kind, url: it.url }, 'Downloading');
    if (st) toast(gg.kind === 'heroes' ? 'New background saved' : 'New cover saved');
  }

  function closeGallery() {
    gallery = null;
    $('#gallery').hidden = true;
    $('#g-grid').replaceChildren();
  }

  function galleryNav(k) {
    if (!gallery) return;
    const cols = galleryCols();
    if (k === 'left') selGallery(gallery.sel - 1);
    else if (k === 'right') selGallery(gallery.sel + 1);
    else if (k === 'up') selGallery(gallery.sel - cols);
    else if (k === 'down') selGallery(gallery.sel + cols);
    else if (k === 'pick') pickGallery(gallery.sel);
    else if (k === 'tab') { const g = gallery.g, kind = gallery.kind === 'grids' ? 'heroes' : 'grids'; Sfx.open(); openGallery(g, kind); }
    else if (k === 'close') { Sfx.close(); closeGallery(); }
  }
  document.querySelectorAll('.g-tabs button').forEach((b) => b.addEventListener('click', () => {
    if (gallery && gallery.kind !== b.dataset.kind) openGallery(gallery.g, b.dataset.kind);
  }));

  // fetch every missing cover + background once, so the shelf looks complete offline
  async function downloadAllArt() {
    closeMenu();
    const todo = lib.games.filter((g) => !g.cover || !g.hero).map((g) => g.id);
    if (!todo.length) { toast('All art is already downloaded'); return; }
    let done = 0, got = 0;
    for (const id of todo) {
      showBusy(`Downloading art ${done + 1} / ${todo.length}`);
      try {
        const r = await api('fetch-art', { id });
        if (r.game) { if (r.game.cover) got++; patchGame(r.game); }
      } catch { /* offline or not found */ }
      done++;
    }
    hideBusy();
    toast(`Art downloaded: ${got} of ${todo.length} games have covers${sgdb ? '' : ' (add a SteamGridDB key for more)'}`);
  }

  function filterOptions() {
    const sys = new Set(lib.games.filter((g) => g.type === 'rom').map((g) => g.system));
    return ['all', 'apps', ...(lib.games.some((g) => g.favorite) ? ['fav'] : []), 'pc', ...Object.keys(CONSOLES).filter((k) => sys.has(k))];
  }
  function filterName(f) {
    if (!f || f === 'all') return 'Everything';
    if (f === 'pc') return 'PC games';
    if (f === 'fav') return 'Favourites';
    if (f === 'apps') return 'System apps';
    return SYSTEMS[f]?.name || f;
  }

  function romMenu(sel = 0) {
    openMenu({
      title: 'ROM FOLDERS',
      text: romFolders.length
        ? 'Pick a folder to remove it from the shelf. Files are never deleted.'
        : 'Add the folder where you keep your ROMs. Subfolders are scanned too. Files are sorted by extension (.nes .sfc .md .gb .gbc .gba .z64…). Zips need to sit in a folder named after the console, like "snes".',
      sel,
      items: [
        { label: 'Add ROM folder…', act: async () => {
            const st = await run('add-rom-folder', {}, 'Pick a folder in the window that just opened');
            if (st && !st.cancelled) toast(`Found ${st.result.added} new ROM${st.result.added === 1 ? '' : 's'}`);
          } },
        romFolders.length && { label: 'Rescan folders', act: async () => {
            const st = await run('scan-roms', {}, 'Scanning ROM folders');
            if (st) toast(`ROM scan: ${st.result.added} new, ${st.result.removed} removed`);
          } },
        ...romFolders.map((p) => ({ label: p.length > 38 ? '…' + p.slice(-37) : p, note: 'remove', act: async () => {
            if (await askYesNo('REMOVE FOLDER?', `Stop showing ROMs from:\n${p}`)) run('remove-rom-folder', { path: p }, 'Updating');
          } })),
      ],
    });
  }

  // ------------------------------------------------------------------ 3D console scene + emulator
  let sceneCtx = null;
  const fade = (to, ms) => $('#scene-fade').animate([{ opacity: +getComputedStyle($('#scene-fade')).opacity }, { opacity: to }],
    { duration: ms, easing: 'ease-in-out', fill: 'forwards' }).finished;

  // ------------------------------------------------------------------ Android: emulator apps
  // Launch commands as used by the ES-DE frontend. "c" lists package/activity names to try;
  // "rom" in extras means "the game file". The first installed emulator of a system is used.
  const ANDROID = new URLSearchParams(location.search).has('android');
  const DOLPHIN = { name: 'Dolphin', c: ['org.dolphinemu.dolphinemu/.ui.main.TvMainActivity', 'org.dolphinemu.dolphinemu/.ui.main.MainActivity'], action: 'android.intent.action.MAIN', category: 'android.intent.category.LEANBACK_LAUNCHER', extras: { AutoStartFile: 'rom' } };
  const ANDROID_EMUS = {
    nds: [
      { name: 'melonDS', c: ['me.magnum.melonds/.ui.emulator.EmulatorActivity', 'me.magnum.melonds.nightly/me.magnum.melonds.ui.emulator.EmulatorActivity'], action: 'me.magnum.melonds.LAUNCH_ROM', extras: { uri: 'rom' } },
      { name: 'DraStic', c: ['com.dsemu.drastic/.DraSticActivity'], data: true, clear: true },
    ],
    n64: [{ name: 'Mupen64Plus FZ', c: ['org.mupen64plusae.v3.fzurita/paulscode.android.mupen64plusae.SplashActivity', 'org.mupen64plusae.v3.fzurita.pro/paulscode.android.mupen64plusae.SplashActivity'], action: 'android.intent.action.VIEW', data: true }],
    psx: [{ name: 'DuckStation', c: ['com.github.stenzek.duckstation/.EmulationActivity'], clear: true, extras: { bootPath: 'rom' }, bools: { resumeState: false } }],
    psp: [{ name: 'PPSSPP', c: ['org.ppsspp.ppssppgold/org.ppsspp.ppsspp.PpssppActivity', 'org.ppsspp.ppsspp/.PpssppActivity'], action: 'android.intent.action.VIEW', category: 'android.intent.category.DEFAULT', data: true }],
    ps2: [{ name: 'NetherSX2', c: ['xyz.aethersx2.android/.EmulationActivity'], clear: true, action: 'android.intent.action.MAIN', extras: { bootPath: 'rom' } }],
    gc: [DOLPHIN],
    wii: [DOLPHIN],
    '3ds': [{ name: 'Azahar', c: ['org.azahar_emu.azahar/org.citra.citra_emu.activities.EmulationActivity', 'io.github.lime3ds.android/org.citra.citra_emu.activities.EmulationActivity'], clear: true, data: true }],
    wiiu: [{ name: 'Cemu', c: ['info.cemu.cemu/info.cemu.cemu.emulation.EmulationActivity', 'info.cemu.Cemu/info.cemu.Cemu.emulation.EmulationActivity'], data: true }],
  };
  const androidEmu = (sysKey) => (ANDROID && window.Android?.installed && ANDROID_EMUS[sysKey]
    ? window.Android.installed(JSON.stringify(ANDROID_EMUS[sysKey])) : '');

  async function playAndroid(g, emuName) {
    busy = true;
    Sfx.select();
    document.body.classList.add('playing');
    $('#scene-name').textContent = g.name;
    await gfx.playOpen(target, Sfx).catch(() => {});
    await gfx.playInsert(g.system, g.name, Sfx, { dive: false }).catch(() => {});
    const used = window.Android.launch(JSON.stringify({ path: g.path, emus: ANDROID_EMUS[g.system] }));
    if (!used) {
      await gfx.playEject(Sfx).catch(() => {});
      document.body.classList.remove('playing');
      busy = false;
      toast(`${emuName} could not be started`, true);
      return;
    }
    api('launch', { id: g.id }).then((st) => { lib = st.library; }).catch(() => {});
    externalCtx = { g, start: Date.now(), android: true };
    $('#scene-name').textContent = `${g.name} · playing in ${used}`;
  }
  // coming back to the shelf from the emulator app takes the cartridge out
  window.__androidResumed = () => {
    if (externalCtx?.android && Date.now() - externalCtx.start > 1500) ejectExternal();
  };
  function androidEmulatorMissing(sysKey) {
    const sys = SYSTEMS[sysKey];
    const names = (ANDROID_EMUS[sysKey] || []).map((e) => e.name);
    openMenu({
      title: `${sys.name.toUpperCase()} NEEDS AN EMULATOR APP`,
      text: `${sys.name} games are played in ${names.join(' or ')}. Install it (Play Store, or its website), open it once, then start the game again here.`,
      items: [{ label: 'OK', act: () => closeMenu() }],
    });
  }

  async function playRom(g, opts = {}) {
    const sys = SYSTEMS[g.system];
    if (!sys || (!sys.core && !sys.external)) { toast('No emulator for this console', true); return; }
    if (ANDROID && ANDROID_EMUS[g.system]) {
      // a dedicated emulator app is faster than the built-in one (DS, N64) and required for the rest
      const emu = androidEmu(g.system);
      if (emu) { playAndroid(g, emu); return; }
      if (sys.external) { androidEmulatorMissing(g.system); return; }
    }
    if (sys.external || NATIVE.includes(g.system)) { playExternal(g, sys, opts); return; }
    busy = true;
    Sfx.select();
    document.body.classList.add('playing');
    $('#scene-name').textContent = g.name;
    try {
      await gfx.playOpen(target, Sfx);
      await gfx.playInsert(g.system, g.name, Sfx, { preview: true });
    } catch (e) {
      await gfx.playEject(Sfx).catch(() => {});
      toast(e.message, true);
      document.body.classList.remove('playing');
      busy = false;
      return;
    }
    sceneCtx = { g, start: Date.now() };
    api('launch', { id: g.id }).then((st) => { lib = st.library; }).catch(() => {});
    // the game boots on the console's own screen (or the TV), then the camera zooms into it
    previewing = true;
    openEmulator(g, sys, { hidden: true });
    const frameWin = () => $('#emu-frame').contentWindow;
    const shown = gfx.setPreview(() => {
      const w = frameWin();
      if (!w) return null;
      return w.__preview ? w.__preview() : w.document.querySelector('canvas');
    });
    if (shown) {
      const t0 = Date.now();
      // wait for the power-on animation to finish and the game to start (max ~5 s)
      while (emuOpen && Date.now() - t0 < 5000) {
        await sleep(100);
        const w = frameWin();
        if (w && w.__preview && !w.__bootCanvas && w.__preview()) break;
        if (w && !w.__preview && Date.now() - t0 > 2500) break; // other emulators: no boot animation
      }
      await sleep(600);
      if (emuOpen) await gfx.zoomToScreen(1.0);
    } else {
      await fade(1, 250);
    }
    revealEmulator();
  }

  // ------------------------------------------------------------------ external emulators (3DS, GameCube, Wii, Wii U)
  let emulators = {};
  let externalCtx = null;

  function emulatorSetup(sysKey) {
    const sys = SYSTEMS[sysKey];
    openMenu({
      title: `${sys.name.toUpperCase()} NEEDS AN EMULATOR`,
      text: `${sys.name} games are played in ${sys.emu}. Install it, then pick its program file (.exe) here. It is found automatically if it has a Start-menu or desktop shortcut.`,
      items: [
        { label: `Pick ${sys.emu.split(' ')[0]}.exe…`, act: async () => {
            const st = await run('set-emulator', { system: sysKey }, 'Pick the emulator in the window that just opened');
            if (st && !st.cancelled) toast(`${sys.name} games will open in ${st.emulators?.[sysKey]?.split(/[\\/]/).pop()}`);
          } },
        { label: 'Cancel', act: () => closeMenu() },
      ],
    });
  }

  async function playExternal(g, sys, opts = {}) {
    busy = true;
    Sfx.select();
    document.body.classList.add('playing');
    $('#scene-name').textContent = g.name;
    try {
      await gfx.playOpen(target, Sfx);
      await gfx.playInsert(g.system, g.name, Sfx, { dive: false });
      await api('launch', { id: g.id, fresh: !!opts.fresh, host: !!opts.host, link: !!opts.link }).then((st) => { lib = st.library; });
    } catch (e) {
      await gfx.playEject(Sfx).catch(() => {});
      document.body.classList.remove('playing');
      busy = false;
      if (String(e.message).startsWith('NO_EMULATOR')) emulatorSetup(g.system);
      else toast(e.message, true);
      return;
    }
    // the emulator now plays inside this window; when it closes (F10, SELECT+START, or quitting
    // the game) the cartridge comes back out
    externalCtx = { g, start: Date.now(), native: NATIVE.includes(g.system) };
    $('#scene-name').textContent = NATIVE.includes(g.system)
      ? `${g.name} · press MENU to come back`
      : `${g.name} · starting ${SYSTEMS[g.system]?.emu?.split(' ')[0] || 'the emulator'}… this can take a minute  (F10 to eject)`;
    (async function watch() {
      while (externalCtx && externalCtx.g === g) {
        await sleep(1000);
        let st = null;
        try { st = await api('external-status'); } catch { /* backend busy */ }
        if (st && !st.running) { ejectExternal(); return; }
      }
    })();
  }

  async function ejectExternal() {
    if (!externalCtx) return;
    const { g, start } = externalCtx;
    externalCtx = null;
    api('external-stop').catch(() => {});
    const secs = Math.round((Date.now() - start) / 1000);
    if (secs > 5) api('add-playtime', { id: g.id, seconds: secs }).then((st) => { lib = st.library; }).catch(() => {});
    $('#scene-name').textContent = g.name;
    await gfx.playEject(Sfx);
    document.body.classList.remove('playing');
    setLibrary({ library: lib, sgdb, romFolders, emulators }, g.id);
    busy = false;
  }

  // Game Boy / Color, NES, GBA, DS, Master System / Game Gear, PC Engine, Neo Geo Pocket, WonderSwan, Virtual Boy, Atari 2600, 7800, Lynx and Mega Drive run on Cartridge Shelf's own cores (cores/ -> play.html);
  // everything else, and any cartridge those cores can't handle, uses the bundled EmulatorJS.
  const OWN_CORES = ['gb', 'gbc', 'nes', 'gba', 'nds', 'sms', 'gg', 'pce', 'ngp', 'ws', 'vb', 'a26', 'a78', 'lynx', 'md', 'snes'];

  function emuUrl(g, sys, own) {
    const file = g.path.split(/[\\/]/).pop();
    const rom = `/rom/${TOKEN}/${g.id}/${encodeURIComponent(file)}`;
    if (own) return '/play.html?' + new URLSearchParams({ system: g.system, rom, id: g.id, token: TOKEN, name: g.name });
    return '/emu.html?' + new URLSearchParams({ core: sys.core, rom, name: g.name, id: g.id });
  }

  function openEmulator(g, sys, { hidden = false } = {}) {
    const frame = $('#emu-frame');
    frame.onload = () => { try { frame.contentWindow.focus(); } catch { /* ignore */ } };
    frame.src = emuUrl(g, sys, OWN_CORES.includes(g.system));
    const box = $('#emu');
    box.hidden = false;
    if (hidden) {
      // running but invisible: the 3D scene shows its picture on the console first
      box.style.opacity = '0';
      box.style.pointerEvents = 'none';
    } else {
      box.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 400 });
    }
    emuOpen = true;
  }
  function revealEmulator() {
    const box = $('#emu');
    previewing = false;
    if (!emuOpen) return;
    box.style.pointerEvents = '';
    const anim = box.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 350, fill: 'forwards' });
    anim.finished.then(() => {
      // only this fade: the eject fade-out may already be running
      if (emuOpen) box.style.opacity = '';
      anim.cancel();
    }).catch(() => {});
    try { $('#emu-frame').contentWindow.focus(); } catch { /* ignore */ }
  }

  async function closeEmulator() {
    if (!emuOpen || !sceneCtx) return;
    emuOpen = false;
    previewing = false;
    const { g, start } = sceneCtx;
    const secs = Math.round((Date.now() - start) / 1000);
    if (secs > 5) api('add-playtime', { id: g.id, seconds: secs }).then((st) => { lib = st.library; }).catch(() => {});
    sceneCtx = null;
    try {
      await $('#emu').animate([{ opacity: 1 }, { opacity: 0 }], { duration: 300, fill: 'forwards' }).finished;
    } catch { /* interrupted: carry on closing */ }
    $('#emu').hidden = true;
    $('#emu').style.opacity = '';
    $('#emu').style.pointerEvents = '';
    $('#emu').getAnimations().forEach((a) => a.cancel());
    $('#emu-frame').src = 'about:blank';
    window.focus();
    fade(0, 600);
    await gfx.playEject(Sfx);
    $('#scene-fade').getAnimations().forEach((a) => a.cancel());
    document.body.classList.remove('playing');
    setLibrary({ library: lib, sgdb, romFolders }, g.id);
    busy = false;
  }

  window.addEventListener('message', (e) => {
    if (e.origin !== location.origin || !e.data) return;
    if (e.data.type === 'emu-exit') closeEmulator();
    if (e.data.type === 'emu-fallback' && emuOpen && sceneCtx) {
      const g = sceneCtx.g;
      $('#emu-frame').src = emuUrl(g, SYSTEMS[g.system], false);
    }
    if (e.data.type === 'emu-error') { toast(e.data.message || 'The emulator failed to load', true); closeEmulator(); }
  });
  $('#emu-eject').addEventListener('click', () => {
    try { $('#emu-frame').contentWindow.postMessage({ type: 'eject' }, location.origin); } catch { closeEmulator(); }
  });

  // ------------------------------------------------------------------ console (Raspberry Pi build)
  // ------------------------------------------------------------------ console simulator (PC)
  // A CM5 core is roughly this many times slower than the PC the speeds were measured on
  // (Ryzen 5 8400F); the player spends that much extra time per frame to show Pi speed.
  const PI_SLOWDOWN = 3.7;
  function simMenu(sel = 0) {
    const s = lib.settings;
    openMenu({
      title: 'SIMULATOR',
      text: 'Pretend USB sticks are the folders in console-sim\\usb-sticks: make a folder there, put ROMs in it, then plug it in here.',
      sel,
      items: [
        ...simSticks.map((st, i) => ({
          label: `USB stick "${st.name}"`, note: st.plugged ? 'plugged in' : 'unplugged',
          act: async () => {
            const r = await api('sim-usb', { name: st.name, plugged: st.plugged ? '0' : '1' }).catch((e) => { toast(e.message, true); return null; });
            if (!r) return;
            Sfx.clunk();
            setLibrary(r);
            usbDrives = r.usbDrives || [];
            const n = r.result?.added || 0;
            toast(st.plugged ? `Unplugged "${st.name}"` : `Plugged in "${st.name}"${n ? `: ${n} new game${n === 1 ? '' : 's'}` : ''}`);
            simMenu(i);
          },
        })),
        !simSticks.length && { label: 'No pretend USB sticks yet', disabled: true },
        { label: 'Open the USB sticks folder', act: () => api('sim-open', { what: 'usb' }) },
        { label: 'Open the console\'s roms folder', act: () => api('sim-open', { what: 'roms' }) },
        { label: 'Raspberry Pi speed', note: s.piSpeed === false ? 'OFF (full PC speed)' : 'ON (CM5 estimate)', act: async () => {
            await run('settings', { piSpeed: s.piSpeed === false }, 'Saving', { keepMenu: true });
            simMenu(simSticks.length + 3);
          } },
        { label: 'Back', act: () => mainMenu(0) },
      ],
    });
  }
  // the console's boot screen (the same logo and chime as on the Pi)
  // Console boot screen: the logo, a blinking power light and a loading bar that follows the real
  // start-up (shelf, game scan). Stays at least ~2 s so it feels like turning a console on.
  function bootScreen() {
    const d = document.createElement('div');
    d.id = 'boot';
    d.innerHTML = '<div class="b-inner"><img class="b-logo" src="/boot/logo.png" alt=""><div class="b-bar"><i></i></div>' +
      '<div class="b-text">starting</div><img class="b-light" src="/boot/light.png" alt=""></div>';
    document.body.append(d);
    const bar = d.querySelector('.b-bar i'), text = d.querySelector('.b-text'), light = d.querySelector('.b-light');
    requestAnimationFrame(() => d.classList.add('in'));
    const blink = setInterval(() => light.classList.toggle('dim'), 420);
    try { const a = new Audio('/boot/chime.wav'); a.volume = lib.settings?.sound === false ? 0 : 0.8; a.play().catch(() => {}); } catch { /* no sound */ }
    const t0 = performance.now();
    return {
      set(p, label) { bar.style.width = `${Math.round(p * 100)}%`; if (label) text.textContent = label; },
      async done() {
        this.set(1, text.textContent);
        await sleep(Math.max(350, 2000 - (performance.now() - t0)));
        d.classList.add('out');
        await sleep(450);
        clearInterval(blink);
        d.remove();
      },
    };
  }

  async function power(action) {
    const off = action === 'poweroff';
    if (action === 'suspend') {
      closeMenu();
      try { await api('power', { action }); toast('Sleeping… press the power button to wake'); } catch (e) { toast(e.message, true); }
      return;
    }
    if (!(await askYesNo(off ? 'TURN OFF?' : 'RESTART?', off ? 'Turn the console off? Wait for the light to stop blinking before unplugging it.' : 'Restart the console?'))) return;
    busy = true;
    Sfx.off();
    document.body.classList.add('power-off');
    await sleep(600);
    api('power', { action }).then((r) => {
      if (r.android) { if (action === 'reboot') location.reload(); else { window.Android?.quit(); busy = false; document.body.classList.remove('power-off'); } }
      else if (r.sim && action === 'reboot') location.reload();
    }).catch((e) => { busy = false; document.body.classList.remove('power-off'); toast(e.message, true); });
  }
  async function rescanConsole(quiet = false) {
    if (!quiet) { closeMenu(); showBusy('Looking for games'); }
    try {
      const r = await api('scan-roms');
      const before = lib.games.length;
      setLibrary(r);
      const n = r.result?.added || 0;
      if (n) toast(`${n} new game${n === 1 ? '' : 's'} on the shelf!`);
      else if (!quiet) toast(before ? 'No new games found' : 'No games found. Plug in a USB stick with ROMs.');
    } catch (e) { if (!quiet) toast(e.message, true); }
    finally { if (!quiet) hideBusy(); }
  }
  // a USB stick plugged in or pulled out: rescan by itself
  function watchUsb() {
    setInterval(async () => {
      if (busy || emuOpen) return;
      try {
        const st = await api('library');
        const now = (st.usbDrives || []).join('|');
        if (now !== usbDrives.join('|')) {
          const plugged = (st.usbDrives || []).length > usbDrives.length;
          usbDrives = st.usbDrives || [];
          await rescanConsole(true);
          if (!plugged) toast('USB stick removed: its games are hidden until it is back');
        }
      } catch { /* backend busy */ }
    }, 4000);
  }

  async function quit() {
    closeMenu();
    busy = true;
    Sfx.off();
    document.body.classList.add('power-off');
    await sleep(500);
    if (window.ipc) window.ipc.postMessage('quit');
    else { try { await api('quit'); } catch { /* already gone */ } }
  }

  // ------------------------------------------------------------------ clean shelf (UI fades, background shows)
  const CLEAN = { off: 'Off', 10: 'After 10 s', 20: 'After 20 s', 60: 'After 1 min' };
  let cleanOn = false, cleanTimer;
  function setClean(on) {
    cleanOn = on;
    document.body.classList.toggle('clean', on);
    gfx.setClean(on);
  }
  function armClean() {
    clearTimeout(cleanTimer);
    const s = lib.settings.clean ?? '20';
    if (s === 'off') return;
    cleanTimer = setTimeout(() => {
      if (!overlay && !gallery && !busy && !emuOpen && view.length) setClean(true);
      else armClean();
    }, +s * 1000);
  }
  // returns true when the input only woke the UI up (so it shouldn't also do something)
  function wakeUi() {
    const was = cleanOn;
    if (cleanOn) setClean(false);
    armClean();
    return was;
  }
  function toggleClean() {
    if (overlay || gallery || busy) return;
    setClean(!cleanOn);
    if (!cleanOn) armClean(); else clearTimeout(cleanTimer);
  }
  document.addEventListener('mousemove', () => wakeUi());
  document.addEventListener('wheel', () => wakeUi(), { passive: true });
  document.addEventListener('pointerdown', () => wakeUi(), true);

  // ------------------------------------------------------------------ input: keyboard
  let cursorTimer;
  function hideCursorSoon(now = false) {
    clearTimeout(cursorTimer);
    if (now) { document.body.classList.add('nocursor'); return; }
    document.body.classList.remove('nocursor');
    cursorTimer = setTimeout(() => document.body.classList.add('nocursor'), 2500);
  }
  document.addEventListener('mousemove', () => hideCursorSoon());

  document.addEventListener('keydown', (e) => {
    if (e.isTrusted) document.body.classList.remove('pad');
    hideCursorSoon(true);
    lastInput = performance.now();
    Sfx.init();
    if (e.key === 'Backspace' && !overlay && !gallery) { e.preventDefault(); toggleClean(); return; }
    if (wakeUi()) { e.preventDefault(); return; }
    if (osk) { oskKey(e); return; }
    if (externalCtx?.native) { e.preventDefault(); return; }   // the native player has the screen and the buttons
    if (externalCtx && (e.key === 'Enter' || e.key === ' ' || e.key === 'Escape')) { e.preventDefault(); ejectExternal(); return; }
    if (gallery) {
      const map = { ArrowLeft: 'left', ArrowRight: 'right', ArrowUp: 'up', ArrowDown: 'down', Enter: 'pick', ' ': 'pick', Tab: 'tab', Escape: 'close', Backspace: 'close' };
      if (map[e.key]) { e.preventDefault(); galleryNav(map[e.key]); }
      return;
    }
    if (overlay) {
      switch (e.key) {
        case 'ArrowUp': stepMenu(-1); break;
        case 'ArrowDown': stepMenu(1); break;
        case 'Enter': activate(overlay.sel); break;
        case 'Escape': closeMenu(true); break;
        default: return;
      }
      e.preventDefault();
      return;
    }
    if (busy || e.ctrlKey || e.altKey || e.metaKey) return;
    if (rowFocus) {
      switch (e.key) {
        case 'ArrowLeft': rowMove(-1); break;
        case 'ArrowRight': rowMove(1); break;
        case 'Enter': case ' ': chooseConsole(rowFocus); break;
        case 'ArrowUp': case 'Escape': leaveRow(); break;
        default: return;
      }
      e.preventDefault();
      return;
    }
    switch (e.key) {
      case 'ArrowDown': enterRow(); break;
      case 'ArrowLeft': move(-1); break;
      case 'ArrowRight': move(1); break;
      case 'PageUp': move(-5); break;
      case 'PageDown': move(5); break;
      case 'Home': select(0); break;
      case 'End': select(view.length - 1); break;
      case 'Enter': case ' ': cartMenu(); break;
      case 'ArrowUp': cartMenu(); break;
      case 'Escape': case 'Tab': mainMenu(); break;
      case 'F11': api('fullscreen').catch(() => {}); break;
      default:
        if (e.key.length === 1 && /[a-z0-9]/i.test(e.key)) { jumpLetter(e.key); break; }
        return;
    }
    e.preventDefault();
  });

  // ------------------------------------------------------------------ input: mouse / touch
  const stage = $('#stage');
  let wheelAcc = 0, wheelReset;
  stage.addEventListener('wheel', (e) => {
    e.preventDefault();
    if (busy || overlay) return;
    wheelAcc += Math.abs(e.deltaX) > Math.abs(e.deltaY) ? e.deltaX : e.deltaY;
    clearTimeout(wheelReset);
    wheelReset = setTimeout(() => { wheelAcc = 0; }, 200);
    // over the bottom shelf the wheel slides the consoles, elsewhere the games
    const shelfWheel = gfx.overConsoleShelf(e.clientY);
    while (Math.abs(wheelAcc) >= 60) {
      if (shelfWheel) { gfx.scrollConsoles(Math.sign(wheelAcc)); Sfx.move(); } else move(Math.sign(wheelAcc));
      wheelAcc -= Math.sign(wheelAcc) * 60;
    }
  }, { passive: false });

  function cartAt(x, y) {
    return gfx.pickAt(x, y);
  }

  stage.addEventListener('pointerdown', (e) => {
    if (externalCtx && e.button === 0) { ejectExternal(); return; }
    if (e.button !== 0 || busy || overlay || !view.length) return;
    Sfx.init();
    const shelfDrag = gfx.overConsoleShelf(e.clientY);
    drag = { x: e.clientX, pos0: pos, moved: false, lastX: e.clientX, lastT: performance.now(), v: 0, shelf: shelfDrag, cs0: gfx.getConsoleScroll() };
    stage.setPointerCapture(e.pointerId);
  });
  stage.addEventListener('pointermove', (e) => {
    if (!drag) return;
    const dx = e.clientX - drag.x;
    if (!drag.moved && Math.abs(dx) > 6) { drag.moved = true; stage.classList.add('dragging'); }
    if (!drag.moved) return;
    if (drag.shelf) {     // dragging the bottom shelf slides the consoles
      gfx.setConsoleScroll(drag.cs0 - dx / Math.max(40, gfx.consolePixelsPerItem()));
      return;
    }
    const now = performance.now();
    const px = Math.max(60, gfx.pixelsPerSlot() * 0.9);
    drag.v = 0.7 * drag.v + 0.3 * (-(e.clientX - drag.lastX) / px) / Math.max(1, now - drag.lastT) * 1000;
    drag.lastX = e.clientX; drag.lastT = now;
    pos = clamp(drag.pos0 - dx / px, -0.45, view.length - 0.55);
    const near = clamp(Math.round(pos), 0, view.length - 1);
    if (near !== target) { target = near; Sfx.move(); updateInfo(); }
  });
  const endDrag = (e) => {
    if (!drag) return;
    const d = drag;
    drag = null;
    stage.classList.remove('dragging');
    if (d.moved) {
      if (d.shelf) { const s = gfx.getConsoleScroll(); gfx.scrollConsoles(Math.round(s) - s); return; }
      select(Math.round(pos + clamp(d.v * 0.18, -4, 4)), false);
        return;
    }
    if (e.type !== 'pointerup') return;
    const k = gfx.pickConsole(e.clientX, e.clientY);
    if (k) { chooseConsole(k); return; }
    const i = cartAt(e.clientX, e.clientY);
    if (i < 0) return;
    if (i === target) cartMenu(); else select(i);
  };
  stage.addEventListener('pointerup', endDrag);
  stage.addEventListener('pointercancel', endDrag);

  stage.addEventListener('contextmenu', (e) => {
    e.preventDefault();
    if (busy || overlay) return;
    const i = cartAt(e.clientX, e.clientY);
    if (i >= 0) { select(i, i !== target); cartMenu(); }
  });

  $('#overlay').addEventListener('pointerdown', (e) => { if (e.target.id === 'overlay') closeMenu(true); });

  document.querySelectorAll('[data-act]').forEach((b) => b.addEventListener('click', () => {
    if (busy) return;
    const act = b.dataset.act;
    if (act === 'add') addGame();
    else if (act === 'steam') scanSteam();
    else if (act === 'roms') romMenu();
    else if (act === 'menu') mainMenu();
  }));



  // ------------------------------------------------------------------ console shelf: filter by console
  let rowFocus = null; // which console is focused when the shelf has keyboard / controller focus
  function consoleKeys() {
    const keys = ['apps', 'all'];   // the system apps first, then every game
    if (lib.games.some((g) => g.favorite)) keys.push('fav');
    if (lib.games.some((g) => g.type !== 'rom')) keys.push('pc');
    const sys = new Set(lib.games.filter((g) => g.type === 'rom').map((g) => g.system));
    for (const k of Object.keys(CONSOLES)) if (sys.has(k)) keys.push(k);
    return keys;
  }
  function syncConsoles(force = false) { gfx.setConsoles(consoleKeys(), lib.settings.filter || 'all', force); }
  function enterRow() {
    const keys = consoleKeys();
    rowFocus = keys.includes(lib.settings.filter) ? lib.settings.filter : 'all';
    gfx.setConsoleFocus(rowFocus);
    document.body.classList.add('row');
    Sfx.move();
  }
  function leaveRow(sound = true) {
    if (!rowFocus) return;
    rowFocus = null;
    gfx.setConsoleFocus(null);
    document.body.classList.remove('row');
    if (sound) Sfx.close();
  }
  function rowMove(d) {
    const keys = consoleKeys();
    const i = clamp(keys.indexOf(rowFocus) + d, 0, keys.length - 1);
    if (keys[i] === rowFocus) { Sfx.bump(); return; }
    rowFocus = keys[i];
    gfx.setConsoleFocus(rowFocus);
    Sfx.move();
  }
  async function chooseConsole(k) {
    if (!k || busy) return;
    const cur = lib.settings.filter || 'all';
    const next = k === cur && k !== 'all' ? 'all' : k; // clicking the active console again shows everything
    leaveRow(false);
    Sfx.select();
    if (next !== cur) {
      await run('settings', { filter: next }, 'Switching');
      select(0, false);
      toast(next === 'all' ? 'All games' : next === 'fav' ? 'Favourites' : next === 'apps' ? 'System apps' : `${(SYSTEMS[next]?.name || 'PC').toUpperCase()} GAMES`);
    }
  }

  // hovering a console on the shelf lifts it
  stage.addEventListener('pointermove', (e) => {
    if (drag || busy || overlay) return;
    const k = gfx.pickConsole(e.clientX, e.clientY);
    gfx.setConsoleHover(k);
    stage.style.cursor = k ? 'pointer' : '';
  });

  // ------------------------------------------------------------------ input: gamepad
  const pad = { held: {}, next: {} };
  const REPEAT = new Set(['left', 'right', 'up', 'down', 'lb', 'rb']);
  function pollGamepad(t) {
    if (!navigator.getGamepads) return;
    let gp = null;
    for (const g of navigator.getGamepads()) if (g && g.connected) { gp = g; break; }
    if (!gp) return;
    // ignore the controller while a game has focus, so playing never triggers the launcher
    if (!document.hasFocus()) { pad.held = {}; return; }
    const b = (i) => !!gp.buttons[i]?.pressed;
    const ax = gp.axes[0] || 0, ay = gp.axes[1] || 0;
    const st = {
      left: b(14) || ax < -0.5, right: b(15) || ax > 0.5,
      up: b(12) || ay < -0.6, down: b(13) || ay > 0.6,
      a: b(0), b: b(1), x: b(2), y: b(3), lb: b(4), rb: b(5), back: b(8), start: b(9), l3: b(10), r3: b(11),
    };
    // the handheld's own buttons are labelled the Nintendo way (A right, B bottom, X top, Y left):
    // confirm with the button marked A, go back with B. Other controllers keep the usual layout.
    if (gp.id === 'Handheld controls (built in)' || gp.id === 'Touch controls') {
      [st.a, st.b, st.x, st.y] = [b(1), b(0), b(3), b(2)];
    }
    for (const k in st) {
      if (st[k]) {
        if (!pad.held[k]) { pad.held[k] = true; pad.next[k] = t + 380; padPress(k); }
        else if (REPEAT.has(k) && t >= pad.next[k]) { pad.next[k] = t + 85; padPress(k); }
      } else pad.held[k] = false;
    }
  }
  function padPress(k) {
    document.body.classList.add('pad'); // hints show controller buttons
    hideCursorSoon(true);
    lastInput = performance.now();
    if ((k === 'l3' || k === 'r3') && !overlay && !gallery) { toggleClean(); return; }
    if (wakeUi()) return;
    if (externalCtx?.native) return;   // the native player reads the buttons itself (MENU brings the shelf back)
    if (externalCtx && (k === 'a' || k === 'b' || k === 'start')) { ejectExternal(); return; }
    if (osk) { oskPad(k); return; }
    if (gallery) {
      const map = { left: 'left', right: 'right', up: 'up', down: 'down', a: 'pick', b: 'close', back: 'close', start: 'close', lb: 'tab', rb: 'tab', y: 'tab' };
      if (map[k]) galleryNav(map[k]);
      return;
    }
    if (overlay) {
      if (k === 'up') stepMenu(-1);
      else if (k === 'down') stepMenu(1);
      else if (k === 'a') activate(overlay.sel);
      else if (k === 'b' || k === 'start' || k === 'back') closeMenu(true);
      return;
    }
    if (busy) return;
    if (rowFocus) {
      if (k === 'left') rowMove(-1);
      else if (k === 'right') rowMove(1);
      else if (k === 'a') chooseConsole(rowFocus);
      else if (k === 'b' || k === 'up') leaveRow();
      return;
    }
    if (k === 'down') { enterRow(); return; }
    if (k === 'left') move(-1);
    else if (k === 'right') move(1);
    else if (k === 'lb') move(-5);
    else if (k === 'rb') move(5);
    else if (k === 'a') cartMenu();
    else if (k === 'y' || k === 'x' || k === 'up') cartMenu();
    else if (k === 'start' || k === 'back') mainMenu();
  }

  // ------------------------------------------------------------------ boot
  async function boot() {
    requestAnimationFrame(frame);
    // consoles (simulator, Android handheld) start with the boot screen; the shelf loads underneath
    const bs = SIM || new URLSearchParams(location.search).has('android') ? bootScreen() : null;
    try {
      bs?.set(0.25, 'starting');
      const st = await api('library');
      bs?.set(0.45, 'preparing games');
      setLibrary(st);
      hwPoll();
      setInterval(hwPoll, 60000);
      armClean();
      if (st.models?.length) {
        gfx.loadCustomModels(st.models).then((loaded) => {
          if (loaded.length) syncConsoles(true);
          if (loaded.length) toast(`Using your 3D models for: ${loaded.map((k) => SYSTEMS[k]?.name || k).join(', ')}`);
        });
      }
      const scan = (async () => {
        if (st.console) {
          bs?.set(0.6, 'looking for games');
          await rescanConsole(true);
          bs?.set(0.9, `${lib.games.filter((g) => !g.offline).length} games ready`);
          watchUsb();
        } else if (st.firstRun) {
          const r = await run('import-steam', {}, 'First start: scanning your Steam library');
          if (r?.result?.found) toast(`Found ${r.result.added} Steam games!`);
        } else if (st.romFolders?.length || st.library.games.some((g) => g.type === 'rom')) {
          const r = await api('scan-roms').catch(() => null);
          if (r && (r.result.added || r.result.removed)) setLibrary(r);
        }
      })();
      // the boot screen waits for the scan at most 5 s (box art downloads can keep the backend busy);
      // the scan finishes in the background and new games appear by themselves
      if (bs) { await Promise.race([scan, sleep(5000)]); await bs.done(); } else { await scan; Sfx.boot(); }
      backupSaves(true); // once a day, if a backup folder was picked
      // dev only: ?consoleTest=snes renders that console with a cartridge inserted
      const ct = new URLSearchParams(location.search).get('consoleTest');
      if (ct) {
        busy = true;
        document.body.classList.add('playing');
        await gfx.loadCustomModels(st.models || []);
        gfx.debugConsole(ct);
      }
    } catch (e) {
      bs?.done();
      toast('Could not reach the launcher backend: ' + e.message, true);
    }
  }
  boot();
})();
