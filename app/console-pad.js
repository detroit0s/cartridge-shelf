// Handheld consoles (Anbernic RG35XX Pro, RG40XX V…): the built-in buttons as a standard browser gamepad.
// The backend reads them from Linux (native/src/pad.rs) and answers /padstate/<token>?since=<n> as soon
// as something changes. When the browser itself already shows a connected gamepad, this stays out of
// the way. On a PC the backend reports no pad, and nothing here does anything.
(() => {
  const token = () => window.LAUNCHER_TOKEN || new URLSearchParams(location.search).get('token')
    || (() => { try { return parent.LAUNCHER_TOKEN; } catch { return ''; } })();
  const real = navigator.getGamepads ? navigator.getGamepads.bind(navigator) : () => [];
  const pad = {
    id: 'Handheld controls (built in)', index: 0, connected: false, mapping: 'standard', timestamp: 0,
    buttons: Array.from({ length: 17 }, () => ({ pressed: false, touched: false, value: 0 })),
    axes: [0, 0, 0, 0], vibrationActuator: null,
  };
  const realPads = () => [...real()].filter((p) => p && p.connected);
  navigator.getGamepads = () => {
    const r = realPads();
    return r.length || !pad.connected ? real() : [pad, null, null, null];
  };
  let since = 0, misses = 0, lastHw = '';
  async function loop() {
    for (;;) {
      const t = token();
      if (!t) { await new Promise((r) => setTimeout(r, 500)); continue; }
      try {
        const res = await fetch(`/padstate/${t}?since=${since}`, { cache: 'no-store' });
        const s = await res.json();
        misses = 0;
        if (s.hw && JSON.stringify(s.hw) !== lastHw) {
          lastHw = JSON.stringify(s.hw);
          try { dispatchEvent(new CustomEvent('hwstate', { detail: s.hw })); } catch {}
        }
        if (!s.present) { await new Promise((r) => setTimeout(r, 3000)); since = s.seq; continue; }
        since = s.seq;
        s.buttons.forEach((v, i) => { const b = pad.buttons[i]; b.pressed = b.touched = !!v; b.value = v ? 1 : 0; });
        pad.axes = s.axes.slice(0, 4);
        pad.timestamp = performance.now();
        if (!pad.connected) {
          pad.connected = true;
          try { dispatchEvent(Object.assign(new Event('gamepadconnected'), { gamepad: pad })); } catch {}
        }
      } catch {
        if (++misses > 3) await new Promise((r) => setTimeout(r, 1000));
      }
    }
  }
  loop();
})();
