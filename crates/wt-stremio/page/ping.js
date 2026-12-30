// The ping to each other person in the room, next to their name in the panel: docs/adr/ping-in-the-room.md.
// Runs after inject.js, which draws the panel and hands over what it needs in `W.parts`.
(() => {
  const W = window.__wt, P = W && W.parts;
  if (!P) return;
  const { send, make, panelOpen } = P;

  const EVERY_MS = 2000;
  const OLD_MS = 7000;      // three questions without an answer

  const last = new Map();   // name → { ms, at }
  let places = [];          // { name, el }, in the panel as it was drawn last
  let timer = null;

  function fill({ name, el }) {
    const known = last.get(name);
    const text = known && Date.now() - known.at <= OLD_MS ? known.ms + ' ms' : '';
    if (el.textContent !== text) el.textContent = text;
    el.style.display = text ? '' : 'none';
  }

  // Nothing is sent when the panel, the room or the page is gone.
  function ask() {
    places = places.filter(({ el }) => document.body.contains(el));
    if (!panelOpen() || !places.length) {
      clearInterval(timer);
      timer = null;
      return;
    }
    places.forEach(fill);
    send('ping');
  }

  function start() {
    if (timer) return;
    timer = setInterval(ask, EVERY_MS);
    ask();
  }

  W.ping = {
    // One person in the panel's list. People are only known by their names, so there is no number for two with the same.
    row(row, at, s) {
      const names = s.names || [], name = names[at];
      if (!name || name === s.name || names.filter(other => other === name).length > 1) return;
      const el = make('small');
      el.title = 'Ping';
      el.style.cssText = 'flex:none;white-space:nowrap;font-variant-numeric:tabular-nums';
      const place = { name, el };
      fill(place);
      places.push(place);
      row.append(el);
      setTimeout(start); // once it is on the page
    },
    show({ who, ms }) {
      last.set(who, { ms, at: Date.now() });
      places.forEach(fill);
      return 0;
    },
  };
})();
