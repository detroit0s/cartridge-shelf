// Cartridge Shelf power-on animation, played while the game loads. Original design:
// a power LED, the screen warming up, the Cartridge Shelf logo assembling from pixels, and a
// short synthesized chime. Any key, click or button skips it.

const FONT = {
  // 5x7 pixel font, just the letters we need
  C: ['01110', '10001', '10000', '10000', '10000', '10001', '01110'],
  A: ['01110', '10001', '10001', '11111', '10001', '10001', '10001'],
  R: ['11110', '10001', '10001', '11110', '10100', '10010', '10001'],
  T: ['11111', '00100', '00100', '00100', '00100', '00100', '00100'],
  I: ['01110', '00100', '00100', '00100', '00100', '00100', '01110'],
  D: ['11110', '10001', '10001', '10001', '10001', '10001', '11110'],
  G: ['01110', '10001', '10000', '10111', '10001', '10001', '01111'],
  E: ['11111', '10000', '10000', '11110', '10000', '10000', '11111'],
  S: ['01111', '10000', '10000', '01110', '00001', '00001', '11110'],
  H: ['10001', '10001', '10001', '11111', '10001', '10001', '10001'],
  L: ['10000', '10000', '10000', '10000', '10000', '10000', '11111'],
  F: ['11111', '10000', '10000', '11110', '10000', '10000', '10000'],
  ' ': ['00000', '00000', '00000', '00000', '00000', '00000', '00000'],
};

function textPixels(text) {
  const px = [];
  [...text].forEach((ch, i) => {
    const g = FONT[ch] || FONT[' '];
    g.forEach((row, y) => [...row].forEach((b, x) => { if (b === '1') px.push([i * 6 + x, y]); }));
  });
  return { px, w: text.length * 6 - 1, h: 7 };
}

const STYLES = {
  gb: { w: 160, h: 144, kind: 'handheld', off: '#2f3a22', on: '#b8c99a', ink: '#203018', accent: '#4a6a30' },
  gbc: { w: 160, h: 144, kind: 'handheld', off: '#202428', on: '#eef3f6', ink: '#283a8c', accent: '#d8402c' },
  gba: { w: 240, h: 160, kind: 'handheld', off: '#1c1e26', on: '#f2f2f6', ink: '#3a2c8c', accent: '#2c8cd8' },
  nes: { w: 256, h: 224, kind: 'tv', off: '#000', on: '#101018', ink: '#ffcc33', accent: '#d03030' },
  nds: { w: 256, h: 384, kind: 'ds', off: '#141418', on: '#f4f4f8', ink: '#22223a', accent: '#2c8cd8' },
};

function chime(volume) {
  try {
    const ac = new AudioContext();
    const g = ac.createGain();
    g.gain.value = 0.12 * volume;
    g.connect(ac.destination);
    // an original little two-phrase chime
    const notes = [[784, 0.0, 0.09], [1175, 0.1, 0.09], [1568, 0.2, 0.32], [1319, 0.2, 0.32]];
    for (const [f, t, d] of notes) {
      const o = ac.createOscillator();
      const e = ac.createGain();
      o.type = 'square';
      o.frequency.value = f;
      e.gain.setValueAtTime(0, ac.currentTime + t);
      e.gain.linearRampToValueAtTime(1, ac.currentTime + t + 0.01);
      e.gain.exponentialRampToValueAtTime(0.001, ac.currentTime + t + d);
      o.connect(e).connect(g);
      o.start(ac.currentTime + t);
      o.stop(ac.currentTime + t + d + 0.05);
    }
    setTimeout(() => ac.close(), 1500);
  } catch { /* no audio */ }
}

/**
 * Play the animation. Resolves when it ends or is skipped.
 * @param {string} system gb | gbc | gba | nes | nds
 * @param {{ name?: string, volume?: number }} opts
 */
