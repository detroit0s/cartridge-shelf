// Android app: the web view can't see controllers by itself, so the app reads the built-in
// buttons and sticks and this makes them look like a normal browser controller.
(() => {
  const A = window.Android || (() => { try { return parent.Android; } catch { return null; } })();
  if (!A || !A.padState) return;
  let cache = [], at = -1;
  const read = () => {
    const now = performance.now();
    if (now - at < 4) return cache; // several reads in one frame share one answer
    at = now;
    try {
      const s = JSON.parse(A.padState());
      cache = s.connected ? [{
        id: 'Built-in controls (standard)', index: 0, connected: true, mapping: 'standard', timestamp: now,
        buttons: s.buttons.map((v) => ({ pressed: v > 0.5, touched: v > 0, value: v })),
        axes: s.axes,
      }] : [];
    } catch { cache = []; }
    return cache;
  };
  try { Object.defineProperty(navigator, 'getGamepads', { value: read, configurable: true }); }
  catch { navigator.getGamepads = read; }
})();
