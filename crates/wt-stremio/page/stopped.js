// Before the page is loaded again. The part after # stays, so Stremio opens the film again, but not if its player still had the old one
// when the page went: the new page waits for the player's first answers, and those get lost. So it is stopped first. Pausing makes
// Stremio write down where the film was.
async () => {
  if (!location.hash.startsWith('#/player/')) return;
  if (window.__wt) window.__wt.quiet(); // none of this is for the room
  const wait = ms => new Promise(done => setTimeout(done, ms));
  const app = window.chrome.webview, tell = (...args) => app.postMessage(JSON.stringify({ id: 1, type: 6, args }));
  tell('mpv-set-prop', ['pause', true]);
  await wait(300);
  const ended = new Promise(done => app.addEventListener('message', e => String(e.data).includes('"mpv-event-ended"') && done()));
  tell('mpv-command', ['stop']);
  await Promise.race([ended, wait(700)]); // no answer if the film had not been loaded yet
}
