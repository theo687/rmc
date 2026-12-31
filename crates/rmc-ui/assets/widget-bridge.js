// Läuft vor der Seite des Widgets, siehe src/webview.rs.
(() => {
  if (window !== window.top) return;
  window.addEventListener('message', (event) => {
    const message = event.data;
    if (event.source !== window || !message || typeof message !== 'object') return;
    const isRequest = message.response === undefined;
    if ((message.api === 'fromWidget' && isRequest) ||
        (message.api === 'toWidget' && !isRequest)) {
      window.ipc.postMessage(JSON.stringify(message));
    }
  });
})();
