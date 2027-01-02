// Runs in the page: gets a state on the screen, and says what a person would see of it and be able to touch.
(() => {
  const ROOTS = '#wt-panel, #wt-fab, #wt-roulette, #wt-chatbar, #wt-host', CONTROLS = 'button, input, select, textarea, summary, a[href]';
  const said = []; // what our script asked the program for because of a person
  const push = __ui.said.push;
  __ui.said.push = message => {
    if (!['ready', 'numbers'].includes(message.action) && /^(panel|chat|gif|roulette)/.test(message.type)) said.push(message);
    return push.call(__ui.said, message);
  };
  // Nothing that moves by itself, so that a place is still right when the mouse gets there.
  const still = document.createElement('style');
  still.textContent = '[id^="wt-"], [id^="wt-"] *, [id^="wt-"] *::before, [id^="wt-"] *::after { animation: none !important; transition: none !important; }';
  document.head.append(still);

  // Not what is in a part that is closed either.
  const drawn = e => e.getClientRects().length > 0 && e.checkVisibility({ visibilityProperty: true });
  const roots = () => [...document.querySelectorAll(ui.only || ROOTS)].filter(drawn);
  const controls = () => roots().flatMap(root => root.matches(CONTROLS) ? [root] : [...root.querySelectorAll(CONTROLS)]).filter(drawn);
  const nameOf = e => `${e.tagName.toLowerCase()}${e.type && e.tagName === 'INPUT' ? '[' + e.type + ']' : ''} "${(e.innerText || e.title || e.placeholder || e.closest('label')?.innerText || e.dataset.key || e.className).trim().replace(/\s+/g, ' ').slice(0, 50)}"`;
  const wait = ms => new Promise(r => setTimeout(r, ms));
  const painted = () => new Promise(r => { requestAnimationFrame(() => requestAnimationFrame(r)); setTimeout(r, 200); });

  // What cuts an element off: not what can be scrolled to, and not what ends in three dots on purpose.
  function cut(node) {
    const range = document.createRange();
    range.selectNodeContents(node);
    let boxes = [...range.getClientRects()].filter(r => r.width && r.height);
    for (let e = node.parentElement; e && e !== document.body; e = e.parentElement) {
      const style = getComputedStyle(e), box = e.getBoundingClientRect();
      if (style.textOverflow === 'ellipsis' || style.webkitLineClamp !== 'none') return null;
      for (const [axis, from, to, size] of [['overflowX', 'left', 'right', 'width'], ['overflowY', 'top', 'bottom', 'height']]) {
        if (style[axis] === 'visible') continue;
        if (style[axis] !== 'hidden' && style[axis] !== 'clip') return null;
        // Whole lines after the last that a title may have.
        if (axis === 'overflowY' && style.maxHeight !== 'none') boxes = boxes.filter(r => r.top < box.bottom - r.height * 0.2);
        // A line of text is higher than its letters.
        for (const r of boxes) {
          const most = axis === 'overflowY' ? r.height * 0.2 : 1.5;
          if (box[from] - r[from] > most || r[to] - box[to] > most) return `${Math.round(Math.max(box[from] - r[from], r[to] - box[to]))} px of its ${size} ${Math.round(r[size])} are cut off`;
        }
      }
      if (style.position === 'fixed') return null;
    }
    return null;
  }

  // A short word on two lines, such as "12:0" and "3". Not a long code, and not what is written without spaces.
  function broken(node) {
    const range = document.createRange();
    for (const { 0: word, index } of node.data.matchAll(/(?<![^\s\-/])[^\s\-/]{2,15}(?![^\s\-/])/gu)) {
      if (/[\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}\p{Script=Hangul}\p{Script=Thai}]/u.test(word)) continue;
      range.setStart(node, index);
      range.setEnd(node, index + word.length);
      const all = [...range.getClientRects()].filter(r => r.width && r.height);
      if (all.some(r => r.top > all[0].top + r.height / 2)) return `"${word}" is broken over two lines`;
    }
    return null;
  }

  const looks = () => JSON.stringify([said.length, roots().map(root => root.outerHTML), [...document.querySelectorAll(ROOTS)].filter(drawn).map(e => e.id),
    controls().map(e => [e.value, e.checked]), controls().indexOf(document.activeElement)]);
  let before = '', filming = 0;
  // A face in front of a wall, as the program sends it: [n, name, width, height].
  function film(list) {
    const shown = {};
    const all = list.map(([n, name, width, height], i) => {
      const c = document.createElement('canvas'), g = c.getContext('2d'), s = Math.min(width, height);
      [c.width, c.height] = [width, height];
      const at = (color, x, y, rx, ry) => { g.fillStyle = color; g.beginPath(); g.ellipse(x, y, rx, ry, 0, 0, 7); g.fill(); };
      g.fillStyle = ['#54707c', '#8a6a52', '#4d5a46'][i % 3];
      g.fillRect(0, 0, width, height);
      g.fillStyle = '#ffffff30';
      g.fillRect(width * .06, height * .1, width * .12, height * .5);
      const y = height > width ? height * .36 : height * .5;
      at(['#20303a', '#7c2f2a', '#26324d'][i % 3], width / 2, y + s * .62, s * .42, s * .36);
      at(['#3a2a20', '#1d1a1a', '#a8743c'][i % 3], width / 2, y - s * .06, s * .25, s * .29);
      at(['#e2b594', '#8d5d43', '#f0cbb0'][i % 3], width / 2, y, s * .2, s * .26);
      at('#222', width / 2 - s * .07, y - s * .03, s * .018, s * .018);
      at('#222', width / 2 + s * .07, y - s * .03, s * .018, s * .018);
      return [n, name, c.toDataURL('image/jpeg', .9).split(',')[1]];
    });
    const draw = () => all.forEach(async ([n, name, jpeg]) => { shown[n] = await __wt.cameras.draw(n, name, jpeg); });
    draw();
    filming = setInterval(draw, 500);
    ui.shown = shown;
  }

  window.ui = {
    only: '',
    name: 'seats', // the look, docs/adr/five-looks.md
    // The state as it is right after the program told it, whatever was touched before.
    async show(state) {
      clearInterval(filming);
      __wt.cameras.off();
      ui.shown = {};
      document.querySelectorAll('.wt-said').forEach(e => e.remove());
      document.querySelector('#wt-roulette .wt-r-top button:last-child')?.click();
      const chat = document.querySelector('#wt-chatbar .wt-bar input');
      if (chat) { // the key is also how Stremio leaves its player
        chat.focus();
        chat.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
      }
      document.activeElement.blur();
      document.querySelector('.wt-tab-top.open')?.click();
      const { panel } = state, isOpen = () => drawn(document.querySelector('#wt-panel') || document.head);
      if (!document.querySelector('#wt-fab')) __wt.panel(panel);
      if (!isOpen()) document.querySelector('#wt-fab').click();
      if (panel.call) __wt.panel({ ...panel, call: { ...panel.call, joined: 'no' } }); // closes a list that is open
      if (panel.members) __wt.panel({ ...panel, members: [], names: [] }); // forgets who was chosen
      __wt.panel({ ...panel });
      document.querySelectorAll('#wt-panel details').forEach(e => { e.open = !!state.opened; });
      await wait(20); // they say so a moment later
      if (ui.name !== document.getElementById('wt-panel-style').dataset.look) document.querySelector(`#wt-panel [data-key="look-${ui.name}"]`).click();
      document.querySelector(`#wt-panel .wt-to-${state.page || 'home'}`)?.click();
      if (state.then) (0, eval)(state.then);
      if (state.cameras) film(state.cameras);
      if (state.hidden) { clearInterval(filming); ui.shown = {}; await wait(200); ui.shown[0] = await __wt.cameras.hidden(); }
      if (state.closed && document.querySelector('#wt-panel').offsetWidth) document.querySelector('#wt-fab').click(); // writing closes it too
      ui.only = state.only || '#wt-panel, #wt-fab';
      if (state.wait) await wait(state.wait);
      if (state.touched) document.querySelector(state.touched).focus(); // shows the same as the mouse over it
      await painted();
      return roots().length;
    },
    // Stremio's player with its bar.
    film: () => location.hash.startsWith('#/player/') && !!document.querySelector('[class*="control-bar-button-"]') && ![...document.querySelectorAll('[class*="background-layer-"], [class*="buffering-layer-"], #wt-backdrop')].some(drawn),
    // What a person needs and cannot see or touch, because something of ours is there: Stremio's player, and our own things. Not what is
    // behind our panel, that is closed again.
    covered() {
      const wrong = new Set(), range = document.createRange(), parts = document.querySelectorAll('[class*="control-bar-layer-"] *, [class*="nav-bar-layer-"] *');
      const ours = [...document.querySelectorAll('#wt-overlay > *, .wt-pop, #wt-fab, #wt-chatbar > *, #wt-chat > *, #wt-host, .wt-cam')].filter(drawn).map(e => [e, e.getBoundingClientRect()]);
      const meet = (a, b) => Math.min(a.right, b.right) - Math.max(a.left, b.left) > 2 && Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top) > 2;
      // Who opens the panel does not look at what is behind it: only the part beside it counts.
      const sheet = document.querySelector('#wt-panel'), over = sheet && drawn(sheet) ? sheet.getBoundingClientRect() : { left: 0, right: 0, top: 0, bottom: 0 };
      const beside = a => a.top < over.top || a.bottom > over.bottom || a.right <= over.left || a.right > over.right ? a : { left: a.left, right: Math.min(a.right, over.left), top: a.top, bottom: a.bottom };
      const called = it => `"${it.innerText.trim().slice(0, 40) || it.id || it.className}"`;
      ours.forEach(([it, a], i) => ours.slice(i + 1).forEach(([other, b]) => { if (meet(a, b) && !it.contains(other)) wrong.add(`${called(it)} and ${called(other)} are over each other`); }));
      for (const e of parts) {
        // A picture, a word, or the line of a slider: not the boxes around them, which are as wide as the window.
        const text = [...e.childNodes].find(node => node.nodeType === 3 && node.data.trim());
        if (!drawn(e) || !(text || e.matches('svg, [class*="track-"]'))) continue;
        range.selectNodeContents(text || e);
        const a = beside((text ? range : e).getBoundingClientRect());
        const name = text ? `"${text.data.trim()}"` : e.matches('svg') ? `button "${e.closest('[title]')?.title || ''}"` : 'slider';
        for (const [it, b] of ours) if (meet(a, b)) wrong.add(`${called(it)} is over Stremio's ${name}`);
      }
      return [...wrong];
    },
    count: () => controls().length,
    // Texts that a person cannot read to the end. Not what goes past in the roulette.
    texts() {
      const wrong = Object.entries(ui.shown).filter(([, width]) => !width).map(([n]) => `the program would hear that nobody can see camera ${n}`);
      for (const root of roots()) {
        const all = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
        while (all.nextNode()) {
          const node = all.currentNode, why = node.data.trim() && !node.parentElement.closest('svg, .wt-r-reel') && drawn(node.parentElement) && (cut(node) || broken(node));
          if (why) wrong.push(`"${node.data.trim().slice(0, 50)}": ${why}`);
        }
      }
      return wrong;
    },
    // Brings a control to where a mouse can be, and says where that is.
    async at(i) {
      const e = controls()[i];
      if (!e) return null;
      e.scrollIntoView({ block: 'center', inline: 'center' });
      await painted();
      const { x, y, width, height } = e.getBoundingClientRect();
      before = looks();
      return { name: nameOf(e), x, y, width, height, off: e.disabled, chosen: e.matches('.on, [aria-pressed=true]'), slider: e.type === 'range', value: Number(e.value),
        text: e.tagName === 'TEXTAREA' || (e.tagName === 'INPUT' && /^(text|search)$/.test(e.type)) };
    },
    // With the mouse on it.
    seen(i) {
      const e = controls()[i], { left, right, top, bottom, width, height } = e.getBoundingClientRect();
      if (width < 8 || height < 8) return `is only ${Math.round(width)}×${Math.round(height)} px`;
      if (left < -1 || top < -1 || right > innerWidth + 1 || bottom > innerHeight + 1) return 'is partly outside the window';
      const there = document.elementFromPoint((left + right) / 2, (top + bottom) / 2);
      if (!there || !(e.contains(there) || there.contains(e) && there.tagName === 'LABEL')) return `is under ${there ? there.outerHTML.slice(0, 80) : 'nothing'}`;
      let opacity = 1;
      for (let p = e; p; p = p.parentElement) opacity *= getComputedStyle(p).opacity;
      return opacity < 0.3 ? 'can be seen through' : '';
    },
    async didSomething() {
      for (const end = Date.now() + 500; Date.now() < end; await wait(10)) if (looks() !== before) return true;
      return false;
    },
    value: i => controls()[i]?.value,
    volumes: () => said.filter(m => m.action === 'volume').length,
    // For the next picture. False at the end.
    scroll() {
      const e = roots().flatMap(root => [root, ...root.querySelectorAll('*')]).find(e => e.scrollHeight > e.clientHeight + 4 && /auto|scroll/.test(getComputedStyle(e).overflowY) && e.clientHeight > 250);
      if (!e) return false;
      const was = e.scrollTop;
      e.scrollTop += e.clientHeight * 0.85;
      return e.scrollTop > was + 4;
    },
    top() { roots().forEach(root => [root, ...root.querySelectorAll('*')].forEach(e => { e.scrollTop = 0; })); },
  };
})();
