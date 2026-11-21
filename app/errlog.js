// Sends script errors to the launcher's log (data/app.log), so problems on someone's PC can be found later.
(() => {
  const token = () => window.LAUNCHER_TOKEN || new URLSearchParams(location.search).get('token') || (() => { try { return parent.LAUNCHER_TOKEN; } catch { return ''; } })();
  let sent = 0;
  const send = (msg) => {
    if (sent++ > 20) return;
    try {
      fetch('/api/client-log', {
        method: 'POST', headers: { 'Content-Type': 'application/json', 'X-Launcher-Token': token() },
        body: JSON.stringify({ msg: `${location.pathname}: ${String(msg).slice(0, 600)}` }),
      }).catch(() => {});
    } catch { /* nothing */ }
  };
  addEventListener('error', (e) => e instanceof ErrorEvent && send(e.error?.stack || `${e.message} (${e.filename}:${e.lineno})`), true);
  addEventListener('unhandledrejection', (e) => send('unhandled: ' + (e.reason?.stack || e.reason)));
  window.__logError = send;
})();
