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

let failed = 0;
export const check = (ok, what, seen) => { if (!ok) failed++; console.log((ok ? 'ok    ' : 'WRONG ') + what + (ok && seen === undefined ? '' : ' · ' + JSON.stringify(seen))); };
export const done = () => { console.log(failed ? failed + ' WRONG' : 'all as expected'); process.exit(failed ? 1 : 0); };

export async function screenshot(name) {
  const file = `${T}/shots/${name}.png`;
  rmSync(file + '.done', { force: true });
  writeFileSync(T + '/shot.req', file);
  await until('screenshot', () => existsSync(file + '.done'));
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
const MOUSE = `global.wtMouse ??= imports.gi.Clutter.get_default_backend().get_default_seat().create_virtual_device(imports.gi.Clutter.InputDeviceType.POINTER_DEVICE);`;
// A real click at a place on the screen.
export async function click(x, y) {
  await shell(`${MOUSE} global.wtMouse.notify_absolute_motion(imports.gi.GLib.get_monotonic_time(), ${x}, ${y}); 1`);
  await sleep(200);
  for (const state of ['PRESSED', 'RELEASED']) await shell(`global.wtMouse.notify_button(imports.gi.GLib.get_monotonic_time(), imports.gi.Clutter.BUTTON_PRIMARY, imports.gi.Clutter.ButtonState.${state}); 1`);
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
  constructor() {
    this.process = spawn(T + '/drive', { env: { ...process.env, PATH: `${HERE}/stand-in:${process.env.PATH}`, RUST_LOG: 'info' }, stdio: ['pipe', 'pipe', 'inherit'] });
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
  state() { return this.eval('window.__wt && window.__wt.state()'); }
  event(text, since = 0) { return until('event ' + text, () => this.events.find(e => e.at >= since && e.text === text), 60000); }
  // The person's own keys, where Stremio's page listens for them.
  key(key, code = key) {
    return this.eval(`['keydown', 'keyup'].forEach(t => (document.activeElement || document.body).dispatchEvent(new KeyboardEvent(t, { key: '${key}', code: '${code}', bubbles: true, cancelable: true })))`);
  }
  since(at, types) { return this.events.filter(e => e.at >= at && e.msg && (!types || types.includes(e.msg.type))).map(e => e.msg); }
}

// Films for the player, with ranges as mpv wants them.
const CLIPS = 8798;
http.createServer((req, res) => {
  const file = T + '/clips' + req.url;
  if (!/^\/[ab]\.mp4$/.test(req.url) || !existsSync(file)) return res.writeHead(404).end();
  const size = statSync(file).size, [, from, to] = /bytes=(\d+)-(\d*)/.exec(req.headers.range || '') || [];
  const start = +(from || 0), end = to ? +to : size - 1;
  res.writeHead(from ? 206 : 200, { 'content-type': 'video/mp4', 'accept-ranges': 'bytes', 'content-length': end - start + 1,
    ...(from && { 'content-range': `bytes ${start}-${end}/${size}` }) });
  createReadStream(file, { start, end }).on('error', () => res.destroy()).pipe(res);
}).listen(CLIPS, '127.0.0.1').unref();
// Address of a film in Stremio's player, as Stremio writes it: the source is JSON, compressed.
export const player = name => '#/player/' + encodeURIComponent(deflateSync(JSON.stringify({ url: `http://127.0.0.1:${CLIPS}/${name}.mp4` })).toString('base64'));
