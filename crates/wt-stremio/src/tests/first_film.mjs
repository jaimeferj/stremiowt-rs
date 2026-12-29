// A room of several of Stremio's pages, each with the real page script and a player that loads and jumps as slowly as it is told to. The
// host's part of a session is played here, as in `waiting.rs`. All goes by one clock that nobody waits for, so a minute takes no time and
// the same room always ends the same. Every line on stdin is a room, how its first film went goes to stdout.
//   node first_film.mjs <inject.js>
import fs from 'node:fs';
import readline from 'node:readline';
import vm from 'node:vm';

const SCRIPT = new vm.Script(fs.readFileSync(process.argv[2], 'utf8').replaceAll('__WT_I18N__', '{}').replaceAll('__WT_VERSION__', ''));
const FILM = '#/player/source/addon/addon/series/tt0000009/tt0000009%3A1%3A1';
const DAY = 1e12, OPENS_MS = 70, PICTURE_MS = 40, WAY_MS = 20, REGULAR_MS = 5000, CLOSE = 100;

class Clock {
  ms = 0;
  #plans = [];
  #last = 0;
  in(ms, run, every = 0) { this.#plans.push({ id: ++this.#last, at: this.ms + Math.max(ms, 0), run, every }); return this.#last; }
  stop = id => { this.#plans = this.#plans.filter(p => p.id !== id); };
  runs(ms) {
    for (const end = this.ms + ms; ;) {
      const next = this.#plans.reduce((a, b) => (b.at < a.at ? b : a), { at: Infinity });
      if (next.at > end) return void (this.ms = end);
      this.ms = next.at;
      if (next.every) next.at += next.every; else this.stop(next.id);
      next.run();
    }
  }
}

// mpv, as far as the page can tell. It says where the film is with every picture.
class Player {
  speed = 1; paused = false; loaded = false; jumps = 0;
  #busy = false; #at = 0; #since = 0; #heard = new Set();
  constructor(clock, { loads, jump }) { Object.assign(this, { clock, loads, jump }); }
  get plays() { return this.loaded && !this.paused && !this.#busy; }
  get time() { return this.#at + (this.plays ? (this.clock.ms - this.#since) * this.speed : 0); }
  #change(what) { this.#at = this.time; this.#since = this.clock.ms; what(); }
  #says(...args) { this.#heard.forEach(l => l({ data: JSON.stringify({ id: 1, type: 1, args }) })); }
  #tells(name, data) { this.#says('mpv-prop-change', { name, data }); }
  #set = {
    speed: v => this.#change(() => (this.speed = v)),
    pause: v => this.#change(() => (this.paused = v)),
    // The film stands until it has the picture of the new place.
    'time-pos': v => {
      this.jumps++;
      this.#change(() => (this.#busy = true));
      this.#at = v * 1000;
      this.#tells('seeking', true);
      this.clock.in(this.jump, () => { this.#change(() => (this.#busy = false)); this.#tells('seeking', false); });
    },
  };
  webview = {
    addEventListener: (_, listener) => this.#heard.add(listener), removeEventListener: (_, listener) => this.#heard.delete(listener),
    postMessage: text => {
      const [what, [name, value]] = JSON.parse(text).args;
      if (name === 'loadfile') this.clock.in(this.loads, () => {
        this.#change(() => (this.loaded = true));
        for (const p of [['pause', false], ['duration', 7200], ['time-pos', 0]]) this.#tells(...p);
        this.clock.in(PICTURE_MS, () => this.plays && this.#tells('time-pos', this.time / 1000), PICTURE_MS);
      });
      else if (what === 'mpv-set-prop') { this.#set[name](value); this.clock.in(1, () => this.#tells(name, value)); }
    },
  };
}

// What the script shows does not matter here.
const anything = () => new Proxy(function () {}, { get: (_, key) => (key === Symbol.toPrimitive ? () => '' : key === 'children' ? [] : anything()), set: () => true, apply: anything });

class Page {
  constructor(clock, options, hears) {
    this.player = new Player(clock, options);
    const shown = [], later = every => (run, ms = 0) => clock.in(ms, run, every ? Math.max(ms, 1) : 0);
    let hash = '#/';
    const location = {
      host: '127.0.0.1:11470', hostname: '127.0.0.1', pathname: '/proxy/d=https%3A%2F%2Fweb.stremio.com/', origin: 'http://127.0.0.1:11470', href: '',
      get hash() { return hash; },
      // Stremio loads what it shows. A film from this computer has no private link, so the others open it by themselves.
      set hash(to) {
        hash = to;
        clock.in(0, () => shown.forEach(listener => listener({})));
        clock.in(OPENS_MS, () => webview.postMessage(JSON.stringify({ id: 0, type: 6, args: ['mpv-command', ['loadfile', 'http://127.0.0.1:11470/film/0']] })));
      },
    };
    const { webview } = this.player;
    const document = { readyState: 'loading', head: anything(), body: anything(), activeElement: null, addEventListener() {}, createElement: anything, createTextNode: anything,
      getElementById: () => null, querySelector: () => null, querySelectorAll: () => [] };
    this.context = vm.createContext({
      document, location, console, URL, chrome: { webview }, navigator: {}, localStorage: { getItem: () => null, setItem() {} },
      Date: class extends Date { static now() { return DAY + clock.ms; } }, performance: { now: () => clock.ms },
      setTimeout: later(false), setInterval: later(true), clearTimeout: clock.stop, clearInterval: clock.stop, requestAnimationFrame: later(false),
      addEventListener: (type, listener) => type === 'hashchange' && shown.push(listener), MutationObserver: class { observe() {} disconnect() {} },
      __wtSend: text => hears(JSON.parse(text)),
    });
    this.context.window = this.context.top = this.context;
    SCRIPT.runInContext(this.context);
  }
  opens(film) { this.context.location.hash = film; }
  get state() { return this.context.__wt.state(); }
  hears(msg) { this.context.__wt.onNode(JSON.parse(JSON.stringify(msg))); }
}

// `loads`: how long each player needs for the film, the host's first. `starts`: when each page began, and with it when it looks, which it
// does every 250 ms. `opener` is who opens the film. `jump`: how long a film stands after a jump. `timed`: whether the guests know when
// something was said. The answer: how `far` a guest was from the host when the film had begun for everybody, after how many seconds all were
// `close` to stay, how far `apart` the two furthest were at the end, and how often a film has jumped since it had begun.
function firstFilm({ loads, starts = loads.map((_, i) => i * 90), opener = 0, jump = 100, timed = true, minutes = 2 }) {
  const clock = new Clock(), opening = new Set(), buffering = new Set();
  let waits = null, shown = '', begins = null;
  const pages = [];
  const names = loads.map((_, i) => 'P' + i), others = who => loads.map((_, i) => i).filter(i => i !== who);
  loads.forEach((ms, i) => clock.in(starts[i], () => (pages[i] = new Page(clock, { loads: ms, jump }, msg => said(i, msg)))));
  clock.runs(1000);
  const tell = (to, msg) => { const at = clock.ms, known = timed && !!to; clock.in(to ? WAY_MS : 0, () => pages[to].hears({ ...msg, timed: known, receivedAt: DAY + (known ? at : clock.ms) })); };
  const post = msg => others(0).forEach(i => tell(i, msg));
  function said(who, msg) {
    if (!['open', 'buffer', 'need-sync', 'play', 'pause', 'seek'].includes(msg.type)) return;
    if (['open', 'play', 'pause', 'seek'].includes(msg.type)) others(who).forEach(i => tell(i, { ...msg, from: names[who] }));
    clock.in(who ? WAY_MS : 0, () => {
      if (msg.type === 'open') others(who).forEach(i => opening.add(i));
      if (msg.type === 'buffer') { if (msg.on) buffering.add(who); else { buffering.delete(who); opening.delete(who); } }
      if (msg.type === 'need-sync') { opening.delete(who); sync(true); }
      look();
    });
  }
  const sync = force => { const state = pages[0].state; if (state) post({ ...state, type: 'sync', force, from: names[0] }); };
  function look() {
    const late = [...new Set([...opening, ...buffering])].sort(), state = pages[0].state;
    if (late.length) {
      waits ??= { paused: !!state?.paused };
      // Also when only somebody's progress is new. That pauses a host whose own film is there by then.
      const news = JSON.stringify([late, [...buffering].sort()]);
      if (shown === news) return;
      shown = news;
      const called = (l, i) => (l === i ? 'toi' : names[l]);
      pages.forEach((_, i) => tell(i, { type: 'wait', names: late.map(l => called(l, i)), mine: late.includes(i), progress: Object.fromEntries([...buffering].map(l => [called(l, i), 0])) }));
    } else if (waits) {
      const go = { type: 'go', paused: waits.paused, time: state?.time ?? null, hash: state?.hash ?? null };
      waits = null;
      shown = '';
      pages.forEach((_, i) => tell(i, go));
    }
  }
  clock.in(0, () => pages[opener].opens(FILM));
  clock.in(REGULAR_MS, () => sync(false), REGULAR_MS);

  const jumped = () => pages.reduce((sum, p) => sum + p.player.jumps, 0);
  let far = 0, close = 0, apart = 0, before = 0;
  for (const end = clock.ms + minutes * 60000; clock.ms < end; ) {
    clock.runs(10);
    if (waits || !pages.every(p => p.player.plays)) continue;
    const at = pages.map(p => p.player.time), widest = Math.max(...at.map(ms => Math.abs(ms - at[0])));
    if (begins === null) [begins, far, before] = [clock.ms, Math.round(widest), jumped()];
    if (widest > CLOSE) close = Math.ceil((clock.ms - begins) / 1000);
    apart = Math.round(Math.max(...at) - Math.min(...at));
  }
  return { begun: begins !== null, far, close, apart, jumps: jumped() - before };
}

for await (const line of readline.createInterface({ input: process.stdin })) console.log(JSON.stringify(firstFilm(JSON.parse(line))));
