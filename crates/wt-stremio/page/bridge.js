// Our half of the script in Stremio's page: what the original gets from Chromium's debugging port (`__wtSend`, evaluating an
// expression, reloading the page when the program leaves), over a WebSocket. `link.rs` is the other end.
//
//   from the program   eval <number> <expression> | reload | leave
//   from the page      value <number> <JSON> | error <number> <text> | send <what the script gave to __wtSend>
//                      playing <1 or 0> | open <address>: what the app cannot ask the desktop for (see `desktop.rs`)
//
// A page that lost the connection says so when it connects again (`?again`): what it shows can be of a room that was left meanwhile.
(() => {
  const tag = document.currentScript;
  const address = tag.src.replace(/^http/, 'ws').replace(/page\.js$/, 'link');
  tag.remove(); // the address is a secret between the program and this function

  let socket = null, before = [], tries = 0, again = ''; // `before`: what is said while there is no connection
  const linked = () => !!socket && socket.readyState === WebSocket.OPEN;
  const say = text => {
    if (linked()) socket.send(text);
    else if (before) before.push(text);
  };
  window.__wtSend = text => say('send ' + text);

  async function evaluate(number, js) {
    let answer;
    try {
      // The brackets make it run as the page's own code, not as part of this function.
      const value = await (0, eval)(js);
      answer = 'value ' + number + ' ' + (JSON.stringify(value) ?? 'null');
    } catch (e) {
      answer = 'error ' + number + ' ' + (e && e.message || e);
    }
    say(answer);
  }

  const inPlayer = () => location.hash.startsWith('#/player/');
  const wait = ms => new Promise(done => setTimeout(done, ms));

  // The part after # stays, so Stremio opens the film again, but not if its player still had the old one when the page went: the
  // new page waits for the player's first answers, and those get lost. So it is stopped first. Pausing makes Stremio write down
  // where the film was.
  async function stopped() {
    if (!inPlayer()) return;
    window.__wt.quiet(); // none of this is for the room
    const app = window.chrome.webview, tell = (...args) => app.postMessage(JSON.stringify({ id: 1, type: 6, args }));
    tell('mpv-set-prop', ['pause', true]);
    await wait(300);
    const ended = new Promise(done => app.addEventListener('message', e => String(e.data).includes('"mpv-event-ended"') && done()));
    tell('mpv-command', ['stop']);
    await Promise.race([ended, wait(700)]); // no answer if the film had not been loaded yet
  }
  const reload = () => stopped().finally(() => location.reload());
  // Without the mark in the address Stremio's server gives its page as it is.
  const leave = () => stopped().finally(() => location.replace(location.pathname + location.hash));

  // A film plays if its clock moves. Told when it changes, and to every new connection.
  let clock = null, told = null;
  setInterval(() => {
    const film = window.__wt && window.__wt.state(), time = film && !film.paused ? film.time : null;
    const plays = time !== null && clock !== null && time !== clock;
    clock = time;
    if (plays !== told && linked()) { told = plays; say('playing ' + +plays); }
  }, 1000);

  // Other sites are for the browser. If the program is not there, the app may try what it can.
  function outside(address) {
    let url;
    try { url = new URL(address, location.href); } catch { return false; }
    if (!linked() || !/^https?:$/.test(url.protocol) || url.origin === location.origin) return false;
    say('open ' + url.href);
    return true;
  }
  const open = window.open;
  window.open = function (address) { return outside(address) ? null : open.apply(this, arguments); };
  window.addEventListener('click', e => {
    const link = e.target.closest && e.target.closest('a[href]');
    if (link && !e.defaultPrevented && !link.hasAttribute('download') && outside(link.href)) e.preventDefault();
  });

  function connect() {
    socket = new WebSocket(address + again);
    socket.onopen = () => {
      again = '?again';
      tries = 0;
      told = null;
      before.forEach(text => socket.send(text));
      before = [];
    };
    socket.onmessage = ({ data }) => {
      const [, order, number, js] = /^(\w+)(?: (\d+) ([^]*))?$/.exec(data) || [];
      if (order === 'eval') evaluate(number, js);
      else if (order === 'reload') reload();
      else if (order === 'leave') leave();
    };
    socket.onclose = () => (++tries < 6 ? setTimeout(connect, 500) : alone());
  }

  // The program ended without a goodbye, and maybe in the middle of a film. The film goes on without us; the page is reloaded once
  // no film is open. Not at the first sight of that: Stremio is still writing down where the film stopped.
  function alone() {
    socket = before = null;
    if (window.__wt) window.__wt.quiet();
    let free = false;
    setInterval(() => {
      const was = free;
      free = !inPlayer();
      if (was && free) leave();
    }, 2000);
  }
  // Not earlier: once connected, the program shows things in the page, and that needs a <body>.
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', connect);
  else connect();
})();
