// Stremio's page without Stremio: the real page script against the real server of this crate, with as much of a document as the
// script touches, and a player that answers like the app's. Every line on stdin is run in the page; what it gives goes to stdout.
//   node page.mjs <address of page.js>
//   node page.mjs <profile folder>: in Stremio 5 for Windows, whose browser is `browser.mjs`. Ends when the browser does.
import readline from 'node:readline';
import vm from 'node:vm';
import { Browser } from './browser.mjs';
import { Stremio } from './stremio.mjs';

const [, , SCRIPT] = process.argv, windows = !SCRIPT.startsWith('http');
const ORIGIN = windows ? 'https://web.stremio.com' : 'http://127.0.0.1:11470', PATH = windows ? '/' : '/proxy/d=https%3A%2F%2Fweb.stremio.com/';

class Target {
  listeners = {};
  addEventListener(type, listener) { (this.listeners[type] ??= []).push(listener); }
  removeEventListener(type, listener) { this.listeners[type] = (this.listeners[type] ?? []).filter(l => l !== listener); }
  tell(type, event = {}) { (this.listeners[type] || []).forEach(l => l({ type, ...event })); }
}
class Element extends Target {
  constructor(tagName) { super(); Object.assign(this, { tagName, children: [], style: { setProperty(name, value) { this[name] = value; } }, dataset: {}, text: '', parent: null }); }
  append(...items) { for (const item of items) if (item instanceof Element) { this.children.push(item); item.parent = this; } else this.text += item; }
  appendChild(item) { this.append(item); }
  remove() { if (this.parent) this.parent.children = this.parent.children.filter(c => c !== this); }
  contains(item) { return item === this || this.children.some(c => c.contains(item)); }
  find(id) { return this.id === id ? this : this.children.map(c => c.find(id)).find(Boolean); }
  get isConnected() { return page.context.document.body.contains(this); }
  // As much of CSS as the script asks for: classes, all of them on it, or one `data-key`.
  querySelectorAll(what) {
    const [, names, key] = /^((?:\.[\w-]+)+)$|^\[data-key="(.*)"\]$/.exec(what);
    const is = e => names ? names.slice(1).split('.').every(name => e.classList.contains(name)) : e.dataset.key === key;
    return this.children.flatMap(c => [...(is(c) ? [c] : []), ...c.querySelectorAll(what)]);
  }
  querySelector(what) { return this.querySelectorAll(what)[0] ?? null; }
  get classList() {
    const names = new Set((this.className ?? '').split(' ')), keep = () => (this.className = [...names].join(' '));
    const toggle = (name, on) => { on ? names.add(name) : names.delete(name); keep(); };
    return { contains: name => names.has(name), add: name => toggle(name, true), remove: name => toggle(name, false), toggle };
  }
  focus() { page.context.document.activeElement = this; }
  blur() { page.context.document.activeElement = null; }
  get childElementCount() { return this.children.length; }
  get textContent() { return this.text + this.children.map(c => c.textContent).join(''); }
  set textContent(text) { this.text = String(text); this.children = []; }
}

// The app's own half: the page tells it what to do, it tells the page how the film goes.
function makePlayer() {
  const webview = new Target(), player = { log: page.log, webview, props: {} };
  const say = (...args) => webview.tell('message', { data: JSON.stringify({ id: 1, type: 1, args }) });
  // mpv keeps its speed when the page goes.
  const tell = (name, data) => { player.props[name] = data; if (name === 'speed') page.speed = data; say('mpv-prop-change', { name, data }); };
  webview.postMessage = text => {
    const [what, args] = JSON.parse(text).args;
    player.log.push([what, ...args]);
    // mpv says nothing of a speed that did not last until it came to say so.
    if (what === 'mpv-set-prop' && player.busy) player.props[args[0]] = args[1];
    else if (what === 'mpv-set-prop') player.late ? setTimeout(tell, player.late, ...args) : tell(...args);
    else if (args[0] === 'stop') say('mpv-event-ended', { error: null, reason: 'stop' });
    else if (args[0] === 'loadfile') setTimeout(() => { for (const p of [['pause', false], ['duration', 120], ['time-pos', 0]]) tell(...p); if (windows) say('mpv-event-video-ready', { ready: true }); }, 20);
  };
  player.tell = tell;
  return player;
}

