// The cameras of a call, above the film: docs/adr/cameras-in-stremio.md, and how they look and move: docs/adr/small-cameras.md. The program
// films, sends and decodes; this gets finished pictures and only shows them. What it gives back says whether they can be seen. The style is
// in looks/base.css. Runs after inject.js, see `W.parts`.
(() => {
  const W = window.__wt, P = W && W.parts;
  if (!P) return;
  const { T, send, make, icon, gone } = P;

  const LEAST = 40, DOT = 26, IN_A_ROW = 56, SPACE = 8, KEY = 'wt-faces';
  const UNSEEN = 1000, SILENT = 5000;
  const tiles = new Map(); // 0 is our own, the others are 1, 2, ...
  const closed = new Set(), ends = new Map(), silent = new Map();
  let filming = false, sign = null, calls = 0, call = null;
  // What somebody chose for each: the middle and the width of the whole picture as parts of the window, so that they fit in one of another
  // size, and how much of the picture is cut off at its left, top, right and bottom. Each only if they chose it.
  let places = {};
  try { places = JSON.parse(localStorage.getItem(KEY) || '{}') || {}; localStorage.removeItem('wt-cameras'); } catch (e) {}

  // ---- Where they are ----
  // A place is { x, y, W, c }: the corner at the top left, how wide the whole picture would be, and what is cut off.

  const clamp = (v, low, high) => Math.max(low, Math.min(Math.max(low, high), v));
  // The square in the middle of a wide picture, and near the top of a high one: where a face is.
  const faceOf = tall => tall <= 1 ? [(1 - tall) / 2, 0, (1 - tall) / 2, 0] : [0, (1 - 1 / tall) * .3, 0, (1 - 1 / tall) * .7];
  const size = (tile, { W, c }) => tile.dot ? [DOT, DOT] : [W * (1 - c[0] - c[2]), W * tile.tall * (1 - c[1] - c[3])];
  const wholeFor = (c, width) => width / (1 - c[0] - c[2]);

  // Small squares from the top right down, under Stremio's buttons and above its bar. Friends first, and ours last.
  function usual(tile) {
    const i = [...tiles.keys()].sort((a, b) => (a || Infinity) - (b || Infinity)).indexOf(tile.n);
    const width = clamp(innerWidth * .082, 72, 130), step = width + SPACE, c = faceOf(tile.tall);
    const rows = innerHeight < 460 ? 1 : Math.max(1, Math.floor((innerHeight - 250 + SPACE) / step));
    return { x: innerWidth - 24 - Math.floor(i / rows) * step - (tile.dot ? DOT : width), y: (innerHeight < 460 ? 76 : 80) + i % rows * step, W: wholeFor(c, width), c };
  }
  // Under our panel, where there is no room beside it.
  function inARow(tile) {
    const i = [...tiles.keys()].sort((a, b) => (a || Infinity) - (b || Infinity)).indexOf(tile.n), c = faceOf(tile.tall);
    return { x: innerWidth - 12 - i * (IN_A_ROW + SPACE) - (tile.dot ? DOT : IN_A_ROW), y: innerHeight - SPACE - IN_A_ROW, W: wholeFor(c, IN_A_ROW), c };
  }

  // Always whole in the window: the sign that our camera is on is on it.
  function fit(tile, at) {
    let [w, h] = size(tile, at), { W } = at;
    if (!tile.dot) W *= Math.min(Math.max(1, LEAST / Math.min(w, h)), innerWidth / w, innerHeight / h);
    [w, h] = size(tile, { ...at, W });
    return { ...at, W, x: clamp(at.x, 0, innerWidth - w), y: clamp(at.y, 0, innerHeight - h) };
  }
  function put(tile, wish) {
    const at = tile.at = fit(tile, wish), [w, h] = size(tile, at), H = at.W * tile.tall, px = v => v.toFixed(1) + 'px';
    Object.assign(tile.box.style, { left: px(at.x), top: px(at.y), width: px(w), height: px(h) });
    Object.assign(tile.canvas.style, { left: px(-at.c[0] * at.W), top: px(-at.c[1] * H), width: px(at.W), height: px(H) });
  }
  const isCut = c => Array.isArray(c) && c.length === 4 && c.every(v => v >= 0 && v < 1) && c[0] + c[2] < .95 && c[1] + c[3] < .95;
  function wanted(tile) {
    const p = places[tile.n] || {}, at = usual(tile), [w] = size({ tall: tile.tall }, at);
    if (isCut(p.c)) at.c = p.c;
    at.W = p.W > 0 ? p.W * innerWidth : wholeFor(at.c, w);
    if (isFinite(p.x) && isFinite(p.y)) { const [w, h] = size(tile, at); at.x = p.x * innerWidth - w / 2; at.y = p.y * innerHeight - h / 2; }
    return fit(tile, at);
  }

  // Our panel would cover them, and it is where the camera is turned on. While it is open they all stand beside it: one at the side moves
  // them as they are, and one that is as wide as the window leaves a column free for them, or a row at its foot if the window is narrow.
  // One that somebody moves meanwhile stays where they put it.
  function arrange() {
    const panel = document.getElementById('wt-panel'), open = !!panel && panel.offsetWidth > 0, style = document.documentElement.style;
    let way = '', aside = 0, column = 0;
    if (!open) tiles.forEach(tile => { tile.stays = false; });
    else if (tiles.size && P.beside()) {
      const left = innerWidth - panel.offsetWidth;
      tiles.forEach(tile => {
        const at = wanted(tile), [w] = size(tile, at);
        if (!tile.stays && at.x + w > left) aside = Math.max(aside, at.x + w + 12 - left);
        if (w + 12 > left) way = 'row';
      });
      if (way) aside = 0;
    } else if (tiles.size) {
      tiles.forEach(tile => { column = Math.max(column, innerWidth - usual(tile).x); });
      way = innerWidth < 760 || innerWidth - column < 560 ? 'row' : 'column';
    }
    style.setProperty('--wt-faces-w', (way === 'column' ? column : 0) + 'px');
    style.setProperty('--wt-faces-h', (way === 'row' ? IN_A_ROW + 2 * SPACE : 0) + 'px');
    if (panel) panel.classList.toggle('with-faces', way === 'row');
    tiles.forEach(tile => {
      tile.box.classList.toggle('over', !!way);
      if (tile.held) return;
      const at = tile.stays || !way ? wanted(tile) : way === 'row' ? inARow(tile) : usual(tile);
      put(tile, { ...at, x: at.x - (tile.stays ? 0 : aside) });
    });
    P.stepAside();
  }
  addEventListener('resize', arrange);

  // How far they reach from the right edge, for what else is in that corner.
  function aside() {
    const panel = P.beside() && document.getElementById('wt-panel'), from = innerWidth - (panel ? panel.offsetWidth : 0);
    let edge = from;
    [...tiles.values()].filter(tile => tile.at).map(tile => [tile.at.x, size(tile, tile.at)[0]]).sort((a, b) => b[0] - a[0]).forEach(([x, w]) => {
      if (x < edge && x + w > edge - 48) edge = x;
    });
    return edge < from ? innerWidth - edge - 12 : 0;
  }

  // Where they end, for a low window: there they stand in a row under Stremio's title, and nothing fits beside them.
  function under() {
    return Math.max(0, ...[...tiles.values()].filter(tile => tile.at && tile.at.y < 140).map(tile => tile.at.y + size(tile, tile.at)[1]));
  }

  // The size and the cut only if that is what changed: on a narrow window or beside our panel they are not the ones somebody chose.
  function remember(tile, sized) {
    const { x, y, W, c } = tile.at, [w, h] = size(tile, tile.at), kept = places[tile.n] || {};
    places[tile.n] = { x: (x + w / 2) / innerWidth, y: (y + h / 2) / innerHeight, W: sized ? W / innerWidth : kept.W, c: sized ? c : kept.c };
    try { localStorage.setItem(KEY, JSON.stringify(places)); } catch (e) {}
    P.stepAside();
  }

  // A corner makes the picture larger or smaller. The opposite one stays where it is, and the cut is the same.
  function resized(tile, at, grip, dx, dy) {
    const [w, h] = size(tile, at), right = grip.includes('e'), down = grip.includes('s');
    const most = Math.min((right ? innerWidth - at.x : at.x + w) / w, (down ? innerHeight - at.y : at.y + h) / h);
    const f = clamp(Math.max((w + (right ? dx : -dx)) / w, (h + (down ? dy : -dy)) / h), Math.min(1, LEAST / Math.min(w, h)), most);
    return { ...at, W: at.W * f, x: right ? at.x : at.x + w - w * f, y: down ? at.y : at.y + h - h * f };
  }
  // An edge cuts: the picture stays where it is, and the edge moves over it.
  function cropped(tile, at, grip, dx, dy) {
    const [w, h] = size(tile, at), H = at.W * tile.tall, c = [...at.c], now = { ...at, c };
    if (grip === 'w') { const d = clamp(dx, -Math.min(c[0] * at.W, at.x), w - LEAST); c[0] += d / at.W; now.x += d; }
    if (grip === 'e') { const d = clamp(-dx, -Math.min(c[2] * at.W, innerWidth - at.x - w), w - LEAST); c[2] += d / at.W; }
    if (grip === 'n') { const d = clamp(dy, -Math.min(c[1] * H, at.y), h - LEAST); c[1] += d / H; now.y += d; }
    if (grip === 's') { const d = clamp(-dy, -Math.min(c[3] * H, innerHeight - at.y - h), h - LEAST); c[3] += d / H; }
    now.c = c.map(v => Math.max(0, v));
    return now;
  }
  function pull(tile, e, grip) {
    if (e.button) return;
    e.stopPropagation(); e.preventDefault();
    const { box } = tile, from = { ...tile.at }, [x0, y0] = [e.clientX, e.clientY];
    tile.pulled = false;
    const move = m => {
      const [dx, dy] = [m.clientX - x0, m.clientY - y0];
      // A click is not a new place: the hand always moves a little.
      if (!tile.held) {
        if (Math.hypot(dx, dy) < 4) return;
        tile.held = tile.stays = tile.pulled = true;
        box.classList.add('held');
        try { box.setPointerCapture(e.pointerId); } catch (error) {}
      }
      put(tile, !grip ? { ...from, x: from.x + dx, y: from.y + dy } : grip.length === 2 ? resized(tile, from, grip, dx, dy) : cropped(tile, from, grip, dx, dy));
    };
    const end = () => {
      removeEventListener('pointermove', move, true); removeEventListener('pointerup', end, true); removeEventListener('pointercancel', end, true);
      box.classList.remove('held');
      if (tile.held) remember(tile, !!grip);
      tile.held = false;
    };
    addEventListener('pointermove', move, true); addEventListener('pointerup', end, true); addEventListener('pointercancel', end, true);
  }
  // The whole picture, or only the face again. The middle stays.
  function wholeOrFace(tile) {
    const { at } = tile, [w, h] = size(tile, at), next = { ...at, c: at.c.some(v => v > .001) ? [0, 0, 0, 0] : faceOf(tile.tall) }, [nw, nh] = size(tile, next);
    changed(tile, { ...next, x: at.x + (w - nw) / 2, y: at.y + (h - nh) / 2 }, true);
  }
  function changed(tile, at, sized) { tile.stays = true; put(tile, at); remember(tile, sized); }
  function key(tile, e) {
    if (e.target !== tile.box || e.ctrlKey || e.altKey || e.metaKey) return;
    const to = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[e.key], more = { '+': 10, '-': -10 }[e.key], { at } = tile;
    if (!to && !more) return;
    e.preventDefault(); e.stopPropagation(); // Stremio would move in the film
    if (to && !e.shiftKey) return changed(tile, { ...at, x: at.x + to[0] * 10, y: at.y + to[1] * 10 }, false);
    if (tile.dot) return;
    if (more) return changed(tile, resized(tile, at, 'se', more, more), true);
    const d = 5 * (to[0] - to[1]), [far, near] = to[0] ? ['e', 'w'] : ['s', 'n'];
    changed(tile, cropped(tile, cropped(tile, at, far, d, d), near, -d, -d), true);
  }

  // ---- What they are ----

  const small = (name, title, what) => {
    const b = make('button');
    b.innerHTML = icon(name, 14);
    b.title = b.ariaLabel = title;
    b.onpointerdown = e => e.stopPropagation();
    b.onclick = e => { e.stopPropagation(); what(); };
    return b;
  };

  function tileFor(n) {
    let tile = tiles.get(n);
    if (tile) { if (!document.body.contains(tile.box)) document.body.append(tile.box); return tile; }
    P.ensureStyle();
    const box = make('div', 'wt-cam' + (n ? '' : ' own')), clip = make('div', 'wt-cam-clip'), canvas = make('canvas'), name = make('div', 'wt-cam-name'), does = make('div', 'wt-cam-do');
    tile = { n, box, canvas, name, tall: 9 / 16, dot: false };
    box.id = 'wt-cam-' + n; // `W.quiet` hides what begins with « wt- »
    box.tabIndex = 0;
    box.role = 'group';
    clip.append(canvas);
    box.append(clip, name);
    for (const grip of ['n', 'e', 's', 'w', 'nw', 'ne', 'sw', 'se']) {
      const g = make('div', 'wt-cam-grip wt-cam-' + grip);
      g.onpointerdown = e => pull(tile, e, grip);
      box.append(g);
    }
    if (n) does.append(small('x', T('Fermer'), () => { closed.add(n); send('close-camera', { n }); off(n); }));
    else {
      tile.mic = small('mic', T('Micro'), () => send('mic', { on: !(call && call.mic) }));
      does.append(tile.mic, small('hide', T('Masquer mon image. Les autres me voient toujours.'), () => send('preview', { on: false })));
      // Hidden, there is only a dot, which brings the picture back.
      const back = make('button', 'wt-cam-back');
      back.innerHTML = icon('camera', 14);
      back.title = back.ariaLabel = T('caméra activée') + ' · ' + T('Voir ma propre image');
      back.onclick = e => { e.stopPropagation(); if (!tile.pulled) send('preview', { on: true }); tile.pulled = false; };
      box.append(back);
      box.ariaLabel = T('caméra activée');
    }
    box.append(does);
    box.onpointerdown = e => pull(tile, e);
    box.onkeydown = e => key(tile, e);
    // Otherwise Stremio takes them for clicks on the film: pause, and full screen.
    for (const type of ['mousedown', 'mouseup', 'click', 'dblclick', 'contextmenu', 'wheel']) box.addEventListener(type, e => e.stopPropagation());
    // The browser would begin its own drag of what is selected in the page, and ours would end.
    box.addEventListener('mousedown', e => e.preventDefault());
    box.addEventListener('dragstart', e => e.preventDefault());
    box.addEventListener('dblclick', e => { if (!tile.dot && !e.target.closest('button')) wholeOrFace(tile); });
    tiles.set(n, tile);
    document.body.append(box);
    told(tile);
    arrange();
    return tile;
  }

  // Who talks, and whether our microphone is on. The program does not say when we talk ourselves.
  function told(tile) {
    const person = tile.n && call && (call.people || []).find(p => p.n === tile.n);
    tile.box.classList.toggle('talks', !!person && !!person.talks && !person.lost);
    if (person) tile.box.style.setProperty('--wt-person', P.nameColor(person.name));
    if (tile.mic) {
      const on = !!call && !!call.mic;
      if (tile.mic.classList.contains('off') === !on && tile.mic.ariaPressed) return;
      tile.mic.classList.toggle('off', !on);
      tile.mic.innerHTML = icon(on ? 'mic' : 'unmic', 14);
      tile.mic.ariaPressed = String(on);
    }
  }

  // On the same layer, what comes later in the page is above.
  function lift(tile, over) {
    if (tile.box.compareDocumentPosition(over) & Node.DOCUMENT_POSITION_FOLLOWING) document.body.append(tile.box);
  }

  function asDot(tile, dot) {
    if (tile.dot === dot) return;
    tile.dot = dot;
    tile.box.classList.toggle('dot', dot);
    arrange();
  }

  // The red point is on our own picture, or on the dot if we hide that. On a friend's it would seem to be about their camera.
  function signs() {
    if (!filming) { if (sign) sign.remove(); return; }
    if (!sign) { sign = make('i', 'wt-cam-sign'); sign.title = T('caméra activée'); }
    const own = tileFor(0), roulette = document.getElementById('wt-roulette');
    // It fills the window, on the highest layer there is. Neither it nor a friend's picture may cover the sign.
    if (roulette) {
      tiles.forEach(tile => lift(tile, roulette));
      tiles.forEach(tile => lift(own, tile.box));
    }
    if (!own.painted) asDot(own, true);
    if (sign.parentNode !== own.box) own.box.append(sign);
  }

  function off(n) {
    ends.set(n, (ends.get(n) || 0) + 1);
    clearTimeout(silent.get(n));
    const tile = tiles.get(n);
    if (tile) { tile.box.remove(); tiles.delete(n); }
    if (!n) filming = false;
    signs();
    if (tile) arrange();
  }

  // A paint alone does not mean that our sign is visible: something may cover it.
  function visible(tile) {
    if (gone() || document.hidden || !tile.box.isConnected) return false;
    if (tile.n) return true;
    const r = sign.getBoundingClientRect(), seen = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2);
    return !!seen && tile.box.contains(seen);
  }
  const drawn = tile => new Promise(done => {
    if (document.hidden) return done(false);
    const timer = setTimeout(() => done(false), UNSEEN);
    requestAnimationFrame(() => setTimeout(() => { clearTimeout(timer); done(visible(tile)); }));
  });

  // Pictures come at least once a second. Without any, whoever sends them is gone, and an old one must not stay.
  function heard(n) {
    clearTimeout(silent.get(n));
    silent.set(n, setTimeout(() => off(n), SILENT));
  }

  W.cameras = {
    arrange, aside, under,
    // The call as the program tells it, each time that it changes.
    people(now) { call = now || null; tiles.forEach(told); },
    // A picture of someone, or ours with 0. Gives how many pixels wide the whole of it is shown, or 0 if it cannot be seen.
    async draw(n, name, jpeg) {
      if (gone() || document.hidden || closed.has(n)) return 0;
      const before = calls, end = ends.get(n);
      const bytes = Uint8Array.fromBase64 ? Uint8Array.fromBase64(jpeg) : Uint8Array.from(atob(jpeg), c => c.charCodeAt(0));
      const picture = await createImageBitmap(new Blob([bytes], { type: 'image/jpeg' }));
      if (gone() || closed.has(n) || calls !== before || ends.get(n) !== end) { picture.close(); return 0; }
      const tile = tileFor(n), { canvas } = tile, tall = picture.height / picture.width;
      if (canvas.width !== picture.width || canvas.height !== picture.height) { canvas.width = picture.width; canvas.height = picture.height; }
      canvas.getContext('2d', { alpha: false }).drawImage(picture, 0, 0);
      picture.close();
      tile.painted = true;
      asDot(tile, false);
      // The same camera in another size can differ by a pixel.
      if (Math.abs(tall - tile.tall) > .02) { tile.tall = tall; arrange(); }
      if (n && tile.name.textContent !== name) { tile.name.textContent = tile.box.ariaLabel = name; tile.name.style.display = name ? '' : 'none'; }
      if (!n) filming = true;
      signs();
      heard(n);
      return await drawn(tile) ? Math.ceil(tile.at.W * devicePixelRatio) : 0;
    },
    // Our camera is on, but we do not want to see ourselves. Gives 0 if its sign cannot be seen.
    async hidden() {
      if (gone()) return 0;
      // A picture that is still decoding must not bring the preview back.
      ends.set(0, (ends.get(0) || 0) + 1);
      const own = tiles.get(0);
      if (own) { own.painted = false; asDot(own, true); }
      filming = true;
      signs();
      heard(0);
      return await drawn(tiles.get(0)) ? 1 : 0;
    },
    // No picture of that one any more. With 0 our camera is off, without a number the call is over.
    off(n) {
      if (n === undefined) calls++;
      for (const one of n === undefined ? [0, ...tiles.keys(), ...closed] : [n]) { closed.delete(one); off(one); }
    },
  };
})();
