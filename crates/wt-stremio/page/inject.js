// Copyright (c) 2026 ilyasb2, MIT licence (see LICENSE): src/Stremio/inject.js of Stremio Watch Together (its address is in NOTICE), at
// c29683a0f59e3093c366e18e7eb4a428c68357a9.
// Changed for the Stremio app from Flathub. Every change has a comment that starts with "stremiowt-rs:".
//
// Script injecté dans l'interface de Stremio : Stremio 4 (app.strem.io, Qt) ou Stremio 5 (web.stremio.com, WebView2).
// Il observe les commandes que l'interface envoie à mpv (qt.webChannelTransport sous Stremio 4,
// chrome.webview.postMessage sous Stremio 5) pour détecter pause / lecture / déplacement, et applique ceux reçus des autres.
(() => {
  const VERSION = '__WT_VERSION__';
  if (window.__wt) return;
  const W = (window.__wt = { version: VERSION });
  const I18N = __WT_I18N__;
  const T = (s, ...a) => (I18N[s] || s).replace(/\{(\d)\}/g, (_, i) => a[i]);
  const LOAD_QUIET_MS = 1500;
  const SEEK_EPS_FORCED = 1000;
  const SEEK_EPS_SYNC = 2500;
  const SEEK_EPS_EXACT = 300;
  // stremiowt-rs: two of our own programs stay closer than that (docs/adr/stay-close.md). A film that stands is lined up from the first
  // on. One that plays gets there with its speed: from the second on, in so many ms, by so much at the most.
  const STANDING_EPS = 50;
  const PLAYING_EPS = 40; // two guests, one on each side of the host, are twice as far from each other
  const CLOSE_MS = 10000;
  const CLOSE_MOST = 0.05;
  let clockHost = null, me = null, serial = Date.now() * 1000, action = null;
  // `start`: this film stands only here, and is at `time` when it goes on at `at`. Until then the room is as far before that place.
  let preparing = null, start = null, measuring = null, trend = 0, lastHold = -Infinity;
  const CROSSING_MS = 1500; // at first it does nothing at all: most likely the two crossed on their way (docs/adr/own-action-counts.md)
  const PICTURE_MS = 100; // the longest that a picture stays, in a film that plays

  let applying = false;
  let loading = false;
  let readyAt = 0;
  let pending = null;
  let remoteOpenKey = null;
  let reopened = null; // stremiowt-rs: the film this page was loaded with, until Stremio has opened it again or the person goes elsewhere
  let lastOpen = { key: null, at: 0 };
  let wasFollowing = false;
  const REOPEN_GUARD_MS = 10000;
  let adminLock = false;
  let lastLockToast = 0;
  const BUFFER_REPORT_MS = 800;
  let bufSince = 0, bufReported = false, bufReportedAt = 0, bufStall = false;
  let bufJump = false; // stremiowt-rs: it loads because of a jump
  let waiting = false;
  let waitText = '', waitSince = 0, waitTimer = null; // stremiowt-rs: see `showWaitBanner`
  let held = false; // stremiowt-rs: the film stands still because we paused it for someone, see `W.quiet`
  let gone = false; // stremiowt-rs: the program is gone, see `W.quiet`
  let acted = -Infinity; // stremiowt-rs: when the person last did something that the others were told, by `steady`
  let stood = null; // stremiowt-rs: where the film was last lined up in a pause
  // Coupure en pleine lecture alors que les autres nous attendent : on reste en pause le temps de faire une réserve
  // de vidéo d'avance, qui grandit si les coupures se répètent (connexion plus lente que la vidéo). Sans réserve,
  // on repartait avec une seconde d'avance et on recoupait aussitôt : tout le salon s'arrêtait toutes les 2 secondes.
  const FILL_MARGINS = [3000, 8000, 15000, 30000];
  const STALL_MEMORY_MS = 5 * 60000;
  const WAIT_HINT_MS = 30000; // stremiowt-rs
  let stalls = [];        // moments des coupures récentes
  let waitedFor = false;  // l'hôte attend notre chargement
  let fill = null;        // réserve en cours : { margin, since, best, grewAt, sent, sentAt }
  let roomSize = -1;      // inconnue tant que l'appli n'a pas envoyé le statut du salon
  const WATCHED_RATIO = 0.85; // film considéré comme vu à 85 % (le générique de fin n'est pas compté)
  let watchedKey = null;
  // Dernier épisode chargé dans ce lecteur : sous Stremio Web, un nouvel essai de lecture du même épisode
  // (par exemple après une erreur de décodage) ne doit pas être renvoyé aux autres comme une nouvelle ouverture.
  let loadedKey = null;
  // stremiowt-rs: the address changes before the player loads its film. Until then the player still talks about the film before, and the
  // room heard the next episode's address with the last one's time.
  const isNextFilm = () => V5 && !WEB && loadedKey !== null && loadedKey !== videoKey(location.hash);

  // stremiowt-rs: the app shows the same page, but through its own server on 127.0.0.1.
  const FLATHUB = location.host === '127.0.0.1:11470' && location.pathname === '/proxy/d=https%3A%2F%2Fweb.stremio.com/';
  const V5 = FLATHUB || /(^|\.)stremio\.com$/.test(location.hostname);
  // Stremio Web dans un navigateur (Mac) : même interface que Stremio 5, mais la vidéo est un <video> HTML.
  const WEB = V5 && !(window.chrome && window.chrome.webview);
  W.shell = WEB ? 'web' : V5 ? 5 : 4;
  // Stremio Web sous Linux : Chromium affirme lire le HEVC (h265) mais n'y arrive souvent pas (erreur de décodage).
  // On répond « non » pour le HEVC : le serveur de Stremio convertit alors la vidéo en H.264, lisible partout.
  if (WEB && /Linux/.test(navigator.userAgent) && !/Android/.test(navigator.userAgent) && !window.__wtNoHevc) {
    window.__wtNoHevc = true;
    const hevc = t => /hev1|hvc1|hevc|h265/i.test(t || '');
    const isType = MediaSource.isTypeSupported.bind(MediaSource);
    MediaSource.isTypeSupported = t => hevc(t) ? false : isType(t);
    const canPlay = HTMLMediaElement.prototype.canPlayType;
    HTMLMediaElement.prototype.canPlayType = function (t) { return hevc(t) ? '' : canPlay.call(this, t); };
    const mc = navigator.mediaCapabilities;
    if (mc && mc.decodingInfo) {
      const info = mc.decodingInfo.bind(mc);
      mc.decodingInfo = c => c && c.video && hevc(c.video.contentType) ? Promise.resolve({ supported: false, smooth: false, powerEfficient: false }) : info(c);
    }
  }
  // Script arrivé après le chargement de la page : sous Stremio 5 l'interface a déjà gardé sa propre
  // référence à postMessage, nos espions ne verraient rien. Le programme recharge alors la page.
  W.needsReload = V5 && !WEB && document.readyState !== 'loading';
  const now = () => Date.now();
  // stremiowt-rs: nobody sets this clock, so it tells how long something takes. The program tells the time of day at which something was said.
  const steady = () => performance.now(), saidAt = msg => steady() - (now() - msg.receivedAt);
  // stremiowt-rs: said by the host less than so long after what the person did here last.
  const early = (msg, ms) => msg.type === 'sync' && saidAt(msg) < acted + ms;
  const toNode = m => { if (gone) return; try { window.__wtSend(JSON.stringify(m)); } catch (e) {} };
  const debug = text => toNode({ type: 'debug', text: String(text).slice(0, 500) });
  // "#/player/series/tt0121955/tt0121955:18:1/<source>" → "#/player/series/tt0121955/tt0121955:18:1" :
  // on compare l'épisode, pas la source (le lien complet peut différer d'un PC à l'autre).
  // Stremio 5 : "#/player/<flux>/<addon flux>/<addon fiche>/<type>/<id>/<épisode>", ramené à la forme de Stremio 4
  // pour que les deux versions (et les anciennes versions de StremioWT) parlent du même épisode.
  const TYPES = ['movie', 'series', 'channel', 'tv', 'other'];
  const dec = s => { try { return decodeURIComponent(s || ''); } catch (e) { return s || ''; } };
  // « ?forceTranscoding » (vidéo convertie par le serveur, voir plus bas) : même épisode, même source.
  const noQuery = h => (h || '').split('?')[0];
  const videoKey = h => {
    const p = noQuery(h).split('/');
    if (p[1] !== 'player' || TYPES.includes(p[2]) || p.length < 3) return p.slice(0, 5).join('/');
    return p.length >= 8 && TYPES.includes(dec(p[5])) ? ['#', 'player', dec(p[5]), dec(p[6]), dec(p[7])].join('/') : '#/player/other/' + (p[2] || '').slice(0, 24);
  };
  const sameVideo = (a, b) => videoKey(a) === videoKey(b);
  const device = () => WEB ? html5.device() : V5 ? mpv.device() : (() => { try { return angular.element(document.body).injector().get('player').device || null; } catch (e) { return null; } })();
  const inPlayer = () => location.hash.indexOf('#/player/') === 0;
  if (inPlayer()) reopened = videoKey(location.hash);
  const isReady = d => !!d && d.length > 0;
  const fmt = ms => { const s = Math.max(0, Math.round(ms / 1000)), h = Math.floor(s / 3600), m = Math.floor(s / 60) % 60, x = s % 60;
    return (h ? h + ':' + String(m).padStart(2, '0') : m) + ':' + String(x).padStart(2, '0'); };

  // Source « privée » : un lien direct (Real-Debrid, autre debrid…) au lieu d'un torrent lu par le serveur
  // local de Stremio (127.0.0.1:11470). Son lien (lié au compte, souvent avec la clé) n'est jamais partagé :
  // les autres ne reçoivent que l'épisode et choisissent leur propre source.
  let privateSource = false;
  const isLocalUrl = u => /^https?:\/\/(127\.0\.0\.1|localhost)(:\d+)?\//i.test(u || '');
  const sharedHash = () => V5 ? (privateSource && videoKey(location.hash).split('/')[2] === 'other' ? '#/player/other/prive' : videoKey(location.hash))
    : !privateSource ? location.hash
    : location.hash.split('/')[2] === 'other' ? '#/player/other/prive' : videoKey(location.hash);
  // Sous Stremio 5, le lien complet (avec la source) voyage à part : seul un autre Stremio 5 sait l'ouvrir.
  const ids = () => V5 && !privateSource && inPlayer() ? { hash: sharedHash(), v5: noQuery(location.hash) } : { hash: sharedHash() };
  const hasSource = h => !!((h || '').split('/')[5]);
  // stremiowt-rs: only the player's address, and only with the episode that it came with. Else anybody in the room could open any page
  // of Stremio here, such as the one that installs an addon.
  const isSource = msg => typeof msg.v5 === 'string' && msg.v5.startsWith('#/player/') && videoKey(msg.v5) === msg.hash;
  const sourceFor = msg => V5 ? (isSource(msg) ? msg.v5 : null) : (hasSource(msg.hash) ? msg.hash : null);
  let choosingSource = false;
  function showChooseSource(who) {
    choosingSource = true;
    showBanner(T('{0} utilise une source privée (Real-Debrid…) : choisis ta propre source pour cet épisode', who || T("L'hôte")));
  }

  // Torrent lu, pour l'alerte de téléchargement trop lent (l'appli lit sa vitesse sur le serveur local de Stremio).
  // Dans le lien du lecteur (Stremio 4 et 5) ; sinon dans l'adresse de la page, où Stremio 5 / Web range la
  // source compressée (zlib + base64) : Stremio Web lit une vidéo convertie, sans le torrent dans son lien.
  async function reportTorrent(src) {
    let hash = null, idx = 0;
    const m = /\/([0-9a-f]{40})\/(\d+)/i.exec(src || '');
    if (m) { hash = m[1].toLowerCase(); idx = +m[2]; }
    else if (V5) try {
      let b64 = dec(location.hash.split('/')[2] || '').replace(/-/g, '+').replace(/_/g, '/');
      b64 += '='.repeat((4 - b64.length % 4) % 4);
      const bytes = Uint8Array.from(atob(b64), c => c.charCodeAt(0));
      const stream = JSON.parse(await new Response(new Blob([bytes]).stream().pipeThrough(new DecompressionStream('deflate'))).text());
      if (stream && /^[0-9a-f]{40}$/i.test(stream.infoHash || '')) { hash = stream.infoHash.toLowerCase(); idx = stream.fileIdx || 0; }
    } catch (e) {}
    toNode({ type: 'torrent', hash, idx });
  }
  W.duration = () => { const d = device(); return (d && d.length) || 0; };

  W.state = () => {
    const d = device();
    if (!inPlayer() || !isReady(d) || loading || isNextFilm()) return null;
    // stremiowt-rs: `d.now` and `start`
    const room = start ? { paused: false, time: Math.max(0, start.time + steady() - start.at) } : { paused: !!d.paused, time: d.now || d.time || 0 };
    return Object.assign(ids(), room, { length: d.length || 0 });
  };

  function onOut(m) {
    if (!m || m.type !== 6 || !Array.isArray(m.args)) return;
    const ev = m.args[0], args = m.args[1] || [];
    if (ev === 'mpv-set-prop') mpv.person(args[0], args[1]); // stremiowt-rs: also once we are gone, see `isOurs`
    if (gone) return;
    if (ev === 'mpv-command' && args[0] === 'loadfile') {
      const h = location.hash;
      // Stremio Web : en quittant le lecteur, la vidéo vidée déclenche aussi un « chargement ». Ce n'est pas une
      // ouverture : la traiter comme telle effaçait l'ouverture demandée par un autre (on restait à l'accueil).
      if (!inPlayer()) return;
      // Stremio Web relance parfois le chargement du même épisode (autre format, nouvel essai) : rien de nouveau
      // à partager, et un lien vide ne veut pas dire « source privée ».
      if (WEB && loadedKey === videoKey(h) && inPlayer()) { debug('nouvel essai de lecture de ' + videoKey(h) + ' (non partagé)'); loading = true; readyAt = 0; return; }
      const place = preparing; // stremiowt-rs: the host still waits to hear from us, also if this is the same film once more
      cancelStart(false);
      if (place) preparing = linedUp(place);
      action = null;
      loading = true; readyAt = 0; held = false;
      stood = null; // stremiowt-rs
      loadedKey = videoKey(h);
      privateSource = !!args[1] && !isLocalUrl(args[1]) && !(WEB && /^blob:/.test(args[1] || ''));
      reportTorrent(args[1]);
      if (V5) mpv.reset();
      if (choosingSource) { choosingSource = false; hideBanner(); }
      // stremiowt-rs: after a reload Stremio opens the film again by itself. The person chose it before, maybe in the room they have
      // just left, so it is no « open » for the room of now: that one is asked where it is.
      wasFollowing = videoKey(h) === reopened || (remoteOpenKey !== null && videoKey(h) === remoteOpenKey);
      reopened = null;
      debug('chargement de ' + videoKey(h) + (wasFollowing ? ' (lancé par un autre)' : '') + (privateSource ? ' · source privée, lien non partagé' : ''));
      remoteOpenKey = null;
      watchedKey = null;
      if (!applying && !wasFollowing) { if (adminLock) blocked(); else toNode(Object.assign({ type: 'open', private: privateSource }, ids())); }
      return;
    }
    if (ev !== 'mpv-set-prop' || applying || loading || !inPlayer() || isNextFilm()) return;
    if (args[0] !== 'pause' && args[0] !== 'time-pos') return;
    stood = null; // stremiowt-rs
    if (adminLock) return blocked();
    cancelStart(args[0] !== 'pause');
    acted = steady();
    const number = {};
    if (clockHost !== null && me !== clockHost) number.rsClock = action = ++serial;
    if (args[0] === 'pause') held = false;
    const d = device();
    if (args[0] === 'pause') toNode(Object.assign({ type: args[1] ? 'pause' : 'play', time: (d && d.time) || 0 }, ids(), number));
    else toNode(Object.assign({ type: 'seek', time: args[1] * 1000, paused: !!(d && d.paused) }, ids(), number));
  }

  let resyncTimer = null;
  function blocked() {
    if (now() - lastLockToast > 3000) { lastLockToast = now(); toast(T("Mode hébergeur admin : seul l'hôte contrôle la lecture")); }
    debug('action locale bloquée (mode admin)');
    askWhere();
  }
  function askWhere() {
    clearTimeout(resyncTimer);
    resyncTimer = setTimeout(() => toNode({ type: 'need-sync' }), 400);
  }
  // stremiowt-rs: what the person did just before may already have been refused, and nobody tells this page.
  function lock(on) {
    if (on && !adminLock && (clockHost !== null ? action !== null : steady() < acted + CROSSING_MS)) { action = null; acted = -Infinity; askWhere(); }
    adminLock = on;
  }

  // Lecteur de Stremio 5 : son état arrive en messages « mpv-prop-change » ; on le pilote avec les mêmes
  // commandes que l'interface, envoyées en texte JSON (le seul format accepté par le shell).
  const mpv = (() => {
    let props = {}, ready = false, post = null;
    const send = (ev, args) => { if (post) post(JSON.stringify({ id: 0, type: 6, args: [ev, args] })); };
    // stremiowt-rs: how far the film is loaded. After a jump mpv's last word on it is still about the old place. The next one is about
    // the new one, and comes within 0.25 s, even before the jump is over. None comes if nothing more is being loaded: then the old one holds.
    let loadedTo = null, ofOldPlace = false, movedAt = -Infinity;
    const OLD_PLACE_MS = 500;
    const jumped = () => { ofOldPlace = true; movedAt = now(); };
    const onLoaded = (name, data) => {
      if (name === 'seeking') { if (data) jumped(); else if (movedAt !== -Infinity) movedAt = now(); }
      if (name === 'demuxer-cache-time' && typeof data === 'number') { loadedTo = data; ofOldPlace = false; }
    };
    const onIn = data => {
      let m = data; try { if (typeof m === 'string') m = JSON.parse(m); } catch (e) { return; }
      const a = m && m.args; if (!Array.isArray(a)) return;
      if (a[0] === 'mpv-prop-change' && a[1]) {
        props[a[1].name] = a[1].data;
        onLoaded(a[1].name, a[1].data);
        // stremiowt-rs
        if (['time-pos', 'pause', 'seeking', 'paused-for-cache'].includes(a[1].name)) moved = steady();
        check();
      } else if (a[0] === 'mpv-event-video-ready' && a[1]) ready = !!a[1].ready;
      else if (a[0] === 'mpv-event-ended') ownSpeed(); // stremiowt-rs
    };
    // stremiowt-rs: this app never sends « mpv-event-video-ready », so a film that played counted as loading for ever and the
    // room waited for it. It is ready once mpv knows its length and its position.
    const isLoaded = () => ready || (FLATHUB && props.duration > 0 && typeof props['time-pos'] === 'number');
    // stremiowt-rs: `speed` is the person's, the last one that Stremio asked for. While a small gap is closed the film plays at one of
    // ours, until `until`, and comes closer by `closing` ms in each. `host` is where the host's film was when it last said so. `moved` is
    // when mpv last said where ours is, or that it goes on. All by `steady`.
    let speed = 1, until = 0, closing = 0, host = null, moved = 0;
    // mpv answers later, and may leave out a speed that did not last, so its answers do not tell whose one is. The number does: all that
    // Stremio offers are multiples of 0.25, and ours, up to 5 % beside one, never is. On its way it may lose a digit.
    const isSame = (a, b) => Math.abs(a - b) < 0.0005;
    const isOurs = v => closing !== 0 && !isSame(v, speed) && !isSame(v, Math.round(v * 4) / 4);
    const setSpeed = v => send('mpv-set-prop', ['speed', v]);
    const ownSpeed = () => { if (until) { until = 0; setSpeed(speed); } };
    // mpv says something with every picture. If it does not, the page's clock ends the correction.
    const check = () => { if (until && (steady() >= until || dev.state !== 3 || !inPlayer())) ownSpeed(); };
    const close = gap => {
      if (until && Math.abs(gap - closing * (until - steady())) <= PLAYING_EPS) return; // on its way
      if (Math.abs(gap) <= PLAYING_EPS || dev.state !== 3) return ownSpeed();
      const most = CLOSE_MOST * speed;
      const v = Math.round((speed + Math.max(-most, Math.min(most, gap / CLOSE_MS))) * 1000) / 1000;
      closing = v - speed;
      until = steady() + gap / closing;
      setSpeed(v);
    };
    // stremiowt-rs: Stremio's own note of where the film is follows the clock only forwards. After a friend's step back it kept the
    // furthest point, and the film went on from there once the person left the room or came back to it another day. So Stremio is
    // told of a step back the way its own player tells it: in whole milliseconds, or its core drops the note without a word.
    const noteBack = time => {
      const args = { time: Math.round(time), duration: Math.round(dev.length), device: 'ShellVideo' };
      Promise.resolve().then(() => window.core.dispatch({ action: 'Player', args: { action: 'Seek', args } }, 'player', location.hash))
        .catch(e => debug('Stremio did not note the step back: ' + (e && e.message || e)));
    };
    const dev = {
      get time() { return (props['time-pos'] || 0) * 1000; },
      // stremiowt-rs: `time` is the last picture's, and the film goes on until the next.
      get now() { return dev.time + (dev.state === 3 ? (props.speed || speed) * Math.min(steady() - moved, PICTURE_MS) : 0); },
      set time(ms) { ownSpeed(); if (ms < dev.time) noteBack(ms); jumped(); moved = steady(); props['time-pos'] = ms / 1000; send('mpv-set-prop', ['time-pos', ms / 1000]); },
      get paused() { return !!props.pause; },
      set paused(v) { ownSpeed(); moved = steady(); props.pause = !!v; send('mpv-set-prop', ['pause', !!v]); },
      get length() { return (props.duration || 0) * 1000; },
      get state() { return !isLoaded() ? 1 : props['paused-for-cache'] || props.seeking ? 2 : props.pause ? 4 : 3; },
      // A short jump can finish between two looks at the player.
      get jumping() { return !!props.seeking || now() - movedAt < 250; },
      // Milliseconds, like the browser's player below. Without a number yet, `updateFill` goes by time.
      get ahead() {
        if (loadedTo === null) return null;
        return props.seeking || (ofOldPlace && now() - movedAt < OLD_PLACE_MS) ? 0 : Math.max(0, loadedTo * 1000 - dev.time);
      },
    };
    return {
      device: () => dev,
      reset: () => { ownSpeed(); host = null; props = {}; ready = false; loadedTo = null; ofOldPlace = false; movedAt = -Infinity; },
      // stremiowt-rs: what follows is ours, up to `install`.
      check,
      quiet: ownSpeed, close,
      person(name, value) {
        if (name === 'speed' && value > 0) { speed = value; until = 0; }
        else if (name === 'pause' || name === 'time-pos') { ownSpeed(); host = null; }
      },
      // `timed` comes from our program: the message says when it was said, not only when it came. An original host's does not, and its
      // way here would look like a gap. The host itself hears no « sync » with it, so it follows nobody. After any other message the
      // film may be somewhere else, and what the host said before is over.
      follow(msg) {
        if (msg.type !== 'sync' || !msg.timed || msg.paused || !Number.isFinite(msg.time)) { host = null; return ownSpeed(); }
        const said = { time: msg.time, at: saidAt(msg) }, before = host || said;
        host = said;
        // By how much its film gained on ours since then, or lost if it is below 0. A person changes the speed by much more than we can
        // make up for, and such a host is not followed. One that is a little slow or fast is, for as long as it lasts.
        const passed = said.at - before.at, gained = said.time - before.time - speed * passed;
        if (Math.abs(gained) > CLOSE_MOST * speed * passed + PLAYING_EPS) return ownSpeed();
        const gap = said.time + speed * (steady() - said.at) - dev.now;
        if (clockHost !== null && speed === 1 && !msg.force && dev.state === 3 && !dev.jumping) {
          const sign = Math.abs(gap) > PLAYING_EPS ? Math.sign(gap) : 0;
          trend = sign && Math.sign(trend) === sign ? trend + sign : sign;
          if (sign && Math.abs(trend) < 3 && Math.abs(gap) <= 2000) return;
          if (Math.abs(gap) > SEEK_EPS_EXACT && Math.abs(gap) <= SEEK_EPS_SYNC && steady() - lastHold >= 60000) {
            if (gap > 0) toNode({ type: 'rs-clock', what: 'gap', time: dev.now });
            else if (-gap > msg.doubt) return hold(-gap); // so much the two clocks may be wrong together
          }
        }
        close(gap);
      },
      install() {
        const wv = window.chrome && window.chrome.webview;
        if (!wv || wv.__wtHooked) return;
        post = wv.postMessage.bind(wv);
        // stremiowt-rs: when a film ends, the app forgets all it was asked to watch, also what the player of the next film asked a
        // moment before. "Next episode" then showed nothing, about every second time. So that is asked again.
        let asked = [];
        const isAsking = m => /"mpv-observe-prop"/.test(m), justNow = a => now() - a.at < 2000;
        wv.postMessage = function (m) {
          try { onOut(typeof m === 'string' ? JSON.parse(m) : m); } catch (e) {}
          if (isAsking(m)) asked = asked.filter(justNow).concat({ at: now(), m });
          return post(m);
        };
        wv.addEventListener('message', e => {
          if (/"mpv-event-ended"/.test(e.data)) { asked.filter(justNow).forEach(a => post(a.m)); asked = []; }
          onIn(e.data);
        });
        // stremiowt-rs: Stremio does not hear of a speed of ours. It would show it as the person's own, and come back to it. `onIn` has
        // heard it before. mpv keeps its speed when the page goes.
        const isAboutOurs = data => {
          if (!/"speed"/.test(data)) return false;
          try { const [ev, prop] = JSON.parse(data).args; return ev === 'mpv-prop-change' && prop.name === 'speed' && isOurs(prop.data); } catch (e) { return false; }
        };
        const listen = wv.addEventListener.bind(wv), unlisten = wv.removeEventListener.bind(wv), told = new WeakMap();
        wv.addEventListener = (type, listener, ...more) => {
          if (type !== 'message' || typeof listener !== 'function') return listen(type, listener, ...more);
          if (!told.has(listener)) told.set(listener, e => { if (!isAboutOurs(e.data)) listener.call(wv, e); });
          return listen(type, told.get(listener), ...more);
        };
        wv.removeEventListener = (type, listener, ...more) => unlisten(type, type === 'message' && told.get(listener) || listener, ...more);
        window.addEventListener('pagehide', () => { cancelStart(true); ownSpeed(); });
        wv.__wtHooked = true;
      },
    };
  })();
  if (V5 && !WEB) mpv.install();

  // Stremio Web : on observe le <video> de la page. Ses évènements sont traduits dans le format des commandes mpv
  // (chargement, pause, déplacement) pour réutiliser la même logique. Nos propres changements déclenchent aussi
  // ces évènements, un peu plus tard : ceux qui suivent de peu une action appliquée par nous sont ignorés.
  const html5 = (() => {
    let video = null, quietUntil = 0;
    // Ce que la synchro vient de demander au lecteur : les événements qui y correspondent sont les nôtres et ne
    // sont pas renvoyés aux autres. Un simple délai ne suffit pas : sous Stremio Web, un saut dans une vidéo
    // convertie arrive souvent plusieurs secondes après (on renvoyait alors notre propre saut, en boucle).
    let wantTime = null, wantPaused = null;
    const OURS_MS = 10000;
    const quiet = () => { quietUntil = now() + 900; };
    const out = (ev, args) => { if (now() >= quietUntil) onOut({ type: 6, args: [ev, args] }); };
    const oursSeek = () => wantTime && now() - wantTime.at < OURS_MS && Math.abs(video.currentTime - wantTime.v) < 1.5;
    const oursPause = () => wantPaused && now() - wantPaused.at < OURS_MS && video.paused === wantPaused.v;
    const dev = {
      get time() { return video ? video.currentTime * 1000 : 0; },
      set time(ms) { if (video) { quiet(); wantTime = { v: ms / 1000, at: now() }; video.currentTime = ms / 1000; } },
      get paused() { return !video || video.paused; },
      set paused(p) { if (!video) return; quiet(); wantPaused = { v: !!p, at: now() }; if (p) video.pause(); else video.play().catch(() => {}); },
      get length() { return video && isFinite(video.duration) ? video.duration * 1000 : 0; },
      get state() { return !video || video.readyState < 1 ? 1 : video.seeking || video.readyState < 3 ? 2 : video.paused ? 4 : 3; },
      get ahead() {
        if (!video) return null;
        const b = video.buffered, t = video.currentTime;
        for (let i = 0; i < b.length; i++) if (b.start(i) <= t + 0.3 && b.end(i) >= t) return (b.end(i) - t) * 1000;
        return 0;
      },
    };
    function attach(v) {
      video = v;
      v.addEventListener('loadstart', () => onOut({ type: 6, args: ['mpv-command', ['loadfile', v.currentSrc || v.src || '']] }));
      // Erreurs de lecture du navigateur (format non pris en charge, décodage…) : visibles dans le journal de l'appli.
      v.addEventListener('error', () => {
        const e = v.error, src = v.currentSrc || v.src || '';
        debug('erreur vidéo du navigateur : ' + (e ? 'code ' + e.code + (e.message ? ' · ' + e.message : '') : 'inconnue') + ' · ' + (isLocalUrl(src) ? 'serveur local ' + src.split('?')[0].split('/').slice(3, 5).join('/') : /^blob:/.test(src) ? 'flux transcodé' : src ? 'lien externe' : 'aucun lien'));
      });
      v.addEventListener('play', () => { if (!oursPause()) out('mpv-set-prop', ['pause', false]); });
      v.addEventListener('pause', () => { if (!v.ended && !oursPause()) out('mpv-set-prop', ['pause', true]); });
      v.addEventListener('seeked', () => { if (!oursSeek()) out('mpv-set-prop', ['time-pos', v.currentTime]); });
      // La vidéo a pu commencer à charger avant qu'on la voie : on signale ce chargement.
      if (v.readyState > 0 || v.currentSrc) onOut({ type: 6, args: ['mpv-command', ['loadfile', v.currentSrc || v.src || '']] });
    }
    return {
      device: () => dev,
      poll() {
        const v = inPlayer() ? document.querySelector('video') : null;
        if (v !== video) { if (v) attach(v); else video = null; }
      },
    };
  })();

  function hook() {
    if (V5) return;
    const t = window.qt && window.qt.webChannelTransport;
    if (!t || t.__wtHooked || typeof t.send !== 'function') return;
    const origSend = t.send;
    t.send = function (s) {
      try { onOut(JSON.parse(s)); } catch (e) {}
      return origSend.apply(this, arguments);
    };
    t.__wtHooked = true;
  }

  function applyState(msg) {
    const d = device();
    const paused = msg.type === 'pause' ? true : msg.type === 'play' ? false : !!msg.paused;
    let target = msg.time;
    if (!paused && msg.receivedAt) target += now() - msg.receivedAt;
    // Départ après une attente : tout le monde est en pause sur ce qu'il a chargé, on se cale au plus près.
    // stremiowt-rs: nobody sees a jump in a pause. Only once to one place: not every film has a picture there. One that is about to play
    // is late after a jump, by up to half a second. So a gap below that is for the speed.
    const near = V5 && !WEB && (clockHost !== null || !early(msg, CROSSING_MS));
    const eps = near && paused && target !== stood ? STANDING_EPS
      : msg.exact || (near && clockHost !== null && msg.timed && d.paused && !paused) ? SEEK_EPS_EXACT : msg.type === 'sync' && !msg.force ? SEEK_EPS_SYNC : SEEK_EPS_FORCED;
    // En retard sur l'hôte sans avoir chargé la suite : sauter en avant viderait notre réserve et couperait aussitôt.
    // On fait plutôt attendre les autres, qui repartent de notre position.
    const behind = typeof target === 'number' ? target - (d.time || 0) : 0;
    if (WEB && msg.type === 'sync' && !msg.force && !paused && behind > eps && typeof d.ahead === 'number' && behind > d.ahead && roomSize !== 1) {
      lagBehind(behind);
      return;
    }
    applying = true;
    held = false;
    try {
      if (typeof target === 'number' && Math.abs((d.time || 0) - target) > eps) d.time = Math.max(0, Math.min(target, d.length - 1000));
      if (!!d.paused !== paused) d.paused = paused;
      if (near) { stood = paused ? target : null; mpv.follow(msg); }
    } finally { applying = false; }
  }

  // Ouvre l'épisode lancé par un autre. Retourne false si on le regarde déjà ou s'il vient
  // d'être ouvert (évite les rechargements en boucle du lecteur → écran blanc), 'detail' si c'est
  // une source privée (pas de lien : on ouvre la page de l'épisode pour choisir sa source), 'player' sinon.
  function openHash(msg, force) {
    const hash = msg.hash, key = videoKey(hash);
    let target = sourceFor(msg), kind = 'player';
    // Même épisode : on ne rouvre que si l'autre a explicitement changé de source (« open » avec un autre lien).
    const otherSource = msg.type === 'open' && !!target && inPlayer() && dec(noQuery(target)) !== dec(noQuery(location.hash));
    if (sameVideo(location.hash, hash) && !otherSource) return false;
    if (!target) {
      const parts = key.split('/');
      if (parts[2] === 'other' || !parts[3]) return false;
      target = '#/detail/' + (V5 ? parts.slice(2, 5).map(encodeURIComponent) : parts.slice(2, 5)).join('/');
      kind = 'detail';
      if (location.hash === target) return false;
    }
    // Garde anti-boucle par lien (épisode + source) : changer de source juste après avoir ouvert reste possible.
    const guard = target || key;
    if (!force && lastOpen.key === guard && now() - lastOpen.at < REOPEN_GUARD_MS) { debug('réouverture ignorée de ' + key); return false; }
    lastOpen = { key: guard, at: now() };
    remoteOpenKey = key;
    debug('ouverture demandée par un autre : ' + key + (kind === 'detail' ? ' (source privée : choix de la source)' : otherSource && sameVideo(location.hash, hash) ? ' (autre source)' : ''));
    if (inPlayer()) {
      // Changer de lien directement dans le lecteur fait arrêter la nouvelle vidéo par l'ancien
      // lecteur qui se ferme (écran blanc). On quitte d'abord le lecteur, puis on ouvre l'épisode.
      location.hash = '#/';
      setTimeout(() => { if (remoteOpenKey === key) location.hash = target; }, 1500);
    } else {
      location.hash = target;
    }
    return kind;
  }

  // Pause « système » (attente d'un participant) : ne doit pas être partagée comme une action.
  function silentPause() {
    const d = device();
    if (!inPlayer() || !isReady(d) || d.paused) return;
    applying = true;
    try { d.paused = true; held = true; } finally { applying = false; }
  }

  // stremiowt-rs: from here to `startAt`, see docs/adr/stay-close.md. Nothing of it is shared as something the person did.
  function quietly(act) {
    applying = true;
    try { act(device()); } finally { applying = false; }
  }
  function goOn() {
    if (!held || !inPlayer() || !isReady(device())) return;
    held = false;
    quietly(d => { d.paused = false; });
  }
  function cancelStart(resume) {
    clearTimeout(measuring);
    measuring = preparing = null;
    trend = 0;
    if (!start) return;
    clearTimeout(start.timer);
    start = null;
    if (resume) goOn();
  }
  function standUntil(at, time, then) {
    start = { at, time, timer: setTimeout(() => { start = null; goOn(); if (then) then(); }, Math.max(0, at - steady())) };
  }
  // Also longer than before, because somebody is further behind.
  function hold(ms) {
    const d = device(), time = d.now;
    if (start) clearTimeout(start.timer);
    else if (d.paused) return;
    lastHold = steady();
    silentPause();
    standUntil(lastHold + ms, time);
  }
  const linedUp = ({ id, time, hash }) => ({ id, time, hash, jumps: 0, margin: FILL_MARGINS[0], since: now(), best: -1, grewAt: now() });
  // Stands where the host says, and tells it once enough is loaded there. Who is not at this film is not waited for, as ever.
  function lineUp() {
    const p = preparing, d = device();
    const ready = more => { preparing = null; toNode(Object.assign({ type: 'rs-clock', what: 'ready', id: p.id }, more)); };
    if (!inPlayer() || (p.hash && !sameVideo(p.hash, location.hash))) return ready({ away: true });
    if (loading || !isReady(d) || isNextFilm() || fill) return;
    silentPause();
    const there = reserved(p, d), time = Math.max(0, Math.min(p.time, d.length - 1000));
    // Not every film has a picture there. After two jumps the host hears where this one stands.
    if (!d.jumping && Math.abs(d.time - time) > 100 && p.jumps < 2) {
      quietly(() => { d.time = time; });
      Object.assign(p, { jumps: p.jumps + 1, since: now(), best: -1, grewAt: now() });
    } else if (there >= 1) ready({ time: d.time });
  }
  function startAt(msg) {
    const { lead, trip } = msg.rsClock, at = saidAt(msg) + lead, d = device();
    clearTimeout(measuring);
    if (msg.type === 'go') {
      silentPause();
      held = true; // also if the person had paused it: the room plays
      const late = Math.max(0, steady() - at);
      if (Math.abs(d.time - msg.time) > SEEK_EPS_EXACT || late > SEEK_EPS_SYNC) quietly(() => { d.time = Math.max(0, Math.min(msg.time + late, d.length - 1000)); });
      standUntil(at, msg.time, () => { if (V5 && !WEB) mpv.close(msg.time + steady() - at - d.time); });
    } else {
      mpv.quiet(); // it closed a gap that ends here
      const ahead = d.now - msg.time + at - steady();
      if (ahead > PLAYING_EPS && ahead <= SEEK_EPS_SYNC) hold(ahead);
    }
    measuring = setTimeout(() => {
      if (inPlayer() && isReady(device())) toNode({ type: 'rs-clock', what: 'started', lead, trip, gap: Math.round((d.now || d.time) - msg.time - (steady() - at)) });
    }, Math.max(0, at - steady()) + 1000);
  }

  const ALLOWED_GIF = /^https:\/\/(media\d?\.giphy\.com|i\.giphy\.com|media\.tenor\.com|c\.tenor\.com)\/[^\s"'<>]+$/i;
  const NAME_COLORS = ['#5498ff', '#3ddc84', '#ffaa46', '#e66edc', '#5ad2dc', '#ff6e6e', '#bea0ff', '#f0dc5a'];
  const nameColor = n => NAME_COLORS[Math.abs([...(n || '')].reduce((h, c) => h * 31 + c.charCodeAt(0) | 0, 17)) % NAME_COLORS.length];
  let chatBox = null, chatInputWrap = null, chatInputEl = null;

  function ensureChatBox() {
    if (chatBox && document.body.contains(chatBox)) return;
    chatBox = document.createElement('div');
    chatBox.id = 'wt-chat';
    chatBox.style.cssText = 'position:fixed;left:20px;bottom:120px;z-index:2147483647;display:flex;flex-direction:column;align-items:flex-start;gap:6px;max-width:420px;pointer-events:none;font:14px/1.4 "Segoe UI",sans-serif';
    document.body.appendChild(chatBox);
    placeChat();
  }
  // stremiowt-rs: the messages are above the bar for a new one, which used to be over the last of them.
  function placeChat() { if (chatBox) chatBox.style.bottom = chatInputWrap ? '180px' : '120px'; }

  function addChatLine(from, text, gif, mine) {
    ensureChatBox();
    const line = document.createElement('div');
    line.style.cssText = 'background:rgba(6,19,45,.82);border:1px solid rgba(47,128,255,.45);border-radius:10px;padding:6px 10px;color:#e8f0ff;transition:opacity .8s;max-width:420px;word-wrap:break-word';
    const name = document.createElement('b');
    name.textContent = from + ' ';
    name.style.color = mine ? '#8ca0c8' : nameColor(from);
    line.appendChild(name);
    if (text) line.appendChild(document.createTextNode(text));
    if (gif && ALLOWED_GIF.test(gif)) {
      const img = document.createElement('img');
      img.src = gif;
      img.referrerPolicy = 'no-referrer';
      img.style.cssText = 'display:block;max-height:140px;max-width:240px;border-radius:6px;margin-top:4px';
      line.appendChild(img);
    }
    chatBox.appendChild(line);
    while (chatBox.children.length > 6) chatBox.removeChild(chatBox.firstChild);
    setTimeout(() => { line.style.opacity = '0'; setTimeout(() => line.remove(), 900); }, 12000);
  }

  // Barre de saisie du chat (touche T), avec un bouton GIF : la recherche passe par l'appli (message gif-search → réponse gifs).
  let gifPicker = null, gifSearchIn = null, gifGrid = null, gifStatus = null, gifReq = 0, gifTimer = 0;
  function openChatInput() {
    if (chatInputWrap && document.body.contains(chatInputWrap)) { chatInputEl.focus(); return; }
    ensureStyle();
    chatInputWrap = make('div');
    chatInputWrap.id = 'wt-chatbar';
    ['pointerdown', 'mousedown', 'click', 'dblclick'].forEach(t => chatInputWrap.addEventListener(t, e => e.stopPropagation()));
    gifPicker = make('div', 'wt-gifs');
    gifPicker.style.display = 'none';
    const [sf, si] = input('search', '', T("Tendances : tape pour chercher, ou colle un lien Giphy puis Entrée"), v => { clearTimeout(gifTimer); gifTimer = setTimeout(() => searchGifs(v), 400); }, null);
    gifSearchIn = si;
    gifStatus = make('div', 'wt-hint');
    gifGrid = make('div', 'wt-grid');
    gifPicker.append(sf, gifStatus, gifGrid);
    const bar = make('div', 'wt-bar');
    chatInputEl = make('input');
    chatInputEl.maxLength = 300;
    chatInputEl.placeholder = T('Message (ou lien Giphy)…');
    chatInputEl.spellcheck = false;
    const gifBtn = make('button', 'wt-gifbtn', 'GIF');
    gifBtn.onclick = () => toggleGifs();
    bar.append(withIcon(make('span', 'wt-bar-ic'), 'chat', null, 16), chatInputEl);
    if (panelState && panelState.gifs) bar.append(gifBtn); // stremiowt-rs: only with a server for the search
    const hint = make('div', 'wt-hint', T('Entrée pour envoyer · Échap pour fermer'));
    chatInputWrap.append(gifPicker, bar, hint);
    document.body.appendChild(chatInputWrap);
    placeChat();
    chatInputEl.focus();
  }

  function toggleGifs(show) {
    if (!gifPicker) return;
    show = show == null ? gifPicker.style.display === 'none' : show;
    gifPicker.style.display = show ? '' : 'none';
    chatInputWrap.querySelector('.wt-gifbtn').classList.toggle('on', show);
    if (show) { gifSearchIn.focus(); if (!gifGrid.firstChild) searchGifs(gifSearchIn.value); }
    else chatInputEl.focus();
  }

  function searchGifs(q) {
    q = (q || '').trim();
    gifStatus.textContent = q ? T('Recherche…') : T("Tendances : clique sur un GIF pour l'envoyer");
    toNode({ type: 'gif-search', q, id: ++gifReq });
  }

  function showGifs(msg) {
    if (!gifGrid || msg.id !== gifReq) return;
    gifGrid.textContent = '';
    if (msg.off) { gifStatus.textContent = T('Recherche de GIF pas encore activée. Colle un lien Giphy dans la barre ci-dessus puis Entrée.'); return; }
    if (msg.error) { gifStatus.textContent = T('Recherche impossible pour le moment. Tu peux coller un lien Giphy puis Entrée.'); return; }
    const list = (msg.results || []).filter(g => ALLOWED_GIF.test(g.gif) && ALLOWED_GIF.test(g.preview));
    gifStatus.textContent = list.length ? (gifSearchIn.value.trim() ? T("Clique sur un GIF pour l'envoyer") : T("Tendances : clique sur un GIF pour l'envoyer")) : T('Aucun GIF trouvé.');
    list.forEach(g => {
      const img = make('img');
      img.src = g.preview; img.referrerPolicy = 'no-referrer'; img.loading = 'lazy';
      img.onclick = () => { toNode({ type: 'chat', text: '', gif: g.gif }); closeChatInput(); };
      gifGrid.append(img);
    });
  }

  function closeChatInput() {
    if (chatInputWrap) chatInputWrap.remove();
    chatInputWrap = chatInputEl = gifPicker = gifSearchIn = gifGrid = gifStatus = null;
    placeChat();
    clearTimeout(gifTimer);
  }

  // Stremio Web retire le focus de tout champ qui n'est pas à lui (écouteur « focusin » sur la page) : impossible
  // de taper le code dans le panneau. On arrête l'évènement à la fenêtre, avant lui, quand il vient de nos éléments.
  ['focusin', 'focusout'].forEach(type => window.addEventListener(type, e => {
    const t = e.target;
    if (t && t.closest && t.closest('[id^="wt-"]')) e.stopImmediatePropagation();
  }, true));

  // Clavier : T ouvre le chat ; pendant la saisie, les touches ne vont pas à Stremio (sinon espace = pause…).
  const typingElsewhere = () => { const a = document.activeElement; return a && !(chatInputWrap && chatInputWrap.contains(a)) && (a.tagName === 'INPUT' || a.tagName === 'TEXTAREA' || a.isContentEditable); };
  ['keydown', 'keypress', 'keyup'].forEach(type => window.addEventListener(type, e => {
    // Champs du panneau Watch Together : les raccourcis de Stremio ne doivent pas réagir à la frappe.
    if (rouletteEl && rouletteEl.contains(document.activeElement) && document.activeElement.tagName === 'INPUT') {
      e.stopImmediatePropagation();
      if (type === 'keydown' && e.key === 'Escape') document.activeElement.blur();
      return;
    }
    if (panelEl && panelEl.contains(document.activeElement)) {
      e.stopImmediatePropagation();
      if (type === 'keydown' && e.key === 'Enter' && document.activeElement.wtEnter) { e.preventDefault(); document.activeElement.wtEnter(); }
      if (type === 'keydown' && e.key === 'Escape') { panelOpen = false; renderPanel(); }
      return;
    }
    if (chatInputWrap && chatInputWrap.contains(document.activeElement)) {
      e.stopImmediatePropagation();
      if (type !== 'keydown') return;
      const inGifs = document.activeElement === gifSearchIn;
      if (e.key === 'Enter') {
        e.preventDefault();
        // Dans la recherche GIF, Entrée n'envoie qu'un lien Giphy collé (l'appli le reconnaît) ; sinon on attend un clic.
        const t = (inGifs ? gifSearchIn : chatInputEl).value.trim();
        if (inGifs && !/^https?:\/\//i.test(t)) return;
        if (t) toNode({ type: 'chat', text: t });
        closeChatInput();
      }
      else if (e.key === 'Escape') { e.preventDefault(); if (inGifs) toggleGifs(false); else closeChatInput(); }
      return;
    }
    if (type === 'keydown' && (e.key === 't' || e.key === 'T') && !e.ctrlKey && !e.altKey && !e.metaKey && !typingElsewhere() && W.inRoom) {
      e.stopImmediatePropagation(); e.preventDefault();
      openChatInput();
    }
  }, true));

  // stremiowt-rs: the program ended without a goodbye. Its film goes on, so the page cannot be reloaded yet (bridge.js does it once
  // no film is open). Until then nothing of ours may be seen, hold the film or act on it.
  W.quiet = () => {
    cancelStart(false);
    const resume = held && inPlayer() && isReady(device());
    gone = true;
    adminLock = waiting = waitedFor = W.inRoom = panelOpen = false;
    fill = pending = remoteOpenKey = panelState = null;
    clearTimeout(resyncTimer);
    mpv.quiet();
    rouletteClose();
    closeChatInput();
    const style = make('style', null, '[id^="wt-"] { display: none !important; }');
    document.head.append(style);
    if (resume) device().paused = false;
  };

  // stremiowt-rs: how long the room waits for somebody is up to people. So the host is told, after a while, where to end it.
  function showWaitBanner() {
    const left = waitSince + WAIT_HINT_MS - now();
    clearTimeout(waitTimer);
    if (left > 0) waitTimer = setTimeout(() => { if (waiting) showWaitBanner(); }, left);
    const hint = left <= 0 && panelState && panelState.host;
    showBanner(waitText + (hint ? ' ' + T("Tu peux arrêter d'attendre dans le panneau Watch Together.") : ''));
  }

  const heard = new Set(); // stremiowt-rs: what must not be missed is said until we answer, so maybe twice
  W.onNode = msg => {
    // In any other it would be from somebody in the room, who may also send a type that only looks like one of these.
    if (msg.said && Object.hasOwn(msg, 'type') && ['open', 'wait', 'go'].includes(msg.type)) {
      if (heard.has(msg.said)) return;
      heard.add(msg.said);
    }
    if (/^subtitle/.test(msg.type)) return W.subtitle(msg); // stremiowt-rs: subtitles.js
    if (msg.type === 'status') { W.inRoom = true; return setStatus(msg); }
    if (msg.type === 'toast') return toast(msg.text);
    if (msg.type === 'chat') return addChatLine(msg.from, msg.text, msg.gif, msg.mine);
    if (msg.type === 'gifs') return showGifs(msg);
    if (msg.type === 'roulette-wait') return rouletteWait(msg.by);
    if (msg.type === 'roulette-spin') return rouletteSpin(msg);
    if (msg.type === 'roulette-error') return rouletteError();
    if (msg.type === 'roulette-open') return rouletteOpen(msg);
    if (msg.type === 'roulette-vote-open') return rouletteVoteOpen(msg);
    if (msg.type === 'roulette-votes') return rouletteVotes(msg);
    if (msg.type === 'roulette-vetoed') return rouletteVetoed(msg);
    if (msg.type === 'roulette-react') return floatEmoji(msg.e, msg.from);
    if (msg.type === 'roulette-feedback-ask') return rouletteFeedback(msg.name);
    if (msg.type === 'roulette-list') return rouletteListUpdate(msg);
    if (msg.type === 'rs-roulette') return rouletteTogether(msg); // stremiowt-rs
    if (msg.type === 'rs-clock') {
      if (clockHost === null) return;
      if (msg.what === 'prepare') {
        preparing = linedUp(msg);
        lineUp();
      } else if (msg.what === 'meet' && msg.rsClock && V5 && !WEB && !waiting && !waitedFor && !fill && action === null && !loading && inPlayer() && isReady(device())
        && sameVideo(msg.hash, location.hash)) startAt(msg);
      return;
    }
    if (msg.type === 'wait') {
      if (start) cancelStart(true);
      const pct = n => msg.progress && msg.progress[n] > 0 ? n + ' ' + msg.progress[n] + ' %' : n;
      if (msg.mine) {
        // C'est nous qu'on attend : pas de pause tant que la vidéo charge (la pause de réserve vient après, voir fill).
        waiting = false;
        waitedFor = true;
        waitOthers = (msg.names || []).filter(n => n !== 'toi').map(pct);
        showWaitedBanner();
        return;
      }
      if (!waiting) waitSince = now();
      waiting = true;
      waitedFor = false;
      fill = null;
      waitText = T('En attente de {0} (chargement)…', (msg.names || []).map(pct).join(', '));
      showWaitBanner();
      silentPause();
      return;
    }
    if (msg.type === 'go') {
      cancelStart(false);
      action = null;
      clearTimeout(waitTimer);
      waiting = false;
      waitedFor = false;
      fill = null;
      hideBanner();
      if (msg.hash && !sameVideo(msg.hash, location.hash)) return;
      // stremiowt-rs: only for the film that is open. This was kept for whatever was opened next, also when none was.
      if (!inPlayer()) return;
      const go = { type: 'sync', force: true, exact: !!msg.exact, time: msg.time, paused: !!msg.paused, timed: msg.timed, receivedAt: msg.receivedAt, film: videoKey(location.hash) };
      if (loading || !isReady(device())) { pending = go; return; }
      if (clockHost !== null && msg.rsClock && !msg.paused && Number.isFinite(msg.time)) return startAt(msg);
      applyState(go);
      return;
    }
    if (msg.type === 'admin') {
      lock(!!msg.on && !msg.isHost);
      if (!msg.isHost) toast(T(msg.on ? "L'hôte contrôle maintenant la lecture" : 'Tout le monde peut de nouveau contrôler la lecture'));
      return;
    }
    if (typeof msg.hash === 'string' && msg.hash.indexOf('#/player/') !== 0) return;
    if (msg.type === 'open') {
      const place = sameVideo(msg.hash, location.hash) ? preparing : null; // stremiowt-rs: the host still waits to hear from us
      cancelStart(true);
      preparing = place;
      action = pending = null;
      const opened = openHash(msg);
      if (opened === 'player') toast(T('{0} a lancé une vidéo', msg.from));
      else if (opened === 'detail') showChooseSource(msg.from);
      else if (!sourceFor(msg) && !sameVideo(msg.hash, location.hash)) toast(T('{0} a lancé une source privée : lance la même vidéo de ton côté', msg.from));
      return;
    }
    if (!['play', 'pause', 'seek', 'sync'].includes(msg.type)) return;
    // stremiowt-rs: the host asks this page where it is once it has this answer, so after what follows.
    if (msg.type !== 'sync' && clockHost !== null && me === clockHost && Number.isSafeInteger(msg.rsClock)) toNode({ type: 'rs-applied', from: msg.from, number: msg.rsClock });
    if (msg.type !== 'sync') cancelStart(true);
    else if (clockHost !== null) {
      if (action !== null && msg.rsClock && msg.rsClock.heard && msg.rsClock.heard[me] === action) action = null;
      if (!msg.hash || sameVideo(msg.hash, location.hash)) {
        // Any of these would be undone by where the host was before it.
        if (preparing || waiting || action !== null) return;
        // But after a start the host only says where it was since. If that is not what was planned, somebody did something.
        if (start) {
          if (!msg.paused && Math.abs(start.time + saidAt(msg) - start.at - msg.time) <= SEEK_EPS_FORCED) return;
          cancelStart(false);
        }
      }
    } else if (!msg.force && early(msg, CROSSING_MS)) return; // docs/adr/own-action-counts.md
    // Pendant qu'on nous attend, la synchro régulière de l'hôte (en pause, plus loin) nous mettait en pause en pleine
    // coupure, puis nous faisait sauter hors de ce qui était chargé. On la reprend au signal de départ.
    if (msg.type === 'sync' && (waitedFor || fill) && (!msg.hash || sameVideo(msg.hash, location.hash))) return;
    checkLength(msg);
    if (msg.type === 'play') toast(T('{0} a repris la lecture', msg.from));
    if (msg.type === 'pause') toast(T('{0} a mis pause', msg.from));
    if (msg.type === 'seek') toast(T('{0} est allé à {1}', msg.from, fmt(msg.time)));
    if (msg.hash && !sameVideo(msg.hash, location.hash)) {
      if (msg.type === 'sync' && !msg.force && !adminLock) return;
      pending = msg;
      const opened = openHash(msg, msg.force || adminLock);
      if (opened === 'detail') { pending = null; showChooseSource(msg.from); }
      else if (!opened && !inPlayer()) pending = null;
      return;
    }
    if (loading || !isReady(device())) { pending = msg; return; }
    applyState(msg);
  };

  window.addEventListener('hashchange', () => {
    debug('page : ' + (inPlayer() ? videoKey(location.hash) : location.hash.split('/').slice(0, 2).join('/')));
    // Torrent connu dès l'ouverture : l'alerte de téléchargement lent marche même si la vidéo ne démarre jamais.
    if (V5 && inPlayer()) reportTorrent('');
    if (videoKey(location.hash) !== reopened) reopened = null; // stremiowt-rs
  });
  let playerHooked = false, lastState = null;
  function hookPlayer() {
    if (playerHooked || V5) return;
    try {
      const p = angular.element(document.body).injector().get('player');
      p.on('error', e => { let t; try { t = JSON.stringify(e); } catch (x) { t = String(e); } debug('erreur du lecteur : ' + t); });
      p.on('statechanged', () => {
        const d = device(), s = d && d.state;
        if (s !== lastState) { lastState = s; debug('état du lecteur : ' + s + (d && d.length ? ' à ' + fmt(d.time || 0) : '')); }
      });
      playerHooked = true;
    } catch (e) {}
  }

  // Stremio Web : lecteur ouvert mais pas encore de vidéo. Le serveur analyse d'abord le début du fichier : tant qu'aucun
  // morceau n'est arrivé du torrent (source sans peer joignable), Stremio Web attend sans limite, avec ou sans nous.
  // Compté comme un chargement : sinon l'hôte n'attend pas et lit seul pendant que l'autre reste bloqué.
  let noVideoSince = 0;
  function webWaiting() {
    const v = WEB && inPlayer() ? document.querySelector('video') : null;
    if (!WEB || !inPlayer() || (v && (v.currentSrc || v.src))) { noVideoSince = 0; return false; }
    if (!noVideoSince) noVideoSince = now();
    return true;
  }
  // Stremio Web s'arrête sur « Error occurred when decoding » (ou « Video is not supported ») : vidéo que le navigateur
  // croit lire mais ne décode pas (H.264 10 bits des animés…), ou accroc du flux converti. On relance la même vidéo en la
  // faisant convertir par le serveur de Stremio (H.264 8 bits, lisible partout), puis une seconde fois si l'erreur revient.
  // L'écran d'erreur garde le message d'origine en anglais dans son info-bulle, quelle que soit la langue de l'interface.
  // Même épisode : ces nouveaux essais ne sont pas renvoyés aux autres.
  const PLAYER_ERRORS = /^(Error occurred when decoding|Video is not supported|Your device does not support the stream)$/;
  let errorRetry = { key: null, n: 0, at: 0 };
  function recoverPlayerError() {
    if (!WEB || !inPlayer()) return;
    const el = document.querySelector('[class*="error-label"][title]');
    if (!el || !PLAYER_ERRORS.test(el.getAttribute('title') || '')) return;
    const key = videoKey(location.hash);
    if (errorRetry.key !== key) errorRetry = { key, n: 0, at: 0 };
    if (errorRetry.n >= 2 || now() - errorRetry.at < 5000) return;
    errorRetry.n++; errorRetry.at = now();
    debug('erreur du lecteur (' + el.getAttribute('title') + ') : nouvel essai ' + errorRetry.n + ', vidéo convertie par le serveur');
    toast(T('Vidéo illisible par le navigateur : nouvel essai en la convertissant…'));
    location.hash = noQuery(location.hash) + '?forceTranscoding' + (errorRetry.n > 1 ? '&essai=' + errorRetry.n : '');
  }

  const isStuck = d => !!d && (d.state === 1 || d.state === 2);
  function isBuffering() {
    if (!inPlayer()) return false;
    if (webWaiting()) return now() - noVideoSince > BUFFER_REPORT_MS;
    if (loading) return true;
    const d = device();
    return isStuck(d) && !d.paused;
  }

  function reportBuffering() {
    if (fill) return updateFill();
    if (isBuffering()) {
      if (!bufSince) { bufSince = now(); const d = device(); bufJump = !!(d && d.jumping); }
      if (!bufReported && now() - bufSince >= BUFFER_REPORT_MS) {
        bufReported = true;
        bufReportedAt = now();
        // Coupure en pleine lecture (pas l'ouverture d'un épisode) : elle compte pour la taille de la réserve.
        bufStall = !loading && !noVideoSince;
        // stremiowt-rs: a jump to where nothing is loaded says nothing about the line, so it does not make the next reserves longer.
        const cut = bufStall && !bufJump;
        if (cut) { stalls = stalls.filter(t => now() - t < STALL_MEMORY_MS); stalls.push(now()); }
        debug('chargement en cours, signalé aux autres' + (cut ? ' (coupure ' + stalls.length + ' en 5 min)' : ''));
        toNode(Object.assign({ type: 'buffer', on: true, progress: 0 }, ids()));
      }
      return;
    }
    bufSince = 0;
    if (!bufReported) return;
    // stremiowt-rs: our own pause, for a common start or for somebody else, does not mean that something is loaded now.
    if ((preparing || start || (waiting && clockHost !== null)) && inPlayer() && isStuck(device())) return;
    // Taille du salon inconnue (statut pas encore reçu après un rechargement) : on fait comme si on n'était pas seul.
    // Chrome repart avec presque rien d'avance. stremiowt-rs: mpv with one second, so that player makes a reserve too
    // (docs/adr/reserve-after-a-stall.md).
    if (V5 && bufStall && roomSize !== 1 && inPlayer()) {
      if (waitedFor) return startFill();
      // L'ordre d'attente de l'hôte peut arriver juste après la reprise : on lui laisse un instant.
      if (now() - bufReportedAt < 2000) return;
    }
    endBuffer();
  }

  // Compté comme une coupure : l'hôte nous attend, on fait une réserve, puis tout le monde repart de notre position.
  function lagBehind(behind) {
    if (bufReported || fill) return;
    bufReported = true;
    bufReportedAt = now();
    bufStall = true; bufJump = false;
    stalls = stalls.filter(t => now() - t < STALL_MEMORY_MS); stalls.push(now());
    debug('en retard de ' + (behind / 1000).toFixed(1) + ' s sur l\'hôte, suite pas encore chargée : les autres nous attendent (coupure ' + stalls.length + ' en 5 min)');
    toNode(Object.assign({ type: 'buffer', on: true, progress: 0 }, ids()));
  }

  function endBuffer(time) {
    bufReported = false;
    debug('chargement terminé, signalé aux autres');
    toNode(Object.assign({ type: 'buffer', on: false }, typeof time === 'number' ? { time } : {}, ids()));
  }

  function startFill() {
    const margin = bufJump ? FILL_MARGINS[0] : FILL_MARGINS[Math.min(stalls.length, FILL_MARGINS.length) - 1];
    fill = { margin, since: now(), best: -1, grewAt: now(), sent: 0, sentAt: 0 };
    silentPause();
    debug('réserve de ' + margin / 1000 + ' s avant de repartir');
    updateFill();
  }

  // stremiowt-rs: how much of a reserve is there, 1 for all of it. Of its own function, because everyone makes one before a common start.
  function reserved(f, d) {
    const ahead = typeof d.ahead === 'number' ? d.ahead : null;
    const need = Math.min(f.margin, Math.max(0, d.length - d.time - 1000));
    // stremiowt-rs: a jump during a reserve leaves the old place's growth timer behind. Neither timeout means mpv can play yet.
    if (!WEB && (d.jumping || d.state === 2)) {
      f.since = f.grewAt = now();
      f.best = -1;
      return 0;
    }
    if (ahead === null) return (now() - f.since) / Math.max(1, f.margin); // pas de mesure : on attend le temps de la réserve
    if (ahead > f.best + 300) { f.best = ahead; f.grewAt = now(); }
    // Le lecteur ne charge pas plus loin d'avance (sa propre limite) : on repart avec ce qu'il a.
    if (now() - f.grewAt > (ahead >= 2000 ? 6000 : 20000)) return 1;
    return need <= 0 ? 1 : ahead / need;
  }

  // En pause, la vidéo continue de se charger : on repart quand la réserve est faite.
  function updateFill() {
    const d = device();
    // Plus dans le lecteur, autre épisode, ou lecture relancée à la main : on arrête d'attendre la réserve.
    if (!inPlayer() || loading || !isReady(d) || !d.paused) { fill = null; return endBuffer(); }
    const ahead = typeof d.ahead === 'number' ? d.ahead : null, progress = reserved(fill, d);
    const pct = Math.max(0, Math.min(100, Math.floor(progress * 100)));
    if (pct !== fill.sent && (pct >= 100 || now() - fill.sentAt >= 1000)) {
      fill.sent = pct; fill.sentAt = now();
      showWaitedBanner();
      if (pct < 100) toNode(Object.assign({ type: 'buffer', on: true, progress: pct }, ids()));
    }
    if (pct < 100) return;
    debug('réserve faite (' + (ahead === null ? 'durée' : Math.round(ahead / 1000) + ' s d\'avance') + ') en ' + Math.round((now() - fill.since) / 1000) + ' s');
    fill = null;
    endBuffer(d.time);
  }

  let waitOthers = [];
  function showWaitedBanner() {
    showBanner(T("Les autres t'attendent (chargement)…") + (fill && fill.sent > 0 ? ' ' + fill.sent + ' %' : '') +
      (waitOthers.length ? T(' · aussi : ') + waitOthers.join(', ') : ''));
  }

  function checkWatched() {
    if (!inPlayer() || loading || isNextFilm()) return;
    const parts = videoKey(location.hash).split('/');
    if ((parts[2] !== 'movie' && parts[2] !== 'series') || !/^tt\d+$/.test(parts[3] || '')) return;
    const key = videoKey(location.hash);
    if (watchedKey === key) return;
    const d = device();
    if (!isReady(d) || !d.time || d.time / d.length < WATCHED_RATIO) return;
    watchedKey = key;
    debug((parts[2] === 'movie' ? 'film vu : ' : 'épisode vu : ') + parts[3] + (parts[2] === 'series' ? ' ' + decodeURIComponent(parts[4] || '') : ''));
    toNode({ type: 'watched', imdb: parts[3], kind: parts[2] });
  }

  // Fond sombre tant que la vidéo n'a pas de première image : l'interface de Stremio est transparente
  // au-dessus de mpv, donc sans image on voit le fond blanc de la fenêtre (« écran blanc »).
  let backdropEl = null, noFrameSince = 0;
  function updateBackdrop() {
    const d = device();
    const noFrame = inPlayer() && (loading || !isReady(d) || !(d.time > 0));
    if (!noFrame) { noFrameSince = 0; if (backdropEl) backdropEl.style.display = 'none'; return; }
    if (!noFrameSince) noFrameSince = now();
    if (!backdropEl || !document.body.contains(backdropEl)) {
      backdropEl = document.createElement('div');
      backdropEl.id = 'wt-backdrop';
      // z-index négatif : derrière les commandes de Stremio, devant le fond blanc de la fenêtre
      backdropEl.style.cssText = 'position:fixed;inset:0;z-index:-1;background:#06132d;display:none;align-items:center;justify-content:center;flex-direction:column;gap:8px;font:15px/1.4 sans-serif;color:#8ca0c8;pointer-events:none';
      document.body.appendChild(backdropEl);
    }
    const slow = now() - noFrameSince > 20000;
    backdropEl.textContent = '';
    const l1 = document.createElement('div'); l1.textContent = T('Chargement de la vidéo…');
    backdropEl.append(l1);
    if (slow) { const l2 = document.createElement('div'); l2.textContent = T('Ça bloque ? Reviens en arrière et essaie une autre source.'); l2.style.fontSize = '13px'; backdropEl.append(l2); }
    backdropEl.style.display = 'flex';
  }

  setInterval(() => {
    if (gone) return;
    if (WEB) html5.poll();
    hook();
    hookPlayer();
    mpv.check(); // stremiowt-rs
    if (preparing) lineUp();
    reportBuffering();
    recoverPlayerError();
    checkWatched();
    updateBackdrop();
    if (!inPlayer()) { loading = false; loadedKey = ''; return; }
    if (!loading) return;
    const d = device();
    if (!isReady(d)) return;
    if (!readyAt) readyAt = now();
    if (now() - readyAt < LOAD_QUIET_MS) return;
    loading = false;
    debug('vidéo prête (durée ' + fmt(d.length) + ')');
    if (pending) { const p = pending; pending = null; if (!p.film || p.film === videoKey(location.hash)) applyState(p); } // stremiowt-rs: `film`, see « go »
    // Toujours signalé quand on suit un autre : l'hôte attend ce signal pour lancer tout le monde ensemble.
    if (wasFollowing) toNode({ type: 'need-sync' });
    if (waiting) silentPause();
  }, 250);

  let box, statusEl, toastsEl, bannerEl, fadeTimer;
  // stremiowt-rs: the room's line is a small tab until somebody opens it: docs/adr/small-line-at-the-top.md.
  let line = { text: '', lost: false }, lineOpen = false, lineHover = false;
  function ensureUi() {
    if (box && document.body.contains(box)) return;
    box = document.createElement('div');
    box.id = 'wt-overlay';
    box.style.cssText = 'position:fixed;top:0;left:50%;transform:translateX(-50%);z-index:2147483647;font:13px/1.4 sans-serif;color:#fff;pointer-events:none;display:flex;flex-direction:column;align-items:center;gap:6px;transition:opacity .4s';
    // As high as the line used to be, so that the messages under it stay where they were.
    const top = document.createElement('div');
    top.style.cssText = 'display:flex;align-items:flex-start;min-height:40px';
    statusEl = document.createElement('button');
    statusEl.onclick = () => { lineOpen = !lineOpen; drawLine(); };
    statusEl.onmouseenter = () => { lineHover = true; };
    statusEl.onmouseleave = () => { lineHover = false; wake(); };
    // Otherwise Stremio takes them for clicks on the film.
    for (const type of ['pointerdown', 'mousedown', 'mouseup', 'click', 'dblclick', 'contextmenu']) statusEl.addEventListener(type, e => e.stopPropagation());
    // Without the keyboard: the space bar would open it and pause the film.
    statusEl.addEventListener('mousedown', e => e.preventDefault());
    top.append(statusEl);
    lineHover = false;
    drawLine();
    toastsEl = document.createElement('div');
    toastsEl.style.cssText = 'display:flex;flex-direction:column;align-items:center;gap:4px';
    bannerEl = document.createElement('div');
    bannerEl.style.cssText = 'display:none;background:rgba(47,128,255,.92);border-radius:8px;padding:6px 14px;font-weight:600';
    box.append(top, bannerEl, toastsEl);
    document.body.appendChild(box);
  }
  function drawLine() {
    const { text, lost } = line;
    // Stremio takes the look away from every element, so all of it is said here.
    statusEl.style.cssText = `display:${text ? 'flex' : 'none'};align-items:center;box-sizing:border-box;min-width:46px;min-height:14px;margin:0;padding:${lineOpen ? '4px 12px' : '0 9px'};` +
      `font:13px/1.4 sans-serif;color:#fff;text-align:start;overflow-wrap:anywhere;cursor:pointer;pointer-events:auto;` +
      `background:${lost ? 'rgba(176,24,24,.95)' : 'rgba(20,20,40,.85)'};border:1px solid ${lost ? '#ff8a8a' : 'rgba(123,91,245,.7)'};border-top:0;border-radius:0 0 9px 9px`;
    statusEl.ariaExpanded = String(lineOpen);
    statusEl.title = lineOpen ? '' : text;
    statusEl.textContent = '';
    const dot = (size, color, margin) => {
      const d = document.createElement('span');
      d.style.cssText = `flex:none;width:${size}px;height:${size}px;border-radius:50%;margin:${margin};background:${color}`;
      return d;
    };
    const words = document.createElement('span');
    words.textContent = lineOpen ? text : '';
    statusEl.append(dot(lineOpen ? 8 : 6, lost ? '#fff' : '#3ddc84', '0 6px 0 0'), words);
    for (let i = 0; i < 3; i++) statusEl.append(dot(3, '#fff', i ? '0 0 0 3px' : lineOpen ? '0 0 0 10px' : '0'));
  }
  function showBanner(text) {
    ensureUi();
    bannerEl.textContent = text;
    bannerEl.style.display = 'block';
    box.style.opacity = '1';
    clearTimeout(fadeTimer);
  }
  function hideBanner() {
    if (!bannerEl) return;
    bannerEl.style.display = 'none';
    wake();
  }
  // Pendant le film, le bandeau et le bouton Watch Together disparaissent avec les commandes de Stremio
  // (souris immobile 3 s) et reviennent au moindre mouvement. Ils restent affichés tant qu'il se passe
  // quelque chose : message d'attente, notification, panneau ouvert, souris sur le bouton.
  // Hors lecture, comme avant : le bandeau s'estompe un peu après 5 s, le bouton reste.
  let idle = false, fabHover = false;
  const busy = () => panelOpen || fabHover || lineHover || (bannerEl && bannerEl.style.display === 'block') || (toastsEl && toastsEl.childElementCount > 0);
  function wake() {
    ensureUi();
    idle = false;
    box.style.opacity = '1';
    fadeFab();
    clearTimeout(fadeTimer);
    const player = inPlayer();
    fadeTimer = setTimeout(() => {
      if (!box) return;
      if (busy()) return wake(); // on revérifie plus tard (panneau fermé, message terminé)
      if (player && inPlayer()) { idle = true; box.style.opacity = line.lost ? '0.8' : '0'; fadeFab(); }
      else box.style.opacity = '0.8';
    }, player ? 3000 : 5000);
  }
  function fadeFab() {
    if (fab && inPlayer()) fab.style.opacity = panelOpen || fabHover ? 1 : idle ? 0 : .55;
  }
  for (const ev of ['mousemove', 'mousedown', 'keydown', 'touchstart', 'wheel'])
    window.addEventListener(ev, () => { if (box && (idle || inPlayer())) wake(); }, { capture: true, passive: true });
  function setStatus(s) {
    ensureUi();
    const host = s.connected && typeof s.rsClock === 'string' ? s.rsClock : null;
    if (clockHost !== host) {
      cancelStart(true);
      mpv.quiet();
      action = null;
      clockHost = host;
      me = s.me;
      lastHold = -Infinity;
      // The room may have gone on while we were away from it.
      if (host !== null && !s.waits && (waiting || waitedFor)) { waiting = waitedFor = false; hideBanner(); }
    }
    lock(!!s.admin && !s.host);
    if (s.host) mpv.quiet(); // stremiowt-rs: the others follow this film now
    roomSize = s.connected ? (s.members || []).length : 0;
    const text = T('Watch Together · salon {0} · ', s.room) +
      (s.connected ? T('{0} connecté(s) : {1}', (s.members || []).length, (s.members || []).join(', ')) : T('déconnecté, reconnexion…')) +
      (s.admin ? T(' · hôte admin') : '');
    // Réaffiché seulement si quelque chose change (arrivée, départ, connexion), pas à chaque envoi identique.
    if (line.text === text && line.lost === !s.connected) return;
    line = { text, lost: !s.connected };
    drawLine();
    wake();
  }
  // Même épisode mais pas la même durée : ce n'est pas le même fichier (autre version, autre montage),
  // donc le même minutage ne montre pas la même scène. Prévenu une fois par épisode.
  let lengthWarned = null;
  function checkLength(msg) {
    if (!msg.length || !msg.hash || !sameVideo(msg.hash, location.hash)) return;
    const d = device(); if (!isReady(d) || loading) return;
    const diff = d.length - msg.length, key = videoKey(location.hash);
    if (Math.abs(diff) < 20000 || lengthWarned === key) return;
    lengthWarned = key;
    toast(T(diff < 0 ? 'Ta vidéo dure {0} de moins que celle de {1} : prends la même source (même nom, même taille) pour rester calé.' : 'Ta vidéo dure {0} de plus que celle de {1} : prends la même source (même nom, même taille) pour rester calé.', fmt(Math.abs(diff)), msg.from || T("L'hôte")), 10000);
  }
  function toast(text, duration = 4000) {
    ensureUi();
    const t = document.createElement('div');
    t.textContent = text;
    t.style.cssText = 'background:rgba(0,0,0,.75);border-radius:8px;padding:4px 10px';
    toastsEl.appendChild(t);
    setTimeout(() => { t.remove(); wake(); }, duration);
    wake();
  }

  // ---- Panneau Watch Together : héberger, rejoindre et inviter sans quitter Stremio ----
  // L'appli envoie son état par W.panel(état) ; les clics repartent par toNode({ type: 'panel', action }).
  // Sans appli à l'écoute (ancienne version), W.panel n'est jamais appelé et rien n'apparaît.
  // Habillé aux couleurs de Stremio (ses variables CSS, avec des valeurs de secours pour les anciennes versions) et en verre dépoli.
  let panelState = null, panelOpen = false, fab, panelEl;
  let nameVal = null, codeVal = '';
  const ICONS = {
    users: '<path d="M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2"/><circle cx="9" cy="7" r="4"/><path d="M22 21v-2a4 4 0 0 0-3-3.87"/><path d="M16 3.13a4 4 0 0 1 0 7.75"/>',
    x: '<path d="M18 6 6 18"/><path d="m6 6 12 12"/>',
    external: '<path d="M15 3h6v6"/><path d="M10 14 21 3"/><path d="M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6"/>',
    user: '<circle cx="12" cy="8" r="4"/><path d="M4 21v-1a6 6 0 0 1 6-6h4a6 6 0 0 1 6 6v1"/>',
    play: '<path d="M6 4.5v15a1 1 0 0 0 1.5.86l12.5-7.5a1 1 0 0 0 0-1.72L7.5 3.64A1 1 0 0 0 6 4.5z" fill="currentColor"/>',
    login: '<path d="M15 3h4a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2h-4"/><path d="m10 17 5-5-5-5"/><path d="M15 12H3"/>',
    wifi: '<path d="M5 12.55a11 11 0 0 1 14.08 0"/><path d="M1.42 9a16 16 0 0 1 21.16 0"/><path d="M8.53 16.11a6 6 0 0 1 6.95 0"/><path d="M12 20h.01"/>',
    link: '<path d="M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71"/><path d="M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71"/>',
    copy: '<rect x="9" y="9" width="13" height="13" rx="2"/><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"/>',
    check: '<path d="M20 6 9 17l-5-5"/>',
    crown: '<path d="m2 6 4.5 4L12 4l5.5 6L22 6l-2 13H4z"/>',
    chat: '<path d="M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z"/>',
    leave: '<path d="M9 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h4"/><path d="m16 17 5-5-5-5"/><path d="M21 12H9"/>',
    search: '<circle cx="11" cy="11" r="8"/><path d="m21 21-4.3-4.3"/>',
    alert: '<circle cx="12" cy="12" r="10"/><path d="M12 8v4"/><path d="M12 16h.01"/>',
    // stremiowt-rs: for the call.
    phone: '<path d="M22 16.92v3a2 2 0 0 1-2.18 2 19.8 19.8 0 0 1-8.63-3.07 19.5 19.5 0 0 1-6-6 19.8 19.8 0 0 1-3.07-8.67A2 2 0 0 1 4.11 2h3a2 2 0 0 1 2 1.72c.13.96.36 1.9.7 2.81a2 2 0 0 1-.45 2.11L8.09 9.91a16 16 0 0 0 6 6l1.27-1.27a2 2 0 0 1 2.11-.45c.91.34 1.85.57 2.81.7A2 2 0 0 1 22 16.92z"/>',
    mic: '<rect x="9" y="2" width="6" height="12" rx="3"/><path d="M5 10v2a7 7 0 0 0 14 0v-2"/><path d="M12 19v3"/>',
    camera: '<path d="m22 8-6 4 6 4z"/><rect x="2" y="6" width="14" height="12" rx="2"/>',
    captions: '<rect x="3" y="5" width="18" height="14" rx="2"/><path d="M7 15h4M15 15h2M7 11h2M13 11h4"/>', // stremiowt-rs
    shuffle: '<path d="M16 3h5v5"/><path d="M4 20 21 3"/><path d="M21 16v5h-5"/><path d="M15 15l6 6"/><path d="M4 4l5 5"/>'
  };
  const icon = (name, size) => '<svg width="' + (size || 18) + '" height="' + (size || 18) + '" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">' + ICONS[name] + '</svg>';
  const CSS = `
#wt-fab, #wt-panel, #wt-chatbar { --wt-accent: var(--primary-accent-color, #7b5bf5); --wt-green: var(--secondary-accent-color, #22b365); --wt-red: var(--danger-accent-color, #dc2626);
  --wt-fg: var(--primary-foreground-color, rgba(255,255,255,.9)); --wt-muted: rgba(255,255,255,.55); --wt-glass: rgba(15,13,32,.72);
  font-family: PlusJakartaSans, "Segoe UI", system-ui, sans-serif; color: var(--wt-fg); box-sizing: border-box; -webkit-font-smoothing: antialiased; }
#wt-panel *, #wt-fab *, #wt-chatbar * { box-sizing: border-box; font-family: inherit; }
#wt-fab { position: fixed; z-index: 2147483647; display: flex; align-items: center; border: 1px solid rgba(255,255,255,.1); border-radius: 999px; cursor: pointer;
  background: var(--wt-glass); backdrop-filter: blur(20px) saturate(160%); -webkit-backdrop-filter: blur(20px) saturate(160%);
  box-shadow: 0 8px 28px rgba(0,0,0,.45); font-weight: 700; font-size: 14px; color: var(--wt-fg); transition: opacity .2s, box-shadow .2s, transform .2s, background .2s; }
#wt-fab:hover, #wt-fab.open { box-shadow: 0 8px 28px rgba(0,0,0,.45), 0 0 18px rgba(123,91,245,.45); border-color: rgba(123,91,245,.6); }
#wt-fab:active { transform: scale(.97); }
#wt-fab.drag { cursor: grabbing; transition: none !important; transform: scale(1.04); }
#wt-fab .wt-fab-ic { display: flex; align-items: center; justify-content: center; width: 28px; height: 28px; border-radius: 50%; background: var(--wt-accent); color: #fff; }
#wt-fab .wt-dot { width: 8px; height: 8px; border-radius: 50%; background: var(--wt-green); box-shadow: 0 0 8px var(--wt-green); }
#wt-fab .wt-count { display: flex; align-items: center; color: var(--wt-muted); font-weight: 600; }
#wt-fab.small { font-size: 12px; padding: 4px 12px 4px 4px; }
#wt-fab.small .wt-fab-ic { width: 24px; height: 24px; }
/* stremiowt-rs: the panel's sizes. Three for text, and 4, 8, 12 or 16 px between things. docs/adr/panel-fits-and-grows.md */
/* Stremio's own interface scale is a zoom of the whole page. Our places are in pixels of the window, so only what is inside follows it. */
#wt-fab, #wt-panel, #wt-grip { zoom: calc(1 / var(--interface-scale, 1)); }
#wt-fab > * { zoom: var(--interface-scale, 1); white-space: nowrap; overflow: visible; }
#wt-panel { --wt-big: 17px; --wt-text: 14px; --wt-small: 13px; --wt-zoom: 1; }
/* Stremio has « * { font-size: 1rem; overflow: hidden; word-break: break-word } » for the whole page. */
#wt-panel * { font-size: inherit; overflow: visible; word-break: normal; overflow-wrap: break-word; }
/* Not the panel itself: its place is in pixels of the window. */
#wt-panel > * { zoom: var(--wt-zoom); }
#wt-panel input:placeholder-shown { text-overflow: ellipsis; }
#wt-panel { position: fixed; z-index: 2147483647; width: 380px; max-height: calc(100vh - 150px); overflow: auto; padding: calc(16px * var(--wt-zoom));
  background: var(--wt-glass); backdrop-filter: blur(28px) saturate(160%); -webkit-backdrop-filter: blur(28px) saturate(160%);
  border: 1px solid rgba(255,255,255,.09); border-radius: 20px; box-shadow: 0 24px 64px rgba(0,0,0,.55), 0 0 15px rgba(123,91,245,.2);
  font-size: var(--wt-text); line-height: 1.4; animation: wt-in .18s ease-out; scrollbar-width: thin; scrollbar-color: rgba(255,255,255,.2) transparent; }
@keyframes wt-in { from { opacity: 0; transform: translateY(8px) scale(.98); } to { opacity: 1; transform: none; } }
#wt-panel .wt-head { display: flex; align-items: center; }
#wt-panel .wt-logo { display: flex; align-items: center; justify-content: center; width: 34px; height: 34px; border-radius: 11px; color: #fff;
  background: linear-gradient(135deg, var(--wt-accent), #5a3fd8); box-shadow: 0 0 15px rgba(123,91,245,.4); flex: none; }
#wt-panel .wt-title { flex: 1; font-weight: 700; font-size: var(--wt-big); }
#wt-panel .wt-sub { display: block; font-weight: 500; font-size: var(--wt-small); color: var(--wt-muted); }
#wt-panel .wt-ib { display: flex; align-items: center; justify-content: center; width: 32px; height: 32px; border: 0; border-radius: 50%; padding: 0; flex: none; font-weight: 700;
  background: transparent; color: var(--wt-muted); cursor: pointer; transition: background .15s, color .15s; }
#wt-panel .wt-ib:disabled { opacity: .35; cursor: default; }
#wt-panel .wt-ib:hover:enabled { background: rgba(255,255,255,.1); color: #fff; }
#wt-panel .wt-sec { margin-top: 12px; padding: 12px; border-radius: 14px; background: rgba(255,255,255,.05); border: 1px solid rgba(255,255,255,.05); display: flex; flex-direction: column; }
#wt-panel .wt-label { display: flex; align-items: center; font-weight: 700; color: var(--wt-fg); }
#wt-panel .wt-label svg { color: var(--wt-accent); }
#wt-panel .wt-hint { color: var(--wt-muted); font-size: var(--wt-small); }
#wt-panel .wt-code { text-align: center; font-size: 22px; font-weight: 800; letter-spacing: .12em; padding: 6px 0; color: #fff; user-select: all; }
#wt-panel .wt-btn { display: flex; align-items: center; justify-content: center; width: 100%; min-height: 44px; padding: 8px 16px; text-align: center; border-radius: 999px; cursor: pointer;
  font-weight: 700; font-size: var(--wt-text); color: #fff; border: 1px solid transparent; background: rgba(255,255,255,.08); transition: background .15s, box-shadow .15s, transform .1s, opacity .15s; }
#wt-panel .wt-input-choice { display: block; width: 100%; padding: 8px 12px; border: 0; border-radius: 9px; background: rgba(255,255,255,.07); color: inherit; text-align: start; font: inherit; cursor: pointer; }
#wt-panel .wt-input-choice:hover, #wt-panel .wt-input-choice[aria-pressed=true] { background: rgba(123,91,245,.32); }
#wt-panel .wt-btn:hover { background: rgba(255,255,255,.14); }
#wt-panel .wt-btn:active { transform: scale(.98); }
#wt-panel .wt-btn.primary { background: var(--wt-accent); }
#wt-panel .wt-btn.primary:hover { box-shadow: 0 0 15px rgba(123,91,245,.55); background: #8a6dff; }
#wt-panel .wt-btn.danger { background: transparent; border-color: rgba(220,38,38,.45); color: #ff8a8a; }
#wt-panel .wt-btn.danger:hover { background: rgba(220,38,38,.15); }
#wt-panel .wt-btn.done { background: var(--wt-green); }
#wt-panel .wt-btn:disabled { opacity: .45; cursor: default; box-shadow: none; }
#wt-panel .wt-field { display: flex; align-items: center; padding: 0 12px; border-radius: 12px; background: rgba(255,255,255,.06);
  border: 1px solid rgba(255,255,255,.08); color: var(--wt-muted); transition: border-color .15s, background .15s; }
#wt-panel .wt-field:focus-within { border-color: var(--wt-accent); background: rgba(123,91,245,.08); color: var(--wt-accent); }
#wt-panel .wt-field input { flex: 1; min-width: 0; height: 42px; border: 0; outline: 0; background: transparent; color: var(--wt-fg); font-size: var(--wt-text); padding: 0; }
#wt-panel .wt-field input::placeholder { color: rgba(255,255,255,.35); }
#wt-panel .wt-row { display: flex; align-items: center; cursor: pointer; font-weight: 600; }
#wt-panel .wt-row.off { cursor: default; }
#wt-panel .wt-row .wt-row-ic { color: var(--wt-muted); display: flex; }
#wt-panel .wt-row span.wt-grow { flex: 1; }
/* In Stremio the browser's own arrow is missing, and without one nothing says that these open. */
#wt-panel .wt-quality > summary { display: block; cursor: pointer; color: var(--wt-fg); font-weight: 600; }
#wt-panel .wt-quality > summary::after { content: " ▾"; }
#wt-panel .wt-quality[open] > summary::after { content: " ▴"; }
/* Stremio hides what is outside of any element, such as the light around the roulette's button. */
#wt-panel .wt-quality { overflow: visible; }
#wt-panel .wt-quality > summary.wt-label { display: flex; font-weight: 700; }
#wt-panel .wt-quality > summary.wt-label::after { margin-left: 5px; }
#wt-panel .wt-quality > * + * { margin-top: 12px; }
#wt-panel .wt-row .wt-input-choice { flex: none; width: auto; max-width: 48%; margin-left: 8px; }
#wt-panel input.wt-sw { appearance: none; -webkit-appearance: none; position: relative; flex: none; width: 38px; height: 22px; margin: 0; opacity: 1; border-radius: 999px;
  background: rgba(255,255,255,.18); cursor: inherit; transition: background .2s; }
#wt-panel input.wt-sw::before { content: ""; position: absolute; top: 3px; left: 3px; width: 16px; height: 16px; border-radius: 50%; background: #fff; transition: transform .2s; box-shadow: 0 1px 3px rgba(0,0,0,.4); }
#wt-panel input.wt-sw:checked { background: var(--wt-accent); }
#wt-panel input.wt-sw:checked::before { transform: translateX(16px); }
#wt-panel input.wt-sw:disabled { opacity: .6; }
/* stremiowt-rs: volume.js. All of it drawn here: Stremio's own style takes the browser's track away and leaves a lone knob. */
#wt-panel input.wt-volume { appearance: none; -webkit-appearance: none; flex: none; width: 90px; height: 22px; margin: 0; padding: 0; border: 0; outline: 0; opacity: 1; background: none; cursor: pointer; }
/* The fill ends under the middle of the knob, which stays inside the track. */
#wt-panel input.wt-volume::-webkit-slider-runnable-track { height: 4px; border-radius: 2px;
  background: linear-gradient(var(--wt-accent), var(--wt-accent)) 0 0 / calc(8px + (100% - 16px) * var(--wt-volume)) 100% no-repeat rgba(255,255,255,.25); }
#wt-panel input.wt-volume::-webkit-slider-thumb { appearance: none; -webkit-appearance: none; width: 16px; height: 16px; margin-top: -6px; border: 0; border-radius: 50%; background: #fff; box-shadow: 0 1px 3px rgba(0,0,0,.4); }
#wt-panel input.wt-volume:focus-visible::-webkit-slider-thumb { box-shadow: 0 0 0 3px var(--wt-accent); }
#wt-panel .wt-status { display: flex; align-items: center; margin-top: 12px; padding: 8px 12px; border-radius: 12px; font-weight: 600; background: rgba(34,179,101,.12); color: #6fe3a2; }
#wt-panel .wt-status.wait { background: rgba(255,165,0,.12); color: #ffc46b; }
#wt-panel .wt-status .wt-dot { width: 8px; height: 8px; border-radius: 50%; background: currentColor; box-shadow: 0 0 8px currentColor; }
#wt-panel .wt-member { display: flex; flex-wrap: wrap; align-items: center; font-weight: 600; }
/* As wide as its longest word at least. What has no room next to it then goes below. */
#wt-panel .wt-member .wt-who { flex: 1 1 90px; max-width: calc(100% - 38px); }
#wt-panel .wt-more small + small::before { content: "·"; margin: 0 4px; }
#wt-panel .wt-av { display: flex; align-items: center; justify-content: center; width: 30px; height: 30px; border-radius: 50%; font-size: var(--wt-small); font-weight: 800; color: #fff; flex: none; }
#wt-panel .wt-member.lost { opacity: .5; }
#wt-panel .wt-member.talks .wt-av { box-shadow: 0 0 0 2px var(--wt-green); }
#wt-panel .wt-member small { color: var(--wt-muted); font-weight: 500; font-size: var(--wt-small); }
#wt-panel .wt-msg { display: flex; align-items: flex-start; margin-top: 12px; color: var(--wt-muted); }
#wt-panel .wt-msg.err { color: #ff8a8a; }
#wt-panel .wt-msg svg { flex: none; margin-top: 1px; }
#wt-panel .wt-spin { width: 14px; height: 14px; flex: none; margin-top: 2px; border-radius: 50%; border: 2px solid rgba(255,255,255,.2); border-top-color: var(--wt-accent); animation: wt-spin .8s linear infinite; }
@keyframes wt-spin { to { transform: rotate(360deg); } }
#wt-panel .wt-foot { display: flex; align-items: center; margin: 12px 0; color: var(--wt-muted); font-size: var(--wt-small); }
#wt-panel kbd { all: unset; display: inline-block; margin: 0 2px; padding: 0 7px; line-height: 20px; font-size: var(--wt-small); font-weight: 700; color: var(--wt-fg); background: rgba(255,255,255,.12); border-radius: 6px; }
/* Espacements en marges : le navigateur intégré à Stremio est trop ancien pour « gap » en flexbox. */
#wt-fab > * + *, #wt-panel .wt-head > * + *, #wt-panel .wt-btn > * + *, #wt-panel .wt-status > * + *, #wt-panel .wt-msg > * + * { margin-left: 8px; }
#wt-panel .wt-label > * + *, #wt-panel .wt-member > * + *, #wt-panel .wt-row > * + * { margin-left: 8px; }
/* The slider and its number, together also when they go below a long name. */
#wt-panel .wt-caller > .wt-level { display: flex; flex: none; align-items: center; margin-left: auto; padding-left: 8px; }
#wt-panel .wt-field > * + * { margin-left: 8px; }
#wt-panel .wt-head > .wt-ib { margin-left: 4px; }
/* stremiowt-rs: Stremio's own style breaks any word, and a time next to a long name became "12:0" and "3". */
#wt-panel .wt-member > small { flex: none; white-space: nowrap; }
#wt-fab .wt-count > * + * { margin-left: 4px; }
#wt-panel .wt-foot > svg { margin-right: 8px; }
#wt-panel .wt-sec > * + * { margin-top: 12px; }
#wt-panel .wt-sec > .wt-hint { margin-top: 8px; }
/* stremiowt-rs: above the times and the line of Stremio's player. Stremio cuts everything at its box, so also our shadow. */
#wt-chatbar { position: fixed; left: 20px; bottom: 100px; overflow: visible; z-index: 2147483647; width: 440px; max-width: calc(100vw - 40px); }
/* stremiowt-rs: the edge of the panel that can be dragged. Outside of it, where its scrollbar is not in the way. */
#wt-grip { position: fixed; z-index: 2147483647; width: 12px; cursor: ew-resize; touch-action: none; }
#wt-grip::before { content: ""; position: absolute; top: 50%; left: 4px; width: 4px; height: 40px; margin-top: -20px; border-radius: 4px; background: rgba(255,255,255,.35); transition: background .15s; }
#wt-grip:hover::before, #wt-grip.drag::before { background: var(--primary-accent-color, #7b5bf5); }
#wt-chatbar .wt-bar { display: flex; align-items: center; height: 48px; padding: 0 6px 0 14px; border-radius: 999px; background: var(--wt-glass);
  backdrop-filter: blur(20px) saturate(160%); -webkit-backdrop-filter: blur(20px) saturate(160%); border: 1px solid rgba(123,91,245,.6);
  box-shadow: 0 8px 28px rgba(0,0,0,.45), 0 0 15px rgba(123,91,245,.3); }
#wt-chatbar .wt-bar-ic { display: flex; color: var(--wt-accent); }
#wt-chatbar .wt-bar input { flex: 1; min-width: 0; height: 46px; margin: 0 10px; border: 0; outline: 0; padding: 0; background: transparent; color: var(--wt-fg); font-size: 15px; }
#wt-chatbar input::placeholder { color: rgba(255,255,255,.4); }
#wt-chatbar .wt-gifbtn { flex: none; height: 34px; padding: 0 14px; border-radius: 999px; border: 1px solid rgba(255,255,255,.15); background: rgba(255,255,255,.08);
  color: var(--wt-fg); font-weight: 800; font-size: 12px; letter-spacing: .06em; cursor: pointer; transition: background .15s, box-shadow .15s; }
#wt-chatbar .wt-gifbtn:hover { background: rgba(255,255,255,.16); }
#wt-chatbar .wt-gifbtn.on { background: var(--wt-accent); border-color: transparent; box-shadow: 0 0 12px rgba(123,91,245,.6); }
#wt-chatbar > .wt-hint { margin: 6px 0 0 16px; color: rgba(255,255,255,.6); font-size: 12px; text-shadow: 0 1px 2px #000; }
#wt-chatbar .wt-gifs { margin-bottom: 10px; padding: 14px; border-radius: 18px; background: var(--wt-glass); backdrop-filter: blur(28px) saturate(160%); -webkit-backdrop-filter: blur(28px) saturate(160%);
  border: 1px solid rgba(255,255,255,.09); box-shadow: 0 24px 64px rgba(0,0,0,.55); animation: wt-in .18s ease-out; }
#wt-chatbar .wt-field { display: flex; align-items: center; padding: 0 12px; border-radius: 12px; background: rgba(255,255,255,.06); border: 1px solid rgba(255,255,255,.08); color: var(--wt-muted); }
#wt-chatbar .wt-field:focus-within { border-color: var(--wt-accent); color: var(--wt-accent); }
#wt-chatbar .wt-field > * + * { margin-left: 10px; }
#wt-chatbar .wt-field input { flex: 1; min-width: 0; height: 40px; border: 0; outline: 0; padding: 0; background: transparent; color: var(--wt-fg); font-size: 14px; }
#wt-chatbar .wt-gifs > .wt-hint { margin: 10px 2px; color: var(--wt-muted); font-size: 12px; }
#wt-chatbar .wt-grid { display: flex; flex-wrap: wrap; max-height: 300px; overflow: auto; margin: -3px; scrollbar-width: thin; scrollbar-color: rgba(255,255,255,.2) transparent; }
#wt-chatbar .wt-grid img { width: calc(33.333% - 6px); height: 96px; margin: 3px; object-fit: cover; border-radius: 10px; cursor: pointer; background: rgba(255,255,255,.06); transition: transform .12s, box-shadow .12s; }
#wt-chatbar .wt-grid img:hover { transform: scale(1.04); box-shadow: 0 0 0 2px var(--wt-accent); }
#wt-roulette { position: fixed; top: 0; left: 0; right: 0; bottom: 0; z-index: 2147483647; display: flex; flex-direction: column; align-items: center; justify-content: center;
  overflow: hidden; background: rgba(6,8,22,.88); backdrop-filter: blur(10px); -webkit-backdrop-filter: blur(10px); color: #fff;
  font-family: PlusJakartaSans, "Segoe UI", system-ui, sans-serif; --wt-accent: var(--primary-accent-color, #7b5bf5); animation: wt-in .2s ease-out; }
#wt-roulette * { box-sizing: border-box; font-family: inherit; }
#wt-roulette .wt-r-top { position: absolute; top: 16px; right: 16px; display: flex; z-index: 3; }
#wt-roulette .wt-r-icon { width: 40px; height: 40px; margin-left: 8px; border-radius: 50%; border: 1px solid rgba(255,255,255,.15); background: rgba(255,255,255,.08);
  color: #fff; font-size: 17px; cursor: pointer; }
/* Marge autour du contenu : sans elle, les lueurs (bouton, carte principale, gagnant) sont coupées net au bord de cette zone. */
#wt-roulette .wt-r-body { display: flex; flex-direction: column; align-items: center; max-width: 100vw; padding: 40px 60px 70px; }
#wt-roulette .wt-r-title { font-size: 26px; font-weight: 800; text-align: center; margin: 0 16px 6px; }
#wt-roulette .wt-r-sub { font-size: 14px; color: rgba(255,255,255,.7); text-align: center; margin: 0 16px 8px; }
#wt-roulette .wt-r-compat { font-size: 13px; color: #c9b8ff; text-align: center; margin: 0 16px 16px; }
#wt-roulette .wt-r-window { position: relative; width: 920px; max-width: 94vw; height: 380px; overflow: hidden; margin-top: -10px;
  -webkit-mask-image: linear-gradient(90deg, transparent, #000 15%, #000 85%, transparent); mask-image: linear-gradient(90deg, transparent, #000 15%, #000 85%, transparent); }
/* La rangée qui défile est plus haute que les affiches : l'affiche gagnante, agrandie, ne doit pas être coupée à ses bords. */
#wt-roulette .wt-r-reel { position: absolute; top: 30px; left: 0; display: flex; align-items: center; padding: 40px 0; }
#wt-roulette .wt-r-card { flex: none; width: 160px; height: 240px; margin: 0 8px; border-radius: 14px; overflow: hidden; position: relative;
  background: #1b1d33 center / cover no-repeat; box-shadow: 0 10px 30px rgba(0,0,0,.5); transition: transform .4s, box-shadow .4s, opacity .6s, filter .6s; }
#wt-roulette .wt-r-card span { position: absolute; left: 0; right: 0; bottom: 0; padding: 26px 8px 8px; font-size: 12px; font-weight: 700; line-height: 1.25;
  background: linear-gradient(transparent, rgba(0,0,0,.85)); }
#wt-roulette .wt-r-card.mys { background: linear-gradient(135deg, #2a1f5e, #13112b); }
#wt-roulette .wt-r-card.mys::before { content: "?"; position: absolute; top: 50%; left: 0; right: 0; margin-top: -40px; text-align: center; font-size: 64px; font-weight: 800; color: rgba(255,255,255,.35); }
#wt-roulette .wt-r-card.mys span { display: none; }
#wt-roulette .wt-r-card.flip { animation: wt-flip .6s ease-out; }
@keyframes wt-flip { from { transform: perspective(900px) rotateY(90deg) scale(1.08); } to { transform: perspective(900px) rotateY(0) scale(1.08); } }
#wt-roulette .wt-r-card.win { transform: scale(1.08); box-shadow: 0 0 0 3px var(--wt-accent), 0 0 40px rgba(123,91,245,.8); }
#wt-roulette .wt-r-mark { position: absolute; top: 0; bottom: 0; left: 50%; width: 3px; margin-left: -1px; background: var(--wt-accent); box-shadow: 0 0 14px var(--wt-accent); z-index: 1; }
#wt-roulette .wt-r-finalists { display: flex; justify-content: center; margin-top: 18px; }
#wt-roulette .wt-r-slot { width: 144px; height: 216px; margin: 0 10px; border-radius: 14px; border: 2px dashed rgba(255,255,255,.18); position: relative; transition: transform .3s; }
#wt-roulette .wt-r-slot.filled { border-color: transparent; }
#wt-roulette .wt-r-slot .wt-r-card { width: 140px; height: 210px; margin: 1px; }
#wt-roulette .wt-r-slot.hot { transform: scale(1.07); }
#wt-roulette .wt-r-slot.hot .wt-r-card { box-shadow: 0 0 0 3px #ff5c5c, 0 0 30px rgba(255,92,92,.7); }
#wt-roulette .wt-r-slot.out .wt-r-card { opacity: .25; filter: grayscale(1); }
#wt-roulette .wt-r-slot.out::after { content: "✖"; position: absolute; top: 50%; left: 0; right: 0; margin-top: -48px; text-align: center; font-size: 80px; color: #ff5c5c; text-shadow: 0 0 20px #000; }
#wt-roulette .wt-r-slot.champion { transform: scale(1.12); }
#wt-roulette .wt-r-slot.champion .wt-r-card { box-shadow: 0 0 0 3px #ffd34d, 0 0 50px rgba(255,211,77,.8); }
#wt-roulette .wt-r-result { display: flex; align-items: center; margin-top: 24px; max-width: 94vw; animation: wt-in .3s ease-out; }
#wt-roulette .wt-r-result img { width: 92px; height: 138px; border-radius: 10px; object-fit: cover; margin-right: 18px; flex: none; }
#wt-roulette .wt-r-name { font-size: 22px; font-weight: 800; }
#wt-roulette .wt-r-meta { font-size: 13px; color: rgba(255,255,255,.7); margin-top: 4px; }
#wt-roulette .wt-r-btns { display: flex; flex-wrap: wrap; margin-top: 12px; }
#wt-roulette .wt-r-btns button, #wt-roulette .wt-r-vote button { height: 40px; padding: 0 18px; margin: 0 8px 8px 0; border-radius: 999px; border: 1px solid rgba(255,255,255,.2);
  background: rgba(255,255,255,.08); color: #fff; font-weight: 700; font-size: 14px; cursor: pointer; }
#wt-roulette .wt-r-btns button.primary { background: var(--wt-accent); border-color: transparent; }
#wt-roulette .wt-r-again { justify-content: center; margin-top: 14px; }
#wt-roulette .wt-r-btns button.veto { border-color: rgba(255,92,92,.6); color: #ff9a9a; }
#wt-roulette .wt-r-vote { display: none; align-items: center; margin-top: 4px; }
#wt-roulette .wt-r-vote button { font-size: 20px; padding: 0 16px; }
#wt-roulette .wt-r-vote button.on { background: var(--wt-accent); border-color: transparent; }
#wt-roulette .wt-r-vote span { font-size: 13px; color: rgba(255,255,255,.75); margin-right: 12px; }
#wt-roulette .wt-r-banner { margin-top: 18px; font-size: 22px; font-weight: 800; text-align: center; animation: wt-in .3s ease-out; }
#wt-roulette .wt-r-spin { width: 46px; height: 46px; border-radius: 50%; border: 4px solid rgba(255,255,255,.15); border-top-color: var(--wt-accent); animation: wt-spin .8s linear infinite; margin-bottom: 18px; }
#wt-roulette .wt-r-react { position: absolute; bottom: 18px; left: 0; right: 0; display: flex; justify-content: center; z-index: 3; }
#wt-roulette .wt-r-react button { width: 44px; height: 44px; margin: 0 4px; border-radius: 50%; border: 1px solid rgba(255,255,255,.12); background: rgba(255,255,255,.07);
  font-size: 22px; cursor: pointer; transition: transform .1s; }
#wt-roulette .wt-r-react button:active { transform: scale(.85); }
#wt-roulette .wt-float { position: absolute; bottom: 70px; z-index: 2; font-size: 34px; text-align: center; pointer-events: none; animation: wt-rise 2.6s ease-out forwards; }
#wt-roulette .wt-float small { display: block; font-size: 11px; font-weight: 700; color: rgba(255,255,255,.8); }
@keyframes wt-rise { from { transform: translateY(0) scale(.6); opacity: 0; } 15% { opacity: 1; transform: translateY(-40px) scale(1.1); } to { transform: translateY(-420px) scale(1); opacity: 0; } }
#wt-roulette .wt-confetti { position: absolute; top: -20px; width: 9px; height: 14px; border-radius: 2px; z-index: 2; pointer-events: none; animation: wt-fall 2.4s linear forwards; }
@keyframes wt-fall { to { top: 105%; transform: rotate(720deg) translateX(40px); } }
#wt-r-feedback { position: fixed; right: 20px; bottom: 90px; z-index: 2147483647; display: flex; align-items: center; padding: 12px 14px; border-radius: 16px;
  background: rgba(15,13,32,.92); border: 1px solid rgba(123,91,245,.5); color: #fff; font: 600 14px "Segoe UI", system-ui, sans-serif; box-shadow: 0 12px 40px rgba(0,0,0,.5); }
#wt-r-feedback .wt-artl { display: inline-flex; align-items: center; } #wt-r-feedback .wt-art { margin-right: 8px; display: inline-flex; } #wt-r-feedback span { font-size: inherit; }
#wt-r-feedback button { margin-left: 8px; width: 38px; height: 38px; border-radius: 50%; border: 0; background: rgba(255,255,255,.1); font-size: 18px; cursor: pointer; }
#wt-roulette.picker .wt-r-react { display: none; }
#wt-roulette .wt-pick-hero { position: relative; display: flex; align-items: center; width: 640px; max-width: 92vw; margin-top: 16px; padding: 22px 26px; border-radius: 22px;
  overflow: hidden; text-align: left; background: linear-gradient(130deg, #7b5bf5, #4b2fd0 55%, #ff5c8a); border: 2px solid rgba(255,255,255,.85);
  box-shadow: 0 0 0 4px rgba(123,91,245,.25), 0 18px 50px rgba(123,91,245,.45); transition: transform .15s ease-out; --mx: 50%; }
#wt-roulette .wt-pick-hero::after { content: ""; position: absolute; top: 0; bottom: 0; left: calc(var(--mx) - 60%); width: 120%; pointer-events: none;
  background: linear-gradient(105deg, transparent 40%, rgba(255,255,255,.22) 50%, transparent 60%); }
#wt-roulette .wt-pick-hero::before { content: "✓"; position: absolute; top: 14px; right: 16px; width: 28px; height: 28px; border-radius: 50%; background: #fff; color: #4b2fd0;
  font-weight: 900; text-align: center; line-height: 28px; }
#wt-roulette .wt-pick-hero .wt-pick-em { font-size: 56px; margin-right: 20px; }
#wt-roulette .wt-pick-hero .wt-pick-name { font-size: 22px; margin-top: 0; }
#wt-roulette .wt-pick-hero .wt-pick-tag { font-size: 13px; max-width: 470px; }
#wt-roulette .wt-pick-hero-theme { margin-top: 8px; font-size: 15px; font-weight: 800; }
#wt-roulette .wt-pick-hero-theme:empty { display: none; }
#wt-roulette .wt-pick-em { line-height: 1; filter: drop-shadow(0 4px 10px rgba(0,0,0,.4)); }
#wt-roulette .wt-pick-name { font-weight: 800; }
#wt-roulette .wt-pick-tag { line-height: 1.35; color: rgba(255,255,255,.88); margin-top: 4px; }
#wt-roulette .wt-themes-label { margin-top: 20px; font-size: 13px; color: rgba(255,255,255,.55); }
#wt-roulette .wt-themes { display: flex; flex-wrap: wrap; justify-content: center; max-width: 680px; margin-top: 6px; }
#wt-roulette .wt-theme { margin: 4px; height: 34px; padding: 0 14px; border-radius: 999px; border: 1px solid rgba(255,255,255,.14); background: rgba(255,255,255,.06);
  color: rgba(255,255,255,.85); font-size: 13px; font-weight: 700; cursor: pointer; transition: background .15s, border-color .15s, transform .1s; }
#wt-roulette .wt-theme:hover { background: rgba(255,255,255,.12); transform: translateY(-1px); }
#wt-roulette .wt-theme.on { color: #fff; border-color: transparent; background: linear-gradient(90deg, #7b5bf5, #ff5c8a); }
#wt-roulette .wt-theme-gem.on { background: linear-gradient(90deg, #f9e27d, #b8860b); color: #2a1a00; }
#wt-roulette .wt-opts { display: flex; flex-wrap: wrap; justify-content: center; margin-top: 10px; }
#wt-roulette .wt-opt { display: flex; align-items: center; margin: 4px 8px; height: 34px; padding: 0 6px 0 12px; border-radius: 999px; border: 0; background: transparent;
  color: rgba(255,255,255,.7); font-size: 13px; font-weight: 700; cursor: pointer; }
#wt-roulette .wt-opt .wt-pick-sw { margin-left: 10px; transform: scale(.8); }
#wt-roulette .wt-opt.on { color: #fff; }
#wt-roulette .wt-opt.on .wt-pick-sw { background: var(--wt-accent); }
#wt-roulette .wt-opt.on .wt-pick-sw::before { transform: translateX(18px); }
#wt-roulette .wt-opt.off { opacity: .35; cursor: default; }
#wt-roulette .wt-pick-sw { position: relative; width: 42px; height: 24px; border-radius: 999px; background: rgba(255,255,255,.2); flex: none; transition: background .2s; }
#wt-roulette .wt-pick-sw::before { content: ""; position: absolute; top: 3px; left: 3px; width: 18px; height: 18px; border-radius: 50%; background: #fff; transition: transform .2s; }
#wt-roulette .wt-pick-go { margin-top: 18px; height: 58px; padding: 0 34px; border: 0; border-radius: 999px; color: #fff; font-size: 18px; font-weight: 800; cursor: pointer;
  background: linear-gradient(90deg, #7b5bf5, #ff5c8a); box-shadow: 0 10px 34px rgba(123,91,245,.6); animation: wt-pulse 1.6s ease-in-out infinite; }
@keyframes wt-pulse { 0%, 100% { transform: scale(1); } 50% { transform: scale(1.05); box-shadow: 0 10px 44px rgba(255,92,138,.7); } }
#wt-panel .wt-rbig { display: flex; align-items: center; justify-content: center; width: 100%; height: 56px; border: 0; border-radius: 16px; cursor: pointer; color: #fff;
  font-weight: 800; font-size: 16px; background: linear-gradient(90deg, #7b5bf5, #ff5c8a); box-shadow: 0 8px 24px rgba(123,91,245,.45); transition: transform .12s, box-shadow .2s; }
#wt-panel .wt-rbig:hover { transform: translateY(-2px); box-shadow: 0 12px 30px rgba(255,92,138,.55); }
#wt-panel .wt-rbig .wt-rbig-ic { font-size: 24px; margin-right: 8px; }
#wt-roulette .wt-art, #wt-panel .wt-art { display: inline-flex; flex: none; filter: drop-shadow(0 3px 6px rgba(0,0,0,.45)); }
#wt-roulette .wt-artl, #wt-panel .wt-artl { display: inline-flex; align-items: center; }
#wt-roulette .wt-artl > .wt-art, #wt-panel .wt-artl > .wt-art { margin-right: 6px; }
#wt-roulette .wt-r-title.wt-artl > .wt-art { margin-right: 12px; }
#wt-roulette .wt-plus { margin: 0 6px 0 2px; font-weight: 800; }
/* Stremio impose « * { font-size: 1rem } » : nos textes reprennent la taille de leur conteneur. */
#wt-roulette span, #wt-panel .wt-artl span, #wt-panel .wt-rbig span, #wt-panel .wt-rchoice span { font-size: inherit; }
#wt-roulette .wt-r-subicons { display: flex; flex-wrap: wrap; justify-content: center; align-items: center; }
#wt-roulette .wt-r-subicons > * { margin: 2px 10px; }
#wt-roulette .wt-pick-hero > .wt-art { margin-right: 18px; }
#wt-roulette .wt-src { display: flex; margin-top: 14px; padding: 4px; border-radius: 999px; background: rgba(255,255,255,.08); border: 1px solid rgba(255,255,255,.12); }
#wt-roulette .wt-src-tab { height: 36px; padding: 0 20px; border: 0; border-radius: 999px; background: transparent; color: rgba(255,255,255,.75); font-size: 14px; font-weight: 700; cursor: pointer; transition: background .2s, color .2s; }
#wt-roulette .wt-src-tab:hover { color: #fff; background: rgba(255,255,255,.08); }
#wt-roulette .wt-src-tab.on { color: #fff; background: linear-gradient(90deg, #7b5bf5, #ff5c8a); box-shadow: 0 4px 16px rgba(123,91,245,.45); }
#wt-roulette .wt-genres-box { display: flex; flex-direction: column; align-items: center; width: 680px; max-width: 92vw; margin-top: 6px; }
#wt-roulette .wt-genres { display: flex; flex-wrap: wrap; justify-content: center; margin-top: 6px; }
#wt-roulette .wt-genre { margin: 4px; height: 34px; padding: 0 14px; border-radius: 999px; border: 1px solid rgba(255,255,255,.14); background: rgba(255,255,255,.06); color: #fff; font-size: 14px; font-weight: 600; cursor: pointer; transition: background .2s, transform .12s; }
#wt-roulette .wt-genre:hover { background: rgba(255,255,255,.12); transform: translateY(-1px); }
#wt-roulette .wt-genre.on { border-color: transparent; background: linear-gradient(90deg, #7b5bf5, #ff5c8a); }
#wt-roulette .wt-genre.shake { animation: wt-shake .35s; }
@keyframes wt-shake { 25% { transform: translateX(-4px); } 75% { transform: translateX(4px); } }
#wt-roulette .wt-pick-go:disabled { opacity: .4; cursor: default; animation: none; }
#wt-roulette .wt-pick-why { margin-top: 8px; min-height: 18px; font-size: 13px; color: #ffc46b; }
#wt-roulette .wt-list { display: flex; flex-direction: column; width: 760px; max-width: 92vw; margin-top: 14px; }
#wt-roulette .wt-search { height: 44px; padding: 0 18px; border-radius: 999px; border: 1px solid rgba(255,255,255,.18); background: rgba(0,0,0,.35); color: #fff; font-size: 15px; outline: none; }
#wt-roulette .wt-search:focus { border-color: rgba(123,91,245,.8); box-shadow: 0 0 0 3px rgba(123,91,245,.25); }
#wt-roulette .wt-results { display: flex; overflow-x: auto; margin-top: 10px; padding-bottom: 6px; min-height: 0; }
#wt-roulette .wt-results:empty { display: none; }
#wt-roulette .wt-results .wt-hint { padding: 6px 4px; color: rgba(255,255,255,.6); font-size: 13px; }
#wt-roulette .wt-res { flex: none; display: flex; flex-direction: column; width: 92px; margin-right: 8px; padding: 4px; border: 2px solid transparent; border-radius: 12px; background: transparent; color: #fff; cursor: pointer; text-align: left; }
#wt-roulette .wt-res:hover, #wt-roulette .wt-res.sel { border-color: rgba(123,91,245,.8); background: rgba(123,91,245,.15); }
#wt-roulette .wt-res-pic, #wt-roulette .wt-tile-pic { width: 100%; aspect-ratio: 2 / 3; border-radius: 8px; background: rgba(255,255,255,.08) center / cover no-repeat; }
/* stremiowt-rs: a long page must not squeeze the names found. */
#wt-roulette .wt-results { flex: none; }
/* stremiowt-rs: which of them are series. */
#wt-roulette .wt-res-pic, #wt-roulette .wt-tile-pic { position: relative; }
#wt-roulette .wt-series { position: absolute; left: 5px; bottom: 5px; padding: 2px 6px; border-radius: 6px; background: rgba(0,0,0,.75); color: #fff; font-size: 10px; font-weight: 700; }
#wt-roulette .wt-res.in .wt-res-pic { box-shadow: inset 0 0 0 3px #22b365; }
#wt-roulette .wt-res-name { margin-top: 4px; font-size: 12px; font-weight: 700; line-height: 1.2; max-height: 2.4em; overflow: hidden; }
#wt-roulette .wt-res-year { font-size: 11px; color: rgba(255,255,255,.55); }
#wt-roulette .wt-preview { display: none; margin-top: 10px; padding: 14px; border-radius: 16px; background: rgba(15,13,32,.75); border: 1px solid rgba(123,91,245,.4); text-align: left; }
#wt-roulette .wt-preview.on { display: flex; }
#wt-roulette .wt-prev-pic { flex: none; width: 110px; aspect-ratio: 2 / 3; border-radius: 10px; margin-right: 16px; background: rgba(255,255,255,.08) center / cover no-repeat; box-shadow: 0 8px 24px rgba(0,0,0,.5); }
#wt-roulette .wt-prev-info { display: flex; flex-direction: column; min-width: 0; }
#wt-roulette .wt-prev-name { font-size: 19px; font-weight: 800; }
#wt-roulette .wt-prev-meta { margin-top: 4px; font-size: 13px; color: #ffd76b; font-weight: 600; }
#wt-roulette .wt-prev-desc { margin-top: 8px; font-size: 13px; line-height: 1.4; color: rgba(255,255,255,.82); display: -webkit-box; -webkit-line-clamp: 4; -webkit-box-orient: vertical; overflow: hidden; }
#wt-roulette .wt-prev-btns { display: flex; flex-wrap: wrap; margin-top: auto; padding-top: 10px; }
#wt-roulette .wt-prev-btns button { height: 36px; margin: 0 8px 0 0; padding: 0 16px; border: 0; border-radius: 999px; color: #fff; font-size: 14px; font-weight: 700; cursor: pointer; }
#wt-roulette .wt-prev-add { background: linear-gradient(90deg, #7b5bf5, #ff5c8a); }
#wt-roulette .wt-prev-add:disabled { cursor: default; opacity: .6; }
#wt-roulette .wt-prev-add.done { background: #22b365; opacity: 1; }
#wt-roulette .wt-prev-trailer { background: rgba(255,255,255,.12); }
#wt-roulette .wt-list-head { display: flex; align-items: center; justify-content: space-between; margin-top: 14px; font-size: 14px; font-weight: 800; }
#wt-roulette .wt-list-clear { height: 28px; padding: 0 12px; border: 1px solid rgba(255,92,92,.5); border-radius: 999px; background: transparent; color: #ff8a8a; font-size: 12px; font-weight: 700; cursor: pointer; }
#wt-roulette .wt-list-grid { display: flex; flex-wrap: wrap; max-height: 230px; overflow-y: auto; margin-top: 6px; }
#wt-roulette .wt-list-grid .wt-hint { padding: 10px 0; color: rgba(255,255,255,.6); font-size: 13px; }
#wt-roulette .wt-tile { position: relative; display: flex; flex-direction: column; width: 84px; margin: 4px 8px 4px 0; cursor: pointer; }
#wt-roulette .wt-tile-x { position: absolute; top: 4px; right: 4px; width: 22px; height: 22px; border: 0; border-radius: 50%; background: rgba(0,0,0,.7); color: #fff; font-size: 11px; cursor: pointer; opacity: 0; transition: opacity .15s; }
#wt-roulette .wt-tile:hover .wt-tile-x { opacity: 1; }
#wt-roulette .wt-tile-name { margin-top: 3px; font-size: 11px; font-weight: 700; line-height: 1.2; max-height: 2.4em; overflow: hidden; }
#wt-roulette .wt-tile-by { font-size: 10px; color: rgba(255,255,255,.5); }
#wt-roulette.picker .wt-r-body { max-height: 100vh; overflow-y: auto; justify-content: flex-start; padding-top: 30px; }
#wt-panel .wt-rlist { display: flex; align-items: center; justify-content: center; width: 100%; height: 40px; margin-top: 8px; border: 1px solid rgba(255,255,255,.14); border-radius: 12px; background: rgba(255,255,255,.06); color: var(--wt-fg); font-weight: 700; font-size: 14px; cursor: pointer; }
#wt-panel .wt-rlist:hover { background: rgba(255,255,255,.12); }
#wt-panel .wt-rlist span { font-size: inherit; }
#wt-panel .wt-rlist .wt-art { margin-right: 8px; }
#wt-roulette .wt-pick-hero-theme { display: flex; align-items: center; }
#wt-roulette .wt-theme, #wt-roulette .wt-opt { display: inline-flex; align-items: center; }
#wt-roulette .wt-theme > .wt-art { margin: 0 6px 0 -4px; }
#wt-roulette .wt-opt > .wt-art { margin-right: 6px; }
#wt-roulette .wt-pick-go { display: inline-flex; align-items: center; }
#wt-roulette .wt-pick-go > .wt-art { margin-right: 10px; }
#wt-panel .wt-rbig > .wt-art { margin-right: 8px; }
#wt-panel .wt-rchoice { display: flex; flex-wrap: wrap; align-items: center; }
#wt-panel .wt-rchoice > * { margin: 2px 8px 2px 0; }
#wt-panel .wt-rchoice .wt-plus { margin: 0 6px 0 0; }
#wt-roulette .wt-bgs { display: flex; align-items: center; margin-top: 18px; font-size: 12px; color: rgba(255,255,255,.55); }
#wt-roulette .wt-bg-pick { margin-left: 8px; height: 28px; padding: 0 12px; border-radius: 999px; border: 1px solid rgba(255,255,255,.14); background: rgba(255,255,255,.05);
  color: rgba(255,255,255,.75); font-size: 12px; font-weight: 700; cursor: pointer; }
#wt-roulette .wt-bg-pick.on { background: #fff; color: #1a1030; border-color: transparent; }
/* Décors de fond : un seul est visible, selon le choix de chacun. */
#wt-roulette .wt-r-decor { position: absolute; top: 0; left: 0; right: 0; bottom: 0; overflow: hidden; pointer-events: none; z-index: 0; }
#wt-roulette .wt-r-decor > div { position: absolute; display: none; }
#wt-roulette .wt-r-body, #wt-roulette .wt-r-top, #wt-roulette .wt-r-react { position: relative; z-index: 1; }
#wt-roulette .wt-r-top, #wt-roulette .wt-r-react { position: absolute; }
#wt-roulette.bg-cinema { background: radial-gradient(ellipse at 50% 0%, rgba(80,14,34,.96) 0%, rgba(20,4,11,.96) 60%, rgba(8,2,6,.97) 100%); }
#wt-roulette.bg-cinema .curtain { display: block; top: 0; bottom: 0; width: clamp(50px, 8vw, 140px);
  background: repeating-linear-gradient(90deg, #6d0f22 0 14px, #a11d36 14px 24px, #5a0b1b 24px 36px); box-shadow: inset 0 0 40px rgba(0,0,0,.6), 0 0 40px rgba(0,0,0,.7); }
#wt-roulette.bg-cinema .curtain.l { left: 0; border-bottom-right-radius: 70% 30%; }
#wt-roulette.bg-cinema .curtain.r { right: 0; border-bottom-left-radius: 70% 30%; }
#wt-roulette.bg-cinema .valance { display: block; left: 0; right: 0; top: 0; height: 34px; background: repeating-linear-gradient(90deg, #8a1a2e 0 22px, #6d0f22 22px 44px);
  box-shadow: 0 8px 20px rgba(0,0,0,.6); border-bottom: 3px solid #d4a24a; }
#wt-roulette.bg-spot { background: radial-gradient(ellipse at 50% 120%, rgba(43,26,94,.96) 0%, rgba(11,10,31,.96) 55%, rgba(5,5,15,.97) 100%); }
#wt-roulette.bg-spot .beam { display: block; top: -60px; width: 28vw; height: 140vh; background: linear-gradient(rgba(255,240,200,.16), transparent 75%); filter: blur(8px); transform-origin: top center; }
#wt-roulette.bg-spot .beam.b1 { left: 8vw; transform: rotate(-20deg); animation: wt-sweep1 9s ease-in-out infinite alternate; }
#wt-roulette.bg-spot .beam.b2 { right: 8vw; transform: rotate(20deg); animation: wt-sweep2 11s ease-in-out infinite alternate; }
@keyframes wt-sweep1 { to { transform: rotate(-8deg); } }
@keyframes wt-sweep2 { to { transform: rotate(9deg); } }
#wt-roulette.bg-spot .grain { display: block; top: 0; left: 0; right: 0; bottom: 0; opacity: .07; background-image: radial-gradient(#fff .6px, transparent .7px); background-size: 3px 3px; }
#wt-roulette.bg-aurora { background: rgba(7,8,24,.94); }
#wt-roulette.bg-aurora .blob { display: block; width: 46vw; height: 46vw; border-radius: 50%; filter: blur(90px); opacity: .5; }
#wt-roulette.bg-aurora .blob.x1 { background: #7b5bf5; top: -16vw; left: -12vw; animation: wt-drift 14s ease-in-out infinite alternate; }
#wt-roulette.bg-aurora .blob.x2 { background: #ff5c8a; bottom: -20vw; right: -14vw; animation: wt-drift 17s ease-in-out infinite alternate-reverse; }
#wt-roulette.bg-aurora .blob.x3 { background: #22d3ee; top: 30%; left: 34%; opacity: .2; animation: wt-drift 20s ease-in-out infinite alternate; }
@keyframes wt-drift { to { transform: translate(6vw, 4vw) scale(1.1); } }
#wt-roulette.lite { backdrop-filter: none; -webkit-backdrop-filter: none; }
#wt-roulette.lite .wt-r-decor .beam, #wt-roulette.lite .wt-r-decor .blob, #wt-roulette.lite .wt-r-decor .grain { display: none; }
#wt-roulette.lite .wt-r-window { -webkit-mask-image: none; mask-image: none; }
#wt-roulette.lite .wt-r-reel { will-change: transform; }
#wt-roulette.lite .wt-r-card:not(.win) { box-shadow: none; }
#wt-roulette.lite .wt-r-card { transition: none; }
/* Aurore sans halos animés : les mêmes couleurs, en dégradés fixes. */
#wt-roulette.lite.bg-aurora { background: radial-gradient(circle at 12% 8%, rgba(123,91,245,.5), transparent 42%), radial-gradient(circle at 88% 92%, rgba(255,92,138,.42), transparent 45%),
  radial-gradient(circle at 50% 55%, rgba(34,211,238,.12), transparent 40%), rgba(7,8,24,.97); }`;
  function ensureStyle() {
    if (document.getElementById('wt-panel-style')) return;
    const st = document.createElement('style');
    st.id = 'wt-panel-style';
    st.textContent = CSS;
    (document.head || document.documentElement).appendChild(st);
  }
  const make = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text != null) e.textContent = text; return e; };
  const withIcon = (el, name, text, size) => { el.innerHTML = icon(name, size); if (text != null) el.append(make('span', null, text)); return el; };
  const button = (ic, text, kind, onClick) => {
    const b = withIcon(make('button', 'wt-btn' + (kind ? ' ' + kind : '')), ic, text, 17);
    b.onclick = e => { e.stopPropagation(); onClick(b); };
    return b;
  };
  const section = (ic, title) => {
    const c = make('div', 'wt-sec');
    if (title) c.append(withIcon(make('div', 'wt-label'), ic, title, 16));
    return c;
  };
  const input = (ic, value, placeholder, onInput, onEnter) => {
    const f = make('label', 'wt-field');
    f.innerHTML = icon(ic, 16);
    const i = make('input');
    i.value = value || ''; i.placeholder = placeholder || ''; i.spellcheck = false;
    i.oninput = () => onInput(i.value);
    i.wtEnter = onEnter;
    f.append(i);
    return [f, i];
  };
  const toggle = (ic, text, checked, enabled, onChange) => {
    const row = make('label', 'wt-row' + (enabled ? '' : ' off'));
    row.append(withIcon(make('span', 'wt-row-ic'), ic, null, 16), make('span', 'wt-grow', text));
    const sw = make('input', 'wt-sw');
    sw.type = 'checkbox'; sw.checked = !!checked; sw.disabled = !enabled;
    sw.onchange = () => onChange(sw.checked);
    row.append(sw);
    return row;
  };
  const flash = (b, text) => {
    const old = b.innerHTML;
    withIcon(b, 'check', text, 17); b.classList.add('done');
    setTimeout(() => { b.innerHTML = old; b.classList.remove('done'); }, 1500);
  };
  const AV = ['#7b5bf5', '#22b365', '#e8569b', '#f59e0b', '#3b82f6', '#14b8a6', '#ef4444', '#a855f7'];
  const avatar = name => {
    let h = 0; for (const ch of name) h = (h * 31 + ch.charCodeAt(0)) | 0;
    const a = make('span', 'wt-av', (name.trim()[0] || '?').toUpperCase());
    a.style.background = AV[Math.abs(h) % AV.length];
    return a;
  };
  const send = (action, extra) => toNode(Object.assign({ type: 'panel', action }, extra || {}));
  // stremiowt-rs: the program has no window, so it cannot fill the clipboard on every desktop. The page can, during a click.
  // `done` tells the program whether it still has to.
  async function copy(text) {
    try { await navigator.clipboard.writeText(text); return true; } catch (e) {}
    const area = make('textarea');
    area.id = 'wt-copy';
    area.value = text;
    document.body.append(area);
    area.select();
    let done = false;
    try { done = document.execCommand('copy'); } catch (e) {}
    area.remove();
    return done;
  }

  function ensureFab() {
    ensureStyle();
    if (fab && document.body.contains(fab)) return;
    fab = make('button');
    fab.id = 'wt-fab';
    // Un glisser-déposer déplace le bouton ; seul un vrai clic (sans déplacement) ouvre ou ferme le panneau.
    fab.onclick = e => { e.stopPropagation(); if (Date.now() - fabDraggedAt < 400) return; panelOpen = !panelOpen; renderPanel(); };
    fab.addEventListener('pointerdown', e => {
      if (e.button !== 0) return;
      e.stopPropagation();
      const r = fab.getBoundingClientRect();
      fabDrag = { dx: e.clientX - r.left, dy: e.clientY - r.top, x0: e.clientX, y0: e.clientY, moved: false };
    });
    fab.addEventListener('mousedown', e => e.stopPropagation());
    document.body.appendChild(fab);
    placeFab();
  }

  // Position du bouton choisie à la souris, retenue sur ce PC : une pendant le film, une hors lecture.
  // Gardée en fraction de l'écran (centre du bouton) pour rester au même endroit quand la fenêtre change de taille.
  let fabPos = {}, fabDrag = null, fabDraggedAt = 0;
  try { fabPos = JSON.parse(localStorage.getItem('wt-fab-pos') || '{}') || {}; } catch (e) {}
  const fabKey = () => inPlayer() ? 'player' : 'home';
  const clamp = (v, lo, hi) => Math.max(lo, Math.min(hi, v));
  function moveFab(left, top) {
    const w = fab.offsetWidth, h = fab.offsetHeight;
    fab.style.left = clamp(left, 8, innerWidth - w - 8) + 'px';
    fab.style.top = clamp(top, 8, innerHeight - h - 8) + 'px';
    fab.style.right = 'auto'; fab.style.bottom = 'auto';
  }
  function applyFabPos() {
    const pos = fab && fabPos[fabKey()];
    if (pos && isFinite(pos.x) && isFinite(pos.y)) moveFab(pos.x * innerWidth - fab.offsetWidth / 2, pos.y * innerHeight - fab.offsetHeight / 2);
  }
  window.addEventListener('pointermove', e => {
    if (!fabDrag || !fab) return;
    if (!fabDrag.moved && Math.hypot(e.clientX - fabDrag.x0, e.clientY - fabDrag.y0) < 6) return;
    fabDrag.moved = true;
    fab.classList.add('drag');
    moveFab(e.clientX - fabDrag.dx, e.clientY - fabDrag.dy);
    if (panelOpen) placePanel();
  }, true);
  window.addEventListener('pointerup', () => {
    const d = fabDrag;
    fabDrag = null;
    if (!d || !d.moved || !fab) return;
    fab.classList.remove('drag');
    fabDraggedAt = Date.now();
    const r = fab.getBoundingClientRect();
    fabPos[fabKey()] = { x: (r.left + r.width / 2) / innerWidth, y: (r.top + r.height / 2) / innerHeight };
    try { localStorage.setItem('wt-fab-pos', JSON.stringify(fabPos)); } catch (e) {}
  }, true);
  window.addEventListener('resize', () => { applyFabPos(); if (panelOpen) placePanel(); });

  // Le panneau s'ouvre à côté du bouton : en dessous s'il est en haut de l'écran, au-dessus sinon,
  // aligné sur son bord droit s'il est à droite. Sans position choisie, aux places habituelles.
  function placePanel() {
    movePanel();
    if (W.cameras) W.cameras.arrange(); // stremiowt-rs: the panel would cover the pictures of a call
  }
  // stremiowt-rs: how large somebody wants the panel, kept on this computer. docs/adr/panel-fits-and-grows.md
  const SIZE_KEY = 'wt-panel-size', TEXTS = [0.9, 1, 1.15, 1.3, 1.5, 1.75];
  const PANEL_W = 380, NARROW_W = 280; // with text of size 1
  let size = {}, grip = null, freeEdge = 'left';
  try { size = JSON.parse(localStorage.getItem(SIZE_KEY) || '{}') || {}; } catch (e) {}
  const saveSize = () => { try { localStorage.setItem(SIZE_KEY, JSON.stringify(size)); } catch (e) {} };
  const textSize = () => TEXTS.indexOf(size.text) < 0 ? 1 : size.text;
  function sizePanel() {
    // Stremio's own text is 14 px, and up to 18 px on a large window.
    const page = getComputedStyle(document.documentElement);
    const theirs = clamp(parseFloat(page.fontSize) / 14 || 1, 1, 1.4) * (parseFloat(page.getPropertyValue('--interface-scale')) || 1);
    const most = innerWidth - 24, zoom = Math.floor(Math.min(theirs * textSize(), most / NARROW_W) * 1000 + 0.01) / 1000;
    const width = Math.round(clamp(size.width > 0 ? size.width : PANEL_W * zoom, NARROW_W * zoom, most));
    panelEl.style.setProperty('--wt-zoom', String(zoom));
    panelEl.style.width = width + 'px';
    return width;
  }
  const textButton = (label, title, step) => {
    const b = make('button', 'wt-ib', label), to = TEXTS[TEXTS.indexOf(textSize()) + step];
    b.title = b.ariaLabel = title;
    b.dataset.key = 'text' + step;
    b.disabled = !to;
    b.onclick = e => { e.stopPropagation(); size.text = to; saveSize(); renderPanel(); };
    return b;
  };
  // Not in the panel, whose content is replaced all the time: a drag goes on through that.
  function placeGrip() {
    if (!grip || !document.body.contains(grip)) {
      grip = make('div');
      grip.id = 'wt-grip';
      grip.title = T('Fais glisser pour élargir ou rétrécir le panneau. Double-clic : largeur habituelle.');
      ['click', 'mousedown'].forEach(type => grip.addEventListener(type, e => e.stopPropagation()));
      grip.addEventListener('pointerdown', e => {
        if (e.button !== 0) return;
        e.stopPropagation(); e.preventDefault();
        const x0 = e.clientX, from = panelEl.offsetWidth, way = freeEdge === 'left' ? -1 : 1;
        try { grip.setPointerCapture(e.pointerId); } catch (error) {}
        grip.classList.toggle('drag', true);
        grip.onpointermove = e => { size.width = Math.max(1, from + (e.clientX - x0) * way); placePanel(); };
      });
      ['pointerup', 'pointercancel', 'lostpointercapture'].forEach(type => grip.addEventListener(type, () => {
        if (!grip.onpointermove) return;
        grip.onpointermove = null;
        grip.classList.toggle('drag', false);
        if (size.width) size.width = panelEl.offsetWidth; // not beyond where it stopped
        saveSize();
      }));
      grip.addEventListener('dblclick', e => { e.stopPropagation(); delete size.width; saveSize(); placePanel(); });
      document.body.appendChild(grip);
      if (window.ResizeObserver) new ResizeObserver(placeGrip).observe(panelEl);
    }
    const { offsetLeft: left, offsetTop: top, offsetWidth: wide, offsetHeight: high } = panelEl;
    grip.style.cssText = wide ? 'top:' + top + 'px;height:' + high + 'px;left:' + (freeEdge === 'left' ? left - 12 : left + wide) + 'px' : 'display:none';
  }
  function movePanel() {
    if (!panelEl) return;
    if (panelEl.style.display !== 'none') putPanel(sizePanel());
    placeGrip();
  }
  function putPanel(pw) {
    const player = inPlayer();
    Object.assign(panelEl.style, { top: '', bottom: '', left: '', right: '', maxHeight: '' });
    if (!fab || !fabPos[fabKey()]) {
      Object.assign(panelEl.style, player ? { top: '108px', right: '16px' } : { bottom: '84px', right: '24px' });
      freeEdge = 'left';
      // Up to the edge of a window that is not wide enough for more.
      if (pw + 24 > innerWidth - 16) panelEl.style.right = '4px';
      return;
    }
    const r = fab.getBoundingClientRect(), W = innerWidth, H = innerHeight;
    freeEdge = r.left + r.width / 2 > W / 2 ? 'left' : 'right';
    panelEl.style.left = clamp(freeEdge === 'left' ? r.right - pw : r.left, 8, W - pw - 8) + 'px';
    if (r.top + r.height / 2 < H / 2) { panelEl.style.top = (r.bottom + 10) + 'px'; panelEl.style.maxHeight = (H - r.bottom - 26) + 'px'; }
    else { panelEl.style.bottom = (H - r.top + 10) + 'px'; panelEl.style.maxHeight = (r.top - 26) + 'px'; }
  }
  // Hors lecture : en bas à droite. Pendant un film : petit et discret en haut à droite, pour ne pas gêner les commandes.
  function placeFab() {
    if (!fab) return;
    const player = inPlayer(), s = panelState || {};
    fab.className = (player ? 'small' : '') + (panelOpen ? ' open' : '');
    fab.innerHTML = '<span class="wt-fab-ic">' + icon('users', player ? 14 : 16) + '</span>';
    if (s.mode === 'room') {
      fab.append(make('span', 'wt-dot'), make('span', null, s.room));
      fab.append(withIcon(make('span', 'wt-count'), 'user', String((s.members || []).length), 13));
    } else fab.append(make('span', null, 'Watch Together'));
    fab.style.cssText = player ? 'top:64px;right:16px;transition:opacity .4s, box-shadow .2s, transform .2s, background .2s' : 'bottom:24px;right:24px;padding:6px 18px 6px 6px';
    applyFabPos();
    fadeFab();
    fab.onmouseenter = () => { fabHover = true; fadeFab(); };
    fab.onmouseleave = () => { fabHover = false; wake(); };
  }
  window.addEventListener('hashchange', () => { placeFab(); if (panelOpen) renderPanel(); if (box) wake(); });

  // stremiowt-rs: the call of the room. Its sound is in a program of our own, this only shows and asks.
  // Its lists are our own: a `select` closes when the panel is drawn again, which can happen at any moment.
  let choosing = null;
  // The button that opens a list, and what it holds while it is open.
  function choices(key, title, current, names, chosen, pick) {
    const isOpen = choosing === key;
    const open = make('button', 'wt-input-choice', current + (isOpen ? ' ▴' : ' ▾'));
    open.title = title;
    open.ariaExpanded = String(isOpen);
    open.dataset.key = key;
    open.onclick = () => { choosing = isOpen ? null : key; renderPanel(); };
    if (!isOpen) return [open];
    return [open, ...names.map((name, i) => {
      const option = make('button', 'wt-input-choice', (i === chosen ? '✓ ' : '') + name);
      option.ariaPressed = String(i === chosen);
      option.dataset.key = key + '-' + i;
      option.onclick = () => { choosing = null; open.focus(); pick(i); renderPanel(); };
      return option;
    })];
  }
  let tuningOpen = false;
  function callQuality(sec, quality) {
    const tuning = make('details', 'wt-quality');
    tuning.open = tuningOpen;
    tuning.ontoggle = () => { if (tuning.isConnected) tuningOpen = tuning.open; };
    tuning.append(make('summary', null, T('Réglages de la caméra')));
    const change = (key, value) => send('camera-quality', { key, value });
    const choice = (key, label, values, unit, zero) => {
      const name = value => value ? value + unit : zero;
      const [open, ...options] = choices('call-' + key, label, name(quality[key]), values.map(name), values.indexOf(quality[key]), i => change(key, values[i]));
      const row = make('div', 'wt-row off');
      row.append(make('span', 'wt-grow', label), open);
      tuning.append(row, ...options);
    };
    choice('upload', T("Envoi de l'appel"), quality.budgets, ' kbit/s');
    choice('download', T("Réception de l'appel"), quality.budgets, ' kbit/s');
    choice('height', T('Résolution maximale envoyée'), quality.heights, 'p', T('Désactivée'));
    choice('fps', T('Images par seconde'), quality.frameRates, ' fps');
    choice('bitrate', T('Débit vidéo cible'), quality.videoRates, ' kbit/s', T('Selon la résolution'));
    tuning.append(toggle('camera', T("Préférer H.265 à l'envoi"), quality.hevc, true, on => change('hevc', on)));
    tuning.append(toggle('camera', T("Réduire l'envoi en cas de congestion"), quality.adaptive, true, on => change('adaptive', on)));
    tuning.append(toggle('camera', T('Recevoir les caméras'), quality.receive, true, on => change('receive', on)));
    tuning.append(button('camera', T('Rétablir les réglages par défaut'), '', () => change('reset', true)));
    sec.append(tuning);
    if (quality.sending) sec.append(make('div', 'wt-hint', T('Vidéo envoyée') + ': ' + quality.sending));
    if (quality.voiceOver) sec.append(make('div', 'wt-hint', T('Les voix seules peuvent dépasser le débit choisi.')));
    if (quality.receive && quality.paused) sec.append(make('div', 'wt-hint', T('Débit insuffisant pour certaines caméras.')));
  }

  function microphoneChoices(sec, call) {
    if (!call.microphones) return;
    if (call.missingMic) sec.append(make('div', 'wt-hint', call.missingMic));
    const title = T('Choisir le micro'), names = call.microphones;
    sec.append(...choices('call-mic', title, names[call.selectedMic] || title, names, call.selectedMic, i => send('use-mic', { name: i === 0 ? null : names[i] })));
  }
  // stremiowt-rs: the sentence in English is Cisco's, who want it here as it is, in every language.
  function codecChoices(sec, call) {
    if (!call.codec) return;
    const hint = text => sec.append(make('div', 'wt-hint', text));
    if (call.codec === 'offered') hint(T('Les caméras ont besoin d\'un codec vidéo. Il se télécharge chez Cisco (630 Ko), et tu peux le supprimer ici.'));
    if (call.codec === 'loading') hint(T('Téléchargement du codec vidéo…'));
    hint('OpenH264 Video Codec provided by Cisco Systems, Inc.');
    if (call.codec === 'offered') {
      sec.append(button('camera', T('Télécharger'), '', () => send('codec', { on: true })));
      sec.append(button('x', T('Non merci'), '', () => send('codec', { on: false })));
    }
    if (call.codec === 'here') sec.append(button('x', T('Supprimer le codec vidéo'), '', () => send('codec', { on: false })));
  }
  function callSection(call) {
    const sec = section('phone', T('Appel vocal'));
    call.people.forEach(p => {
      const row = make('div', 'wt-member wt-caller' + (p.lost ? ' lost' : ''));
      row.classList.toggle('talks', p.talks);
      row.append(avatar(p.name), make('span', 'wt-who', p.name));
      if (p.camera) row.append(withIcon(make('small'), 'camera', null, 15));
      W.volume.row(row, p); // stremiowt-rs: volume.js
      sec.append(row);
    });
    if (call.joined === 'no') {
      choosing = null;
      sec.append(button('phone', T("Rejoindre l'appel"), '', () => send('call', { on: true })));
      sec.append(make('div', 'wt-hint', call.hint));
      codecChoices(sec, call);
      return sec;
    }
    if (call.joined === 'joining') sec.append(make('div', 'wt-hint', T("Connexion à l'appel…")));
    else if (!call.people.length) sec.append(make('div', 'wt-hint', T("Personne d'autre dans l'appel pour l'instant.")));
    sec.append(toggle('mic', T('Micro'), call.mic, true, on => send('mic', { on })));
    microphoneChoices(sec, call);
    const quality = call.quality;
    sec.append(toggle('camera', T('Caméra'), call.camera, !quality || quality.height > 0 || call.camera, on => send('camera', { on })));
    if (call.cameraHint) sec.append(make('div', 'wt-hint', call.cameraHint));
    sec.append(toggle('camera', T('Voir ma propre image'), call.preview, true, on => send('preview', { on })));
    if (quality) callQuality(sec, quality);
    if (call.hiddenCameras) sec.append(button('camera', T('Voir les caméras'), '', () => send('cameras')));
    codecChoices(sec, call);
    W.stats.part(sec, call); // stremiowt-rs: stats.js
    sec.append(button('leave', T("Quitter l'appel"), 'danger', () => send('call', { on: false })));
    return sec;
  }
  // stremiowt-rs: people start and stop talking all the time, and a volume changes with every step of its slider. Drawing
  // the whole panel again each time would take the click away from under the mouse. Says whether that was all that is new.
  // If nothing is, the app wants the panel drawn again, because a switch may have moved without it.
  function onlyCallersAreNew(before, now) {
    const quiet = s => JSON.stringify(s, (key, value) => key === 'talks' || key === 'volume' ? undefined : value);
    if (W.volume.owed()) return false; // other people may be on the page still
    if (!before || !before.call || !now.call || quiet(before) !== quiet(now)) return false;
    if (JSON.stringify(before) === JSON.stringify(now)) return false;
    const rows = panelEl ? panelEl.querySelectorAll('.wt-caller') : [];
    now.call.people.forEach((p, i) => { if (rows[i]) { rows[i].classList.toggle('talks', p.talks); if (rows[i].wtVolume) rows[i].wtVolume(p); } });
    return true;
  }

  let rouletteOpened = false; // stremiowt-rs: the part of the panel, not the wheel
  function renderPanel() {
    ensureStyle();
    placeFab();
    if (!panelEl || !document.body.contains(panelEl)) {
      panelEl = make('div');
      panelEl.id = 'wt-panel';
      panelEl.onclick = e => e.stopPropagation();
      document.body.appendChild(panelEl);
    }
    const player = inPlayer();
    const wasHidden = panelEl.style.display === 'none';
    panelEl.style.cssText = panelOpen && panelState ? '' : 'display:none';
    placePanel();
    if (!panelOpen || !panelState) return;
    if (W.volume.putOff()) return; // stremiowt-rs: volume.js
    // L'animation d'ouverture ne rejoue qu'à l'ouverture, pas à chaque mise à jour.
    panelEl.style.animation = wasHidden || !panelEl.firstChild ? '' : 'none';
    // Garder le curseur dans le champ en cours de saisie quand on redessine.
    const focused = document.activeElement && panelEl.contains(document.activeElement) ? document.activeElement.dataset.key : null;
    panelEl.textContent = '';
    const s = panelState;
    if (nameVal == null) nameVal = s.name || '';
    if (s.invite && !codeVal && !s.asks) codeVal = s.invite;

    const head = make('div', 'wt-head');
    const logo = make('div', 'wt-logo'); logo.innerHTML = icon('users', 18);
    const title = make('div', 'wt-title', 'Watch Together');
    title.append(make('span', 'wt-sub', s.mode === 'room' ? T('Participants') + ' · ' + (s.members || []).length : 'stremiowt-rs')); // stremiowt-rs: our name
    const app = make('button', 'wt-ib'); app.innerHTML = icon('external', 17); app.title = 'stremiowt-rs'; // stremiowt-rs: our name
    app.onclick = e => { e.stopPropagation(); send('window'); };
    const close = make('button', 'wt-ib'); close.innerHTML = icon('x', 18);
    close.onclick = e => { e.stopPropagation(); panelOpen = false; renderPanel(); };
    head.append(logo, title);
    if (s.window) head.append(app); // stremiowt-rs: only for a program that has a window
    head.append(textButton('A−', T('Texte plus petit'), -1), textButton('A+', T('Texte plus grand'), 1), close); // stremiowt-rs
    panelEl.append(head);

    if (s.mode === 'room') {
      const st = make('div', 'wt-status' + (s.connected ? '' : ' wait'));
      st.append(make('span', 'wt-dot'), make('span', null, T(!s.connected ? 'Salon {0} · connexion…' : s.host ? 'Salon {0} · tu héberges' : 'Salon {0} · connecté', s.room)));
      panelEl.append(st);
      // stremiowt-rs: what the host has to know about the room, such as « friends cannot get in yet ».
      if (s.notice) { const n = make('div', 'wt-msg'); n.append(make('span', null, s.notice)); panelEl.append(n); }
      if (player && V5 && W.subtitles) panelEl.append(W.subtitles()); // stremiowt-rs: subtitles.js
      if (s.code) { // stremiowt-rs: whoever opened the room keeps the invite, also when someone else is the host
        const inv = section('link', T('Inviter des amis'));
        // stremiowt-rs: there is always a link, and the long code comes last. The page copies by itself.
        const isShort = s.code !== s.longCode;
        // Code court (« K7MQ2X9F ») : assez court pour être lu à voix haute ou recopié.
        if (isShort) inv.append(make('div', 'wt-code', s.code));
        const give = (ic, text, kind, done, action, what) => inv.append(button(ic, T(text), kind, async b => { flash(b, T(done).replace(' ✓', '')); send(action, { done: await copy(what) }); }));
        give('link', "Copier le lien d'invitation", 'primary', 'Lien copié ✓', 'copy-link', s.link);
        if (isShort) give('copy', 'Copier le code', '', 'Code copié ✓', 'copy-code', s.code);
        if (s.codeNote) inv.append(make('div', 'wt-hint', s.codeNote));
        give('copy', 'Copier le code long', '', 'Code copié ✓', 'copy-long', s.longCode);
        inv.append(make('div', 'wt-hint', T(s.hasPage ? "Le lien fait aussi télécharger StremioWT aux amis qui ne l'ont pas." : "Un ami qui a StremioWT a besoin du code long : le reste ne marche qu'avec stremiowt-rs.")));
        panelEl.append(inv);
      }
      const who = section('users', T('Participants'));
      (s.members || []).forEach((m, i) => {
        const at = m.indexOf(' · '), name = (at < 0 ? m : m.slice(0, at)).trim();
        const row = make('div', 'wt-member');
        // stremiowt-rs: what is said about a person is under their name, which gets the whole line.
        const about = make('div', 'wt-who'), more = make('div', 'wt-more');
        about.append(make('div', null, name), more);
        row.append(avatar(name), about);
        if (at >= 0) more.append(make('small', null, m.slice(at + 3)));
        W.ping.row(more, i, s); // stremiowt-rs: ping.js
        W.host.row(row, i, s); // stremiowt-rs: host.js
        who.append(row);
      });
      W.host.people(who, s);
      panelEl.append(who);
      if (s.call) panelEl.append(callSection(s.call)); // stremiowt-rs: the original has no calls
      const adm = section(null, null);
      // stremiowt-rs: no `adminLocked`. The original's Linux version forces this on, here it is the host's choice (docs/STREMIO.md).
      adm.append(toggle('crown', T('Hébergeur admin'), s.admin, s.host, on => send('admin', { on })));
      adm.append(make('div', 'wt-hint', s.host
        ? (s.admin ? T('Activé : toi seul peux mettre pause, avancer ou changer d\'épisode. Les autres suivent.') : T('Désactivé : tout le monde peut mettre pause, avancer ou changer d\'épisode.'))
        : (s.admin ? T("Activé par l'hôte : seul l'hôte contrôle la lecture.") : T('Désactivé : tout le monde peut mettre pause, avancer ou changer d\'épisode.'))));
      panelEl.append(adm);
      // Roulette : un film tiré au sort selon les goûts de tout le salon (historique Stremio de chacun).
      // stremiowt-rs: at the bottom, and closed until somebody opens it.
      const rouSec = section(null, null), rou = make('details', 'wt-quality');
      rou.append(withIcon(make('summary', 'wt-label'), 'shuffle', T('Roulette'), 16));
      rou.open = rouletteOpened;
      rou.ontoggle = () => {
        if (!document.body.contains(rou) || rou.open === rouletteOpened) return;
        rouletteOpened = rou.open;
        if (rouletteOpened) rouSec.scrollIntoView({ block: 'nearest' });
      };
      const big = make('button', 'wt-rbig');
      big.append(art('wheel', 30), make('span', null, T('Lancer la roulette')));
      big.onclick = e => { e.stopPropagation(); panelOpen = false; renderPanel(); roulettePicker(); };
      // Seul l'hôte fait tourner la roue ; les invités la voient tourner chez eux.
      const listBtn = make('button', 'wt-rlist');
      listBtn.append(art('list', 20), make('span', null, T(together.series ? 'Notre liste' : 'Notre liste de films') + (rouletteList.known ? ' (' + listed().length + ')' : '')));
      listBtn.onclick = e => { e.stopPropagation(); panelOpen = false; renderPanel(); roulettePicker('list'); };
      // stremiowt-rs: a guest may start it too, if the host's program can do that.
      if (mayStart() && together.series && !s.admin) rou.append(make('div', 'wt-hint', T('Tout le salon peut lancer la roulette et ajouter des films et des séries.')));
      if (mayStart()) rou.append(big, rouletteChoice('wt-hint wt-rchoice'), listBtn);
      else rou.append(make('div', 'wt-hint', T('Seul l\'hôte peut lancer la roulette, mais tout le monde peut ajouter des films à la liste.')), listBtn);
      rouSec.append(rou);
      panelEl.append(rouSec);
      const foot = make('div', 'wt-foot');
      foot.innerHTML = icon('chat', 15);
      const tip = T('Touche T dans Stremio'), k = tip.search(/\bT\b/);
      if (k >= 0) foot.append(tip.slice(0, k), make('kbd', null, 'T'), tip.slice(k + 1)); else foot.append(tip);
      panelEl.append(foot);
      panelEl.append(button('leave', T('Quitter'), 'danger', () => send('leave')));
    } else {
      const busy = s.mode === 'busy';
      const me = section('user', T('Ton pseudo'));
      const [nameF, nameIn] = input('user', nameVal, '', v => { nameVal = v; }, null);
      nameIn.dataset.key = 'name'; nameIn.maxLength = 32; nameIn.disabled = busy;
      me.append(nameF);
      panelEl.append(me);

      const host = section('play', T('Héberger un salon'));
      const hb = button('play', T('Héberger un salon'), 'primary', () => send('host', { name: nameVal }));
      hb.disabled = busy;
      host.append(hb);
      if (!s.asks) panelEl.append(host);

      const join = section('login', T('Rejoindre un salon'));
      const doJoin = () => { const code = s.asks ? s.invite : codeVal.trim(); if (code) send('join', { name: nameVal, code }); };
      // stremiowt-rs: short codes can be off.
      const [codeF, codeIn] = input('link', codeVal, s.shortCodes ? T("Colle le lien ou tape le code reçu") : T("Colle ou tape le code reçu (WT-…)"), v => { codeVal = v; }, doJoin);
      codeIn.dataset.key = 'code'; codeIn.disabled = busy;
      if (!s.asks) nameIn.wtEnter = doJoin; // stremiowt-rs: whoever types their name has not said yes to a link
      const jb = button('login', T('Rejoindre'), '', doJoin);
      jb.disabled = busy;
      join.append(codeF, jb);
      if (!s.asks) panelEl.append(join);
      else { // stremiowt-rs: a link was clicked, and any web page can have made it
        const ask = section('login', T('Rejoindre ce salon ?'));
        const which = make('div', s.invite.length > 20 ? 'wt-hint' : 'wt-code', s.invite); // to compare with the friend's
        which.style.wordBreak = 'break-all';
        ask.append(which, make('div', 'wt-hint', T("Celui qui l'a ouvert verra ton pseudo et ton adresse IP. Dis oui seulement si le lien vient d'un ami.")),
          button('login', T('Rejoindre'), 'primary', doJoin), button('x', T('Non'), '', () => send('dismiss')));
        panelEl.append(ask);
      }

      if (s.message) {
        const m = make('div', 'wt-msg' + (s.error ? ' err' : ''));
        if (busy) m.append(make('span', 'wt-spin')); else if (s.error) m.innerHTML = icon('alert', 16);
        m.append(make('span', null, s.message));
        panelEl.append(m);
      }
      // stremiowt-rs: opening a room can take minutes, and nothing else in the panel works meanwhile.
      if (busy) panelEl.append(button('x', T('Annuler'), 'danger', () => send('leave')));
    }
    if (focused) { const f = panelEl.querySelector('[data-key="' + focused + '"]'); if (f) { f.focus(); if (f.setSelectionRange && f.type !== 'range') f.setSelectionRange(f.value.length, f.value.length); } }
  }

  // ---- Roulette : la même roue tourne chez tout le monde et s'arrête sur le film tiré par l'hôte ----
  // Tout le spectacle (rotation, battle royale, éliminations) est calculé par l'hôte et rejoué à l'identique ici :
  // la page ne choisit rien, elle anime. Le vote, le veto et les réactions repartent vers l'appli.
  let rouletteEl = null, rouletteTimer = 0, rouletteState = null, rouletteAnim = 0;
  // Stremio 4 (Qt) dessine la page sans l'aide de la carte graphique : le flou plein écran, le masque de la roue,
  // les ombres de 70 affiches et les halos animés le figeaient. Version allégée, même déroulé ('wt-lite' = '1' la force ailleurs).
  const rouletteLite = () => { if (!V5) return true; try { return localStorage.getItem('wt-lite') === '1'; } catch (e) { return false; } };
  // Genres du catalogue de Stremio (en anglais) → texte français, qui sert de clé aux traductions.
  const GENRE_FR = { Action: 'Action', Adventure: 'Aventure', Animation: 'Animation', Biography: 'Biographie', Comedy: 'Comédie', Crime: 'Policier',
    Documentary: 'Documentaire', Drama: 'Drame', Family: 'Famille', Fantasy: 'Fantastique', History: 'Histoire', Horror: 'Horreur', Mystery: 'Mystère',
    Romance: 'Romance', 'Sci-Fi': 'Science-fiction', Sport: 'Sport', Thriller: 'Thriller', War: 'Guerre', Western: 'Western' };
  const genreName = g => T(GENRE_FR[g] || g);
  // ---- Icônes dessinées de la roulette (SVG 64×64) : identiques sur Windows, Mac et Linux, sans fichier image ----
  // Chaque dessin reçoit un préfixe unique pour ses dégradés : plusieurs exemplaires peuvent cohabiter dans la page.
  const ART = {
    // Logo : une roue de roulette vue de face, avec son repère.
    wheel: p => `
      <defs><linearGradient id="${p}a" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#9b7bff"/><stop offset="1" stop-color="#5a3fd8"/></linearGradient>
      <linearGradient id="${p}b" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#ff7aa2"/><stop offset="1" stop-color="#ff3d77"/></linearGradient>
      <radialGradient id="${p}h" cx=".4" cy=".35" r=".7"><stop offset="0" stop-color="#fff6c9"/><stop offset="1" stop-color="#f2b33d"/></radialGradient></defs>
      <circle cx="32" cy="34" r="27" fill="#1a1440"/><circle cx="32" cy="34" r="25" fill="url(#${p}a)"/>
      ${[0, 1, 2, 3, 4, 5, 6, 7].map(i => { const a1 = (i * 45 - 90) * Math.PI / 180, a2 = ((i + 1) * 45 - 90) * Math.PI / 180;
        return i % 2 ? '' : `<path d="M32 34 L${32 + 25 * Math.cos(a1)} ${34 + 25 * Math.sin(a1)} A25 25 0 0 1 ${32 + 25 * Math.cos(a2)} ${34 + 25 * Math.sin(a2)}Z" fill="url(#${p}b)"/>`; }).join('')}
      <circle cx="32" cy="34" r="25" fill="none" stroke="#fff" stroke-opacity=".35" stroke-width="1.5"/>
      <circle cx="32" cy="34" r="9" fill="url(#${p}h)"/><circle cx="32" cy="34" r="3" fill="#a5620f"/>
      <path d="M32 13 l-6 -9 h12z" fill="#fff"/><path d="M32 13 l-6 -9 h12z" fill="none" stroke="#1a1440" stroke-width="1.5" stroke-linejoin="round"/>`,

    // Le mélange des goûts : un pot de pop-corn rayé qui déborde.
    popcorn: p => `
      <defs><linearGradient id="${p}k" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#fffbe9"/><stop offset="1" stop-color="#ffd978"/></linearGradient>
      <clipPath id="${p}c"><path d="M13 27 H51 L46 59 H18Z"/></clipPath></defs>
      ${[[20, 22, 8], [30, 17, 9], [41, 21, 8], [25, 12, 7], [37, 11, 7], [14, 27, 6], [49, 27, 6], [31, 25, 8]].map(([x, y, r]) =>
        `<circle cx="${x}" cy="${y}" r="${r}" fill="url(#${p}k)" stroke="#e8b34a" stroke-width="1.2"/>`).join('')}
      <g clip-path="url(#${p}c)"><rect x="10" y="26" width="44" height="34" fill="#fff"/>
      ${[0, 1, 2, 3, 4].map(i => `<path d="M${9 + i * 10} 26 h5 l-3 34 h-5z" fill="#ef3b4f"/>`).join('')}</g>
      <path d="M13 27 H51 L46 59 H18Z" fill="none" stroke="#7a1020" stroke-opacity=".35" stroke-width="1.5"/>
      <rect x="11" y="25" width="42" height="5" rx="2.5" fill="#d92b40"/>`,

    // Horreur : une citrouille sculptée qui s'illumine de l'intérieur.
    pumpkin: p => `
      <defs><radialGradient id="${p}o" cx=".45" cy=".4" r=".75"><stop offset="0" stop-color="#ffb04d"/><stop offset="1" stop-color="#e2580f"/></radialGradient>
      <radialGradient id="${p}g" cx=".5" cy=".5" r=".6"><stop offset="0" stop-color="#fff3a0"/><stop offset="1" stop-color="#ffb300"/></radialGradient></defs>
      <path d="M30 14 q2 -8 9 -9" stroke="#3f7d2a" stroke-width="4" fill="none" stroke-linecap="round"/>
      <ellipse cx="20" cy="37" rx="13" ry="20" fill="url(#${p}o)"/><ellipse cx="44" cy="37" rx="13" ry="20" fill="url(#${p}o)"/>
      <ellipse cx="32" cy="37" rx="14" ry="21" fill="url(#${p}o)"/>
      <path d="M32 17 v40 M22 19 q-6 18 0 36 M42 19 q6 18 0 36" stroke="#b9420a" stroke-opacity=".45" stroke-width="1.5" fill="none"/>
      <path d="M18 31 l7 -6 l3 8z M46 31 l-7 -6 l-3 8z" fill="url(#${p}g)" stroke="#5a1d02" stroke-width="1.2" stroke-linejoin="round"/>
      <path d="M17 41 q15 12 30 0 l-4 2 l-3 -2 l-4 3 l-4 -3 l-4 3 l-4 -3 l-3 2z" fill="url(#${p}g)" stroke="#5a1d02" stroke-width="1.2" stroke-linejoin="round"/>`,

    // Nanar : un clap de cinéma cabossé, avec un pansement.
    clap: p => `
      <defs><linearGradient id="${p}d" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#3b3d52"/><stop offset="1" stop-color="#1c1d2b"/></linearGradient></defs>
      <rect x="9" y="25" width="46" height="32" rx="4" fill="url(#${p}d)"/>
      <g transform="rotate(-16 10 24)"><rect x="9" y="14" width="46" height="10" rx="2" fill="#f4f4f8"/>
      ${[0, 1, 2, 3, 4].map(i => `<path d="M${12 + i * 10} 14 h6 l-5 10 h-6z" fill="#1c1d2b"/>`).join('')}</g>
      <path d="M30 26 l-3 9 l5 4 l-4 9" stroke="#8b8fae" stroke-width="1.6" fill="none" stroke-linecap="round"/>
      <g transform="rotate(30 42 43)"><rect x="33" y="39" width="20" height="8" rx="4" fill="#ffcf9e"/><rect x="40" y="39" width="6" height="8" fill="#f2b37a"/>
      <circle cx="36.5" cy="43" r=".9" fill="#c98a52"/><circle cx="49.5" cy="43" r=".9" fill="#c98a52"/></g>
      <text x="17" y="50" font-family="Arial Black,Arial" font-weight="900" font-size="9" fill="#ffd34d">0/10</text>`,

    // Années 90 : une cassette VHS aux couleurs rétro.
    vhs: p => `
      <defs><linearGradient id="${p}r" x1="0" y1="0" x2="1" y2="0"><stop offset="0" stop-color="#ff3dbb"/><stop offset=".5" stop-color="#ffb347"/><stop offset="1" stop-color="#22d3ee"/></linearGradient></defs>
      <rect x="6" y="15" width="52" height="34" rx="4" fill="#1b1b26"/><rect x="6" y="15" width="52" height="34" rx="4" fill="none" stroke="#3a3a50" stroke-width="1.5"/>
      <rect x="11" y="19" width="42" height="11" rx="2" fill="url(#${p}r)"/>
      <text x="14" y="27.5" font-family="Arial Black,Arial" font-weight="900" font-size="7" fill="#1b1b26">VHS · 1994</text>
      <rect x="16" y="33" width="32" height="12" rx="6" fill="#0d0d14"/>
      ${[22, 42].map(x => `<circle cx="${x}" cy="39" r="4.5" fill="#f4f4f8"/><circle cx="${x}" cy="39" r="1.6" fill="#1b1b26"/>
        ${[0, 60, 120].map(a => `<rect x="${x - .6}" y="35" width="1.2" height="2.2" fill="#1b1b26" transform="rotate(${a} ${x} 39)"/>`).join('')}`).join('')}`,

    // Pépite cachée : un diamant taillé qui scintille.
    gem: p => `
      <defs><linearGradient id="${p}1" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#dff6ff"/><stop offset="1" stop-color="#5ac8ff"/></linearGradient>
      <linearGradient id="${p}2" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#3fa7ff"/><stop offset="1" stop-color="#1c5fd6"/></linearGradient></defs>
      <path d="M18 14 H46 L57 27 L32 58 L7 27Z" fill="url(#${p}2)"/>
      <path d="M18 14 L25 27 H39 L46 14Z" fill="url(#${p}1)"/><path d="M7 27 H25 L18 14Z M57 27 H39 L46 14Z" fill="#9fe0ff"/>
      <path d="M25 27 L32 58 L39 27Z" fill="#7fd0ff"/><path d="M7 27 L32 58 L25 27Z" fill="#2b7fe0"/>
      <path d="M18 14 H46 L57 27 L32 58 L7 27Z" fill="none" stroke="#fff" stroke-opacity=".6" stroke-width="1.2" stroke-linejoin="round"/>
      <path d="M52 6 l1.6 4 l4 1.6 l-4 1.6 l-1.6 4 l-1.6 -4 l-4 -1.6 l4 -1.6z" fill="#fff"/>`,

    // Moins de 1 h 40 : un chronomètre, l'aiguille avant la fin du tour.
    timer: p => `
      <defs><linearGradient id="${p}t" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#5eead4"/><stop offset="1" stop-color="#0d9488"/></linearGradient></defs>
      <rect x="28" y="5" width="8" height="7" rx="2" fill="#0f766e"/><rect x="25" y="3" width="14" height="4" rx="2" fill="#14b8a6"/>
      <path d="M47 13 l5 -4 l3 3 l-4 5z" fill="#0f766e"/>
      <circle cx="32" cy="36" r="24" fill="url(#${p}t)"/><circle cx="32" cy="36" r="19" fill="#f4fffd"/>
      <path d="M32 17 A19 19 0 1 1 15.6 26.5 L32 36Z" fill="#99f6e4"/>
      ${[...Array(12)].map((_, i) => `<rect x="31.2" y="18.5" width="1.6" height="${i % 3 ? 2.5 : 4}" fill="#0f766e" transform="rotate(${i * 30} 32 36)"/>`).join('')}
      <path d="M32 36 L18.5 28" stroke="#0b3b37" stroke-width="2.6" stroke-linecap="round"/><circle cx="32" cy="36" r="2.6" fill="#0b3b37"/>`,

    // Surprise : un dé en relief.
    dice: p => `
      <path d="M32 6 L56 19 L32 32 L8 19Z" fill="#ffffff"/><path d="M8 19 L32 32 V59 L8 46Z" fill="#e6e3ff"/><path d="M56 19 L32 32 V59 L56 46Z" fill="#c9c3ff"/>
      <path d="M32 6 L56 19 V46 L32 59 L8 46 V19Z M8 19 L32 32 L56 19 M32 32 V59" fill="none" stroke="#5a3fd8" stroke-width="1.6" stroke-linejoin="round"/>
      <ellipse cx="32" cy="19" rx="3.2" ry="2" fill="#ff3d77"/>
      <ellipse cx="14" cy="28" rx="2" ry="2.6" fill="#5a3fd8"/><ellipse cx="20" cy="38" rx="2" ry="2.6" fill="#5a3fd8"/><ellipse cx="26" cy="48" rx="2" ry="2.6" fill="#5a3fd8"/>
      <ellipse cx="38" cy="38" rx="2" ry="2.6" fill="#5a3fd8"/><ellipse cx="50" cy="28" rx="2" ry="2.6" fill="#5a3fd8"/>
      <ellipse cx="38" cy="50" rx="2" ry="2.6" fill="#5a3fd8"/><ellipse cx="50" cy="40" rx="2" ry="2.6" fill="#5a3fd8"/>`,

    // Battle royale : deux épées croisées.
    swords: p => `
      <defs><linearGradient id="${p}s" x1="0" y1="0" x2="1" y2="0"><stop offset="0" stop-color="#ffffff"/><stop offset="1" stop-color="#9aa4c4"/></linearGradient></defs>
      ${[45, -45].map(a => `<g transform="rotate(${a} 32 32)">
        <path d="M29 6 h6 v34 l-3 4 l-3 -4z" fill="url(#${p}s)" stroke="#4b5374" stroke-width="1"/>
        <rect x="22" y="40" width="20" height="4" rx="2" fill="#f2b33d"/><rect x="30" y="44" width="4" height="10" rx="1.5" fill="#7a4a1c"/>
        <circle cx="32" cy="56" r="3" fill="#f2b33d"/></g>`).join('')}`,

    // Affiches cachées : une carte retournée avec un point d'interrogation.
    hidden: p => `
      <defs><linearGradient id="${p}m" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#8b6cff"/><stop offset="1" stop-color="#3b1fa8"/></linearGradient></defs>
      <rect x="20" y="10" width="30" height="44" rx="5" fill="#2a2450" transform="rotate(12 35 32)"/>
      <rect x="14" y="10" width="30" height="44" rx="5" fill="url(#${p}m)" stroke="#fff" stroke-opacity=".5" stroke-width="1.5" transform="rotate(-8 29 32)"/>
      <text x="29" y="42" text-anchor="middle" font-family="Arial Black,Arial" font-weight="900" font-size="26" fill="#fff" transform="rotate(-8 29 32)">?</text>`,
    // Notre liste : une feuille de films cochés, avec une étoile.
    list: p => `
      <defs><linearGradient id="${p}l" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#ff7aa8"/><stop offset="1" stop-color="#7b5bf5"/></linearGradient></defs>
      <rect x="12" y="8" width="38" height="48" rx="7" fill="url(#${p}l)" stroke="#fff" stroke-opacity=".5" stroke-width="1.5"/>
      <rect x="24" y="4" width="14" height="8" rx="3" fill="#2a2450" stroke="#fff" stroke-opacity=".6" stroke-width="1.2"/>
      <path d="M18 22l3 3 5-6M18 33l3 3 5-6M18 44l3 3 5-6" fill="none" stroke="#fff" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round"/>
      <path d="M30 22h14M30 33h14M30 44h10" stroke="#fff" stroke-opacity=".85" stroke-width="2.6" stroke-linecap="round"/>
      <path d="M50 40l2.6 5.3 5.8.8-4.2 4.1 1 5.8-5.2-2.7-5.2 2.7 1-5.8-4.2-4.1 5.8-.8z" fill="#ffd76b" stroke="#2a2450" stroke-width="1.2"/>`,
  };
  let artId = 0;
  const art = (name, size) => { const e = document.createElement('span'); e.className = 'wt-art';
    e.innerHTML = '<svg width="' + size + '" height="' + size + '" viewBox="0 0 64 64">' + ART[name]('wa' + (++artId)) + '</svg>'; return e; };
  // Une icône suivie d'un texte.
  const artLabel = (name, size, text, cls) => { const e = make('span', 'wt-artl' + (cls ? ' ' + cls : '')); e.append(art(name, size), make('span', null, text)); return e; };
  const MODE_ART = { classic: 'popcorn', horror: 'pumpkin', nanar: 'clap', '90s': 'vhs', gem: 'gem', short: 'timer', surprise: 'dice' };
  const ROULETTE_MODES = { classic: ['🎬', 'Classique'], horror: ['🎃', 'Horreur'], nanar: ['🤣', 'Nanar'], '90s': ['📼', 'Années 90'],
    gem: ['💎', 'Pépite cachée'], short: ['⏱️', 'Moins de 1 h 40'] };
  const ROULETTE_BGS = [['cinema', 'Salle de cinéma'], ['spot', 'Projecteurs'], ['aurora', 'Aurore']];
  const REACTIONS = ['🔥', '😂', '😱', '🤞', '😍', '💀', '👏', '🍿'];
  const CARD_W = 176; // largeur d'une affiche + ses marges
  // Choix gardés d'une fois sur l'autre sur ce PC (mode, battle royale, mystère, son).
  const rouletteOpts = { mode: 'classic', battle: false, mystery: false, surprise: false, muted: false, bg: 'cinema', source: 'taste', genres: [] };
  try { Object.assign(rouletteOpts, JSON.parse(localStorage.getItem('wt-roulette') || '{}')); } catch (e) {}
  const saveRouletteOpts = () => { try { localStorage.setItem('wt-roulette', JSON.stringify(rouletteOpts)); } catch (e) {} };
  if (['taste', 'genres', 'list'].indexOf(rouletteOpts.source) < 0) rouletteOpts.source = 'taste';
  if (!Array.isArray(rouletteOpts.genres)) rouletteOpts.genres = [];
  // Source des films : « taste » (le mélange des goûts), « genres » (genres choisis, 4 au plus), « list » (Notre liste).
  const rouletteSource = () => rouletteOpts.source === 'genres' && !rouletteOpts.genres.length ? 'taste' : rouletteOpts.source;
  // stremiowt-rs: what our program adds to the original's roulette, `docs/adr/roulette-together.md`: we may start it as guests,
  // the list takes series, and these are in it.
  const together = { room: null, start: false, series: false, items: [] };
  const mayStart = () => !!panelState && (!!panelState.host || (together.start && !panelState.admin));
  const listed = () => rouletteList.films.concat(together.items);
  const listMax = () => rouletteList.max + together.items.length;
  const ofRoom = s => {
    const room = s.mode === 'room' ? s.room : null;
    if (room === together.room) return;
    Object.assign(together, { room, start: false, series: false, items: [] });
    if (room) toNode({ type: 'rs-roulette-get' });
  };
  function rouletteTogether(msg) {
    together.start = !!msg.start;
    together.series = !!msg.series;
    together.items = (together.series && msg.items || []).filter(f => f && /^tt\d+$/.test(f.id)).slice(0, 100).map(f => Object.assign({}, f, { series: true }));
    rouletteRedraw();
  }
  function rouletteRedraw() {
    if (listRender) listRender();
    if (pickerRefresh && rouletteEl && rouletteEl.classList.contains('picker')) pickerRefresh();
    if (panelOpen) renderPanel();
  }
  // The host's program answers a guest at once, unless it is busy with somebody else's wheel.
  let startAsked = 0;
  const startHeard = () => { clearTimeout(startAsked); startAsked = 0; };
  const launchRoulette = () => {
    if (startAsked) return;
    if (!panelState || !panelState.host) startAsked = setTimeout(() => { startAsked = 0; toast(T('Roulette impossible pour le moment. Réessaie dans un instant.'), 5000); }, 5000);
    const source = rouletteSource(), extra = { source, genres: source === 'genres' ? rouletteOpts.genres.slice(0, 4) : [] };
    toNode(Object.assign(rouletteOpts.surprise && source !== 'list'
      ? { type: 'roulette', mode: ['classic', 'horror', 'nanar', '90s', 'gem', 'short'][Math.floor(Math.random() * 6)], battle: Math.random() < 0.4, mystery: Math.random() < 0.4 }
      : { type: 'roulette', mode: rouletteOpts.mode, battle: !!rouletteOpts.battle, mystery: !!rouletteOpts.mystery }, extra));
  };

  // Sons de la roue, fabriqués sur place (aucun fichier) : tic à chaque affiche, fanfare, élimination, veto.
  let audioCtx = null;
  function sfx(kind, n) {
    if (rouletteOpts.muted) return;
    try {
      audioCtx = audioCtx || new (window.AudioContext || window.webkitAudioContext)();
      if (audioCtx.state === 'suspended') audioCtx.resume();
      const t0 = audioCtx.currentTime;
      const note = (freq, at, dur, type, vol) => {
        const o = audioCtx.createOscillator(), g = audioCtx.createGain();
        o.type = type; o.frequency.value = freq;
        g.gain.setValueAtTime(vol, t0 + at); g.gain.exponentialRampToValueAtTime(0.0001, t0 + at + dur);
        o.connect(g); g.connect(audioCtx.destination); o.start(t0 + at); o.stop(t0 + at + dur + 0.02);
      };
      if (kind === 'tick') note(850 + (n % 6) * 40, 0, 0.035, 'square', 0.025);
      else if (kind === 'win') [523, 659, 784, 1047].forEach((f, i) => note(f, i * 0.11, 0.25, 'triangle', 0.08));
      else if (kind === 'out') { note(170, 0, 0.35, 'sawtooth', 0.05); note(110, 0.1, 0.45, 'sawtooth', 0.05); }
      else if (kind === 'veto') { note(300, 0, 0.18, 'square', 0.05); note(200, 0.18, 0.4, 'square', 0.05); }
      else if (kind === 'hover') note(1300, 0, 0.04, 'sine', 0.02);
      else if (kind === 'select') { note(660, 0, 0.07, 'triangle', 0.06); note(990, 0.06, 0.1, 'triangle', 0.05); }
    } catch (e) {}
  }

  function rouletteStop() { clearTimeout(rouletteTimer); cancelAnimationFrame(rouletteAnim); rouletteAnim = 0; if (rouletteState) clearInterval(rouletteState.countdown); }
  function rouletteClose() { rouletteStop(); rouletteState = null; if (rouletteEl) rouletteEl.remove(); rouletteEl = null; }

  // Le cadre de la roulette (bouton son, fermer, barre de réactions) ; renvoie la zone centrale, vidée.
  function rouletteBody() {
    ensureStyle();
    if (!rouletteEl || !document.body.contains(rouletteEl)) {
      rouletteEl = make('div');
      rouletteEl.id = 'wt-roulette';
      ['pointerdown', 'mousedown', 'click', 'dblclick'].forEach(t => rouletteEl.addEventListener(t, e => e.stopPropagation()));
      const top = make('div', 'wt-r-top');
      const snd = make('button', 'wt-r-icon', rouletteOpts.muted ? '🔇' : '🔊');
      snd.onclick = () => { rouletteOpts.muted = !rouletteOpts.muted; snd.textContent = rouletteOpts.muted ? '🔇' : '🔊'; saveRouletteOpts(); };
      const x = make('button', 'wt-r-icon', '✕');
      x.onclick = rouletteClose;
      top.append(snd, x);
      const react = make('div', 'wt-r-react');
      REACTIONS.forEach(em => { const b = make('button', null, em); b.onclick = () => { floatEmoji(em, T('toi')); toNode({ type: 'roulette-react', e: em }); }; react.append(b); });
      const decor = make('div', 'wt-r-decor');
      ['curtain l', 'curtain r', 'valance', 'beam b1', 'beam b2', 'grain', 'blob x1', 'blob x2', 'blob x3'].forEach(c => decor.append(make('div', c)));
      rouletteEl.append(decor, top, make('div', 'wt-r-body'), react);
      if (rouletteLite()) rouletteEl.classList.add('lite');
      document.body.appendChild(rouletteEl);
    }
    rouletteStop();
    rouletteEl.classList.remove('picker');
    ROULETTE_BGS.forEach(b => rouletteEl.classList.toggle('bg-' + b[0], b[0] === (rouletteOpts.bg || 'cinema')));
    const body = rouletteEl.querySelector('.wt-r-body');
    body.textContent = '';
    return body;
  }

  // ---- Écran de sélection : de grandes cartes de mode, comme le menu d'un jeu ----
  // Le choix en cours, en icônes : le mélange des goûts, plus le thème et les réglages éventuels.
  function rouletteChoice(cls) {
    const e = make('div', cls), source = rouletteSource();
    if (source === 'list') { e.append(artLabel('list', 18, together.items.length ? T('Notre liste') + ' (' + listed().length + ')' : T('Notre liste ({0} films)', rouletteList.films.length))); }
    else e.append(artLabel('popcorn', 18, source === 'genres' ? rouletteOpts.genres.map(genreName).join(', ') : T('Le mélange de vos goûts')));
    const m = rouletteOpts.surprise ? 'surprise' : rouletteOpts.mode;
    if (m !== 'classic' && source !== 'list') e.append(make('span', 'wt-plus', '+'), artLabel(MODE_ART[m], 18, m === 'surprise' ? T('Surprise') : T(ROULETTE_MODES[m][1])));
    if (rouletteOpts.battle && !rouletteOpts.surprise) e.append(artLabel('swords', 18, T('Battle royale')));
    if (rouletteOpts.mystery && !rouletteOpts.surprise) e.append(artLabel('hidden', 18, T('Affiches cachées')));
    return e;
  }
  // Carte qui s'incline vers la souris, avec un reflet qui la traverse.
  function tilt(card) {
    card.addEventListener('mousemove', e => {
      const r = card.getBoundingClientRect(), x = (e.clientX - r.left) / r.width - 0.5, y = (e.clientY - r.top) / r.height - 0.5;
      card.style.transform = 'perspective(700px) rotateY(' + (x * 14) + 'deg) rotateX(' + (-y * 14) + 'deg) translateY(-4px)';
      card.style.setProperty('--mx', (x + 0.5) * 100 + '%');
    });
    card.addEventListener('mouseenter', () => sfx('hover'));
    card.addEventListener('mouseleave', () => { card.style.transform = ''; });
  }
  function roulettePicker(startTab) {
    const host = !!(panelState && panelState.host);
    const may = mayStart(); // stremiowt-rs: and it may change while this is open
    const body = rouletteBody();
    rouletteEl.classList.add('picker');
    if (!may) startTab = 'list';
    if (startTab) { rouletteOpts.source = startTab; saveRouletteOpts(); }
    body.append(artLabel('wheel', 46, may ? 'Roulette' : T('Notre liste'), 'wt-r-title'));
    toNode({ type: 'roulette-list-get' });
    toNode({ type: 'rs-roulette-get' }); // stremiowt-rs
    listAsked = Date.now();
    // Trois sources de films : le mélange des goûts (par défaut), des genres choisis, ou la liste faite par le salon.
    const tabs = make('div', 'wt-src');
    [['taste', T('Vos goûts')], ['genres', T('Mes genres')], ['list', T('Notre liste')]].forEach(([id, label]) => {
      const t = make('button', 'wt-src-tab', label);
      t.dataset.src = id;
      t.onclick = () => { sfx('select'); rouletteOpts.source = id; saveRouletteOpts(); refresh(); };
      tabs.append(t);
    });
    // Le mélange des goûts : la carte d'avant.
    const hero = make('div', 'wt-pick-hero');
    const heroTheme = make('div', 'wt-pick-hero-theme');
    const heroText = make('div', 'wt-pick-hero-text');
    heroText.append(make('div', 'wt-pick-name', T('Le mélange de vos goûts')),
      make('div', 'wt-pick-tag', T('Un film au hasard parmi ceux qui plaisent à tout le monde, d\'après ce que chacun a déjà regardé.')), heroTheme);
    hero.append(art('popcorn', 84), heroText);
    tilt(hero);
    // Mes genres : jusqu'à 4 genres, les goûts du salon trient toujours les films dedans.
    const genres = make('div', 'wt-genres-box');
    const genreGrid = make('div', 'wt-genres');
    GENRES.forEach(g => {
      const b = make('button', 'wt-genre', genreName(g));
      b.dataset.genre = g;
      b.onclick = () => {
        const i = rouletteOpts.genres.indexOf(g);
        if (i >= 0) rouletteOpts.genres.splice(i, 1);
        else if (rouletteOpts.genres.length < 4) rouletteOpts.genres.push(g);
        else { b.classList.remove('shake'); void b.offsetWidth; b.classList.add('shake'); return; }
        sfx('select'); saveRouletteOpts(); refresh();
      };
      genreGrid.append(b);
    });
    genres.append(make('div', 'wt-themes-label', T('Choisis jusqu\'à 4 genres : la roue ne prend que des films de ces genres.')), genreGrid);
    // Notre liste : recherche, prévisu, et les films ajoutés par le salon.
    const list = rouletteListPane(host);
    // En option : un thème (un seul, désélectionnable) et deux petits réglages.
    const themesLabel = make('div', 'wt-themes-label', T('Envie d\'un thème ? (facultatif)'));
    const themes = make('div', 'wt-themes');
    const theme = (mode, emoji, name) => {
      const t = make('button', 'wt-theme wt-theme-' + mode.replace(/\W/g, ''));
      t.append(art(MODE_ART[mode], 22), make('span', null, name));
      t.dataset.mode = mode;
      t.onclick = () => {
        sfx('select');
        const was = rouletteOpts.surprise ? 'surprise' : rouletteOpts.mode;
        rouletteOpts.surprise = mode === 'surprise' && was !== 'surprise';
        rouletteOpts.mode = mode === 'surprise' || was === mode ? 'classic' : mode;
        saveRouletteOpts(); refresh();
      };
      t.onmouseenter = () => sfx('hover');
      themes.append(t);
    };
    Object.keys(ROULETTE_MODES).filter(m => m !== 'classic').forEach(m => theme(m, ROULETTE_MODES[m][0], T(ROULETTE_MODES[m][1])));
    theme('surprise', '🎲', T('Surprise'));
    const opts = make('div', 'wt-opts');
    [['battle', 'swords', T('Battle royale'), T('3 tirages, puis élimination jusqu\'au dernier')],
     ['mystery', 'hidden', T('Affiches cachées'), T('Les affiches restent cachées jusqu\'à l\'arrêt')]].forEach(([opt, pic, name, hint]) => {
      const o = make('button', 'wt-opt');
      o.append(art(pic, 24), make('span', null, name));
      o.dataset.opt = opt;
      o.title = hint;
      o.append(make('span', 'wt-pick-sw'));
      o.onclick = () => { if (rouletteOpts.surprise && rouletteOpts.source !== 'list') return; sfx('select'); rouletteOpts[opt] = !rouletteOpts[opt]; saveRouletteOpts(); refresh(); };
      opts.append(o);
    });
    const launch = make('button', 'wt-pick-go');
    const why = make('div', 'wt-pick-why');
    const show = (el, on) => { el.style.display = on ? '' : 'none'; };
    const refresh = () => {
      const may = mayStart(), src = may ? rouletteOpts.source : 'list', surprise = rouletteOpts.surprise && src !== 'list';
      tabs.querySelectorAll('.wt-src-tab').forEach(t => t.classList.toggle('on', t.dataset.src === src));
      genreGrid.querySelectorAll('.wt-genre').forEach(b => b.classList.toggle('on', rouletteOpts.genres.indexOf(b.dataset.genre) >= 0));
      const current = surprise ? 'surprise' : rouletteOpts.mode;
      themes.querySelectorAll('.wt-theme').forEach(t => t.classList.toggle('on', t.dataset.mode === current));
      opts.querySelectorAll('.wt-opt').forEach(o => { o.classList.toggle('on', !!rouletteOpts[o.dataset.opt]); o.classList.toggle('off', surprise); });
      const m = ROULETTE_MODES[rouletteOpts.mode];
      heroTheme.textContent = '';
      if (current !== 'classic') heroTheme.append(make('span', 'wt-plus', '+'), artLabel(MODE_ART[current], 22, current === 'surprise' ? T('Surprise') : T(m[1])));
      show(tabs, may); show(hero, may && src === 'taste'); show(genres, may && src === 'genres'); show(list, src === 'list');
      show(themesLabel, may && src !== 'list'); show(themes, may && src !== 'list'); show(opts, may); show(launch, may); show(why, may);
      // Pas assez de quoi tirer : le bouton reste grisé, avec la raison.
      const n = listed().length;
      const blocked = src === 'genres' && !rouletteOpts.genres.length ? T('Choisis au moins un genre.')
        : src === 'list' && n < 2 ? T(together.series ? 'Ajoutez au moins 2 titres à la liste.' : 'Ajoutez au moins 2 films à la liste.') : '';
      launch.disabled = !!blocked;
      why.textContent = blocked;
      launch.textContent = '';
      launch.append(art('wheel', 32), make('span', null, T('Lancer !')));
    };
    pickerRefresh = refresh;
    const go = () => { if (launch.disabled) return; sfx('win'); launchRoulette(); };
    launch.onclick = go;
    hero.ondblclick = go;
    const bgs = make('div', 'wt-bgs');
    bgs.append(make('span', null, T('Fond :')));
    ROULETTE_BGS.forEach(([id, name]) => {
      const b = make('button', 'wt-bg-pick' + (rouletteOpts.bg === id ? ' on' : ''), T(name));
      b.onclick = () => {
        sfx('select'); rouletteOpts.bg = id; saveRouletteOpts();
        ROULETTE_BGS.forEach(x => rouletteEl.classList.toggle('bg-' + x[0], x[0] === id));
        bgs.querySelectorAll('.wt-bg-pick').forEach(x => x.classList.toggle('on', x === b));
      };
      bgs.append(b);
    });
    body.append(tabs, hero, genres, list, themesLabel, themes, opts, launch, why, bgs);
    refresh();
  }

  // ---- Notre liste : tout le salon y ajoute des films ; l'hôte la garde et la renvoie à chacun ----
  const GENRES = Object.keys(GENRE_FR);
  const CINEMETA = 'https://v3-cinemeta.strem.io';
  const rouletteList = { films: [], max: 50, host: false, known: false };
  let pickerRefresh = null, listRender = null, listAsked = 0, addedAt = 0;
  function rouletteListUpdate(msg) {
    rouletteList.films = (msg.films || []).filter(f => f && /^tt\d+$/.test(f.id)).slice(0, 100);
    rouletteList.max = msg.max ?? 50;
    rouletteList.host = !!msg.host;
    rouletteList.known = true;
    // Les avertissements ne concernent que celui qui vient d'ajouter un film.
    if (msg.note && Date.now() - addedAt < 15000) toast(msg.note === 'full' ? together.items.length ? T('Liste pleine') : T('La liste est pleine ({0} films).', rouletteList.max) : T('Film introuvable dans le catalogue de Stremio.'), 5000);
    rouletteRedraw();
  }
  const inList = id => listed().some(f => f.id === id);
  const ours = f => f.series ? 'rs-' : ''; // stremiowt-rs: the original's messages are only for films
  const addToList = f => { addedAt = Date.now(); sfx('select'); toNode({ type: ours(f) + 'roulette-list-add', id: f.id }); };
  const removeFromList = f => { sfx('out'); toNode({ type: ours(f) + 'roulette-list-remove', id: f.id }); };
  const seriesMark = () => make('span', 'wt-series', T('Série'));
  async function cinemeta(path) {
    try { const r = await fetch(CINEMETA + path); return r.ok ? await r.json() : null; } catch (e) { return null; }
  }

  function rouletteListPane(host) {
    const pane = make('div', 'wt-list');
    const search = make('input', 'wt-search');
    search.type = 'search';
    search.autocomplete = 'off';
    const results = make('div', 'wt-results');
    const preview = make('div', 'wt-preview');
    const head = make('div', 'wt-list-head');
    const grid = make('div', 'wt-list-grid');
    pane.append(search, results, preview, head, grid);
    let timer = 0, seq = 0, shownId = null, drawn = false;

    // Recherche dans le catalogue de Stremio, un instant après la dernière touche.
    search.oninput = () => {
      clearTimeout(timer);
      const q = search.value.trim();
      if (q.length < 2) { results.textContent = ''; return; }
      timer = setTimeout(async () => {
        const mine = ++seq;
        results.textContent = '';
        results.append(make('div', 'wt-hint', T('Recherche…')));
        const find = async kind => {
          const res = await cinemeta('/catalog/' + kind + '/top/search=' + encodeURIComponent(q) + '.json');
          return ((res && res.metas) || []).filter(m => m && /^tt\d+$/.test(m.id)).slice(0, 12);
        };
        const [films, found] = await Promise.all([find('movie'), together.series ? find('series') : []]);
        if (mine !== seq) return;
        const series = together.series ? found : [];
        results.textContent = '';
        // stremiowt-rs: the best of both first.
        const metas = films.flatMap((m, i) => [m, series[i]]).concat(series.slice(films.length)).filter(Boolean).slice(0, 12)
          .map(m => Object.assign({}, m, { series: series.includes(m) }));
        if (!metas.length) { results.append(make('div', 'wt-hint', T(together.series ? 'Aucun film ni série trouvé.' : 'Aucun film trouvé.'))); return; }
        metas.forEach(m => {
          const c = make('button', 'wt-res' + (inList(m.id) ? ' in' : ''));
          c.dataset.id = m.id;
          const pic = make('div', 'wt-res-pic');
          if (posterUrl(m)) pic.style.backgroundImage = 'url("' + posterUrl(m) + '")';
          if (m.series) { c.classList.add('series'); pic.append(seriesMark()); }
          c.append(pic, make('span', 'wt-res-name', m.name || m.id), make('span', 'wt-res-year', String(m.releaseInfo || m.year || '').slice(0, 4)));
          c.onclick = () => showPreview(m);
          let hover = 0;
          c.onmouseenter = () => { hover = setTimeout(() => showPreview(m), 350); };
          c.onmouseleave = () => clearTimeout(hover);
          results.append(c);
        });
      }, 350);
    };

    // Prévisu d'un film : affiche, année, note, durée, genres, résumé, bande-annonce, et le bouton pour l'ajouter.
    async function showPreview(m) {
      if (shownId === m.id && preview.classList.contains('on')) return;
      shownId = m.id;
      preview.classList.toggle('series', !!m.series);
      results.querySelectorAll('.wt-res').forEach(r => r.classList.toggle('sel', r.dataset.id === m.id));
      draw(m, null);
      const res = await cinemeta('/meta/' + (m.series ? 'series/' : 'movie/') + m.id + '.json');
      if (shownId === m.id) draw(m, res && res.meta);
    }
    function draw(m, full) {
      const f = Object.assign({}, m, full || {});
      preview.textContent = '';
      preview.classList.add('on');
      const pic = make('div', 'wt-prev-pic');
      if (posterUrl(f)) pic.style.backgroundImage = 'url("' + posterUrl(f) + '")';
      const info = make('div', 'wt-prev-info');
      const year = String(f.year || f.releaseInfo || '').slice(0, 4);
      info.append(make('div', 'wt-prev-name', (f.name || f.id) + (year ? ' (' + year + ')' : '')));
      const facts = [m.series ? T('Série') : '', f.imdbRating ? '★ ' + f.imdbRating + ' IMDb' : '', f.runtime || '', (f.genres || []).slice(0, 3).map(genreName).join(', ')].filter(Boolean);
      if (facts.length) info.append(make('div', 'wt-prev-meta', facts.join(' · ')));
      info.append(make('div', 'wt-prev-desc', full ? (f.description || T('Pas de résumé.')) : T('Chargement…')));
      const btns = make('div', 'wt-prev-btns');
      const add = make('button', 'wt-prev-add');
      const sync = () => {
        add.textContent = '';
        const there = inList(f.id), full2 = listed().length >= listMax();
        add.append(make('span', null, there ? T('✓ Dans la liste') : full2 ? T('Liste pleine') : T('+ Ajouter à la liste')));
        add.disabled = there || full2;
        add.classList.toggle('done', there);
      };
      add.onclick = () => { addToList(m); add.disabled = true; add.textContent = T('Ajout…'); };
      add.wtSync = sync;
      sync();
      btns.append(add);
      const yt = ((f.trailerStreams || []).find(t => t && /^[A-Za-z0-9_-]{11}$/.test(t.ytId)) || {}).ytId;
      if (yt) { const tr = make('button', 'wt-prev-trailer', T('▶ Bande-annonce')); tr.onclick = () => toNode({ type: 'roulette-trailer', yt }); btns.append(tr); }
      info.append(btns);
      preview.append(pic, info);
    }

    // La liste du salon, en petites affiches ; chacun peut retirer un film, l'hôte peut tout vider.
    function render() {
      // Sélecteur fermé ou remplacé : on arrête de redessiner cette liste (pas au tout premier dessin, avant son ajout à la page).
      if (drawn && !pane.isConnected) { if (listRender === render) listRender = null; return; }
      drawn = true;
      head.textContent = '';
      const n = listed().length;
      search.placeholder = T(together.series ? 'Chercher un film ou une série à ajouter…' : 'Chercher un film à ajouter…');
      if (!together.series) { // stremiowt-rs: somebody came in whose program doesn't know them
        results.querySelectorAll('.wt-res.series').forEach(r => r.remove());
        if (preview.classList.contains('series')) { preview.className = 'wt-preview'; preview.textContent = ''; shownId = null; }
      }
      head.append(make('span', 'wt-list-title', T('Notre liste ({0}/{1})', n, listMax())));
      if (host && n) {
        const clear = make('button', 'wt-list-clear', T('Vider'));
        let armed = false;
        clear.onclick = () => {
          if (!armed) { armed = true; clear.textContent = T('Sûr ? Vider la liste'); setTimeout(() => { armed = false; clear.textContent = T('Vider'); }, 3000); return; }
          sfx('out'); toNode({ type: 'roulette-list-clear' });
        };
        head.append(clear);
      }
      grid.textContent = '';
      if (!rouletteList.known && Date.now() - listAsked > 4000)
        grid.append(make('div', 'wt-hint', T('L\'hôte doit avoir la dernière version de StremioWT pour utiliser la liste.')));
      else if (!n) grid.append(make('div', 'wt-hint', T(together.series ? 'La liste est vide : cherchez un film ou une série. Tout le salon peut en ajouter.' : 'La liste est vide : cherchez un film et ajoutez-le. Tout le salon peut en ajouter.')));
      listed().forEach(f => {
        const t = make('div', 'wt-tile');
        const pic = make('div', 'wt-tile-pic');
        if (posterUrl(f)) pic.style.backgroundImage = 'url("' + posterUrl(f) + '")';
        if (f.series) pic.append(seriesMark());
        const x = make('button', 'wt-tile-x', '✕');
        x.title = T('Retirer de la liste');
        x.onclick = e => { e.stopPropagation(); removeFromList(f); };
        t.append(pic, x, make('span', 'wt-tile-name', f.name + (f.year ? ' (' + f.year + ')' : '')));
        if (f.by) t.append(make('span', 'wt-tile-by', T('par {0}', f.by)));
        t.onclick = () => showPreview({ id: f.id, name: f.name, poster: f.poster, year: f.year, series: !!f.series });
        grid.append(t);
      });
      results.querySelectorAll('.wt-res').forEach(r => r.classList.toggle('in', inList(r.dataset.id)));
      const add = preview.querySelector('.wt-prev-add');
      if (add && add.wtSync) add.wtSync();
    }
    listRender = render;
    render();
    // Sans réponse (hôte en ancienne version), on le dit au bout de quelques secondes.
    setTimeout(() => { if (!rouletteList.known && listRender === render) render(); }, 4500);
    return pane;
  }


  function floatEmoji(em, who) {
    if (!rouletteEl) return;
    const f = make('div', 'wt-float', em);
    if (who) f.append(make('small', null, who));
    f.style.left = (10 + Math.random() * 80) + '%';
    rouletteEl.append(f);
    setTimeout(() => f.remove(), 2700);
  }

  function confetti() {
    if (!rouletteEl) return;
    const colors = ['#7b5bf5', '#ffd34d', '#3ddc84', '#ff5c8a', '#5ac8ff', '#ff8a3d'];
    for (let i = 0, n = rouletteLite() ? 24 : 90; i < n; i++) {
      const p = make('i', 'wt-confetti');
      p.style.left = Math.random() * 100 + '%';
      p.style.background = colors[i % colors.length];
      p.style.animationDelay = Math.random() * 0.5 + 's';
      p.style.animationDuration = 1.8 + Math.random() * 1.4 + 's';
      rouletteEl.append(p);
      setTimeout(() => p.remove(), 4200);
    }
  }

  // stremiowt-rs: only from where Stremio's catalogue keeps them. The original takes any address, and somebody else in the room can choose it.
  const ALLOWED_POSTER = /^https:\/\/[a-z\d-]+\.metahub\.space\/[^\s"'<>\\]+$/i;
  const posterUrl = f => f && ALLOWED_POSTER.test(f.poster) ? f.poster : null;
  function rouletteCard(f, mystery) {
    const c = make('div', 'wt-r-card' + (mystery ? ' mys' : ''));
    if (!mystery && posterUrl(f)) c.style.backgroundImage = 'url("' + posterUrl(f) + '")';
    c.append(make('span', null, f.name || f.id));
    return c;
  }
  function reveal(c, f) {
    if (!c.classList.contains('mys')) return;
    c.classList.remove('mys');
    if (posterUrl(f)) c.style.backgroundImage = 'url("' + posterUrl(f) + '")';
    c.classList.add('flip');
  }

  function rouletteWait(by) {
    startHeard();
    const body = rouletteBody();
    body.append(make('div', 'wt-r-spin'), artLabel('wheel', 40, T('Roulette lancée par {0}', by || '?'), 'wt-r-title'),
      make('div', 'wt-r-sub', T('On mélange les goûts de tout le salon…')));
    rouletteTimer = setTimeout(rouletteError, 60000); // filet de sécurité si l'hôte ne répond plus
  }
  function rouletteError() {
    startHeard();
    const body = rouletteBody();
    body.append(art('wheel', 56), make('div', 'wt-r-sub', T('Roulette impossible pour le moment. Réessaie dans un instant.')));
    rouletteTimer = setTimeout(rouletteClose, 4000);
  }

  // Une rotation : les affiches défilent, ralentissent fort à la fin (on frôle la voisine) et s'arrêtent sur stopAt.
  function spinReel(win, items, order, stopAt, duration, mystery, done) {
    const reel = make('div', 'wt-r-reel'), cards = [], LAPS = rouletteLite() ? 4 : 6;
    for (let lap = 0; lap < LAPS; lap++) order.forEach(i => { const c = rouletteCard(items[i], mystery); reel.append(c); cards.push(c); });
    win.append(reel);
    const width = win.clientWidth || 920;
    const target = (LAPS - 2) * order.length + stopAt;
    const start = width / 2 - CARD_W / 2;
    const end = width / 2 - (target * CARD_W + CARD_W / 2) + (Math.random() - 0.5) * 90;
    const dist = start - end;
    // Une seule décélération, de plus en plus forte : les dernières affiches défilent très lentement jusqu'à l'arrêt.
    const ease = t => 1 - Math.pow(1 - t, 4);
    const t0 = performance.now();
    let last = -1;
    const step = time => {
      const t = Math.min(1, (time - t0) / duration);
      const x = start - dist * ease(t);
      reel.style.transform = 'translateX(' + x + 'px)';
      const idx = Math.floor((width / 2 - x) / CARD_W);
      if (idx !== last) { last = idx; sfx('tick', idx); }
      if (t < 1) rouletteAnim = requestAnimationFrame(step);
      else { rouletteAnim = 0; done(cards[target]); }
    };
    reel.style.transform = 'translateX(' + start + 'px)';
    rouletteAnim = requestAnimationFrame(step);
  }

  function rouletteHeader(body, msg) {
    body.append(artLabel('wheel', 40, T('Roulette lancée par {0}', msg.by || '?'), 'wt-r-title'));
    const mode = ROULETTE_MODES[msg.mode];
    const common = (msg.common || []).slice(0, 3).map(genreName);
    const sub = make('div', 'wt-r-sub wt-r-subicons');
    if (msg.battle) sub.append(artLabel('swords', 20, T('Battle royale : 3 tirages, puis on élimine jusqu\'au dernier')));
    if (msg.source === 'list') sub.append(artLabel('list', 20, T('Tiré au sort dans votre liste')));
    else {
      if (mode && msg.mode !== 'classic') sub.append(artLabel(MODE_ART[msg.mode], 20, T(mode[1])));
      if (msg.source === 'genres') sub.append(make('span', null, T('Genres choisis : {0}', (msg.common || []).slice(0, 4).map(genreName).join(', '))));
      else if (!mode || msg.mode === 'classic') sub.append(make('span', null, common.length ? T('Vos goûts communs : {0}', common.join(', ')) : T('Films populaires du moment (pas assez d\'historique pour connaître vos goûts)')));
    }
    body.append(sub);
    const compat = (msg.compat || []).slice(0, 3).map(c => T('{0} et {1} : {2} % compatibles', c.a, c.b, c.pct));
    if (compat.length) body.append(make('div', 'wt-r-compat', '💞 ' + compat.join(' · ')));
  }

  function rouletteSpin(msg) {
    const items = (msg.items || []).slice(0, 24).map(f => f && /^tt\d+$/.test(f.id) ? f : null);
    const picks = (msg.picks || []).filter(i => items[i]);
    const reels = (msg.reels || []).map(r => (r || []).filter(i => items[i]));
    if (!items[msg.winner] || !picks.length || reels.length < picks.length) return rouletteError();
    rouletteState = { round: msg.round, winner: items[msg.winner], host: !!msg.host };
    const body = rouletteBody();
    rouletteHeader(body, msg);
    const win = make('div', 'wt-r-window');
    win.append(make('div', 'wt-r-mark'));
    if (!msg.battle) {
      body.append(win);
      spinReel(win, items, reels[0], reels[0].indexOf(picks[0]), 8500, msg.mystery, c => {
        reveal(c, items[picks[0]]);
        c.classList.add('win');
        rouletteTimer = setTimeout(() => rouletteResult(body, msg, items), 500);
      });
      return;
    }
    // Battle royale : trois tirages remplissent les places des finalistes, puis on élimine jusqu'au dernier.
    const stage = make('div', 'wt-r-sub');
    const finals = make('div', 'wt-r-finalists');
    const slots = picks.map(() => { const s = make('div', 'wt-r-slot'); finals.append(s); return s; });
    body.append(stage, win, finals);
    let k = 0;
    const nextDraw = () => {
      if (k >= picks.length) return eliminate();
      stage.textContent = '';
      stage.append(artLabel('swords', 22, T('Tirage {0} sur {1}', k + 1, picks.length)));
      win.querySelectorAll('.wt-r-reel').forEach(r => r.remove());
      spinReel(win, items, reels[k], reels[k].indexOf(picks[k]), 6000, msg.mystery, c => {
        reveal(c, items[picks[k]]);
        c.classList.add('win');
        sfx('win');
        slots[k].append(rouletteCard(items[picks[k]], false));
        slots[k].classList.add('filled');
        k++;
        rouletteTimer = setTimeout(nextDraw, 1300);
      });
    };
    const alive = picks.map((_, i) => i);
    let round = 0;
    const eliminate = () => {
      win.remove();
      stage.textContent = '';
      stage.append(artLabel('swords', 22, T('Les finalistes')));
      rouletteTimer = setTimeout(eliminationRound, 900);
    };
    const eliminationRound = () => {
      const out = (msg.eliminated || [])[round];
      if (out == null || alive.length <= 1) {
        const last = alive[0];
        slots.forEach(s => s.classList.remove('hot'));
        slots[last].classList.add('champion');
        stage.textContent = '🏆 ' + T('Dernier survivant');
        rouletteTimer = setTimeout(() => rouletteResult(body, msg, items), 1300);
        return;
      }
      // La surbrillance passe d'un finaliste à l'autre, de plus en plus lentement, et s'arrête sur l'éliminé.
      let hops = 12 + alive.length;
      while (alive[(hops - 1) % alive.length] !== out) hops++;
      let h = 0;
      const hop = () => {
        slots.forEach(s => s.classList.remove('hot'));
        slots[alive[h % alive.length]].classList.add('hot');
        sfx('tick', h);
        h++;
        if (h < hops) { rouletteTimer = setTimeout(hop, 60 + h * h * 3); return; }
        rouletteTimer = setTimeout(() => {
          slots[out].classList.remove('hot');
          slots[out].classList.add('out');
          sfx('out');
          stage.textContent = '❌ ' + T('Éliminé : {0}', items[picks[out]].name);
          alive.splice(alive.indexOf(out), 1);
          round++;
          rouletteTimer = setTimeout(eliminationRound, 1700);
        }, 600);
      };
      hop();
    };
    nextDraw();
  }

  // Le film gagnant : fanfare, confettis, infos, boutons (regarder, bande-annonce, veto, relancer) et vote express.
  function rouletteResult(body, msg, items) {
    const w = items[msg.winner];
    sfx('win');
    confetti();
    const res = make('div', 'wt-r-result');
    if (posterUrl(w)) { const img = make('img'); img.onerror = () => img.remove(); img.src = posterUrl(w); res.append(img); }
    const info = make('div');
    info.append(make('div', 'wt-r-name', w.name + (w.year ? ' (' + w.year + ')' : '')),
      make('div', 'wt-r-meta', [w.series ? T('Série') : '', (w.genres || []).map(genreName).join(', '), w.rating ? '★ ' + w.rating + ' IMDb' : ''].filter(Boolean).join(' · ')));
    if (msg.fits && !w.series) info.append(make('div', 'wt-r-meta', '🎯 ' + T('Ce film colle surtout aux goûts de {0}', msg.fits)));
    const st = msg.stats || {};
    if (st.picks > 0) info.append(make('div', 'wt-r-meta', '📊 ' + T('Films choisis par la roue : {0}', st.picks) + (st.rated > 0 ? ' · ' + T('La roue a vu juste {0} fois sur {1}', st.good, st.rated) : '')));
    const btns = make('div', 'wt-r-btns');
    const btn = (text, cls, fn) => { const b = make('button', cls, text); b.onclick = () => fn(b); btns.append(b); return b; };
    if (msg.host) btn(T('On regarde !'), 'primary', () => toNode({ type: 'roulette-go', id: w.id }));
    if (w.trailer && /^[A-Za-z0-9_-]{11}$/.test(w.trailer)) btn('▶ ' + T('Bande-annonce'), '', () => toNode({ type: 'roulette-trailer', yt: w.trailer }));
    if (msg.vetoLeft !== false) btn('🚫 ' + T('Veto'), 'veto', b => { b.remove(); toNode({ type: 'roulette-veto' }); });
    if (msg.host) btn(T('Relancer'), '', launchRoulette);
    info.append(btns, make('div', 'wt-r-vote'));
    if (w.series) info.append(make('div', 'wt-r-meta', T("La page de la série s'ouvre pour tout le salon : choisissez l'épisode ensemble."))); // stremiowt-rs
    else if (!msg.host) info.append(make('div', 'wt-r-meta', T("L'hôte peut lancer ce film pour tout le monde.")));
    res.append(info);
    body.append(res);
    if (msg.host) toNode({ type: 'roulette-done', round: msg.round });
  }

  function rouletteVoteOpen(msg) {
    const box = rouletteEl && rouletteEl.querySelector('.wt-r-vote');
    if (!box || !rouletteState || rouletteState.round !== msg.round) return;
    box.textContent = '';
    box.style.display = 'flex';
    let left = msg.seconds || 12;
    const yes = make('button', null, '👍'), no = make('button', null, '👎');
    const vote = v => { toNode({ type: 'roulette-vote', yes: v }); yes.classList.toggle('on', v); no.classList.toggle('on', !v); };
    yes.onclick = () => vote(true);
    no.onclick = () => vote(false);
    const timer = make('span', null, T('Vote : {0} s', left));
    const tally = make('span', 'wt-r-tally', T('{0} pour, {1} contre', 0, 0));
    box.append(yes, no, timer, tally);
    clearInterval(rouletteState.countdown);
    rouletteState.countdown = setInterval(() => { left--; timer.textContent = T('Vote : {0} s', Math.max(0, left)); if (left <= 0) clearInterval(rouletteState.countdown); }, 1000);
  }

  function rouletteVotes(msg) {
    if (!rouletteEl || !rouletteState || rouletteState.round !== msg.round) return;
    const tally = rouletteEl.querySelector('.wt-r-tally');
    if (tally) tally.textContent = T('{0} pour, {1} contre', msg.yes || 0, msg.no || 0);
    if (!msg.result) return;
    clearInterval(rouletteState.countdown);
    const box = rouletteEl.querySelector('.wt-r-vote');
    if (box) box.style.display = 'none';
    if (msg.result === 'yes') rouletteEl.querySelector('.wt-r-body').append(make('div', 'wt-r-banner', '🎉 ' + T('Le salon a dit oui : on regarde !')));
    if (msg.result === 'no') { sfx('out'); rouletteEl.querySelector('.wt-r-body').append(make('div', 'wt-r-banner', '👎 ' + T(rouletteState.winner.series ? 'Le salon a dit non.' : 'Le salon a dit non : film écarté.'))); afterRefusal(); }
    // stremiowt-rs: as many for as against. The host has had the button all along.
    if (msg.result === 'none' && !rouletteState.host && mayStart()) {
      const again = make('button', null, T('Relancer')), btns = rouletteEl.querySelector('.wt-r-btns');
      again.onclick = launchRoulette;
      if (btns) btns.append(again);
    }
  }

  // Film refusé (vote ou veto) : l'hôte relance quand il veut, les invités l'attendent.
  function afterRefusal() {
    const body = rouletteEl && rouletteEl.querySelector('.wt-r-body');
    if (!body) return;
    body.querySelectorAll('.wt-r-btns').forEach(e => e.remove());
    if (rouletteState && (rouletteState.host || mayStart())) {
      const btns = make('div', 'wt-r-btns wt-r-again'), b = make('button', 'primary', T('Relancer'));
      b.onclick = launchRoulette;
      btns.append(b);
      body.append(btns);
    } else body.append(make('div', 'wt-r-meta', T('L\'hôte peut relancer la roulette.')));
  }

  function rouletteVetoed(msg) {
    if (!rouletteEl) return;
    rouletteStop();
    sfx('veto');
    const body = rouletteEl.querySelector('.wt-r-body');
    body.querySelectorAll('.wt-r-btns, .wt-r-vote').forEach(e => e.remove());
    body.append(make('div', 'wt-r-banner', '🚫 ' + T('{0} a mis son veto !', msg.by || '?')));
    afterRefusal();
  }

  function rouletteOpen({ id, series }) {
    rouletteClose();
    if (!/^tt\d+$/.test(id || '')) return;
    location.hash = series ? '#/detail/series/' + id : '#/detail/movie/' + id + '/' + id;
  }

  // Après le film choisi par la roue : « elle avait raison ? » (compte dans les statistiques de la roulette).
  function rouletteFeedback(name) {
    ensureStyle();
    const old = document.getElementById('wt-r-feedback');
    if (old) old.remove();
    const box = make('div');
    box.id = 'wt-r-feedback';
    box.append(artLabel('wheel', 26, T('La roue avait raison avec {0} ?', name || '?')));
    [['👍', true], ['👎', false]].forEach(([em, good]) => {
      const b = make('button', null, em);
      b.onclick = e => { e.stopPropagation(); toNode({ type: 'roulette-feedback', good }); box.remove(); };
      box.append(b);
    });
    document.body.appendChild(box);
    setTimeout(() => box.remove(), 60000);
  }

  window.addEventListener('keydown', e => { if (rouletteEl && e.key === 'Escape') { e.stopImmediatePropagation(); e.preventDefault(); rouletteClose(); } }, true);

  W.panel = s => {
    const first = !panelState;
    const same = onlyCallersAreNew(panelState, s); // stremiowt-rs
    panelState = s;
    ofRoom(s); // stremiowt-rs
    if (same) return; // stremiowt-rs
    if (s.open && (first || s.asks)) panelOpen = true; // stremiowt-rs: a link asks to join a room
    if (s.mode === 'room' && first) panelOpen = false;
    ensureFab();
    renderPanel();
    if (pickerRefresh && rouletteEl && rouletteEl.classList.contains('picker')) pickerRefresh(); // stremiowt-rs: who may start it
    W.host.card(s); // stremiowt-rs: host.js
  };
  // Au chargement (et après chaque rechargement de l'interface), on redemande l'état à l'appli.
  send('ready');
  toNode({ type: 'rs-clock', what: 'new' }); // stremiowt-rs: what the page before said of loading is over
  // Page ouverte (ou rechargée) directement sur le lecteur : le torrent est signalé tout de suite.
  if (V5 && inPlayer()) reportTorrent('');
  setInterval(() => { if (panelState) ensureFab(); }, 2000);
  // stremiowt-rs: for host.js, volume.js, stats.js, ping.js and subtitles.js, which takes it away again.
  W.parts = { T, toast, toNode, send, debug, sharedHash, make, section, button, gone: () => gone, panelOpen: () => panelOpen, redraw: () => { if (panelOpen) renderPanel(); },
    ready: () => inPlayer() && !loading && isReady(device()), readyAt: () => readyAt };
})();
