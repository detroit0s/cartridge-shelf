// On-screen controls for the Android app: a touch pad that looks like a standard browser gamepad
// (the same button numbers as a real controller), so the shelf, the player and its menus need nothing
// special. On the shelf page it drives the shelf (slide, open, back, menu) and hides while a game runs;
// in the player it is the game's controller, in the shelf's style or styled like the game's own console.
// Only in the Android app (?android=1 on the page or its parent), or with ?touch=1 for testing.
(() => {
  const q = new URLSearchParams(location.search);
  const parentQ = (() => { try { return new URLSearchParams(parent.location.search); } catch { return q; } })();
  const forced = q.has('touch') || parentQ.has('touch');
  const android = q.has('android') || parentQ.has('android') || !!(window.Android && window.Android.padState);
  if (!forced && !android) return;
  const shelf = !!document.getElementById('emu');     // the shelf page, not the player
  const system = q.get('system') || '';
  const ds = system === 'nds';
  const shoulders = shelf || ds || system === 'gba';

  // standard gamepad numbering: 0 B(bottom) 1 A(right) 2 Y(left) 3 X(top) 4 L 5 R 6 LT 7 RT 8 Select 9 Start 12-15 d-pad 16 Menu
  const pad = {
    id: 'Touch controls', index: 0, connected: true, mapping: 'standard', timestamp: 0,
    buttons: Array.from({ length: 17 }, () => ({ pressed: false, touched: false, value: 0 })),
    axes: [0, 0, 0, 0], vibrationActuator: null,
  };
  const prev = navigator.getGamepads ? navigator.getGamepads.bind(navigator) : () => [];
  let shown = false;
  // a tap shorter than one frame must still be seen as pressed once: a release waits until the press was read
  const seen = new Set(), late = new Set();
  const emu = document.getElementById('emu');
  const read = () => {
    const real = [...prev()].filter((p) => p && p.connected);
    if (real.length) { show(false); return prev(); }
    if (shelf && emu && !emu.hidden) { show(false); return prev(); } // a game is running in its frame: that frame has its own pad
    show(true);
    for (const i of late) if (seen.has(i)) { late.delete(i); release(i); }
    pad.buttons.forEach((b, i) => { if (b.pressed) seen.add(i); });
    return [pad, null, null, null];
  };
  // android-pad.js defines getGamepads as a read-only property, so a plain assignment would be ignored there
  try { Object.defineProperty(navigator, 'getGamepads', { value: read, configurable: true, writable: true }); }
  catch { navigator.getGamepads = read; }
  const release = (i) => {
    const b = pad.buttons[i];
    b.pressed = b.touched = false; b.value = 0;
    seen.delete(i);
    pad.timestamp = performance.now();
  };
  const press = (i, on) => {
    const b = pad.buttons[i];
    if (!on) { if (b.pressed) { if (seen.has(i)) release(i); else late.add(i); } return; }
    late.delete(i);
    if (b.pressed) return;
    b.pressed = b.touched = true; b.value = 1;
    pad.timestamp = performance.now();
    if (navigator.vibrate) { try { navigator.vibrate(8); } catch { /* not allowed */ } }
  };

  const root = document.createElement('div');
  root.id = 'tpad';
  root.innerHTML = `
    <div class="tp-top">
      ${shoulders ? '<div class="tp-btn tp-pill" data-b="4">L</div>' : '<span></span>'}
      <div class="tp-mid">
        ${shelf ? '' : '<div class="tp-btn tp-small" data-b="6">&#9664;&#9664;</div>'}
        <div class="tp-btn tp-small" data-b="${shelf ? 9 : 16}">MENU</div>
        ${shelf ? '' : '<div class="tp-btn tp-small" data-b="7">&#9654;&#9654;</div>'}
      </div>
      ${shoulders ? '<div class="tp-btn tp-pill" data-b="5">R</div>' : '<span></span>'}
    </div>
    <div class="tp-main">
      <div class="tp-dpad" id="tp-dpad"><div class="tp-cross"><i class="u"></i><i class="d"></i><i class="l"></i><i class="r"></i></div></div>
      <div class="tp-center">
        ${shelf ? '' : '<div class="tp-btn tp-pill tp-tiny" data-b="8">SELECT</div><div class="tp-btn tp-pill tp-tiny" data-b="9">START</div>'}
      </div>
      <div class="tp-face ${ds ? 'four' : ''}">
        ${ds ? '<div class="tp-btn tp-round x" data-b="3">X</div><div class="tp-btn tp-round y" data-b="2">Y</div>' : ''}
        <div class="tp-btn tp-round a" data-b="1">A</div>
        <div class="tp-btn tp-round b" data-b="0">B</div>
      </div>
    </div>`;
  const style = document.createElement('style');
  style.textContent = `
    #tpad { position: fixed; left: 0; right: 0; bottom: 0; z-index: ${shelf ? 60 : 11}; display: none; flex-direction: column; gap: 10px;
            padding: 8px 12px calc(14px + env(safe-area-inset-bottom)); user-select: none; -webkit-user-select: none; touch-action: none; }
    body.touch #tpad { display: flex; }
    ${shelf ? '' : 'body.touch #screen, body.touch #fx { top: 6px; transform: translate(-50%, 0); }'}
    body.touch #keys, body.touch #hints { display: none; }
    /* ---- like the original console: the shell colour behind the pad, the buttons' own shapes and colours */
    #tpad.console { --shell: #c8c4bc; --dpad: #2a2a2a; --ab: #a2286a; --ab-ink: #fff; --pill: #8a8a8a; --pill-ink: #111; --ink: #333; }
    #tpad.console.sys-gbc { --shell: #6f3fa0; --dpad: #26222f; --ab: #26222f; --ab-ink: #ddd; --pill: #3a3a44; --pill-ink: #ddd; --ink: #eee; }
    #tpad.console.sys-nes { --shell: #d9d5cf; --dpad: #1c1c1c; --ab: #c8102e; --ab-ink: #fff; --pill: #3c3c3c; --pill-ink: #c8102e; --ink: #222; }
    #tpad.console.sys-gba { --shell: #3d3f8c; --dpad: #26262e; --ab: #cfd0dd; --ab-ink: #222; --pill: #cfd0dd; --pill-ink: #222; --ink: #eee; }
    #tpad.console.sys-nds { --shell: #e6e6ea; --dpad: #3a3a3e; --ab: #d4d4d9; --ab-ink: #222; --pill: #d4d4d9; --pill-ink: #222; --ink: #333; }
    #tpad.console .tp-btn { background: var(--pill); border-color: rgba(0, 0, 0, .35); color: var(--pill-ink); box-shadow: 0 3px 0 rgba(0,0,0,.35); }
    #tpad.console .tp-round { background: var(--ab); color: var(--ab-ink); }
    #tpad.console .tp-cross i { background: var(--dpad); border-color: rgba(0, 0, 0, .45); }
    #tpad.console .tp-tiny { transform: rotate(-22deg); border-radius: 12px; }
    #tpad.console.sys-nes .tp-tiny, #tpad.console.sys-gba .tp-tiny, #tpad.console.sys-nds .tp-tiny { transform: none; }
    #tpad.console.sys-nes .tp-round { border-radius: 50%; }
    #tpad.console .tp-btn.on, #tpad.console .tp-cross i.on { filter: brightness(1.35); box-shadow: 0 1px 0 rgba(0,0,0,.35); transform: translateY(2px); }
    #tpad.console.sys-gb .tp-face { transform: rotate(-20deg); } #tpad.console.sys-gb .tp-face .tp-round { transform: rotate(20deg); }
    @media (orientation: portrait) { #tpad.console { background: var(--shell); padding-top: 14px; box-shadow: 0 -6px 18px rgba(0,0,0,.35); } }
    .tp-top { display: flex; justify-content: space-between; align-items: center; }
    .tp-mid { display: flex; gap: 10px; }
    .tp-main { display: flex; justify-content: space-between; align-items: flex-end; }
    .tp-btn { display: grid; place-items: center; color: rgba(255, 255, 255, .85); font: bold 15px Consolas, 'Cascadia Mono', monospace;
              background: rgba(255, 255, 255, .22); border: 2px solid rgba(255, 255, 255, .6); box-shadow: 0 2px 0 rgba(0,0,0,.5);
              touch-action: none; -webkit-tap-highlight-color: transparent; }
    .tp-btn.on { background: rgba(255, 204, 51, .55); border-color: #ffcc33; color: #000; }
    .tp-round { width: 62px; height: 62px; border-radius: 50%; font-size: 20px; }
    .tp-pill { min-width: 64px; height: 34px; border-radius: 17px; padding: 0 14px; }
    .tp-tiny { min-width: 56px; height: 26px; font-size: 11px; letter-spacing: 1px; }
    .tp-small { min-width: 48px; height: 30px; border-radius: 8px; font-size: 12px; padding: 0 8px; }
    .tp-center { display: flex; gap: 10px; align-self: flex-end; margin: 0 6px 6px; }
    .tp-dpad { width: 150px; height: 150px; position: relative; touch-action: none; }
    .tp-cross { position: absolute; inset: 0; }
    .tp-cross i { position: absolute; background: rgba(255, 255, 255, .22); border: 2px solid rgba(255, 255, 255, .6); box-sizing: border-box; }
    .tp-cross i.u, .tp-cross i.d { left: 50px; width: 50px; height: 60px; }
    .tp-cross i.l, .tp-cross i.r { top: 50px; width: 60px; height: 50px; }
    .tp-cross i.u { top: 0; border-radius: 8px 8px 0 0; border-bottom: 0; }
    .tp-cross i.d { bottom: 0; border-radius: 0 0 8px 8px; border-top: 0; }
    .tp-cross i.l { left: 0; border-radius: 8px 0 0 8px; border-right: 0; }
    .tp-cross i.r { right: 0; border-radius: 0 8px 8px 0; border-left: 0; }
    .tp-cross i.on { background: rgba(255, 204, 51, .55); border-color: #ffcc33; }
    .tp-face { position: relative; width: 150px; height: 150px; }
    .tp-face .a { position: absolute; right: 0; top: 30px; }
    .tp-face .b { position: absolute; left: 10px; bottom: 0; }
    .tp-face.four .x { position: absolute; right: 44px; top: 0; }
    .tp-face.four .y { position: absolute; left: 0; top: 44px; }
    .tp-face.four .a { right: 0; top: 44px; }
    .tp-face.four .b { left: 44px; bottom: 0; }
    @media (orientation: portrait) {
      /* the shelf's menus and the pause menu sit above the pad, so the pad still drives them */
      body.touch #overlay { align-items: flex-start; padding-top: 8px; box-sizing: border-box; }
      body.touch #overlay .panel { max-height: calc(100vh - 250px); overflow-y: auto; }
      body.touch #menu.open { place-items: start center; padding-top: 10px; box-sizing: border-box; }
      body.touch .panel { max-height: calc(100vh - 270px); }
    }
    @media (orientation: landscape) {
      #tpad { padding-bottom: 10px; }
      .tp-top { position: fixed; left: 12px; right: 12px; top: 8px; pointer-events: none; }
      .tp-top .tp-btn { pointer-events: auto; }
      .tp-main { pointer-events: none; } .tp-main > * { pointer-events: auto; }
    }`;
  document.head.appendChild(style);
  document.body.appendChild(root);

  // buttons: one finger each, following the finger (slide from B to A), several at once
  const fingers = new Map(); // pointerId -> { kind: 'btn', i } | { kind: 'dpad' }
  const btnAt = (x, y) => {
    const el = document.elementFromPoint(x, y);
    return el && el.closest ? el.closest('.tp-btn') : null;
  };
  const dpadEl = root.querySelector('#tp-dpad');
  const arrows = { 12: dpadEl.querySelector('.u'), 13: dpadEl.querySelector('.d'), 14: dpadEl.querySelector('.l'), 15: dpadEl.querySelector('.r') };
  function dpad(x, y, on) {
    const r = dpadEl.getBoundingClientRect();
    const dx = (x - (r.left + r.width / 2)) / (r.width / 2), dy = (y - (r.top + r.height / 2)) / (r.height / 2);
    const dead = 0.22;
    const st = {
      14: on && dx < -dead && Math.abs(dx) > Math.abs(dy) * 0.45, 15: on && dx > dead && Math.abs(dx) > Math.abs(dy) * 0.45,
      12: on && dy < -dead && Math.abs(dy) > Math.abs(dx) * 0.45, 13: on && dy > dead && Math.abs(dy) > Math.abs(dx) * 0.45,
    };
    for (const i of [12, 13, 14, 15]) { press(i, !!st[i]); arrows[i].classList.toggle('on', !!st[i]); }
  }
  function setBtn(f, el) {
    const i = el ? +el.dataset.b : -1;
    if (f.i === i) return;
    if (f.i >= 0) { press(f.i, false); f.el.classList.remove('on'); }
    f.i = i; f.el = el;
    if (i >= 0) { press(i, true); el.classList.add('on'); }
  }
  root.addEventListener('pointerdown', (e) => {
    if (e.pointerType === 'mouse' && e.button !== 0) return;
    e.preventDefault();
    try { root.setPointerCapture(e.pointerId); } catch { /* synthetic event */ }
    if (dpadEl.contains(e.target)) { fingers.set(e.pointerId, { kind: 'dpad' }); dpad(e.clientX, e.clientY, true); return; }
    const f = { kind: 'btn', i: -1, el: null };
    fingers.set(e.pointerId, f);
    setBtn(f, btnAt(e.clientX, e.clientY));
  });
  root.addEventListener('pointermove', (e) => {
    const f = fingers.get(e.pointerId);
    if (!f) return;
    e.preventDefault();
    if (f.kind === 'dpad') dpad(e.clientX, e.clientY, true); else setBtn(f, btnAt(e.clientX, e.clientY));
  });
  const lift = (e) => {
    const f = fingers.get(e.pointerId);
    if (!f) return;
    fingers.delete(e.pointerId);
    if (f.kind === 'dpad') { if (![...fingers.values()].some((o) => o.kind === 'dpad')) dpad(0, 0, false); } else setBtn(f, null);
  };
  root.addEventListener('pointerup', lift);
  root.addEventListener('pointercancel', lift);
  root.addEventListener('contextmenu', (e) => e.preventDefault());

  function setSkin(mode) {
    root.classList.toggle('console', mode === 'console' && !shelf);
    for (const c of [...root.classList]) if (c.startsWith('sys-')) root.classList.remove(c);
    if (mode === 'console' && !shelf) root.classList.add('sys-' + (system || 'gb'));
  }
  window.__touchPad = { setSkin, get shown() { return shown; } };

  function show(on) {
    if (on === shown) return;
    shown = on;
    document.body.classList.toggle('touch', on);
    dispatchEvent(new Event('resize')); // the player re-fits the screen above the pad
  }
})();