const page = { loads: 0, clean: null, log: [], speed: 1, storage: { getItem(key) { return this[key] ?? null; }, setItem(key, value) { this[key] = value; } } };
const browser = windows && new Browser(js => vm.runInContext(js, page.context));
async function load(hash) {
  const timers = new Set(), sockets = [], player = makePlayer(), window = new Target(), stremio = new Stremio();
  const document = Object.assign(new Target(), { readyState: 'loading', documentElement: new Element('HTML'), head: new Element('HEAD'), body: new Element('BODY'), activeElement: null,
    createElement: tag => new Element(tag.toUpperCase()), createTextNode: text => text, getElementById: id => id === 'app' ? stremio.root : document.head.find(id) || document.body.find(id) || null, currentScript: { src: SCRIPT, remove() {} } });
  const leave = () => { window.tell('pagehide'); timers.forEach(clearTimeout); sockets.forEach(s => { s.onclose = null; s.close(); }); };
  const timer = set => (...args) => { const t = set(...args); timers.add(t); return t; };
  const location = {
    host: new URL(ORIGIN).host, hostname: new URL(ORIGIN).hostname, pathname: PATH,
    href: ORIGIN + PATH, origin: ORIGIN,
    get hash() { return hash; },
    set hash(to) { hash = to; setTimeout(() => window.tell('hashchange')); },
    reload() { leave(); if (windows) browser.whenFree(() => load(hash)); else load(hash); },
    replace(to) { leave(); page.clean = to; },
  };
  page.context = vm.createContext({
    document, location, player, stremio, console, URL, TextDecoder, TextEncoder, crypto, AbortSignal, fetch: stremio.fetch, performance: { now: () => performance.now() }, clearTimeout, clearInterval: clearTimeout, setTimeout: timer(setTimeout), setInterval: timer(setInterval), cancelAnimationFrame() {},
    innerWidth: 1280, innerHeight: 800, getComputedStyle: () => ({ fontSize: '14px', getPropertyValue: () => '' }), localStorage: page.storage,
    chrome: { webview: player.webview }, open: address => 'the app opens ' + address, addEventListener: window.addEventListener.bind(window),
    WebSocket: class extends WebSocket {
      constructor(address) {
        super(address, { headers: { origin: ORIGIN } });
        sockets.push(this);
        // Every browser says `close` after a connection that failed. Node 22 only says `error`.
        let closed = false;
        this.addEventListener('close', () => (closed = true));
        this.addEventListener('error', () => setTimeout(() => closed || this.dispatchEvent(new Event('close')), 20));
      }
    },
    // What the person does goes the same way as in the app: Stremio's page tells the player, and our script sees it pass.
    person: (what, ...args) => player.webview.postMessage(JSON.stringify({ id: 0, type: 6, args: [what, args] })),
    click: (href, download) => { let app = true; const link = { href, hasAttribute: () => !!download }; window.tell('click', { target: { closest: () => link }, preventDefault: () => (app = false) }); return app; },
    tell: window.tell.bind(window),
    button: text => { const at = e => e.children.map(at).find(Boolean) || (e.onclick && e.textContent.includes(text) ? e : null); at(document.body).onclick({ stopPropagation() {} }); },
    drop: () => (windows ? browser.drop() : sockets.at(-1).close()), page, browser,
  });
  page.context.window = page.context.top = page.context;
  page.loads++;
  if (windows) page.clean = browser.load(page.context) ? null : PATH + hash;
  else {
    const script = await fetch(SCRIPT, { headers: { origin: ORIGIN } });
    vm.runInContext(await script.text(), page.context);
  }
  document.currentScript = null;
  document.readyState = 'complete';
  document.tell('DOMContentLoaded');
}
await load('#/');
if (windows) await browser.listen(SCRIPT);
for await (const line of readline.createInterface({ input: process.stdin })) {
  let answer;
  try { answer = vm.runInContext(line, page.context) ?? null; } catch (e) { answer = 'threw ' + e; }
  console.log(JSON.stringify(answer));
}
if (!windows) process.exit(0);
