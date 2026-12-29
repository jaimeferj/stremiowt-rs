// The cameras of a call, above the film: docs/adr/cameras-in-stremio.md. The program films, sends and decodes; this gets finished
// pictures and only shows them. What it gives back says whether they can be seen. Runs after inject.js, see `W.parts`.
(() => {
  const W = window.__wt, P = W && W.parts;
  if (!P) return;
  const { T, send, make, gone } = P;

  const SHAPE = 16 / 9, LEAST = 144, BADGE = [190, 32], KEY = 'wt-cameras';
  const UNSEEN = 1000, SILENT = 5000;
  const tiles = new Map(); // 0 is our own, the others are 1, 2, ...
  const closed = new Set(), ends = new Map(), silent = new Map();
  let filming = false, sign = null, calls = 0;
  let places = {}; // the middle and the width, as parts of the window, so that they fit in one of another size
  try { places = JSON.parse(localStorage.getItem(KEY) || '{}') || {}; } catch (e) {}

  const CSS = `
.wt-cam { position: fixed; z-index: 2147483000; overflow: hidden; border-radius: 10px; background: #000; color: #fff; cursor: grab; touch-action: none; user-select: none;
  box-shadow: 0 4px 18px rgba(0,0,0,.45); font: 13px/1.3 PlusJakartaSans, "Segoe UI", system-ui, sans-serif; }
.wt-cam.own { z-index: 2147483001; }
#wt-roulette ~ .wt-cam { z-index: 2147483647; }
.wt-cam canvas { display: block; width: 100%; height: 100%; object-fit: contain; }
.wt-cam.own canvas { transform: scaleX(-1); }
.wt-cam-name { position: absolute; left: 0; bottom: 0; max-width: 100%; box-sizing: border-box; padding: 3px 8px; border-radius: 0 8px 0 0; background: rgba(0,0,0,.62); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.wt-cam-sign { position: absolute; left: 4px; top: 4px; max-width: calc(100% - 44px); box-sizing: border-box; padding: 4px 9px 4px 22px; border-radius: 12px; background: rgba(0,0,0,.78); font-size: 12px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.wt-cam-sign::before { content: ""; position: absolute; left: 9px; top: 50%; width: 8px; height: 8px; margin-top: -4px; border-radius: 50%; background: #ff5550; }
.wt-cam-x { position: absolute; right: 4px; top: 4px; width: 26px; height: 26px; padding: 5px; box-sizing: border-box; border: 0; border-radius: 50%; background: rgba(0,0,0,.7); color: #fff; cursor: pointer; opacity: 0; }
.wt-cam-x svg { display: block; width: 16px; height: 16px; fill: none; stroke: currentColor; stroke-width: 2; stroke-linecap: round; }
.wt-cam:hover .wt-cam-x, .wt-cam.badge .wt-cam-x { opacity: 1; }
.wt-cam-x:hover { background: #98312a; }
.wt-cam.own:not(.badge) .wt-cam-x:hover { background: #444; }
.wt-cam-corner { position: absolute; width: 16px; height: 16px; }
.wt-cam.badge .wt-cam-corner, .wt-cam.badge canvas, .wt-cam.badge .wt-cam-name { display: none; }`;
  const CROSS = '<svg viewBox="0 0 24 24"><path d="M5 5l14 14M19 5L5 19"/></svg>';
  const EYE = '<svg viewBox="0 0 24 24"><path d="M2 12s4-6 10-6 10 6 10 6-4 6-10 6S2 12 2 12z"/><circle cx="12" cy="12" r="2.5"/><path d="M4 4l16 16"/></svg>';

  // ---- Where they are ----

  const clamp = (v, low, high) => Math.max(low, Math.min(high, v));
  const fits = width => clamp(width, LEAST, Math.max(LEAST, Math.min(innerWidth, innerHeight * SHAPE)));

  // Upwards from the corner at the bottom right, above Stremio's own controls. Ours is smaller, at the left of the first one.
  function usual(n) {
    const width = clamp(innerWidth * .25, LEAST, 320), right = innerWidth - 24, bottom = innerHeight - 110;
    const step = [width + 12, width / SHAPE + 12];
    if (!n) {
      const own = Math.max(LEAST, width * .6), alone = tiles.get(0).badge;
      return { x: right - step[0] - (alone ? BADGE[0] : own) / 2, y: bottom - own / SHAPE / 2, width: own };
    }
    const rows = Math.max(1, Math.floor(bottom / step[1])), at = n <= rows ? n - 1 : n; // the second column begins with ours
    return { x: right - width / 2 - Math.floor(at / rows) * step[0], y: bottom - width / SHAPE / 2 - at % rows * step[1], width };
  }

  const size = (tile, width) => tile.badge ? BADGE : [fits(width), fits(width) / SHAPE];

  // Always whole in the window: the sign that our camera is on may be on it.
  function put(tile, { x, y, width }) {
    const [w, h] = size(tile, width);
    const left = clamp(x - w / 2, 0, Math.max(0, innerWidth - w)), top = clamp(y - h / 2, 0, Math.max(0, innerHeight - h));
    Object.assign(tile.box.style, { left: left + 'px', top: top + 'px', width: w + 'px', height: h + 'px' });
    return { x: left + w / 2, y: top + h / 2, width: fits(width) };
  }
  function wanted(tile) {
    const p = places[tile.n], known = p && [p.x, p.y, p.width].every(isFinite);
    return known ? { x: p.x * innerWidth, y: p.y * innerHeight, width: p.width * innerWidth } : usual(tile.n);
  }

  // Our panel is above them, and it is where the camera is turned on. While it is open they all move to its side, as they are.
  // One that somebody moves meanwhile stays where they put it.
  function arrange() {
    const panel = document.getElementById('wt-panel'), wide = panel ? panel.offsetWidth : 0;
    const left = wide && panel.offsetLeft, right = left + wide;
    let aside = 0;
    tiles.forEach(tile => {
      if (!wide) tile.stays = false;
      if (!wide || tile.stays) return;
      const { x, width } = wanted(tile), half = size(tile, width)[0] / 2, middle = clamp(x, half, innerWidth - half);
      if (middle + half <= left || middle - half >= right) return;
      const move = left + right > innerWidth ? left - 12 - middle - half : right + 12 - middle + half;
      if (Math.abs(move) > Math.abs(aside)) aside = move;
    });
    tiles.forEach(tile => {
      if (tile.held) return;
      const at = wanted(tile);
      tile.at = put(tile, { ...at, x: at.x + (tile.stays ? 0 : aside) });
    });
  }
  function remember(tile) {
    places[tile.n] = { x: tile.at.x / innerWidth, y: tile.at.y / innerHeight, width: tile.at.width / innerWidth };
    try { localStorage.setItem(KEY, JSON.stringify(places)); } catch (e) {}
  }
  addEventListener('resize', arrange);

  // `corner` is which one is pulled, as [-1 or 1, -1 or 1]. The opposite one stays where it is.
  function pull(tile, e, corner) {
    if (e.button) return;
    e.stopPropagation(); e.preventDefault();
    const { box } = tile, from = { ...tile.at }, [x0, y0] = [e.clientX, e.clientY];
    try { box.setPointerCapture(e.pointerId); } catch (error) {}
    box.onpointermove = e => {
      const [dx, dy] = [e.clientX - x0, e.clientY - y0];
      // A click is not a new place: the hand always moves a little.
      if (!tile.held && Math.hypot(dx, dy) < 4) return;
      tile.held = tile.stays = true;
      if (!corner) { tile.at = put(tile, { ...from, x: from.x + dx, y: from.y + dy }); return; }
      const [sx, sy] = corner, more = Math.abs(dx) >= Math.abs(dy) ? dx * sx : dy * sy * SHAPE;
      const still = [from.x - sx * from.width / 2, from.y - sy * from.width / SHAPE / 2];
      const room = Math.min(sx > 0 ? innerWidth - still[0] : still[0], (sy > 0 ? innerHeight - still[1] : still[1]) * SHAPE);
      const width = fits(Math.min(from.width + more, room));
      tile.at = put(tile, { x: still[0] + sx * width / 2, y: still[1] + sy * width / SHAPE / 2, width });
    };
    box.onpointerup = box.onpointercancel = () => { box.onpointermove = box.onpointerup = box.onpointercancel = null; if (tile.held) remember(tile); tile.held = false; };
  }

  // ---- What they are ----

  function ensureStyle() {
    if (document.getElementById('wt-cam-style')) return;
    const style = make('style', null, CSS);
    style.id = 'wt-cam-style';
    document.head.append(style);
  }

  function tileFor(n) {
    let tile = tiles.get(n);
    if (tile) { if (!document.body.contains(tile.box)) document.body.append(tile.box); return tile; }
    ensureStyle();
    const box = make('div', 'wt-cam' + (n ? '' : ' own')), canvas = make('canvas'), name = make('div', 'wt-cam-name'), x = make('button', 'wt-cam-x');
    tile = { n, box, canvas, name, x, badge: false };
    box.id = 'wt-cam-' + n; // `W.quiet` hides what begins with « wt- »
    x.onpointerdown = e => e.stopPropagation();
    x.onclick = e => {
      e.stopPropagation();
      if (n) { closed.add(n); send('close-camera', { n }); off(n); }
      else if (tile.badge) send('camera', { on: false });
      else send('preview', { on: false });
    };
    box.append(canvas, name);
    for (const corner of [[-1, -1], [1, -1], [-1, 1], [1, 1]]) {
      const c = make('div', 'wt-cam-corner'), [sx, sy] = corner;
      c.style[sx < 0 ? 'left' : 'right'] = c.style[sy < 0 ? 'top' : 'bottom'] = '0';
      c.style.cursor = sx === sy ? 'nwse-resize' : 'nesw-resize';
      c.onpointerdown = e => pull(tile, e, corner);
      box.append(c);
    }
    box.append(x);
    box.onpointerdown = e => pull(tile, e);
    // Otherwise Stremio takes them for clicks on the film: pause, and full screen.
    for (const type of ['mousedown', 'mouseup', 'click', 'dblclick', 'contextmenu', 'wheel']) box.addEventListener(type, e => e.stopPropagation());
    tiles.set(n, tile);
    face(tile, false);
    document.body.append(box);
    return tile;
  }

  // On the same layer, what comes later in the page is above.
  function lift(tile, over) {
    if (tile.box.compareDocumentPosition(over) & Node.DOCUMENT_POSITION_FOLLOWING) document.body.append(tile.box);
  }

  // As a badge there is no picture, only the sign, and its cross turns the camera off.
  function face(tile, badge) {
    tile.badge = badge;
    tile.box.classList.toggle('badge', badge);
    tile.x.innerHTML = tile.n || badge ? CROSS : EYE;
    tile.x.title = tile.n ? '' : badge ? T('Couper la caméra') : T('Masquer mon image. Les autres me voient toujours.');
    arrange();
  }

  // The sign is on our own picture, or alone if we hide that. On a friend's it would seem to be about their camera.
  function signs() {
    if (!filming) { if (sign) sign.remove(); return; }
    if (!sign) sign = make('div', 'wt-cam-sign', T('caméra activée'));
    const own = tileFor(0), roulette = document.getElementById('wt-roulette');
    // It fills the window, on the highest layer there is. Neither it nor a friend's picture may cover the sign.
    if (roulette) {
      tiles.forEach(tile => lift(tile, roulette));
      tiles.forEach(tile => lift(own, tile.box));
    }
    if (!own.painted && !own.badge) face(own, true);
    if (sign.parentNode !== own.box) own.box.append(sign);
  }

  function off(n) {
    ends.set(n, (ends.get(n) || 0) + 1);
    clearTimeout(silent.get(n));
    const tile = tiles.get(n);
    if (tile) { tile.box.remove(); tiles.delete(n); }
    if (!n) filming = false;
    signs();
  }

  // A paint alone does not mean that our sign is visible: a panel may cover it.
  function visible(tile) {
    if (gone() || document.hidden || !tile.box.isConnected) return false;
    if (tile.n) return true;
    const r = sign.getBoundingClientRect();
    return document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2) === sign;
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
    arrange,
    // A picture of someone, or ours with 0. Gives how many pixels wide it is shown, or 0 if it cannot be seen.
    async draw(n, name, jpeg) {
      if (gone() || document.hidden || closed.has(n)) return 0;
      const call = calls, end = ends.get(n);
      const bytes = Uint8Array.fromBase64 ? Uint8Array.fromBase64(jpeg) : Uint8Array.from(atob(jpeg), c => c.charCodeAt(0));
      const picture = await createImageBitmap(new Blob([bytes], { type: 'image/jpeg' }));
      if (gone() || closed.has(n) || calls !== call || ends.get(n) !== end) { picture.close(); return 0; }
      const tile = tileFor(n), { canvas } = tile;
      if (canvas.width !== picture.width || canvas.height !== picture.height) { canvas.width = picture.width; canvas.height = picture.height; }
      canvas.getContext('2d', { alpha: false }).drawImage(picture, 0, 0);
      picture.close();
      tile.painted = true;
      if (tile.badge) face(tile, false);
      if (tile.name.textContent !== name) { tile.name.textContent = name; tile.name.style.display = name ? '' : 'none'; }
      if (!n) filming = true;
      signs();
      heard(n);
      return await drawn(tile) ? Math.ceil(tile.at.width * devicePixelRatio) : 0;
    },
    // Our camera is on, but we do not want to see ourselves. Gives 0 if its sign cannot be seen.
    async hidden() {
      if (gone()) return 0;
      // A picture that is still decoding must not bring the preview back.
      ends.set(0, (ends.get(0) || 0) + 1);
      const own = tiles.get(0);
      if (own && !own.badge) { own.box.remove(); tiles.delete(0); }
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
