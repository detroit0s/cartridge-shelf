// A pretend backend inside the page, so the handheld simulator runs anywhere (a phone, a claude.ai
// artifact) with no Cartridge Shelf backend behind it: sample games with drawn covers, made-up Wi-Fi,
// Bluetooth, battery and update answers, and games that "play" for a few seconds. Loaded only when
// the page is opened with ?mock=1; everything stays in the browser.
(() => {
  if (!new URLSearchParams(location.search).has('mock')) return;
  window.LAUNCHER_TOKEN = 'mock';
  const now = Date.now();
  const iso = (d) => new Date(d).toISOString();
  const SAMPLE = [
    ['Pixel Quest', 'gbc', 'green', 3, 2600, 1], ['Castle of Echoes', 'nes', 'grey', 12, 36000, 2], ['Mega Drift', 'md', 'charcoal', 0, 0, 0],
    ['Star Runner', 'gba', 'blue', 5, 7200, 3], ['Puzzle Pals', 'nds', 'white', 1, 900, 10], ['Sky Kart', 'n64', 'gold', 2, 1800, 7],
    ['Moon Harvest', 'gb', 'grey', 8, 12000, 1], ['Neon Circuit', 'snes', 'lightgrey', 0, 0, 0], ['Tide Pool', 'gbc', 'lime', 4, 3000, 4],
  ];
  const games = SAMPLE.map(([name, system, color, plays, playtime, daysAgo], i) => ({
    id: `mock${i}`, type: 'rom', name, system, path: `/games/${system}/${name}.${system}`, color, cover: `mock-cover-${i}.png`, hero: `mock-hero-${i}.png`,
    plays, playtime, lastPlayed: plays ? iso(now - daysAgo * 86400000) : null, added: iso(now - 20 * 86400000), sgdbId: null, icon: null, artTried: true,
  }));
  games[1].favorite = true; games[3].favorite = true;   // two favourites, so the Favourites shelf shows
  const lib = { settings: { sort: 'az', sound: true, theme: 'neon', clean: '20', achievements: {} }, games, hiddenRoms: [], hiddenSteam: [] };
  // the pretend games card for the file manager (folders are objects, files their size)
  const fsTree = { 'usb-games': { gb: { 'Moon Harvest.gb': 262144, 'Pad Test.gb': 32768 }, gbc: { 'Pixel Quest.gbc': 1048576, 'Tide Pool.gbc': 524288 }, nes: { 'Castle of Echoes.nes': 393216, 'Castle of Echoes.txt': 4100 }, music: { Chiptunes: { 'Boss Rush.mp3': 4200000, 'Overworld Theme.mp3': 3800000 }, 'Rainy Day Mix.flac': 31000000 }, pictures: { 'Beach.jpg': 2400000, 'Mountain.png': 3100000 }, books: { 'Game Boy Manual.pdf': 2200000 }, bios: {}, 'README.txt': 900 } };
  const fsNode = (p) => { if (!p.startsWith('/media/')) return null; let n = fsTree; for (const part of p.slice(7).split('/').filter(Boolean)) { if (!n || typeof n !== 'object') return null; n = n[part]; } return n; };
  const native = ['gb', 'gbc', 'nes', 'gba', 'nds', 'ports'];
  let wifiConnected = null, btConnected = new Set(), running = 0, brightness = 80, volume = 60, raUser = null, sgdb = false, uploadCode = '7312', portInstall = null, led = { mode: 'solid', color: '#20b4ff', brightness: 60 }, cheats = {}, ota = 0;
  // pretend screenshots (drawn on the spot) for the first two sample games
  const shots = { [games[0].id]: ['0002.png', '0001.png'], [games[1].id]: ['0001.png'] };

  // drawn covers and backgrounds, one per game
  const hue = (s) => [...s].reduce((a, c) => (a * 31 + c.charCodeAt(0)) % 360, 7);
  function cover(g) {
    const c = document.createElement('canvas'); c.width = 256; c.height = 256; const q = c.getContext('2d');
    const h = hue(g.name);
    const grad = q.createLinearGradient(0, 0, 256, 256); grad.addColorStop(0, `hsl(${h} 60% 40%)`); grad.addColorStop(1, `hsl(${(h + 60) % 360} 60% 22%)`);
    q.fillStyle = grad; q.fillRect(0, 0, 256, 256);
    for (let i = 0; i < 18; i++) { q.fillStyle = `hsla(${(h + i * 20) % 360} 80% 70% / .35)`; const s = 10 + (i * 37) % 60; q.fillRect((i * 83) % 230, (i * 61) % 230, s, s); }
    q.fillStyle = 'rgba(0,0,0,.45)'; q.fillRect(0, 150, 256, 106);
    q.fillStyle = '#fff'; q.font = 'bold 26px sans-serif'; q.textAlign = 'center';
    const words = g.name.split(' '); let line = '', y = 190; const lines = [];
    for (const w of words) { const t = line ? line + ' ' + w : w; if (q.measureText(t).width > 230) { lines.push(line); line = w; } else line = t; }
    lines.push(line); for (const l of lines) { q.fillText(l, 128, y); y += 30; }
    q.font = '14px sans-serif'; q.fillStyle = 'rgba(255,255,255,.75)'; q.fillText((window.SYSTEMS?.[g.system]?.name || g.system).toUpperCase(), 128, 170);
    return c;
  }
  function hero(g) {
    const c = document.createElement('canvas'); c.width = 640; c.height = 360; const q = c.getContext('2d');
    const h = hue(g.name);
    const grad = q.createLinearGradient(0, 0, 0, 360); grad.addColorStop(0, `hsl(${h} 50% 30%)`); grad.addColorStop(1, `hsl(${(h + 40) % 360} 60% 10%)`);
    q.fillStyle = grad; q.fillRect(0, 0, 640, 360);
    q.fillStyle = `hsl(${(h + 180) % 360} 70% 70%)`; q.beginPath(); q.arc(470, 110, 48, 0, Math.PI * 2); q.fill();
    q.fillStyle = `hsl(${h} 40% 16%)`; q.beginPath(); q.moveTo(0, 360);
    for (let x = 0; x <= 640; x += 16) q.lineTo(x, 230 + 40 * Math.sin(x / 70) + 25 * Math.sin(x / 23 + 1));
    q.lineTo(640, 360); q.fill();
    return c;
  }
  const blob = (canvas) => new Promise((r) => canvas.toBlob(r, 'image/png'));

  const realFetch = window.fetch.bind(window);
  const json = (obj, status = 200) => new Response(JSON.stringify(obj), { status, headers: { 'Content-Type': 'application/json' } });
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  const state = (extra = {}) => ({ library: lib, sgdb, firstRun: false, romFolders: [], emulators: {}, console: true, nativePlayer: native, sim: false, simSticks: [], usbDrives: ['/media/usb-games'], backupFolder: null, pocketFolder: null, artMissing: sgdb ? 0 : games.length, ...extra });

  async function api(name, body) {
    const g = () => games.find((x) => x.id === body.id);
    switch (name) {
      case 'library': return state();
      case 'ping': return { ok: true };
      case 'settings': for (const k of ['sort', 'sound', 'theme', 'shelf', 'clean', 'filter', 'achievements', 'lang']) if (k in body) lib.settings[k] = body[k]; return state();
      case 'manual': { const pages = ['PRETEND MANUAL\n\nThis is page one of a pretend manual. On the console, a .txt or .pdf next to the game is read here.\n\nCONTROLS\nD-pad moves, A jumps, B runs.', 'PAGE TWO\n\nHints: hold B to run faster. Collect every coin on a level for a bonus.']; const p = Math.min(body.page || 0, 1); return { pages: 2, page: p, text: pages[p], file: 'pretend.txt' }; }
      case 'shots-list': return { shots: shots[body.id] || [] };
      case 'shot-cover': { const x = g(); if (x) x.cover = 'shot'; return state({ message: 'Screenshot set as the cover' }); }
      case 'shot-delete': shots[body.id] = (shots[body.id] || []).filter((f) => f !== body.file); return { ok: true, shots: shots[body.id] };
      case 'cheats-find': { await sleep(800); const x = g(); const sys = x?.system; const codes = sys === 'nes' ? [['Infinite lives', 'SXIOPO'], ['Max score', 'NVXKSVSE']] : sys === 'gba' ? [['Infinite lives', '32028B52 0063']] : [['Infinite lives', '010A3CDA'], ['Max score', '3E0-5EC-E6A']]; return { found: codes.map(([name, code]) => ({ name, code })), file: `${x?.name || 'Game'} (USA).cht`, skipped: 1, candidates: [] }; }
      case 'sync-start': case 'sync-status': return { on: true, address: '192.168.1.42:47904', code: '4242' };
      case 'sync-stop': return { ok: true };
      case 'sync-run': await sleep(1500); if (body.code !== '4242') throw new Error('Wrong code'); return { matched: 3, pulled: 2, pushed: 1, games: ['Tetris', 'Pad Test'], remoteGames: 5 };
      case 'update-online-start': ota = Date.now(); return { busy: true, done: false, step: 'Looking for the latest build', got: 0, total: 0, error: '', version: '' };
      case 'update-online-status': { const t = Date.now() - ota; return t > 3500 ? { busy: false, done: true, step: 'done', got: 295e6, total: 295e6, error: '', version: '20261230-abc1234' } : { busy: true, done: false, step: 'Downloading', got: Math.min(t, 3000) * 98000, total: 295e6, error: '', version: '' }; }
      case 'update-online-apply': await sleep(900); return { ok: true, staged: '20261230-abc1234', fake: true };
      case 'scan-roms': await sleep(900); return state({ result: { added: 0, removed: 0 }, message: 'Nothing new on the cards' });
      case 'launch': { const x = g(); if (x) { x.plays++; x.lastPlayed = iso(Date.now()); } running = Date.now() + 7000; return state(); }
      case 'external-status': return { running: Date.now() < running, embedded: false };
      case 'external-stop': running = 0; return { ok: true };
      case 'native-state': return { auto: (g()?.plays || 0) > 0, quick: false, manual: true, shots: (shots[body.id] || []).length };
      case 'cheats-list': case 'cheats-set': {
        const sys = g()?.system || 'gb';
        const formats = { gb: 'GameShark 01VVLLHH or Game Genie ABC-DEF(-GHI); or address:value', gbc: 'GameShark 01VVLLHH or Game Genie ABC-DEF(-GHI); or address:value', nes: 'Game Genie, 6 or 8 letters (SXIOPO); or address:value', gba: 'CodeBreaker 3AAAAAAA 00VV / 8AAAAAAA VVVV; or address:value' }[sys] || 'address:value';
        if (name === 'cheats-set') {
          for (const c of body.cheats || []) { const code = String(c.code || '').toUpperCase().replace(/[-\s]/g, ''); const ok = code.includes(':') || (sys === 'nes' ? /^[APZLGITYEOXUKSVN]{6}([APZLGITYEOXUKSVN]{2})?$/.test(code) : sys === 'gba' ? /^[38][0-9A-F]{11}$/.test(code) : /^[0-9A-F]{6}$|^[0-9A-F]{8}$|^[0-9A-F]{9}$/.test(code)); if (!ok) throw new Error(`"${c.code}" is not a code this game's core knows. Formats for this game: ${formats}`); }
          cheats[body.id] = (body.cheats || []).map((c) => ({ on: !!c.on, name: c.name || c.code, code: String(c.code).toUpperCase() }));
        }
        return { cheats: cheats[body.id] || [], system: sys, formats };
      }
      case 'add-playtime': { const x = g(); if (x) x.playtime += body.seconds || 0; return state(); }
      // media and files on the pretend games card
      case 'media-list': { const kind = body.kind; const L = (dir, n, ext, size) => ({ name: n, path: `/media/usb-games/${dir}/${n}.${ext}`, dir: dir.split('/').pop(), size });
        const items = kind === 'music' ? [L('music/Chiptunes', 'Boss Rush', 'mp3', 4200000), L('music/Chiptunes', 'Overworld Theme', 'mp3', 3800000), L('music/Chiptunes', 'Title Screen', 'ogg', 2100000), L('music', 'Rainy Day Mix', 'flac', 31000000)]
          : kind === 'video' ? [L('videos', 'Speedrun - Castle of Echoes', 'mp4', 180000000), L('videos', 'Unboxing', 'mkv', 420000000)]
          : kind === 'pictures' ? [L('pictures', 'Beach', 'jpg', 2400000), L('pictures', 'Mountain', 'png', 3100000), L('pictures/Shots', 'High score', 'png', 310000)]
          : [L('books', 'Castle of Echoes - Guide', 'txt', 12000), L('books', 'Game Boy Manual', 'pdf', 2200000)];
        await sleep(400); return { kind, items }; }
      case 'media-play': running = Date.now() + 6000; return { ok: true, running: true, fake: true };
      case 'media-pic': return { file: `mock-hero-${(body.path || '').length % games.length}.png` };
      case 'read': { const pages = ['THE GUIDE\n\nThis is a pretend book from the "books" folder of the games card. On the console, any .txt or .pdf in that folder opens here, page by page.', 'Page two.\n\nChapter 1: the first dungeon.\n\nTake the left door; the key is behind the torch.', 'Page three.\n\nThe end.']; const n = Math.min(body.page || 0, pages.length - 1); return { pages: pages.length, page: n, text: pages[n], file: (body.path || '').split('/').pop() }; }
      case 'files-list': {
        if (!body.path) return { path: '', parent: null, items: [{ name: 'usb-games', path: '/media/usb-games', dir: true, size: 0, root: true }] };
        const node = fsNode(body.path); if (!node || typeof node !== 'object') throw new Error('That folder is not on a games card.');
        const items = Object.entries(node).map(([name, v]) => ({ name, path: `${body.path}/${name}`, dir: typeof v === 'object', size: typeof v === 'object' ? 0 : v }));
        items.sort((a, b) => (b.dir - a.dir) || a.name.localeCompare(b.name));
        return { path: body.path, parent: body.path === '/media/usb-games' ? null : body.path.slice(0, body.path.lastIndexOf('/')), items }; }
      case 'file-dests': return { dests: [{ name: 'usb-games (the card\'s root)', path: '/media/usb-games' }, ...Object.entries(fsTree['usb-games']).filter(([, v]) => typeof v === 'object').map(([n]) => ({ name: n, path: `/media/usb-games/${n}` }))] };
      case 'file-move': { const name = body.path.split('/').pop(); const from = fsNode(body.path.slice(0, body.path.lastIndexOf('/'))); const to = fsNode(body.to); if (!from || !to || !(name in from)) throw new Error('Only within the games cards.'); if (name in to) throw new Error('There is already a file of that name there.'); to[name] = from[name]; delete from[name]; return { ok: true }; }
      case 'file-delete': { const name = body.path.split('/').pop(); const from = fsNode(body.path.slice(0, body.path.lastIndexOf('/'))); if (!from || !(name in from)) throw new Error('Only files on the games cards.'); if (typeof from[name] === 'object' && Object.keys(from[name]).length) throw new Error('Only empty folders can be deleted here.'); delete from[name]; return { ok: true }; }
      case 'file-mkdir': { const d = fsNode(body.path); if (!d || !(body.name || '').trim()) throw new Error('Only on the games cards, with a plain name.'); d[body.name.trim()] = {}; return { ok: true }; }
      case 'update': { const x = g(); if (x && body.name) x.name = body.name; if (x && body.color) x.color = body.color; if (x && 'favorite' in body) x.favorite = !!body.favorite; return state(); }
      case 'remove': lib.games = games.filter((x) => x.id !== body.id); return state();
      case 'hw-status': case 'hw-set': if (body.brightness) brightness = body.brightness; if (body.volume != null) volume = body.volume; return { available: true, battery: { percent: 72, charging: false }, brightness, volume, fake: true };
      case 'power': if (body.action === 'reboot') setTimeout(() => location.reload(), 800); return { ok: true, sim: true };
      case 'wifi-list': await sleep(900); {
        const nets = [['Home Wi-Fi', 'psk', 4], ['Neighbours 5G', 'psk', 3], ['Cafe Guest', 'open', 2], ['Printer-Setup', 'open', 1]].map(([n, s, b]) => ({ name: n, security: s, bars: b, connected: wifiConnected === n, known: wifiConnected === n }));
        nets.sort((a, b) => b.connected - a.connected);
        return { available: true, connected: wifiConnected, ip: wifiConnected ? '192.168.1.42' : null, networks: nets };
      }
      case 'wifi-connect': await sleep(1200); if (['Cafe Guest', 'Printer-Setup'].includes(body.name) || body.passphrase === 'password' || wifiConnected === body.name) { wifiConnected = body.name; return { ok: true, message: `Connected to ${body.name}` }; } throw new Error(`Could not connect to ${body.name}. Check the password and try again. (The password here is "password")`);
      case 'wifi-disconnect': wifiConnected = null; return { ok: true, message: 'Disconnected' };
      case 'wifi-forget': if (wifiConnected === body.name) wifiConnected = null; return { ok: true, message: `Forgot ${body.name}` };
      case 'bt-list': await sleep(1200); return { available: true, devices: [['E4:17:D8:11:22:33', '8BitDo Pro 2', 'controller', true], ['A0:B1:C2:44:55:66', 'Pixel Buds', 'audio', false], ['00:11:22:33:44:55', 'Living room TV', 'other', false]].map(([m, n, k, p]) => ({ mac: m, name: n, kind: k, paired: p || btConnected.has(m), connected: btConnected.has(m) })) };
      case 'bt-connect': await sleep(1200); btConnected.add(body.mac); return { ok: true, message: 'Connected' };
      case 'bt-disconnect': case 'bt-forget': btConnected.delete(body.mac); return { ok: true, message: name === 'bt-forget' ? 'Forgotten' : 'Disconnected' };
      case 'update-check': await sleep(600); return { current: '20261222-61381a2', staged: false, found: [{ version: '20261230-abc1234', path: '/media/usb-games/cartridge-update', same: false }] };
      case 'update-apply': await sleep(1500); return { ok: true, staged: body.path ? '20261230-abc1234' : '' };
      case 'led-status': case 'led-set': if (body.mode) led.mode = body.mode; if (body.color) led.color = body.color; if (body.brightness != null) led.brightness = body.brightness; return { available: true, setting: { ...led }, fake: true };
      case 'ports-list': { await sleep(700); const all = [['cavestory.zip', 'Cave Story', 'A classic free platform adventure.', 'platformer', true, 24e6], ['openttd.zip', 'OpenTTD', 'Build a transport empire.', 'strategy', true, 60e6], ['supertux.zip', 'SuperTux', "A free jump'n'run with a penguin.", 'platformer', true, 110e6], ['stardew.zip', 'Stardew Valley', 'Farm, mine and make friends.', 'rpg', false, 8e6], ['celeste.zip', 'Celeste', 'A precision platformer about climbing a mountain.', 'platformer', false, 5e6]].map(([name, title, desc, genre, rtr, size]) => ({ name, title, desc, genres: [genre], rtr, size, porter: ['someone'], availability: rtr ? 'free' : 'paid', inst: rtr ? '' : "Needs the game's data files from your own copy." })).filter((p) => (!body.rtr || p.rtr) && (!body.query || p.title.toLowerCase().includes(body.query.toLowerCase()))); return { total: all.length, ports: all }; }
      case 'ports-install': portInstall = { name: body.name, start: Date.now() }; return { busy: true, done: false, name: body.name, step: 'starting', got: 0, total: 0, error: '' };
      case 'ports-status': { if (!portInstall) return { done: true, name: '', error: '' }; const t = Date.now() - portInstall.start; if (t > 4000) { const n = portInstall.name; portInstall = null; return { done: true, name: n, error: '', step: 'done', got: 0, total: 0 }; } return { done: false, busy: true, name: portInstall.name, step: t < 3000 ? 'downloading' : 'unpacking', got: Math.min(t, 3000) * 8000, total: 24e6, error: '' }; }
      case 'lan-hosts': await sleep(1500); return { hosts: [{ name: 'cartridge-2', game: 'Castle of Echoes', system: 'nes', address: '192.168.1.77:47902' }, { name: 'cartridge-3', game: 'Tetris', system: 'gb+link', address: '192.168.1.78:47902' }] };
      case 'lan-join': return { ok: true, fake: true };
      case 'ra-status': return { user: raUser };
      case 'ra-login': await sleep(900); if (!body.user || !body.password) throw new Error('User name and password, please.'); raUser = body.user; return { ok: true, user: raUser };
      case 'ra-logout': raUser = null; return { ok: true };
      case 'set-key': await sleep(700); if ((body.key || '').length < 8) throw new Error('SteamGridDB rejected that key'); sgdb = true; return state();
      case 'upload-start': case 'upload-status': return { address: 'http://192.168.1.42:47901', code: uploadCode, on: true };
      case 'upload-stop': return { ok: true };
      case 'refresh-covers': case 'fetch-art': case 'download-art': return state({ message: 'Art is drawn here; the console fetches the real one' });
      case 'client-log': return { ok: true };
      default: return state();
    }
  }

  let seq = 1;
  window.fetch = async (url, opts) => {
    const u = String(url);
    try {
      if (u.startsWith('/api/') || u.includes('/api/')) {
        const name = u.split('/api/')[1].split('?')[0];
        let body = {}; try { body = JSON.parse(opts?.body || '{}'); } catch { /* empty */ }
        try { return json(await api(name, body)); } catch (e) { return json({ error: e.message }, 400); }
      }
      if (u.includes('/padstate/')) { await sleep(3000); return json({ seq: seq++, present: false, buttons: [], axes: [0, 0, 0, 0] }); }
      if (u.includes('mock-cover-')) { const i = +u.match(/mock-cover-(\d+)/)[1]; return new Response(await blob(cover(games[i] || SAMPLE[0])), { headers: { 'Content-Type': 'image/png' } }); }
      if (u.includes('mock-hero-')) { const i = +u.match(/mock-hero-(\d+)/)[1]; return new Response(await blob(hero(games[i] || SAMPLE[0])), { headers: { 'Content-Type': 'image/png' } }); }
      if (u.includes('covers/shots/')) { const id = u.split('covers/shots/')[1].split('/')[0]; return new Response(await blob(hero(games.find((x) => x.id === id) || SAMPLE[0])), { headers: { 'Content-Type': 'image/png' } }); }
      if (u.includes('models.json')) return new Response('[]', { headers: { 'Content-Type': 'application/json' } });
    } catch (e) { return json({ error: e.message }, 500); }
    return realFetch(url, opts);
  };
  // the shelf's <img> tags for covers go through fetch too: an <img> can't, so hand it a data URL
  const origSet = Object.getOwnPropertyDescriptor(HTMLImageElement.prototype, 'src');
  Object.defineProperty(HTMLImageElement.prototype, 'src', {
    set(v) { const m = String(v).match(/mock-(cover|hero)-(\d+)/); if (m) { const c = m[1] === 'cover' ? cover(games[+m[2]] || SAMPLE[0]) : hero(games[+m[2]] || SAMPLE[0]); origSet.set.call(this, c.toDataURL('image/png')); } else origSet.set.call(this, v); },
    get() { return origSet.get.call(this); },
  });
  // CSS background images of the heroes: same trick for style.backgroundImage
  const bgDesc = Object.getOwnPropertyDescriptor(CSSStyleDeclaration.prototype, 'backgroundImage');
  if (bgDesc?.set) Object.defineProperty(CSSStyleDeclaration.prototype, 'backgroundImage', {
    set(v) { const m = String(v).match(/mock-(cover|hero)-(\d+)/); if (m) { const c = m[1] === 'cover' ? cover(games[+m[2]] || SAMPLE[0]) : hero(games[+m[2]] || SAMPLE[0]); bgDesc.set.call(this, `url("${c.toDataURL('image/png')}")`); } else bgDesc.set.call(this, v); },
    get() { return bgDesc.get.call(this); },
  });
})();
