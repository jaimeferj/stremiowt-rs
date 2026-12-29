// Runs the real crate (crates/wt-stremio/examples/drive.rs) against the real app, for the scripts in this folder.
// Only inside the sandbox of run.sh.
import { spawn } from 'node:child_process';
import { createReadStream, existsSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs';
import http from 'node:http';
import readline from 'node:readline';
import { deflateSync } from 'node:zlib';

const { T, HERE } = process.env;
if (process.env.HOME !== T + '/home' || !existsSync('/.flatpak-info')) throw new Error('only for interop/native/run.sh');

export const sleep = ms => new Promise(r => setTimeout(r, ms));
export async function until(what, test, ms = 20000) {
  for (const end = Date.now() + ms; Date.now() < end; await sleep(50)) { const x = await test(); if (x) return x; }
  throw new Error('timed out: ' + what);
}

// Among the results: run.sh sends the errors of the whole sandbox elsewhere.
process.on('uncaughtException', e => { console.log('WRONG ' + e.stack); process.exit(1); });

let failed = 0;
export const check = (ok, what, seen) => { if (!ok) failed++; console.log((ok ? 'ok    ' : 'WRONG ') + what + (ok && seen === undefined ? '' : ' · ' + JSON.stringify(seen))); };
export const done = () => { console.log(failed ? failed + ' WRONG' : 'all as expected'); process.exit(failed ? 1 : 0); };

export async function screenshot(name) {
  const file = `${T}/shots/${name}.png`;
  rmSync(file + '.done', { force: true });
  writeFileSync(T + '/shot.req', file);
  await until('screenshot', () => existsSync(file + '.done'), 60000);
  return file;
}

// Runs JavaScript in the sandbox's own GNOME Shell, for what a page cannot fake: see sealed.sh. Gives what gdbus prints.
export async function shell(js) {
  rmSync(T + '/shell.done', { force: true });
  writeFileSync(T + '/shell.req', js);
  await until('the shell', () => existsSync(T + '/shell.done'));
  const answer = readFileSync(T + '/shell.done', 'utf8');
  if (!answer.startsWith('(true')) throw new Error('shell: ' + answer);
  return answer;
}
// The person closes the window of the app.
export const closeWindow = () => shell(`const windows = global.get_window_actors().map(a => a.meta_window); windows.forEach(w => w.delete(global.get_current_time())); windows.length`);
const lines = name => (existsSync(`${T}/${name}`) ? readFileSync(`${T}/${name}`, 'utf8').split('\n').filter(Boolean) : []);
// What the desktop was asked: to keep the screen on (session-manager.js), and to open in the browser (stand-in/xdg-open).
export const screen = () => lines('screen.log');
export const opened = () => lines('opened.log');
const MOUSE = `global.wtMouse ??= imports.gi.Clutter.get_default_backend().get_default_seat().create_virtual_device(imports.gi.Clutter.InputDeviceType.POINTER_DEVICE);`;
// A real click at a place on the screen.
export async function click(x, y) {
  await shell(`${MOUSE} global.wtMouse.notify_absolute_motion(imports.gi.GLib.get_monotonic_time(), ${x}, ${y}); 1`);
  await sleep(200);
  for (const state of ['PRESSED', 'RELEASED']) await shell(`global.wtMouse.notify_button(imports.gi.GLib.get_monotonic_time(), imports.gi.Clutter.BUTTON_PRIMARY, imports.gi.Clutter.ButtonState.${state}); 1`);
}
// Real keys, one after the other: names of Clutter's constants without KEY_, or single letters. `held` is down for all of them.
export function keys(names, held) {
  const value = name => name.length === 1 ? name.codePointAt(0) : `imports.gi.Clutter.KEY_${name}`;
  const key = (name, state) => `keys.notify_keyval(imports.gi.GLib.get_monotonic_time(), ${value(name)}, imports.gi.Clutter.KeyState.${state});`;
  const all = names.map(name => key(name, 'PRESSED') + key(name, 'RELEASED')).join('');
  return shell(`const keys = global.wtKeys ??= imports.gi.Clutter.get_default_backend().get_default_seat().create_virtual_device(imports.gi.Clutter.InputDeviceType.KEYBOARD_DEVICE);
    ${held ? key(held, 'PRESSED') + all + key(held, 'RELEASED') : all} 1`);
}
export async function clipboard() {
  await shell(`const St = imports.gi.St; global.wtText = null; St.Clipboard.get_default().get_text(St.ClipboardType.CLIPBOARD, (c, text) => (global.wtText = text)); 1`);
  await sleep(500);
  return shell('global.wtText');
}

// The program: the crate behind lines of text.
export class Program {
  events = []; // { at, text } or { at, msg }
  answers = {};
  lines = [];
  number = 0;
  constructor(env = {}) {
    this.process = spawn(T + '/drive', { env: { ...process.env, PATH: `${HERE}/stand-in:${process.env.PATH}`, RUST_LOG: 'info', ...env }, stdio: ['pipe', 'pipe', 'inherit'] });
    readline.createInterface({ input: this.process.stdout }).on('line', line => {
      const [, kind, rest] = /^(\w+) ?(.*)$/.exec(line);
      if (kind === 'eval') { const [, n, answer] = /^(\d+) (.*)$/.exec(rest); this.answers[n](answer); }
      else if (kind === 'event') this.events.push({ at: Date.now(), ...(rest.startsWith('message ') ? { msg: JSON.parse(rest.slice(8)) } : { text: rest }) });
      else this.lines.push(line);
    });
  }
  say(line) { this.process.stdin.write(line + '\n'); }
  async ask(command) {
    const n = this.lines.length;
    this.say(command);
    return until(command, () => this.lines.slice(n).find(l => l.startsWith(command)), 40000);
  }
  // A value, or an error as the program sees it.
  raw(js) { const n = ++this.number; this.say(`eval ${n} ${js.replace(/\n\s*/g, ' ')}`); return new Promise(r => (this.answers[n] = r)); }
  async eval(js) { const a = await this.raw(js); if (a[0] === '!') throw new Error(a + ' in ' + js); return JSON.parse(a); }
  // What wt-session does with a message of the room.
  deliver(msg) { return this.eval(`window.__wt && window.__wt.onNode(${JSON.stringify({ ...msg, receivedAt: Date.now() })})`); }
  // The Stremio that was started last, by this program or an earlier one.
  static get stremio() { return +readFileSync(T + '/stremio.pid', 'utf8'); }
  state() { return this.eval('window.__wt && window.__wt.state()'); }
  event(text, since = 0) { return until('event ' + text, () => this.events.find(e => e.at >= since && e.text === text), 60000); }
  // The person's own keys, where Stremio's page listens for them.
  key(key, code = key, shiftKey = false) {
    return this.eval(`['keydown', 'keyup'].forEach(t => (document.activeElement || document.body).dispatchEvent(new KeyboardEvent(t, { key: '${key}', code: '${code}', shiftKey: ${shiftKey}, bubbles: true, cancelable: true })))`);
  }
  since(at, types) { return this.events.filter(e => e.at >= at && e.msg && (!types || types.includes(e.msg.type))).map(e => e.msg); }
}

// Films for the player, with ranges as mpv wants them, and a series of two episodes as an addon gives it.
const CLIPS = 8798, ADDON = `http://127.0.0.1:${CLIPS}/manifest.json`, SERIES = 'tt0000009', EPISODES = { a: SERIES + ':1:1', b: SERIES + ':1:2' };
const source = name => ({ name, url: `http://127.0.0.1:${CLIPS}/${name}.mp4`, behaviorHints: { bingeGroup: 'clips' } });
const addon = {
  '/manifest.json': { id: 'clips', version: '1.0.0', name: 'Clips', description: '', types: ['series'], resources: ['meta', 'stream'], catalogs: [] },
  [`/meta/series/${SERIES}.json`]: { meta: { id: SERIES, type: 'series', name: 'Clips', videos: Object.values(EPISODES).map((id, i) => ({ id, title: 'Clip ' + (i + 1), season: 1, episode: i + 1, released: '2020-01-01T00:00:00.000Z' })) } },
  ...Object.fromEntries(Object.entries(EPISODES).map(([name, id]) => [`/stream/series/${id}.json`, { streams: [source(name)] }])),
};
// A second way into the page, for when our program is gone: `app.spy`, put into it before, asks here for something to run.
let question = null, answered = null, lastSeen = 0;
export const app = {
  spy: `setInterval(() => fetch('http://127.0.0.1:${CLIPS}/ask').then(r => r.text()).then(js => { if (!js) return; let a; try { a = (0, eval)(js); } catch (e) { a = String(e); }
    fetch('http://127.0.0.1:${CLIPS}/answer', { method: 'POST', body: JSON.stringify(a ?? null) }); }), 100) && 1`,
  // What the page tells by itself, with a POST to /tell.
  told() {},
  async ask(js) { answered = null; question = js; const a = await until('the page answers', () => answered); return JSON.parse(a); },
  // The page was loaded again: nobody asks any more.
  async ends(ms) { lastSeen = Date.now(); return until('the page ends', () => Date.now() - lastSeen > 1500, ms).catch(() => false); },
};
http.createServer((req, res) => {
  if (/^\/(ask|answer|tell)$/.test(req.url)) {
    lastSeen = Date.now();
    const parts = [];
    req.on('data', part => parts.push(part)).on('end', () => {
      const body = Buffer.concat(parts).toString();
      if (req.url === '/answer') answered = body;
      if (req.url === '/tell') app.told(body);
      res.writeHead(200, { 'access-control-allow-origin': '*', 'cache-control': 'no-store' }).end(req.url === '/ask' && question || '');
      if (req.url === '/ask') question = null;
    });
    return;
  }
  const known = addon[decodeURIComponent(req.url)];
  if (known) return res.writeHead(200, { 'content-type': 'application/json', 'access-control-allow-origin': '*' }).end(JSON.stringify(known));
  const file = T + '/clips' + req.url;
  if (!/^\/[ab]\.mp4$/.test(req.url) || !existsSync(file)) return res.writeHead(404).end();
  const size = statSync(file).size, [, from, to] = /bytes=(\d+)-(\d*)/.exec(req.headers.range || '') || [];
  const start = +(from || 0), end = to ? +to : size - 1;
  res.writeHead(from ? 206 : 200, { 'content-type': 'video/mp4', 'accept-ranges': 'bytes', 'content-length': end - start + 1,
    ...(from && { 'content-range': `bytes ${start}-${end}/${size}` }) });
  createReadStream(file, { start, end }).on('error', () => res.destroy()).pipe(res);
}).listen(CLIPS, '127.0.0.1').unref();
// Address of an episode in Stremio's player, as Stremio writes it (the source is JSON, compressed), and as the room names it.
export const player = name => ['#/player', deflateSync(JSON.stringify(source(name))).toString('base64'), ADDON, ADDON, 'series', SERIES, EPISODES[name]]
  .map((part, i) => i ? encodeURIComponent(part) : part).join('/');
export const episode = name => `#/player/series/${SERIES}/${EPISODES[name]}`;
