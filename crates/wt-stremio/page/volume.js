// How loud we hear each person in the call: docs/adr/turn-each-person-down.md.
// Runs after inject.js, which draws the people and hands over what it needs in `W.parts`.
(() => {
  const W = window.__wt, P = W && W.parts;
  if (!P) return;
  const { T, send, make, redraw } = P;

  const ANSWER_MS = 2000;   // the program has said by then what became of a change

  let held = false;         // a slider, by the mouse
  let owed = false;         // the panel is to be drawn again after that
  let mine = null;          // our last change, until the program says it too: what it says before that is older
  let unsaid = null;        // the change that goes on, for the program's log once it ends

  function shown(p) {
    if (mine && mine.n === p.n && (mine.volume === p.volume || Date.now() - mine.at > ANSWER_MS)) mine = null;
    return mine && mine.n === p.n ? mine.volume : p.volume;
  }

  function ended() {
    if (!unsaid) return;
    send('volume', { ...unsaid, ended: true });
    unsaid = null;
  }

  // Adds the slider to the row of a person. Without a volume the call cannot change it.
  function row(row, p) {
    if (p.volume == null) return;
    const name = row.children[1];
    // Two lines at most, and all of it under the mouse.
    name.title = p.name;
    name.style.cssText = 'flex:1;min-width:0;overflow:hidden;overflow-wrap:anywhere;display:-webkit-box;-webkit-box-orient:vertical;-webkit-line-clamp:2';
    const slider = make('input', 'wt-volume'), percent = make('small');
    slider.type = 'range';
    // In steps of 1: it can only show what is on a step, and a terminal can ask for any.
    [slider.min, slider.max, slider.step] = ['0', '100', '1'];
    slider.dataset.key = 'call-volume-' + p.n;
    slider.title = slider.ariaLabel = T('Volume de {0}', p.name);
    percent.style.cssText = 'flex:none;width:42px;margin-left:4px;text-align:right;white-space:nowrap';
    const fill = volume => { slider.style.cssText = '--wt-volume:' + volume / 100; percent.textContent = volume + ' %'; };
    const show = volume => { slider.value = String(volume); fill(volume); };
    show(shown(p));
    slider.oninput = () => {
      const volume = Number(slider.value);
      mine = { n: p.n, volume, at: Date.now() };
      fill(volume);
      unsaid = { n: p.n, volume };
      send('volume', unsaid);
    };
    // The arrow keys. For the mouse this can come after the slider was taken off the page, so not at all.
    slider.onchange = ended;
    slider.onpointerdown = e => { if (e.button === 0) held = true; };
    // Held down for a moment on the film, the mouse makes it go faster.
    slider.onmousedown = e => e.stopPropagation();
    row.append(slider, percent);
    row.wtVolume = p => show(shown(p));
  }

  // Taking a slider off the page ends the drag, so the panel is not drawn again before the mouse lets go.
  ['pointerup', 'pointercancel', 'blur'].forEach(type => window.addEventListener(type, e => {
    // Leaving a field is a `blur` too, and passes here on its way to it.
    if (!held || (type === 'blur' && e.target !== window)) return;
    held = false;
    ended();
    if (owed) redraw();
  }, true));

  W.volume = {
    row,
    // Whether the panel must wait. It is drawn again by itself then.
    putOff: () => (owed = held),
    owed: () => owed,
  };
})();
