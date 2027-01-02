// A room of several of Stremio's pages, each with the real page script and a player whose film comes in as fast as its line lets it. The
// host's part of a session is played here, as in `waiting.rs`. All goes by one clock that nobody waits for, so a minute takes no time and
// the same room always ends the same. Every line on stdin is a room, how it went goes to stdout.
//   node room.mjs <inject.js>
import fs from 'node:fs';
import readline from 'node:readline';
import vm from 'node:vm';

const source = fs.readFileSync(process.argv[2], 'utf8').replaceAll('__WT_I18N__', '{}').replaceAll('__WT_VERSION__', '').replaceAll('__WT_LOOKS__', "{base:' ',seats:' '}").replaceAll('__WT_FONTS__', '{}');
const SCRIPT = new vm.Script(source);
// Keep everything but the reserve equal between runs.
const ONE_SECOND = new vm.Script(source.replace(/const FILL_MARGINS = \[.*?\];/, 'const FILL_MARGINS = [1000];'));
const FILM = '#/player/source/addon/addon/series/tt0000009/tt0000009%3A1%3A1';
const DAY = 1e12, OPENS_MS = 70, WAY_MS = 40, REGULAR_MS = 5000;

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

// mpv, as far as the page can tell, with the times measured with mpv 0.41 (docs/adr/reserve-after-a-stall.md). `line` is how many
// seconds of film come in per second. `cuts` are the times at which nothing comes, as [from, to].
const STEP_MS = 10, PICTURE_MS = 40, SAYS_LOADED_MS = 250, STANDS_AT = 400, GOES_ON_AT = 1460, LENGTH = 7200e3, MEMORY = 150e3;
class Player {
  skipped = 0; replayed = 0; speed = 1;
  at = 0; paused = false; loaded = false; jumping = false; short = false; stalls = [];
  #from = 0; #to = 0; #heard = new Set();
  constructor(clock, { line = 20, cuts = [], opens = 100 }) { Object.assign(this, { clock, line, cuts, opens }); }
  get plays() { return this.loaded && !this.paused && !this.short && !this.jumping; }
  get ahead() { return this.#to - this.at; }
  tells(name, data) { this.#heard.forEach(l => l({ data: JSON.stringify({ id: 1, type: 1, args: ['mpv-prop-change', { name, data }] }) })); }
  #step() {
    const { ms } = this.clock, comes = !this.cuts.some(([from, to]) => ms >= from && ms < to);
    if (comes) this.#to = Math.max(this.#to, Math.min(this.#to + this.line * STEP_MS, LENGTH, this.at + MEMORY));
    if (this.jumping && this.ahead >= 100) this.tells('seeking', (this.jumping = false));
    if (this.plays) this.at += STEP_MS * this.speed;
    if (this.plays && this.ahead <= STANDS_AT && this.#to < LENGTH) { this.stalls.push(ms); this.tells('paused-for-cache', (this.short = true)); }
    if (this.short && this.ahead >= GOES_ON_AT) this.tells('paused-for-cache', (this.short = false));
    if (this.plays && ms % PICTURE_MS === 0) this.tells('time-pos', this.at / 1000);
    // Not when the page looks, which it does at every full quarter of a second.
    if (comes && ms % SAYS_LOADED_MS === 130) this.tells('demuxer-cache-time', this.#to / 1000);
  }
  #set = {
    speed: v => { this.speed = v; this.tells('speed', v); },
    pause: v => { this.paused = v; this.tells('pause', v); },
    'time-pos': v => {
      this.skipped += Math.max(0, v * 1000 - this.at);
      this.replayed += Math.max(0, this.at - v * 1000);
      this.at = v * 1000;
      this.tells('time-pos', v);
      this.tells('seeking', (this.jumping = true));
      if (this.at < this.#from || this.at > this.#to) this.#from = this.#to = this.at;
      if (this.short) this.tells('paused-for-cache', (this.short = false));
    },
  };
  webview = {
    addEventListener: (_, listener) => this.#heard.add(listener), removeEventListener: (_, listener) => this.#heard.delete(listener),
    postMessage: text => {
      const [what, [name, value]] = JSON.parse(text).args;
      if (name === 'loadfile') this.clock.in(this.opens, () => {
        const again = this.loaded;
        this.loaded = true;
        this.at = this.#from = 0;
        for (const p of [['pause', false], ['duration', LENGTH / 1000], ['time-pos', 0]]) this.tells(...p);
        this.#to = GOES_ON_AT;
        if (!again) this.clock.in(STEP_MS - (this.clock.ms % STEP_MS), () => this.#step(), STEP_MS);
      });
      else if (what === 'mpv-set-prop') this.clock.in(1, () => this.#set[name]?.(value));
    },
  };
}

// What the script shows does not matter here.
const anything = () => new Proxy(function () {}, { get: (_, key) => (key === Symbol.toPrimitive ? () => '' : key === 'children' ? [] : anything()), set: () => true, apply: anything });

class Page {
  constructor(clock, player, hears, script = SCRIPT) {
    this.player = new Player(clock, player);
    const shown = [], later = every => (run, ms = 0) => clock.in(ms, run, every ? Math.max(ms, 1) : 0);
    let hash = '#/';
    const { does } = this;
    const location = {
      host: '127.0.0.1:11470', hostname: '127.0.0.1', pathname: '/proxy/d=https%3A%2F%2Fweb.stremio.com/', origin: 'http://127.0.0.1:11470', href: '',
      get hash() { return hash; },
      // Stremio loads what it shows. A film from this computer has no private link, so the others open it by themselves.
      set hash(to) {
        hash = to;
        clock.in(0, () => shown.forEach(listener => listener({})));
        clock.in(OPENS_MS, () => does('mpv-command', 'loadfile', 'http://127.0.0.1:11470/film/0'));
      },
    };
    const { webview } = this.player;
    const document = { readyState: 'loading', head: anything(), body: anything(), documentElement: anything(), activeElement: null, addEventListener() {}, createElement: anything, createTextNode: anything,
      getElementById: () => null, querySelector: () => null, querySelectorAll: () => [] };
    this.context = vm.createContext({
      document, location, console, URL, chrome: { webview }, navigator: {}, localStorage: { getItem: () => null, setItem() {} },
      Date: class extends Date { static now() { return DAY + clock.ms; } }, performance: { now: () => clock.ms },
      setTimeout: later(false), setInterval: later(true), clearTimeout: clock.stop, clearInterval: clock.stop, requestAnimationFrame: later(false),
      addEventListener: (type, listener) => type === 'hashchange' && shown.push(listener), MutationObserver: class { observe() {} disconnect() {} },
      __wtSend: text => hears(JSON.parse(text)),
    });
    this.context.window = this.context.top = this.context;
    script.runInContext(this.context);
  }
  // Stremio's own page tells the player, by a click of the person or by itself.
  does = (what, ...args) => this.player.webview.postMessage(JSON.stringify({ id: 0, type: 6, args: [what, args] }));
  opens(film) { this.context.location.hash = film; }
  get state() { return this.context.__wt.state(); }
  hears(msg) { this.context.__wt.onNode(JSON.parse(JSON.stringify(msg))); }
}

// The first is the host. `skipped` are those the host does not wait for.
class Room {
  clock = new Clock();
  heard = []; stops = [];
  #opening = new Set(); #buffering = new Map(); #skipped; #waits = null; #shown = ''; #from = null;
  constructor(players, skipped = [], script) {
    this.#skipped = new Set(skipped);
    this.pages = players.map((player, i) => new Page(this.clock, player, msg => this.#said(i, msg), script));
    this.clock.in(REGULAR_MS, () => this.#sync(false), REGULAR_MS);
  }
  get stands() { return !!this.#waits; }
  #others = who => this.pages.map((_, i) => i).filter(i => i !== who);
  #tell(to, msg, delay = to ? WAY_MS : 0) { this.clock.in(delay, () => this.pages[to].hears({ ...msg, receivedAt: DAY + this.clock.ms })); }
  #said(who, msg) {
    if (!['open', 'buffer', 'need-sync', 'play', 'pause', 'seek'].includes(msg.type)) return;
    this.heard.push({ who, ...msg });
    if (['open', 'play', 'pause', 'seek'].includes(msg.type)) this.#others(who).forEach(i => this.#tell(i, { ...msg, from: 'P' + who }, WAY_MS));
    this.clock.in(who ? WAY_MS : 0, () => {
      if (msg.type === 'open') this.#others(who).forEach(i => this.#opening.add(i));
      if (msg.type === 'buffer' && msg.on) this.#buffering.set(who, msg.progress);
      if (msg.type === 'buffer' && !msg.on) {
        this.#opening.delete(who);
        if (this.#buffering.delete(who) && this.#waits && !this.#skipped.has(who) && typeof msg.time === 'number') this.#from = msg.time;
      }
      if (msg.type === 'need-sync') { this.#opening.delete(who); this.#sync(true); }
      this.#look();
    });
  }
  #sync(force) { const { state } = this.pages[0]; if (state) this.#others(0).forEach(i => this.#tell(i, { ...state, type: 'sync', force, from: 'P0' })); }
  #look() {
    const late = [...new Set([...this.#opening, ...this.#buffering.keys()])].filter(i => !this.#skipped.has(i)).sort(), { state } = this.pages[0];
    if (late.length) {
      if (!this.#waits) { this.#waits = { paused: !!state?.paused }; this.stops.push({ from: this.clock.ms }); }
      const news = JSON.stringify(late.map(i => [i, this.#buffering.get(i)]));
      if (this.#shown === news) return;
      this.#shown = news;
      this.pages.forEach((_, i) => {
        const called = l => (l === i ? 'toi' : 'P' + l);
        this.#tell(i, { type: 'wait', names: late.map(called), mine: late.includes(i), progress: Object.fromEntries(late.map(l => [called(l), this.#buffering.get(l) ?? 0])) });
      });
    } else if (this.#waits) {
      const at = this.#from === null ? { time: state?.time ?? null } : { time: this.#from, exact: true };
      this.pages.forEach((_, i) => this.#tell(i, { type: 'go', paused: this.#waits.paused, ...at, hash: state?.hash ?? null }));
      this.stops.at(-1).to = this.clock.ms;
      this.#waits = this.#from = null;
      this.#shown = '';
    }
  }
  // The film of the first is open everywhere and plays.
  opens() {
    this.pages[0].opens(FILM);
    for (let ms = 0; ms < 3000 || this.stands || !this.pages.every(p => p.player.plays); ms += 10) {
      if (ms > 60000) throw new Error('the film does not play');
      this.clock.runs(10);
    }
    Object.assign(this, { heard: [], stops: [] });
  }
}

// A film that plays for so many minutes, and somebody whose line does not carry it, or not all the time. `does`: what the person at that
// page does, as [ms, what, …]. The answer: how often each player ran `dry`; how often the room stood for somebody (`stops`), and for how
// long at most; how much film that person had each time it went on (`reserves`); how far `apart` the films were a second later, at most;
// what the pages `said`, how far they `advanced` and how much they `skipped` or `replayed` by seeking. All in ms.
function reserve({ players, skipped, oneSecond, minutes = 5, who = 1, does = [] }) {
  const room = new Room(players, skipped, oneSecond ? ONE_SECOND : SCRIPT), { clock, pages } = room;
  room.opens();
  const start = pages.map(({ player: p }) => {
    p.skipped = p.replayed = 0;
    return p.at;
  });
  const { player } = pages[who], dry = pages.map(p => p.player.stalls.length), reserves = [];
  for (const [ms, ...args] of does) clock.in(ms, () => pages[who].does(...args));
  let apart = 0, stood = false, check = Infinity;
  for (const end = clock.ms + minutes * 60000; clock.ms < end; ) {
    clock.runs(10);
    if (stood && !room.stands) { reserves.push(player.ahead); check = clock.ms + 1000; }
    if (room.stands) check = Infinity;
    stood = room.stands;
    if (clock.ms < check) continue;
    check = Infinity;
    const at = pages.map(p => p.player.at);
    apart = Math.max(apart, Math.max(...at) - Math.min(...at));
  }
  const word = m => `${m.who} ${m.type}` + (m.type === 'buffer' ? (m.on ? ` ${m.progress} %` : ' off') : '') + ('time' in m ? ` at ${Math.round(m.time)}` : '');
  return {
    advanced: pages.map((p, i) => p.player.at - start[i]), skipped: pages.map(p => p.player.skipped), replayed: pages.map(p => p.player.replayed),
    dry: pages.map((p, i) => p.player.stalls.length - dry[i]), stops: room.stops.length, longest: Math.max(0, ...room.stops.map(s => (s.to ?? clock.ms) - s.from)),
    stood: room.stops.reduce((sum, s) => sum + (s.to ?? clock.ms) - s.from, 0), reserves, apart, said: room.heard.map(word),
  };
}

// A stalled film jumps back before it goes on. mpv has not said how much of the new place is loaded yet.
function afterJump({ fresh, again }) {
  const clock = new Clock(), sent = [];
  const page = new Page(clock, { cuts: [[3000, 35000]] }, m => { if (m.type === 'buffer' && !m.on) sent.push(clock.ms); });
  page.opens(FILM);
  clock.runs(3000);
  sent.length = 0;
  const player = page.player;
  player.paused = true; // Stop the model stepping: these notifications are under the test’s control.
  player.tells('paused-for-cache', true);
  clock.runs(1500);
  page.hears({ type: 'wait', mine: true, names: ['toi'] });
  player.tells('time-pos', 1);
  player.tells('seeking', true);
  player.tells('paused-for-cache', false);
  clock.runs(500);
  player.tells('seeking', false);
  clock.runs(300);
  if (fresh) player.tells('demuxer-cache-time', 2.5);
  clock.runs(700);
  if (again) {
    player.tells('seeking', true);
    player.tells('time-pos', 0.5);
    clock.runs(21000);
    player.tells('paused-for-cache', true);
    player.tells('seeking', false);
    player.tells('demuxer-cache-time', 2);
    clock.runs(1000);
    player.tells('paused-for-cache', false);
    clock.runs(1000);
  }
  player.tells('demuxer-cache-time', 4);
  clock.runs(300);
  return { sent };
}

// Pages that line up and start. Who loads the same film `again` after they heard where to stand still says when they are ready.
function together({ delay, lead, again }) {
  const clock = new Clock(), ready = [], started = [], starts = [], reserves = [];
  const members = ['A', 'B', 'C'];
  const pages = members.map((me, i) => new Page(clock, { line: i ? 1.15 : 5, opens: i * 500 + 100 }, msg => {
    if (msg.what === 'ready') {
      ready.push([i, msg.id, msg.time]);
      reserves.push(pages[i].player.ahead);
    }
    if (msg.what === 'started') started.push([msg.lead, msg.trip, msg.gap]);
    if (msg.type === 'open' && clock.ms > 3000) pages.forEach((page, j) => j !== i && clock.in(WAY_MS, () => page.hears({ ...msg, from: members[i] })));
  }));
  pages.forEach((page, i) => {
    page.hears({ type: 'status', connected: true, host: !i, me: members[i], rsClock: 'A', members });
    page.opens(FILM);
  });
  clock.runs(3000);
  for (const page of pages) {
    page.hears({ type: 'wait', mine: true, names: ['toi'] });
    page.hears({ type: 'rs-clock', what: 'prepare', time: 2000, id: 8 });
  }
  if (again) clock.in(200, () => pages[again].does('mpv-command', 'loadfile', 'http://127.0.0.1:11470/film/0'));
  while (ready.length < pages.length && clock.ms < 12000) clock.runs(10);
  const sent = clock.ms;
  pages.forEach((page, i) => clock.in(delay[i], () => page.hears({ type: 'go', time: 2000, receivedAt: DAY + sent, rsClock: { id: 9, lead, trip: 80 } })));
  for (let ms = 0; ms < lead + 1100; ms++) {
    clock.runs(1);
    pages.forEach((p, i) => { if (p.player.plays && starts[i] === undefined) starts[i] = clock.ms - sent; });
  }
  const at = pages.map(p => p.player.at);
  return { starts, ready, started, reserves, apart: Math.max(...at) - Math.min(...at) };
}

for await (const line of readline.createInterface({ input: process.stdin })) {
  const test = JSON.parse(line);
  console.log(JSON.stringify(test.delay ? together(test) : test.jump ? afterJump(test) : reserve(test)));
}
