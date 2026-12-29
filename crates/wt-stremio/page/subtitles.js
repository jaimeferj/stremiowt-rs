// One person's subtitle for everyone in the room: docs/SUBTITLES.md.
// Runs right after inject.js, which hands over what it needs in `W.parts`.
(() => {
  const W = window.__wt, P = W && W.parts;
  if (!P) return;
  delete W.parts;
  const { T, toast, toNode, make } = P;

  const MAX_BYTES = 1 << 20;    // the session takes no more
  const ADDONS_MS = 6000;       // so long after the film is ready, add-ons may still be listing theirs
  const FETCH_MS = 5000;
  const LOAD_MS = 5000;
  const SAME_LENGTH_MS = 2000;
  const TICK_MS = 400;
  const CANDIDATES = 4;         // of the add-ons, for each time they list something new
  const MAX_FILES = 20;         // from the room for one film: Stremio keeps each until that is closed

  const sleep = ms => new Promise(done => setTimeout(done, ms));
  async function until(ready, ms) {
    for (const end = Date.now() + ms; !ready();) {
      if (Date.now() > end) return false;
      await sleep(50);
    }
    return true;
  }

  // ---- Stremio's own player and subtitle menu ----

  // Its page keeps both in React's state, and there is no other way to them: Stremio's core does not know which subtitle is in use.
  function inReact(wanted) {
    try {
      const root = document.getElementById('app');
      const container = root[Object.keys(root).find(key => key.startsWith('__reactContainer$'))];
      const fibers = [container.stateNode.current];
      while (fibers.length) {
        const fiber = fibers.pop();
        if (fiber.sibling) fibers.push(fiber.sibling);
        if (fiber.child) fibers.push(fiber.child);
        // The kinds of component that are functions: the others keep no hooks here.
        if (![0, 11, 14, 15].includes(fiber.tag)) continue;
        for (let hook = fiber.memoizedState; hook && typeof hook === 'object' && 'next' in hook; hook = hook.next)
          if (hook.memoizedState && wanted(hook.memoizedState)) return hook.memoizedState;
      }
    } catch (e) {}
    return null;
  }

  // The reference stays for as long as the player is on screen, what it points to is new after every change.
  let player = null;
  function video() {
    const now = () => player && player.current && player.current.containerRef.current && player.current;
    if (!now()) player = inReact(s => s.current && s.current.containerRef && typeof s.current.addLocalSubtitles === 'function');
    return now() || null;
  }
  const menu = () => {
    const memo = inReact(s => Array.isArray(s) && s[0] && typeof s[0].onExtraSubtitlesTrackSelected === 'function');
    return memo && memo[0];
  };

  // The subtitle in use, in one text: « i » for one inside the video, « x » for any other, and its id. Empty for none.
  function inUse() {
    const { state } = video() || { state: {} };
    if (state.selectedExtraSubtitlesTrackId != null) return 'x' + state.selectedExtraSubtitlesTrackId;
    if (state.selectedSubtitlesTrackId != null) return 'i' + state.selectedSubtitlesTrackId;
    return '';
  }
  // The menu has those the add-ons list, the player those it already knows.
  function listed() {
    const m = menu(), v = video(), tracks = new Map();
    for (const track of [...(v && v.state.extraSubtitlesTracks || []), ...(m && m.extraSubtitlesTracks || [])]) tracks.set('x' + track.id, track);
    return tracks;
  }
  const inside = () => (video() && video().state.subtitlesTracks) || [];

  // As a click in Stremio's menu, which also keeps it from choosing another by itself.
  function choose(key) {
    const m = menu();
    const track = key[0] === 'i' ? inside().find(t => 'i' + t.id === key) : listed().get(key);
    if (!m || (key && !track)) return false;
    if (key[0] === 'i') m.onSubtitlesTrackSelected(track);
    else m.onExtraSubtitlesTrackSelected(track || null);
    return true;
  }

  // Gives the key of the subtitle once Stremio shows it, or null. Either one of the list, or a new `file` with its contents.
  async function show(my, key, file, data) {
    if (key && inUse() === key) {
      // Stremio keeps one chosen that did not load, and passes over a second click on it. The lines it has ready show that it did load.
      if (key[0] === 'i' || (video().state.extraSubtitlesPreview || []).length) return key;
      choose('');
    }
    const v = video();
    let loaded = null, taken = false, away = 0;
    const is = track => !!track && 'x' + track.id === key;
    const onAdded = track => { if (track.local && track.filename === file) key = 'x' + track.id; };
    const onLoaded = track => { if (is(track)) loaded = taken = true; };
    const onError = error => { if (error && is(error.track)) loaded = false; };
    const listen = [['extraSubtitlesTrackAdded', onAdded], ['extraSubtitlesTrackLoaded', onLoaded], ['error', onError]];
    listen.forEach(([name, f]) => v.events.on(name, f));
    try {
      if (file) v.addLocalSubtitles(file, data);
      else if (!choose(key)) return null;
      const there = () => key && inUse() === key && (taken = true) && (loaded || key[0] === 'i');
      // Stremio had it in use, and now another: they chose that meanwhile. Not at the first sight, as below.
      const left = () => taken && loaded !== false && inUse() !== key && !!video() && video().state.stream === v.state.stream;
      const known = () => loaded === false || there() || (away = left() ? away + 1 : 0) > 10;
      if (!await until(known, LOAD_MS) && away) await until(known, 1000);
      if (there()) return key;
      if (away > 10 && my === job) back();
      return null;
    } finally {
      listen.forEach(([name, f]) => v.events.off(name, f));
    }
  }

  // ---- What a subtitle says ----

  // For a file that is not UTF-8, by its language, as Stremio does.
  const OLD = { 'windows-1250': 'pol cze ces slo slk hun hrv slv rum ron bos alb sqi pl cs sk hu hr sl ro bs sq', 'windows-1251': 'rus ukr bul srp mac mkd bel ru uk bg sr mk be',
    'windows-1253': 'gre ell el', 'windows-1254': 'tur tr', 'windows-1255': 'heb he', 'windows-1256': 'ara per fas ar fa', 'windows-1257': 'est lav lit et lv lt',
    'windows-1258': 'vie vi', 'windows-874': 'tha th', gb18030: 'chi zho zh', shift_jis: 'jpn ja', 'euc-kr': 'kor ko' };
  function decode(bytes, lang) {
    const as = (name, fatal) => new TextDecoder(name, { fatal }).decode(bytes);
    if (bytes[0] === 0xFF && bytes[1] === 0xFE) return as('utf-16le', false);
    if (bytes[0] === 0xFE && bytes[1] === 0xFF) return as('utf-16be', false);
    try { return as('utf-8', true); } catch (e) {}
    return as(Object.keys(OLD).find(name => OLD[name].split(' ').includes(lang)) || 'windows-1252', false);
  }
  // Two copies of one file are the same text after this. It also leaves no long runs of blanks: on those, a search in the text
  // (Stremio's or ours) can take minutes, and the text may come from someone who wants that.
  const tidy = text => text.replace(/^﻿/, '').split(/\r\n|\r|\n/).map(line => line.trimEnd()).join('\n').replace(/\n{3,}/g, '\n\n').trim();
  function format(text) {
    if (text.includes('\0')) return null;
    if (/^[ \t]*\[(Script Info|V4\+? Styles|Events)\]/im.test(text)) return /^[ \t]*Dialogue[ \t]*:[^,\n]*(,[ \t]*\d+:\d{2}:\d{2}[.:]\d+[ \t]*){2},/im.test(text) ? 'ass' : null;
    if (!/^[ \t]*(\d+:)?\d{1,2}:\d{2}[,.]\d{1,3}[ \t]*-->[ \t]*(\d+:)?\d{1,2}:\d{2}[,.]\d{1,3}(?!\S)/m.test(text)) return null;
    return /^WEBVTT(\s|$)/.test(text) ? 'vtt' : 'srt';
  }
  const bytes = text => new TextEncoder().encode(text);
  async function sha256(text) {
    const hash = await crypto.subtle.digest('SHA-256', bytes(text));
    return [...new Uint8Array(hash)].map(b => b.toString(16).padStart(2, '0')).join('');
  }

  // Only ever from this person's own list. Stremio's server gives every format as VTT, so for ASS the original comes first.
  async function* texts(track) {
    if (track.buffer) return yield tidy(decode(new Uint8Array(track.buffer), track.lang));
    for (const url of track.ass ? [track.fallbackUrl, track.url] : [track.url, track.fallbackUrl]) try {
      if (!url) continue;
      const answer = await fetch(url, { signal: AbortSignal.timeout(FETCH_MS) });
      if (answer.ok) yield tidy(decode(new Uint8Array(await answer.arrayBuffer()), track.lang));
    } catch (e) {}
  }

  // An address is never told to anybody: it may hold the key of an account. Not even as a hash, which lets others try keys.
  const clean = text => {
    const plain = typeof text === 'string' ? text.replace(/\p{Cc}/gu, '').trim() : '';
    return /(\/|%(25)*2f){2}/i.test(plain) ? '' : plain;
  };
  // A few digits to find it in the list of someone with the same add-on.
  async function itemHash(track) {
    const parts = [track.origin, track.addonSubtitleId, track.lang].map(clean);
    return parts.every(Boolean) ? (await sha256(parts.join('\n'))).slice(0, 4) : undefined;
  }
  const title = track => ([track.filename, track.label, track.addonTransportUrl && track.origin].map(clean).find(Boolean) || '').replace(/\.(srt|vtt|ass|ssa|sub|txt)$/i, '').slice(0, 80);
  const language = track => track.local ? '' : clean(track.lang).slice(0, 20);

  // For people: « Español · Pirates.2003.BluRay ».
  function label(s) {
    let lang = s.lang;
    try { lang = new Intl.DisplayNames([W.version.split('/')[1]], { type: 'language' }).of(lang); } catch (e) {}
    return [lang, s.name !== s.lang && s.name].filter(Boolean).join(' · ') || '?';
  }

  // ---- Sharing ours ----

  let offered = null; // what we shared last, until the program says that the room has it
  async function share() {
    const key = inUse(), v = video();
    if (!key) return toast(T("Choisis d'abord un sous-titre dans Stremio."));
    const what = { type: 'subtitle-share', video: P.sharedHash(), length: W.duration() };
    const stream = v.state.stream;
    if (key[0] === 'i') {
      const tracks = inside(), at = tracks.findIndex(t => 'i' + t.id === key);
      if (at < 0) return toast(reason('player'));
      Object.assign(what, { kind: 'track', name: title(tracks[at]), lang: language(tracks[at]), at, of: tracks.length });
    } else {
      const track = listed().get(key);
      let text = null;
      if (track) for await (const t of texts(track)) if (format(t)) { text = t; break; }
      if (text == null) return toast(reason('format'));
      if (bytes(text).length > MAX_BYTES) return toast(reason('big'));
      Object.assign(what, { kind: 'text', name: title(track), lang: language(track), itemHash: await itemHash(track), textHash: await sha256(text), text });
    }
    offered = { stream, key };
    toNode(what);
  }

  // ---- The room's ----

  let job = null;    // the last subtitle shared, as the program told it, and how far we are with it
  let busy = false;
  let given = null;  // the last one chosen here for the room: { stream, key }
  let own = null;    // what this person had before that, for the way back: { stream, key }

  // Every private film goes by the same name, so there the length has to be the same too.
  const fits = () => P.ready() && P.sharedHash() === job.video &&
    (!job.video.startsWith('#/player/other/') || Math.abs(W.duration() - job.length) <= SAME_LENGTH_MS);

  W.subtitle = msg => {
    if (msg.type === 'subtitle') return take(msg);
    if (!job || msg.id !== job.id) return;
    if (msg.type === 'subtitle-text') job.text = msg.text;
    else if (msg.type === 'subtitle-lost') job.lost = true;
    else if (msg.type === 'subtitle-got') tell(msg);
  };

  function take(msg) {
    if (job && job.id === msg.id) {
      // The program had lost us for a moment, and with that perhaps our question.
      if (job.asking) toNode({ type: 'subtitle-need', id: job.id });
      return;
    }
    job = { ...msg, told: new Map(), away: 0 };
    if (msg.mine && offered) {
      Object.assign(job, offered);
      given = own = offered;
      offered = null;
      toast(T('Sous-titre partagé avec le salon.'));
    }
    P.redraw();
  }

  setInterval(() => {
    if (!job || busy || P.gone() || !fits()) return;
    const v = video(), stream = v && v.state.stream;
    if (!stream) return;
    if (job.stream !== stream) {
      job.stream = stream;
      job.key = null;
      if (job.back) return;
      busy = true;
      apply(job, stream).catch(e => P.debug('subtitle: ' + e)).finally(() => { busy = false; });
    } else if (job.key && !job.back) {
      // Another one chosen in Stremio's menu is the way back too. Not at the first sight: Stremio changes in steps.
      job.away = inUse() === job.key ? 0 : job.away + 1;
      if (job.away >= 3) back();
    }
  }, TICK_MS);

  async function apply(my, stream) {
    const still = () => my === job && !my.back && !P.gone() && !!video() && video().state.stream === stream;
    let before = null;
    const got = await (my.kind === 'track' ? fromVideo : fromList)(my, still, () => {
      if (before != null) return;
      before = inUse();
      if (!given || given.stream !== stream || given.key !== before) own = { stream, key: before };
    }, stream);
    if (!got || !still()) {
      // Another film, or none: from the start when this one is back. Or they went back to their own.
      my.stream = null;
      return;
    }
    Object.assign(my, { key: got.key, why: got.why });
    if (got.key) given = { stream, key: got.key };
    // What did not load may have taken the place of what they had.
    else if (before != null && inUse() !== before) choose(before);
    toNode({ type: 'subtitle-done', id: my.id, how: got.how, why: got.why, text: got.text });
    if (!my.mine || my.why) notice(my, before === got.key);
    P.redraw();
  }

  const no = why => ({ how: 'no', why });
  const listing = () => Date.now() < P.readyAt() + ADDONS_MS;

  async function fromVideo(my, still, remember) {
    const like = track => title(track) === my.name && language(track) === my.lang;
    for (;;) {
      if (!still()) return null;
      const tracks = inside(), all = tracks.filter(like);
      const track = tracks.length === my.of && all.includes(tracks[my.at]) ? tracks[my.at] : all.length === 1 ? all[0] : null;
      if (track) {
        remember();
        const key = await show(my, 'i' + track.id);
        return key ? { how: 'inside', key } : no('player');
      }
      if (!listing()) return no('inside');
      await sleep(TICK_MS);
    }
  }

  const received = new WeakMap(); // for each film, how many files Stremio got from here
  const hashes = new WeakMap();   // of the files Stremio has, by their contents: each is read once
  async function fromList(my, still, remember, stream) {
    const same = async track => {
      const { buffer } = track;
      if (hashes.has(buffer) && hashes.get(buffer) !== my.textHash) return;
      for await (const text of texts(track)) {
        const hash = await sha256(text);
        if (buffer) hashes.set(buffer, hash);
        if (hash === my.textHash) return text;
      }
    };
    // First each one's own list, as the user asked. The hash only says where to look, or else the name. The contents decide.
    const like = async track => my.itemHash ? await itemHash(track) === my.itemHash : title(track) === my.name && language(track) === my.lang;
    const seen = new Set();
    for (;;) {
      const files = [], items = [];
      for (const [key, track] of listed()) {
        if (seen.has(key)) continue;
        seen.add(key);
        if (track.buffer) files.push({ key, track });
        else if (items.length < CANDIDATES && await like(track)) items.push({ key, track, contents: same(track) });
      }
      // The add-ons are asked at once, and files read one by one: those can be many.
      for (const { key, track, contents = same(track) } of [...files, ...items]) {
        const text = await contents;
        if (text === undefined) continue;
        if (!still()) return null;
        remember();
        if (await show(my, key)) return { how: track.buffer ? 'file' : 'list', key, text };
      }
      if (!still()) return null;
      if (!listing()) break;
      await sleep(TICK_MS);
    }

    const count = received.get(stream) || 0;
    if (count >= MAX_FILES) return no('player');
    if (my.text == null) {
      my.lost = false;
      my.asking = true;
      toNode({ type: 'subtitle-need', id: my.id });
      await until(() => my.text != null || my.lost || !still(), Infinity);
      my.asking = false;
      if (!still()) return null;
      if (my.text == null) return no('lost');
    }
    // It comes from someone else's computer.
    const text = String(my.text), kind = text.length <= MAX_BYTES && tidy(text) === text && format(text);
    if (!kind || await sha256(text) !== my.textHash) {
      my.text = null;
      return no('format');
    }
    if (!still()) return null;
    remember();
    received.set(stream, count + 1);
    const file = (my.name.replace(/[\\/]/g, ' ') || 'subtitle') + '.' + kind;
    const key = await show(my, null, file, bytes(text).buffer);
    return key ? { how: 'file', key } : no('player');
  }

  // Theirs again, until someone shares anew or they ask for the room's.
  function back() {
    if (!job || job.back) return;
    job.back = true;
    toNode({ type: 'subtitle-back', id: job.id });
    P.redraw();
  }
  function backToOwn() {
    const v = video();
    if (own && v && own.stream === v.state.stream && !choose(own.key)) choose('');
    back();
  }
  function again() {
    Object.assign(job, { back: false, stream: null, why: null });
  }

  // ---- What people see ----

  const reason = why => T(({
    big: 'Ce sous-titre est trop gros pour être partagé.',
    format: "Ce sous-titre n'a pas pu être lu.",
    lost: "Plus personne dans le salon ne peut l'envoyer.",
    inside: 'Il se trouve dans la vidéo elle-même, et vos deux copies du film sont différentes.',
    silent: 'Son programme ne connaît pas les sous-titres partagés.',
  })[why] || "Stremio ne l'a pas accepté.");
  const failed = s => T("Le sous-titre de {0} n'a pas pu être utilisé.", s.by) + ' ' + reason(s.why);

  function notice(my, already) {
    const old = document.getElementById('wt-subtitle');
    if (old) old.remove();
    if (my.why) return toast(failed(my), 8000);
    if (already) return toast(T('{0} a partagé un sous-titre : tu as déjà le même.', my.by));
    // Above Stremio's bar and the subtitle itself, which people want to read now.
    const box = make('div'), style = 'font: 14px/1.4 PlusJakartaSans, "Segoe UI", system-ui, sans-serif; color: #fff;';
    box.id = 'wt-subtitle';
    box.style.cssText = style + 'position: fixed; right: 20px; bottom: 200px; z-index: 2147483647; max-width: 340px; padding: 14px 16px; border-radius: 16px; background: rgba(15,13,32,.92); border: 1px solid rgba(255,255,255,.1); overflow-wrap: anywhere;';
    box.append(make('div', null, T('{0} a partagé un sous-titre : {1}', my.by, label(my))));
    if (my.length > 0 && Math.abs(W.duration() - my.length) > SAME_LENGTH_MS) {
      const off = make('div', null, T("Ta copie du film n'a pas la même durée : il peut être décalé."));
      off.style.cssText = 'margin-top: 6px; font-size: 12px; color: rgba(255,255,255,.65);';
      box.append(off);
    }
    const b = make('button', null, T('Revenir au mien'));
    b.style.cssText = style + 'margin-top: 10px; padding: 8px 16px; border-radius: 999px; border: 0; background: rgba(255,255,255,.14); cursor: pointer;';
    b.onclick = e => { e.stopPropagation(); box.remove(); if (my === job) backToOwn(); };
    box.append(b);
    document.body.appendChild(box);
    setTimeout(() => box.remove(), 15000);
  }

  // Whoever shared hears once from each person how it went.
  const have = new Set();
  function tell({ from, how, why }) {
    const good = how !== 'no' && how !== 'silent';
    if (job.told.get(from) === good) return;
    job.told.set(from, good);
    if (!good) return toast(T("{0} n'a pas pu utiliser ton sous-titre.", from) + ' ' + reason(how === 'silent' ? how : why), 8000);
    if (!have.size) setTimeout(() => { toast(T('{0} : même sous-titre que toi', [...have].join(', '))); have.clear(); }, 1000);
    have.add(from);
  }

  // The part of the panel, while a film is open.
  W.subtitles = () => {
    const box = P.section('captions', T('Sous-titres')), here = !!job && fits();
    if (here) {
      box.append(make('div', 'wt-hint', job.mine ? T('Le salon utilise ton sous-titre : {0}', label(job)) : T('{0} a partagé un sous-titre : {1}', job.by, label(job))));
      if (job.why) box.append(make('div', 'wt-msg err', failed(job)));
      if (!job.mine && job.key && !job.back && own && own.key !== job.key) box.append(P.button('x', T('Revenir au mien'), '', backToOwn));
      if (!job.mine && (job.back || job.why)) box.append(P.button('captions', T('Utiliser celui de {0}', job.by), '', again));
    }
    box.append(P.button('users', T('Utiliser mon sous-titre pour tout le monde'), '', async b => {
      b.disabled = true;
      await share().catch(e => { P.debug('subtitle: ' + e); toast(reason('player')); });
      b.disabled = false;
    }));
    return box;
  };
})();
