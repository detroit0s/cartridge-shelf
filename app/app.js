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

  // ------------------------------------------------------------------ state
  let lib = { settings: { sort: 'az', sound: true }, games: [] };
  let sgdb = false;
  let view = [];      // games in display order
  const gfx = createGfx({ canvas: document.getElementById('gl'), carts: CARTS, systems: SYSTEMS, shells: SHELLS });
  if (location.search.includes('debug')) window.__gfx = { gfx, get target() { return target; }, get view() { return view; } };
  let pos = 0;        // animated carousel position (float)
  let target = 0;     // selected index
  let busy = false;
  let overlay = null;
  let drag = null;

  let romFolders = [];
  let backupFolder = '', pocketFolder = '';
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
  function sysOf(g) { return g.type === 'rom' || g.folder ? g.system : (g.type === 'steam' ? 'steam' : 'pc'); }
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
  function toast(msg, err = false) {
    const t = $('#toast');
    t.textContent = msg;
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
  // one collator for every comparison (localeCompare with options builds a new one each call,
  // which made sorting a 1,000-game shelf take a noticeable moment)
  const COLLATE = new Intl.Collator(undefined, { sensitivity: 'base', numeric: true });

  // ------------------------------------------------------------------ series folders
  // When one console is shown, games of the same series sit together in a folder
  // (all the Zeldas, all the Final Fantasys...). Known series are matched anywhere in the
  // title ("Zelda II", "Dr. Mario"); other games are grouped when their titles start the same.
  const SERIES = [
    [/\bzelda\b/, 'The Legend of Zelda'], [/pok.?mon|^poke(?!r)/, 'Pokémon'], [/\bfinal fantasy\b/, 'Final Fantasy'],
    [/\bfire emblem\b/, 'Fire Emblem'], [/\bwario\b/, 'Wario'], [/\bmario\b/, 'Mario'], [/\bmetroid\b/, 'Metroid'],
    [/\bkirby/, 'Kirby'], [/\bdonkey kong\b/, 'Donkey Kong'], [/\bmega ?man\b|\brockman\b/, 'Mega Man'],
    [/\bcastlevania\b|\bdracula\b/, 'Castlevania'], [/\bdragon (warrior|quest)\b/, 'Dragon Quest'], [/\bsonic\b/, 'Sonic'],
    [/\byoshi/, 'Yoshi'], [/\bharvest moon\b|\bstory of seasons\b/, 'Harvest Moon'], [/\btetris\b/, 'Tetris'],
    [/\bbomberman\b/, 'Bomberman'], [/\bcontra\b/, 'Contra'], [/\bgolden sun\b/, 'Golden Sun'], [/\badvance wars\b/, 'Advance Wars'],
    [/\bkingdom hearts\b/, 'Kingdom Hearts'], [/\bdragon ball\b/, 'Dragon Ball'], [/\byu-?gi-?oh/, 'Yu-Gi-Oh!'],
    [/\bdigimon\b/, 'Digimon'], [/\bspider-?man\b/, 'Spider-Man'], [/\bstar wars\b/, 'Star Wars'], [/\blego\b/, 'LEGO'],
    [/\bmedabots?\b/, 'Medabots'], [/\bharry potter\b/, 'Harry Potter'], [/\blooney tunes\b|\bbugs bunny\b|\bdaffy duck\b/, 'Looney Tunes'],
    [/\btiny toon/, 'Tiny Toon Adventures'], [/\bbatman\b/, 'Batman'], [/\bspongebob\b/, 'SpongeBob'], [/\brayman\b/, 'Rayman'],
    [/\btomb raider\b|\blara croft\b/, 'Tomb Raider'], [/\bpac-? ?man\b/, 'Pac-Man'], [/\bstreet fighter\b/, 'Street Fighter'],
    [/\bmortal kombat\b/, 'Mortal Kombat'], [/\btony hawk/, 'Tony Hawk'], [/\bfifa\b/, 'FIFA'], [/\bmadden\b/, 'Madden NFL'],
    [/\bnba\b/, 'NBA'], [/\bnhl\b/, 'NHL'], [/\bww[fe]\b/, 'Wrestling'], [/\bturok\b/, 'Turok'], [/\bmetal gear\b/, 'Metal Gear'],
    [/\bresident evil\b/, 'Resident Evil'], [/\bcrash bandicoot\b|\bcrash nitro\b/, 'Crash Bandicoot'], [/\bspyro\b/, 'Spyro'],
    [/\bshantae\b/, 'Shantae'], [/\bpicross\b/, 'Picross'], [/\bgame & watch\b/, 'Game & Watch'], [/\bwizardry\b/, 'Wizardry'],
    [/\barmy men\b/, 'Army Men'], [/\bsurvival kids\b/, 'Survival Kids'], [/\bmicro machines\b/, 'Micro Machines'],
    [/\bbust-? ?a-? ?move\b|\bpuzzle bobble\b/, 'Bust-A-Move'], [/\blufia\b/, 'Lufia'], [/\boddworld\b/, 'Oddworld'],
    [/\bsuper robot\b/, 'Super Robot Wars'], [/\bteenage mutant\b|\btmnt\b/, 'Teenage Mutant Ninja Turtles'],
    [/\bx-? ?men\b/, 'X-Men'], [/\bdouble dragon\b/, 'Double Dragon'], [/\bblaster master\b/, 'Blaster Master'],
    [/\bstar ocean\b/, 'Star Ocean'], [/\br-? ?type\b/, 'R-Type'], [/\bmegami tensei\b|\bpersona\b/, 'Megami Tensei'],
    [/\btales of\b/, 'Tales of'], [/\bbreath of fire\b/, 'Breath of Fire'], [/\bf-? ?zero\b/, 'F-Zero'], [/\bstar ?fox\b/, 'Star Fox'],
    [/\bpikmin\b/, 'Pikmin'], [/\banimal crossing\b/, 'Animal Crossing'], [/\bprofessor layton\b/, 'Professor Layton'],
    [/\bace attorney\b|\bphoenix wright\b/, 'Ace Attorney'], [/\bnaruto\b/, 'Naruto'], [/\bthe sims\b|\bsims \d/, 'The Sims'],
    [/\bfrogger\b/, 'Frogger'], [/\blemmings\b/, 'Lemmings'], [/\bking of fighters\b/, 'The King of Fighters'],
    [/\bdisney'?s?\b/, 'Disney'], [/\bsimpsons\b/, 'The Simpsons'], [/\bscooby/, 'Scooby-Doo'], [/\bpower rangers\b/, 'Power Rangers'],
    [/\bmonster rancher\b/, 'Monster Rancher'], [/\bsmurfs?\b/, 'The Smurfs'], [/\bjurassic park\b/, 'Jurassic Park'],
    [/\bshin ?chan\b/, 'Crayon Shin-chan'], [/\bconan\b/, 'Detective Conan'], [/\bmight (and|&) magic\b/, 'Might and Magic'], [/\bdragon slayer\b/, 'Dragon Slayer'], [/\bninja gaiden\b/, 'Ninja Gaiden'],
  ];
  const ROMAN = /^(i|ii|iii|iv|v|vi|vii|viii|ix|x|xi|xii|\d+|dx|deluxe|advance|color|gb|gbc)$/;
  /** -> [key, display name] for a game's series; titles that match nothing get an automatic key. */
  function seriesOf(name) {
    const n = name.toLowerCase();
    for (const [re, label] of SERIES) if (re.test(n)) return ['s:' + label, label];
    // automatic: the main title (before " - ", ":" or "(") without "The" and sequel numbers, first two words
    let main = n.replace(/^(the|a)\s+/, '').split(/\s+-\s+|:|\(/)[0].replace(/[^a-z0-9'&!. ]+/g, ' ').trim();
    const words = main.split(/\s+/).filter(Boolean);
    while (words.length > 1 && ROMAN.test(words[words.length - 1])) words.pop();
    // two words, more when the second is a filler ("Adventures of Lolo", "Tom and Jerry")
    let wc = Math.min(2, words.length);
    while (wc < words.length && wc < 4 && /^(of|the|and|&|no|de|to|a|in|on|vs\.?)$/.test(words[wc - 1])) wc++;
    if (/^(of|the|and|&|no|de|to|a|in|on)$/.test(words[wc - 1] || '')) return null;
    const key = words.slice(0, wc).join(' ');
    if (key.length < 4) return null;
    const pretty = name.replace(/^(the|a)\s+/i, '').split(/\s+-\s+|:|\(/)[0].replace(/[-_]+/g, ' ').trim().split(/\s+/).slice(0, wc).join(' ');
    return ['a:' + key, pretty];
  }
  let openFolder = null; // key of the folder that is open, or null
  let openFolderName = '', folderReturnId = null;
  let lastState = {};
  // re-sort the shelf without asking the backend (opening / closing a folder)
  function refreshView(keepId) { setLibrary({ ...lastState, library: lib }, keepId); }
  function openFolderAt(g) {
    openFolder = g.key; openFolderName = g.name; folderReturnId = g.id;
    Sfx.open();
    refreshView(g.games[0]?.id);
    select(0, false);
  }
  function closeFolder() {
    if (!openFolder) return;
    openFolder = null;
    Sfx.close();
    refreshView(folderReturnId);
  }
  const foldersOn = () => lib.settings.folders !== false && (lib.settings.filter || 'all') !== 'all';
  /** Group a sorted list into folders (2+ games of one series) and loose games, keeping the order. */
  function groupSeries(arr, f) {
    const groups = new Map();
    for (const g of arr) {
      const s = seriesOf(g.name);
      if (!s) continue;
      if (!groups.has(s[0])) groups.set(s[0], { label: s[1], games: [] });
      groups.get(s[0]).games.push(g);
    }
    const out = [], placed = new Set();
    for (const g of arr) {
      const s = seriesOf(g.name);
      const grp = s && groups.get(s[0]);
      if (!grp || grp.games.length < 2) { out.push(g); continue; }
      if (placed.has(s[0])) continue;
      placed.add(s[0]);
      out.push(makeFolder(f, s[0], grp));
    }
    return out;
  }
  function makeFolder(system, key, grp) {
    const games = grp.games;
    const withCover = games.filter((g) => g.cover);
    const latest = (k) => games.map((g) => g[k] || '').sort().pop() || null;
    return {
      id: `folder:${system}:${key}`, folder: true, key, type: 'folder', system,
      name: grp.label, games,
      covers: withCover.slice(0, 4).map((g) => g.cover),
      cover: withCover[0]?.cover || null,
      hero: games.find((g) => g.hero)?.hero || null,
      lastPlayed: latest('lastPlayed'), added: latest('added'),
      playtime: games.reduce((a, g) => a + (g.playtime || 0), 0),
      plays: games.reduce((a, g) => a + (g.plays || 0), 0),
    };
  }
  function sortGames() {
    const arr = [...lib.games];
    const byName = (a, b) => COLLATE.compare(a.name, b.name);
    const newer = (x, y) => (x > y ? -1 : x < y ? 1 : 0); // ISO dates sort as plain strings
    const s = lib.settings.sort;
    if (s === 'recent') arr.sort((a, b) => newer(a.lastPlayed || '', b.lastPlayed || '') || byName(a, b));
    else if (s === 'added') arr.sort((a, b) => newer(a.added || '', b.added || '') || byName(a, b));
    else if (s === 'played') arr.sort((a, b) => (b.playtime || 0) - (a.playtime || 0) || (b.plays || 0) - (a.plays || 0) || byName(a, b));
    else arr.sort(byName);
    // favorites are pinned at the start (in their usual order), and stay out of series folders
    const pin = (list) => [...list.filter((g) => g.favorite), ...list.filter((g) => !g.favorite)];
    const f = lib.settings.filter || 'all';
    if (f === 'all') return pin(arr);
    const shown = f === 'pc' ? arr.filter((g) => g.type !== 'rom') : arr.filter((g) => g.type === 'rom' && g.system === f);
    if (!foldersOn()) return pin(shown);
    const favs = shown.filter((g) => g.favorite);
    const grouped = groupSeries(shown.filter((g) => !g.favorite), f);
    if (openFolder) {
      const open = grouped.find((x) => x.folder && x.key === openFolder);
      if (open) return open.games;
      openFolder = null; // the folder is gone (games removed, renamed...)
    }
    if (!s || s === 'az') grouped.sort(byName); // folders by their series name
    return [...favs, ...grouped];
  }

  function makeCart(g, i) {
    return { game: g, sys: sysOf(g), shell: shellKey(g), i };
  }

  function setLibrary(state, keepId) {
    lastState = state;
    lib = state.library;
    sgdb = !!state.sgdb;
    romFolders = state.romFolders || [];
    emulators = state.emulators || emulators;
    if (state.systems) onlySystems = state.systems;
    backupFolder = state.backupFolder || '';
    pocketFolder = state.pocketFolder || '';
    const theme = THEMES[lib.settings.theme] ? lib.settings.theme : 'neon';
    if (document.body.dataset.theme !== theme) { document.body.dataset.theme = theme; gfx.setTheme(theme); }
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
    const label = f === 'all' ? '' : ` · ${f === 'pc' ? 'PC' : SYSTEMS[f]?.name.toUpperCase()}`;
    const nGames = view.reduce((a, g) => a + (g.folder ? g.games.length : 1), 0);
    const inFolder = openFolder ? ` · ${openFolderName.toUpperCase()} · ESC TO GO BACK` : '';
    $('#count').textContent = empty && f === 'all' ? '' : `${nGames} CARTRIDGE${nGames === 1 ? '' : 'S'}${label}${inFolder}`;
    if (empty && f !== 'all') {
      $('#empty h1').textContent = 'NOTHING HERE';
      $('#empty p').textContent = 'No cartridges for this console. Press Esc and change "Show".';
    } else {
      $('#empty h1').textContent = 'NO CARTRIDGES';
      $('#empty p').textContent = 'Your shelf is empty. Pull in your Steam games, add a PC game, or add a ROM folder.';
    }
    updateInfo(true);
    renderRecent();
    queueArt();
    checkAchievements();
  }

  // replace a single game (e.g. after its box art arrived) without rebuilding the shelf
  function patchGame(g) {
    const li = lib.games.findIndex((x) => x.id === g.id);
    if (li >= 0) lib.games[li] = g;
    if (recentList.some((x) => x.id === g.id)) renderRecent();
    const vi = view.findIndex((x) => x.id === g.id);
    if (vi < 0) return;
    const old = view[vi];
    view[vi] = g;
    // rebuilding a case redraws its textures: only when something on it changed
    const looks = (x) => [x.name, x.cover, x.color, !!x.favorite].join('|');
    if (looks(old) !== looks(g)) gfx.refreshCart(vi, makeCart(g, vi));
    if (vi === target) updateInfo(true);
  }

  // box art for ROMs is fetched in the background, a few at a time, starting with the games
  // around the one you are looking at, and paused while a game is running
  const artQueue = new Set();
  let artWorkers = 0;
  const ART_PARALLEL = 3;
  function queueArt() {
    for (const g of lib.games) if (g.type === 'rom' && !g.artTried) artQueue.add(g.id);
    for (let k = artWorkers; k < ART_PARALLEL; k++) runArt();
  }
  function nextArt() {
    // closest to the selected cartridge first, so the covers you see arrive first
    for (let d = 0; d < view.length; d++) {
      for (const i of d ? [target + d, target - d] : [target]) {
        const id = view[i]?.id;
        if (id && artQueue.has(id)) { artQueue.delete(id); return id; }
      }
    }
    const id = artQueue.values().next().value; // games hidden by the console filter
    artQueue.delete(id);
    return id;
  }
  async function runArt() {
    artWorkers++;
    try {
      while (artQueue.size) {
        while (emuOpen || busy) await sleep(1000);
        const id = nextArt();
        if (!id || !lib.games.some((g) => g.id === id)) continue;
        try { const r = await api('rom-art', { id }); if (r.game) patchGame(r.game); } catch { /* skip */ }
      }
    } finally { artWorkers--; }
  }

  // ------------------------------------------------------------------ animation loop (3D)
  let activeIdx = -1;
  let last = performance.now();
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
    if (!emuOpen || previewing) gfx.frame(pos, activeIdx, dt, t);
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

  // ------------------------------------------------------------------ find a game by name
  // Start typing on the shelf (or Y on a controller): matching games appear as you type,
  // Enter goes to the one you pick (opening its console or series folder if needed).
  let search = null; // { sel, results, key, pad }
  const KEYS_PAD = [...'ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789', 'SPACE', 'DELETE'];
  const fold = (t) => t.normalize('NFD').replace(/[̀-ͯ]/g, '').toLowerCase().replace(/[^a-z0-9]+/g, ' ').trim();
  function searchScore(name, q) {
    const n = fold(name);
    const words = q.split(' ');
    if (words.every((w) => n.includes(w))) {
      let s = 100;
      if (n.startsWith(q)) s += 60;
      else if ((' ' + n).includes(' ' + q)) s += 40;          // a word starts with what you typed
      else if ((' ' + n).includes(' ' + words[0])) s += 20;
      return s - n.length / 10;                               // shorter names first
    }
    // initials or letters in order: "lttp" finds "A Link to the Past"
    const qq = q.replace(/ /g, '');
    if (qq.length < 3) return 0;
    const initials = n.split(' ').map((w) => w[0]).join('');
    if (initials.includes(qq)) return 60 - n.length / 10;
    let i = 0;
    for (const ch of n) if (ch === qq[i]) i++;
    return i >= qq.length ? 20 - n.length / 10 : 0;
  }
  function searchUpdate() {
    if (!search) return;
    const q = fold($('#search-input').value);
    search.results = !q ? [] : lib.games
      .map((g) => [g, searchScore(g.name, q) + (g.favorite ? 5 : 0) + (g.lastPlayed ? 2 : 0)])
      .filter(([, s]) => s > 0)
      .sort((a, b) => b[1] - a[1] || COLLATE.compare(a[0].name, b[0].name))
      .slice(0, search.pad ? 5 : 8) // fewer with the on-screen letters, so it all fits
      .map(([g]) => g);
    search.sel = Math.min(search.sel, Math.max(0, search.results.length - 1));
    const ul = $('#search-list');
    ul.replaceChildren();
    if (q && !search.results.length) {
      const li = document.createElement('li');
      li.className = 'none';
      li.textContent = 'No game with that name';
      ul.append(li);
    }
    search.results.forEach((g, i) => {
      const li = document.createElement('li');
      li.className = i === search.sel ? 'sel' : '';
      const th = document.createElement('div');
      th.className = 'thumb';
      if (g.cover) th.style.backgroundImage = `url("${coverUrl(g.cover)}")`;
      const nm = document.createElement('div');
      nm.className = 'name';
      nm.textContent = g.name;
      const tag = document.createElement('div');
      tag.className = 'tag';
      tag.textContent = (SYSTEMS[sysOf(g)]?.name || 'PC').toUpperCase();
      if (g.favorite) { const st = document.createElement('div'); st.className = 'fav'; st.textContent = '★ FAVORITE'; tag.append(st); }
      li.append(th, nm, tag);
      li.addEventListener('mouseenter', () => { search.sel = i; markSearch(); });
      li.addEventListener('click', () => { search.sel = i; searchGo(); });
      ul.append(li);
    });
  }
  function markSearch() {
    [...$('#search-list').children].forEach((li, i) => li.classList.toggle('sel', i === search.sel));
    [...$('#search-keys').children].forEach((k, i) => k.classList.toggle('sel', search.pad && i === search.key));
  }
  function openSearch(first = '', pad = false) {
    if (search || overlay || gallery || busy || emuOpen) return;
    search = { sel: 0, results: [], key: 0, pad };
    const box = $('#search');
    box.hidden = false;
    box.classList.toggle('pad', pad);
    const keys = $('#search-keys');
    keys.replaceChildren(...KEYS_PAD.map((k, i) => {
      const s = document.createElement('span');
      s.textContent = k === 'SPACE' ? 'SPACE' : k === 'DELETE' ? '⌫ DEL' : k;
      if (k.length > 1) s.className = 'wide';
      s.addEventListener('click', () => { search.key = i; typeKey(); });
      return s;
    }));
    $('#search .s-foot').innerHTML = pad
      ? '<kbd>✚</kbd> LETTERS &nbsp; <kbd>A</kbd> TYPE &nbsp; <kbd>B</kbd> DELETE &nbsp; <kbd>LB</kbd><kbd>RB</kbd> CHOOSE &nbsp; <kbd>START</kbd> GO &nbsp; <kbd>Y</kbd> CLOSE'
      : '<kbd>&#9650;&#9660;</kbd> CHOOSE &nbsp; <kbd>ENTER</kbd> GO TO IT &nbsp; <kbd>ESC</kbd> CLOSE';
    const inp = $('#search-input');
    inp.value = first;
    inp.focus();
    inp.setSelectionRange(first.length, first.length);
    Sfx.open();
    searchUpdate();
    markSearch();
  }
  function closeSearch(sound = true) {
    if (!search) return;
    search = null;
    $('#search').hidden = true;
    $('#search-input').blur();
    if (sound) Sfx.close();
  }
  function searchMove(d) {
    if (!search?.results.length) return;
    search.sel = (search.sel + d + search.results.length) % search.results.length;
    Sfx.move();
    markSearch();
  }
  function typeKey() {
    const k = KEYS_PAD[search.key];
    const inp = $('#search-input');
    if (k === 'DELETE') inp.value = inp.value.slice(0, -1);
    else inp.value += k === 'SPACE' ? ' ' : k.toLowerCase();
    Sfx.move();
    searchUpdate();
    markSearch();
  }
  function searchGo() {
    const g = search?.results[search.sel];
    if (!g) { Sfx.bump(); return; }
    closeSearch(false);
    goToGame(g.id);
  }
  function searchKey(e) {
    if (e.key === 'Escape') { e.preventDefault(); closeSearch(); }
    else if (e.key === 'ArrowDown') { e.preventDefault(); searchMove(1); }
    else if (e.key === 'ArrowUp') { e.preventDefault(); searchMove(-1); }
    else if (e.key === 'Enter') { e.preventDefault(); searchGo(); }
    // anything else is typed into the box
  }
  function searchPad(k) {
    const cols = 10, n = KEYS_PAD.length;
    // the two wide keys at the end take two cells each
    const cellOf = (i) => (i < 36 ? i : 36 + (i - 36) * 2);
    const keyAt = (c) => (c < 36 ? c : 36 + Math.min(1, Math.floor((c - 36) / 2)));
    let c = cellOf(search.key);
    if (k === 'left') c = c % cols ? c - 1 : c + cols - 1;
    else if (k === 'right') c = (c + 1) % cols ? c + 1 : c - cols + 1;
    else if (k === 'up') c = (c - cols + 40) % 40;
    else if (k === 'down') c = (c + cols) % 40;
    else if (k === 'a') { typeKey(); return; }
    else if (k === 'b') {
      const inp = $('#search-input');
      if (inp.value) { inp.value = inp.value.slice(0, -1); searchUpdate(); markSearch(); } else closeSearch();
      return;
    }
    else if (k === 'lb') { searchMove(-1); return; }
    else if (k === 'rb') { searchMove(1); return; }
    else if (k === 'start' || k === 'x') { searchGo(); return; }
    else if (k === 'y' || k === 'back') { closeSearch(); return; }
    else return;
    search.key = Math.min(n - 1, keyAt(c));
    if (!search.pad) { search.pad = true; $('#search').classList.add('pad'); searchUpdate(); }
    Sfx.move();
    markSearch();
  }
  $('#search-input').addEventListener('input', () => { if (search) { search.sel = 0; searchUpdate(); } });
  $('#search').addEventListener('pointerdown', (e) => { if (e.target.id === 'search') closeSearch(); });

  /** Bring a game into view: switch to its console and open its series folder when needed. */
  async function goToGame(id) {
    const g = lib.games.find((x) => x.id === id);
    if (!g) return;
    const f = lib.settings.filter || 'all';
    const here = f === 'all' || (f === 'pc' ? g.type !== 'rom' : g.type === 'rom' && g.system === f);
    if (!here) { openFolder = null; await run('settings', { filter: g.type === 'rom' ? g.system : 'pc' }, 'Switching'); }
    if (!view.some((x) => x.id === id) && openFolder) { openFolder = null; refreshView(); }
    if (!view.some((x) => x.id === id)) {
      const fo = view.find((x) => x.folder && x.games.some((y) => y.id === id));
      if (fo) { openFolder = fo.key; openFolderName = fo.name; folderReturnId = fo.id; refreshView(id); }
    }
    const i = view.findIndex((x) => x.id === id);
    if (i < 0) return;
    if (Math.abs(i - pos) > 12) pos = i + (i > pos ? -4 : 4); // long jumps: skip ahead, slide in the last few
    select(i, false);
    Sfx.select();
  }

  // ------------------------------------------------------------------ recently played row (top)
  let recentSel = -1; // which tile has keyboard / controller focus, -1 = none
  let recentList = [];
  function recentGames() {
    return lib.games.filter((g) => g.lastPlayed)
      .sort((a, b) => (a.lastPlayed < b.lastPlayed ? 1 : a.lastPlayed > b.lastPlayed ? -1 : 0))
      .slice(0, 10);
  }
  function renderRecent() {
    recentList = recentGames();
    $('#recent').hidden = !recentList.length;
    if (recentSel >= recentList.length) recentSel = recentList.length - 1;
    const box = $('#recent-list');
    box.replaceChildren(...recentList.map((g, i) => {
      const t = document.createElement('button');
      t.className = 'r-tile' + (i === recentSel ? ' sel' : '');
      t.title = `${g.name} · ${(SYSTEMS[sysOf(g)]?.name || 'PC')} · played ${ago(g.lastPlayed)}`;
      if (g.cover) t.style.backgroundImage = `url("${coverUrl(g.cover)}")`;
      else t.textContent = g.name;
      t.addEventListener('click', () => { if (!busy && !overlay) { leaveRecent(false); goToGame(g.id); } });
      return t;
    }));
    $('#recent-name').textContent = recentSel >= 0 ? recentList[recentSel].name : '';
  }
  function enterRecent() {
    if (!recentList.length) { cartMenu(); return; } // nothing played yet: Up keeps opening the game menu
    recentSel = 0;
    document.body.classList.add('in-recent');
    renderRecent();
    Sfx.move();
  }
  function leaveRecent(sound = true) {
    if (recentSel < 0) return;
    recentSel = -1;
    document.body.classList.remove('in-recent');
    renderRecent();
    if (sound) Sfx.close();
  }
  function recentMove(d) {
    const i = clamp(recentSel + d, 0, recentList.length - 1);
    if (i === recentSel) { Sfx.bump(); return; }
    recentSel = i;
    renderRecent();
    Sfx.move();
  }
  function recentPick() {
    const g = recentList[recentSel];
    leaveRecent(false);
    if (g) goToGame(g.id);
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
    src.textContent = (SYSTEMS[sysOf(g)]?.name || 'PC').toUpperCase();
    if (g.folder) { meta.append(src, ` · SERIES · ${g.games.length} GAMES · ${target + 1}/${view.length}`); clearTimeout(heroTimer); heroTimer = setTimeout(() => setHero(view[target]), now ? 0 : 280); return; }
    if (g.favorite) { const st = document.createElement('span'); st.className = 'fav'; st.textContent = ' ★ FAVORITE'; src.append(st); }
    meta.append(src, ` · ${g.lastPlayed ? 'PLAYED ' + ago(g.lastPlayed) : 'NEVER PLAYED'} · ${target + 1}/${view.length}`);
    clearTimeout(heroTimer);
    heroTimer = setTimeout(() => setHero(view[target]), now ? 0 : 280);
  }

  // ------------------------------------------------------------------ overlay menus
  function openMenu(o) {
    overlay = { items: o.items.filter(Boolean), sel: o.sel ?? 0, onCancel: o.onCancel };
    const ov = $('#overlay');
    ov.hidden = false;
    ov.classList.toggle('docked', !!o.side);
    ov.classList.toggle('wide', !!o.wide);
    $('#panel-title').textContent = o.title || '';
    $('#panel-extra').replaceChildren(...(o.content ? [o.content] : []));
    const pt = $('#panel-text');
    pt.hidden = !o.text;
    pt.textContent = o.text || '';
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
      li.append(document.createTextNode(it.label));
      if (it.note) {
        const n = document.createElement('span');
        n.className = 'note';
        n.textContent = it.note;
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

  async function play() {
    const g = view[target];
    if (!g || busy) return;
    if (g.folder) { openFolderAt(g); return; }
    if (g.type === 'rom') { playRom(g); return; }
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

  // favorites: pinned at the start of the shelf (also X on a controller, F2 on the keyboard)
  async function toggleFavorite(g = view[target]) {
    if (!g || g.folder || busy) return;
    const on = !g.favorite;
    await run('update', { id: g.id, favorite: on }, 'Saving');
    // keep the same game selected: it just moved to the front (or back to its place)
    const i = view.findIndex((x) => x.id === g.id);
    if (i >= 0) select(i, false);
    Sfx.select();
    toast(on ? `★ ${g.name} pinned to the front` : `${g.name} unpinned`);
  }

  function cartMenu() {
    const g = view[target];
    if (!g || busy) return;
    if (g.folder) { openFolderAt(g); return; }
    Sfx.open();
    openMenu({
      title: g.name.toUpperCase(),
      side: true,
      wide: true,
      content: detailsContent(g),
      items: [
        { label: '▶ Play', play: true, act: () => { closeMenu(); play(); } },
        { label: g.favorite ? '★ Remove from favorites' : '☆ Add to favorites', act: () => { closeMenu(); toggleFavorite(g); } },
        { label: 'Browse covers…', note: sgdb ? 'SteamGridDB' : 'set up', act: () => openGallery(g, 'grids') },
        { label: 'Browse backgrounds…', note: sgdb ? 'SteamGridDB' : 'set up', act: () => openGallery(g, 'heroes') },
        { label: 'Cover from file…', act: () => run('set-cover', { id: g.id }, 'Pick an image in the window that just opened') },
        { label: 'Cartridge color…', act: () => colorMenu(g) },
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
        { label: 'Add PC game…', act: addGame },
        { label: 'ROM folders…', note: romFolders.length ? String(romFolders.length) : 'none', act: () => romMenu() },
        { label: 'Scan Steam library', act: scanSteam },
        { label: 'Show', note: filterName(s.filter), act: async () => {
            const opts = filterOptions();
            const next = opts[(opts.indexOf(s.filter || 'all') + 1) % opts.length];
            openFolder = null;
            await run('settings', { filter: next }, 'Saving', { keepMenu: true });
            mainMenu(3);
          } },
        { label: 'Series folders', note: s.folders === false ? 'OFF' : 'ON', act: async () => {
            openFolder = null;
            await run('settings', { folders: s.folders === false }, 'Saving', { keepMenu: true });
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
        { label: 'Stats & achievements', note: `${unlockedCount()}/${ACHIEVEMENTS.length}`, act: statsMenu },
        { label: 'Back up saves', note: backupFolder ? 'now' : 'pick folder', act: () => folderMenu('BACK UP SAVES', backupFolder, 'Back up now', backupSaves) },
        { label: 'Send to handheld', note: pocketFolder ? 'SD card' : 'pick SD card', act: () => folderMenu('SEND TO HANDHELD', pocketFolder, 'Sync now', sendToPocket) },
        { label: 'SteamGridDB', note: sgdb ? 'connected' : 'set up', act: sgdbSetup },
        sgdb && { label: 'Refresh all covers', note: 'SteamGridDB', act: () => run('refresh-covers', {}, 'Fetching covers from SteamGridDB') },
        { label: 'Download all art', note: 'for offline', act: downloadAllArt },
        { label: 'Turn off', act: quit },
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
    openMenu({ title: 'STATS', wide: true, content: wrap, items: [{ label: 'Back', act: () => mainMenu(9) }], onCancel: () => {} });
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
    return ['all', 'pc', ...Object.keys(CONSOLES).filter((k) => sys.has(k))];
  }
  function filterName(f) {
    if (!f || f === 'all') return 'Everything';
    if (f === 'pc') return 'PC games';
    return SYSTEMS[f]?.name || f;
  }

  function romMenu(sel = 0) {
    openMenu({
      title: 'ROM FOLDERS',
      text: romFolders.length
        ? 'Pick a folder to remove it from the shelf. Files are never deleted.'
        : 'Add the folder where you keep your ROMs. Subfolders are scanned too. Files are sorted by extension (.nes .sfc .md .gb .gbc .gba .z64…). Zipped ROMs work too.',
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

  async function playRom(g) {
    const sys = SYSTEMS[g.system];
    if (!sys || (!sys.core && !sys.external)) { toast('No emulator for this console', true); return; }
    if (onlySystems.length && !onlySystems.includes(g.system)) { toast("This console isn't in this version of Cartridge Shelf", true); return; }
    if (sys.external) { playExternal(g, sys); return; }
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
  let onlySystems = []; // a copy made for a friend plays only some consoles (edition.json); empty = all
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

  async function playExternal(g, sys) {
    busy = true;
    Sfx.select();
    document.body.classList.add('playing');
    $('#scene-name').textContent = g.name;
    try {
      await gfx.playOpen(target, Sfx);
      await gfx.playInsert(g.system, g.name, Sfx, { dive: false, tv: true });
      await api('launch', { id: g.id }).then((st) => { lib = st.library; });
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
    externalCtx = { g, start: Date.now() };
    $('#scene-name').textContent = `${g.name} · starting ${SYSTEMS[g.system]?.emu?.split(' ')[0] || 'the emulator'}… this can take a minute  (F10 to eject)`;
    (async function watch() {
      let errorShown = false;
      while (externalCtx && externalCtx.g === g) {
        await sleep(1000);
        let st = null;
        try { st = await api('external-status'); } catch { /* backend busy */ }
        if (st?.error && !errorShown) { errorShown = true; toast(st.error, true); }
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

  // Game Boy / Color, NES and GBA run on Cartridge Shelf's own cores (cores/ -> play.html);
  // everything else, and any cartridge those cores can't handle, uses the bundled EmulatorJS.
  const OWN_CORES = ['gb', 'gbc', 'nes', 'gba', 'nds', 'snes', 'vb', 'n64'];

  function emuUrl(g, sys, own) {
    // zipped ROMs are unpacked by the server; the emulator sees the file inside
    const file = (g.zipEntry || g.path).split(/[\\/]/).pop();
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
      // the public EmulatorJS isn't in a friend's copy: say so instead of falling back to it
      if (onlySystems.length) { toast("This game doesn't run on the built-in emulator yet", true); closeEmulator(); return; }
      $('#emu-frame').src = emuUrl(g, SYSTEMS[g.system], false);
    }
    if (e.data.type === 'emu-error') { toast(e.data.message || 'The emulator failed to load', true); closeEmulator(); }
  });
  $('#emu-eject').addEventListener('click', () => {
    try { $('#emu-frame').contentWindow.postMessage({ type: 'eject' }, location.origin); } catch { closeEmulator(); }
  });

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
    hideCursorSoon(true);
    Sfx.init();
    if (search) { searchKey(e); return; }
    if (e.key === 'Backspace' && !overlay && !gallery) { e.preventDefault(); toggleClean(); return; }
    if (wakeUi()) { e.preventDefault(); return; }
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
    if (recentSel >= 0) {
      switch (e.key) {
        case 'ArrowLeft': recentMove(-1); break;
        case 'ArrowRight': recentMove(1); break;
        case 'Enter': case ' ': recentPick(); break;
        case 'ArrowDown': case 'Escape': leaveRecent(); break;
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
      case 'ArrowUp': enterRecent(); break;
      case 'Escape': if (openFolder) closeFolder(); else mainMenu(); break;
      case 'Tab': mainMenu(); break;
      case 'F11': api('fullscreen').catch(() => {}); break;
      case 'F2': toggleFavorite(); break;
      default:
        if (e.key.length === 1 && /[a-z0-9]/i.test(e.key)) { openSearch(e.key); break; }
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
    const keys = ['all'];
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
    // in a folder, picking the same console again just goes back out of the folder
    if (openFolder) { const same = k === cur; openFolder = null; if (same) { leaveRow(false); Sfx.select(); refreshView(folderReturnId); return; } }
    leaveRow(false);
    Sfx.select();
    if (next !== cur) {
      await run('settings', { filter: next }, 'Switching');
      select(0, false);
      toast(next === 'all' ? 'All games' : `${(SYSTEMS[next]?.name || 'PC').toUpperCase()} GAMES`);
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
    for (const k in st) {
      if (st[k]) {
        if (!pad.held[k]) { pad.held[k] = true; pad.next[k] = t + 380; padPress(k); }
        else if (REPEAT.has(k) && t >= pad.next[k]) { pad.next[k] = t + 85; padPress(k); }
      } else pad.held[k] = false;
    }
  }
  function padPress(k) {
    hideCursorSoon(true);
    if (search) { searchPad(k); return; }
    if ((k === 'l3' || k === 'r3') && !overlay && !gallery) { toggleClean(); return; }
    if (wakeUi()) return;
    if (externalCtx && (k === 'a' || k === 'b' || k === 'start')) { ejectExternal(); return; }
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
    if (recentSel >= 0) {
      if (k === 'left') recentMove(-1);
      else if (k === 'right') recentMove(1);
      else if (k === 'a') recentPick();
      else if (k === 'b' || k === 'down') leaveRecent();
      return;
    }
    if (k === 'down') { enterRow(); return; }
    if (k === 'left') move(-1);
    else if (k === 'right') move(1);
    else if (k === 'lb') move(-5);
    else if (k === 'rb') move(5);
    else if (k === 'a') cartMenu();
    else if (k === 'x') toggleFavorite();
    else if (k === 'y') openSearch('', true);
    else if (k === 'up') enterRecent();
    else if (k === 'b' && openFolder) closeFolder();
    else if (k === 'start' || k === 'back') mainMenu();
  }

  // ------------------------------------------------------------------ boot
  async function boot() {
    requestAnimationFrame(frame);
    try {
      const st = await api('library');
      setLibrary(st);
      armClean();
      if (st.models?.length) {
        gfx.loadCustomModels(st.models).then((loaded) => {
          if (loaded.length) syncConsoles(true);
          if (loaded.length) toast(`Using your 3D models for: ${loaded.map((k) => SYSTEMS[k]?.name || k).join(', ')}`);
        });
      }
      if (st.firstRun) {
        const r = await run('import-steam', {}, 'First start: scanning your Steam library');
        if (r?.result?.found) toast(`Found ${r.result.added} Steam games!`);
      } else if (st.romFolders?.length || st.library.games.some((g) => g.type === 'rom')) {
        const r = await api('scan-roms').catch(() => null);
        if (r && (r.result.added || r.result.removed)) setLibrary(r);
      }
      Sfx.boot();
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
      toast('Could not reach the launcher backend: ' + e.message, true);
    }
  }
  boot();
})();
