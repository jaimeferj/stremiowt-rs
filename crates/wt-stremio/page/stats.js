// "Advanced" in the voice call, what it really sends and receives: docs/adr/live-numbers.md.
// Runs after inject.js, which draws the panel and hands over what it needs in `W.parts`.
(() => {
  const W = window.__wt, P = W && W.parts;
  if (!P) return;
  const { T, send, make, panelOpen } = P;

  const EVERY_MS = 1000;
  const OLD_MS = 3000;      // what was measured before that says nothing about now
  const UNKNOWN = '—';

  let open = false;
  let lines = null;         // where the numbers are, in the panel as it was drawn last
  let last = null;          // { report, at }
  let timer = null;

  const speed = kbps => kbps == null ? UNKNOWN : kbps + ' kbit/s';
  const picture = p => p ? [p.width + '×' + p.height, p.fps + ' fps', p.kbps === undefined ? null : speed(p.kbps), p.hevc ? 'H.265' : 'H.264'] : [UNKNOWN];
  const join = parts => parts.filter(part => part != null).join(' · ');

  function told(r) {
    const both = [T("Tout l'appel"), join(['↑ ' + speed(r.up), '↓ ' + speed(r.down)])];
    const sizes = r.camera && r.camera.length ? r.camera : [null];
    const mine = [T('Ma caméra'), r.on === false ? T('Désactivée') : sizes.map(size => join(picture(size))).join('\n')];
    const people = (r.people || []).map(p => {
      // The word is the last: in Arabic it would take a number after it to its other side.
      const line = ['↓ ' + speed(p.down), p.rtt == null ? null : p.rtt + ' ms', p.way && T(p.way === 'relay' ? 'par relais' : 'en direct')];
      return [p.name, join(line) + (p.camera ? '\n' + join(picture(p.picture)) : '')];
    });
    return [both, mine, ...people];
  }

  // Changes only what is new: the panel is not drawn again for this.
  function fill() {
    if (last && Date.now() - last.at > OLD_MS) last = null;
    const now = told(last ? last.report : {});
    while (lines.children.length > now.length) lines.children[lines.children.length - 1].remove();
    now.forEach((texts, i) => {
      if (!lines.children[i]) {
        const line = make('div'), numbers = make('div', 'wt-hint');
        numbers.style.cssText = 'white-space:pre-line;font-variant-numeric:tabular-nums'; // the digits don't move when they change
        const name = make('div');
        name.style.cssText = 'font-size:13px;overflow-wrap:anywhere';
        if (i) line.style.cssText = 'margin-top:8px';
        line.append(name, numbers);
        lines.append(line);
      }
      texts.forEach((text, j) => {
        const part = lines.children[i].children[j];
        if (part.textContent !== text) part.textContent = text;
      });
    });
  }

  // The program measures only when it is asked. So nothing goes on when the part, the panel or the page is gone.
  function ask() {
    if (!open || !panelOpen() || !document.body.contains(lines)) {
      clearInterval(timer);
      timer = null;
      return;
    }
    fill();
    send('numbers');
  }

  function start() {
    if (timer) return;
    timer = setInterval(ask, EVERY_MS);
    ask();
  }

  function part(sec, call) {
    if (!call.numbers) return; // an older program for calls
    const all = make('details', 'wt-quality');
    lines = make('div');
    const here = lines;
    all.open = open;
    // The one that was drawn before says this too, when it is taken away.
    all.ontoggle = () => {
      if (here !== lines || !document.body.contains(here)) return;
      open = all.open;
      if (open) start();
    };
    all.append(make('summary', null, T('Avancé')), lines,
      make('div', 'wt-hint', T("Mesuré environ chaque seconde. Non comptés : le film, les messages du salon et ce que l'hôte transmet pour les autres.")));
    fill();
    sec.append(all);
    if (open) setTimeout(start); // once it is on the page
  }

  W.stats = {
    part,
    show: report => {
      last = { report, at: Date.now() };
      if (lines) fill();
      return 0;
    },
  };
})();