export function powerOn(system, opts = {}) {
  const st = STYLES[system] || STYLES.gba;
  const volume = opts.volume ?? 0.8;
  return new Promise((resolve) => {
    const wrap = document.createElement('div');
    wrap.style.cssText = 'position:fixed;inset:0;z-index:20;background:#000;display:grid;place-items:center;cursor:none';
    const c = document.createElement('canvas');
    c.width = st.w;
    c.height = st.h;
    c.style.cssText = 'image-rendering:pixelated;max-width:100vw;max-height:100vh';
    const fit = () => {
      const s = Math.max(1, Math.min(innerWidth / st.w, innerHeight / st.h));
      c.style.width = Math.floor(st.w * s) + 'px';
      c.style.height = Math.floor(st.h * s) + 'px';
    };
    fit();
    addEventListener('resize', fit);
    wrap.appendChild(c);
    document.body.appendChild(wrap);
    const ctx = c.getContext('2d');
    window.__bootCanvas = c; // the launcher shows this on the 3D console's screen

    const logo = textPixels('CARTRIDGE');
    const logo2 = textPixels('SHELF');
    const screenH = st.kind === 'ds' ? 192 : st.h;
    const scale = st.w >= 240 ? 2 : 1;
    const lx = Math.floor((st.w - logo.w * scale) / 2);
    const ly = Math.floor(screenH / 2 - 12 * scale);
    const l2x = Math.floor((st.w - logo2.w * scale) / 2);
    const l2y = ly + 10 * scale;
    // each logo pixel flies in from a random spot
    const rnd = (a, b) => a + Math.random() * (b - a);
    const parts = [
      ...logo.px.map(([x, y]) => ({ tx: lx + x * scale, ty: ly + y * scale, sx: rnd(0, st.w), sy: rnd(0, screenH) })),
      ...logo2.px.map(([x, y]) => ({ tx: l2x + x * scale, ty: l2y + y * scale, sx: rnd(0, st.w), sy: rnd(0, screenH) })),
    ];
    const name = (opts.name || '').toUpperCase().replace(/[^A-Z0-9 :&'-]/g, '').slice(0, 30);

    let done = false;
    let chimed = false;
    const start = performance.now();
    const total = 2300;
    const finish = () => {
      if (done) return;
      done = true;
      window.__bootCanvas = null;
      removeEventListener('resize', fit);
      removeEventListener('keydown', skip, true);
      removeEventListener('pointerdown', skip, true);
      wrap.animate([{ opacity: 1 }, { opacity: 0 }], { duration: 250 }).finished.then(() => wrap.remove());
      resolve();
    };
    const skip = (e) => { if (e.type === 'keydown') e.preventDefault(); finish(); };
    addEventListener('keydown', skip, true);
    addEventListener('pointerdown', skip, true);
    setTimeout(finish, total + 1500); // never block loading

    const ease = (t) => 1 - Math.pow(1 - Math.min(1, Math.max(0, t)), 3);
    const mix = (a, b, t) => {
      const pa = parseInt(a.slice(1).padEnd(6, a.slice(1)), 16), pb = parseInt(b.slice(1).padEnd(6, b.slice(1)), 16);
      const ch = (s) => Math.round(((pa >> s) & 255) * (1 - t) + ((pb >> s) & 255) * t);
      return `rgb(${ch(16)},${ch(8)},${ch(0)})`;
    };

    function screen(y0, h, t, label) {
      // backlight warm-up
      const warm = st.kind === 'tv' ? 1 : ease((t - 250) / 500);
      ctx.fillStyle = mix(st.off, st.on, warm);
      ctx.fillRect(0, y0, st.w, h);
      if (st.kind === 'tv') {
        // CRT: a line of light opens vertically, then a burst of static
        const open = ease((t - 150) / 350);
        if (open < 1) {
          ctx.fillStyle = '#000';
          const band = Math.floor(h / 2 * open);
          ctx.fillRect(0, y0, st.w, h / 2 - band);
          ctx.fillRect(0, y0 + h / 2 + band, st.w, h / 2 - band);
          ctx.fillStyle = '#fff';
          ctx.fillRect(0, y0 + h / 2 - 1, st.w, 2);
        } else if (t < 800) {
          const img = ctx.getImageData(0, y0, st.w, h);
          for (let i = 0; i < img.data.length; i += 4) {
            const v = Math.random() * 120 * (1 - (t - 500) / 300);
            img.data[i] = img.data[i + 1] = img.data[i + 2] = v; img.data[i + 3] = 255;
          }
          ctx.putImageData(img, 0, y0);
        }
      }
      if (label) {
        // logo pixels assemble
        const k = ease((t - 600) / 700);
        if (t > 500) {
          ctx.fillStyle = st.ink;
          for (const p of parts) {
            const x = p.sx + (p.tx - p.sx) * k, y = y0 + p.sy + (p.ty - p.sy) * k;
            ctx.fillRect(Math.round(x), Math.round(y), scale, scale);
          }
        }
        // underline sweep + game name
        if (t > 1300) {
          const u = ease((t - 1300) / 300);
          ctx.fillStyle = st.accent;
          const uw = Math.floor(logo.w * scale * u);
          ctx.fillRect(Math.floor(st.w / 2 - uw / 2), l2y + 9 * scale + y0, uw, scale);
          if (name && t > 1500) {
            ctx.globalAlpha = Math.min(1, (t - 1500) / 300);
            ctx.fillStyle = st.ink;
            ctx.font = `${scale === 2 ? 8 : 7}px monospace`;
            ctx.textAlign = 'center';
            ctx.fillText(name, st.w / 2, y0 + h - 14);
            ctx.globalAlpha = 1;
          }
        }
        if (st.kind === 'tv') {
          ctx.fillStyle = 'rgba(0,0,0,0.25)';
          for (let y = y0; y < y0 + h; y += 2) ctx.fillRect(0, y, st.w, 1);
        }
      }
    }

    function frame(now) {
      if (done) return;
      const t = now - start;
      ctx.fillStyle = '#000';
      ctx.fillRect(0, 0, st.w, st.h);
      if (st.kind === 'ds') {
        screen(0, 192, t, true);
        ctx.fillStyle = '#000';
        ctx.fillRect(0, 191, st.w, 2);
        screen(193, 191, t - 120, false);
        if (t > 1500) {
          ctx.globalAlpha = Math.min(1, (t - 1500) / 300) * 0.5;
          ctx.fillStyle = st.accent;
          ctx.fillRect(st.w / 2 - 20, 193 + 92, 40, 2);
          ctx.globalAlpha = 1;
        }
      } else {
        screen(0, st.h, t, true);
      }
      // power LED: blinks once, then stays on
      if (st.kind !== 'tv') {
        const on = t > 120 && !(t > 220 && t < 300);
        ctx.fillStyle = on ? '#ff3a2a' : '#401010';
        ctx.fillRect(3, 3, 3, 3);
      }
      if (!chimed && t > 1250) { chimed = true; chime(volume); }
      if (t >= total) { finish(); return; }
      requestAnimationFrame(frame);
    }
    requestAnimationFrame(frame);
  });
}
