// Starts the real Stremio app in the sandbox, ours and others, and runs code in its page.
import http from 'node:http';
import { spawn } from 'node:child_process';
import { createHash } from 'node:crypto';
import { createWriteStream, existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { deflateSync } from 'node:zlib';
import { Program as Drive } from '../stremio.mjs';

export const { T, HERE } = process.env;
if (!T || !HERE || process.env.HOME !== `${T}/home`) throw new Error('only through interop/native/run.sh');
const BESIDE = `${HERE}/beside`;

export const sleep = ms => new Promise(done => setTimeout(done, ms));
export const say = (...words) => console.log('  ', ...words);
export async function until(test, ms = 40000) {
  for (const end = Date.now() + ms; Date.now() < end; await sleep(200)) if (await test()) return true;
  return false;
}
export async function shot(name) {
  writeFileSync(`${T}/shot.req`, `${T}/shots/${name}.png`);
  await sleep(2500);
}
export const asked = () => (existsSync(`${T}/asked.log`) ? readFileSync(`${T}/asked.log`, 'utf8').trim().split('\n') : []);
export const forget = () => rmSync(`${T}/asked.log`, { force: true });
// The page's address for playing a link, as Stremio itself writes it.
export const play = url => `#/player/${encodeURIComponent(deflateSync(JSON.stringify({ url })).toString('base64'))}`;
export const FILM = 'http://127.0.0.1:11470/wt-film.mp4';

// In the page: run what we send, send back the result.
const script = port => `(() => {
  const go = () => {
    const ws = new WebSocket('ws://127.0.0.1:${port}/');
    ws.onmessage = async e => {
      const { id, code } = JSON.parse(e.data);
      try { ws.send(JSON.stringify({ id, value: await (0, eval)(code) })); }
      catch (error) { ws.send(JSON.stringify({ id, value: 'THROWS ' + error })); }
    };
    ws.onclose = () => setTimeout(go, 500);
  };
  go();
})();`;

function frame(text) {
  const body = Buffer.from(text);
  const head = body.length < 126 ? Buffer.from([0x81, body.length]) : Buffer.from([0x81, 126, body.length >> 8, body.length & 255]);
  return Buffer.concat([head, body]);
}

// The whole masked messages at the start of `bytes`, and what is left.
function unframe(bytes) {
  const texts = [];
  for (;;) {
    if (bytes.length < 2) break;
    let length = bytes[1] & 127;
    let at = 2;
    if (length === 126) { if (bytes.length < 4) break; length = bytes.readUInt16BE(2); at = 4; }
    if (length === 127) { if (bytes.length < 10) break; length = Number(bytes.readBigUInt64BE(2)); at = 10; }
    if (bytes.length < at + 4 + length) break;
    const mask = bytes.subarray(at, at + 4);
    const body = bytes.subarray(at + 4, at + 4 + length).map((byte, i) => byte ^ mask[i & 3]);
    if ((bytes[0] & 15) === 1) texts.push(Buffer.from(body).toString());
    bytes = bytes.subarray(at + 4 + length);
  }
  return [texts, bytes];
}

let ports = 18100;
class Page {
  constructor() {
    this.port = ports++;
    this.socket = null;
    this.waiting = new Map();
    this.last = 0;
    this.server = http.createServer((req, res) => {
      res.writeHead(200, { 'content-type': 'text/javascript', 'cache-control': 'no-store' });
      res.end(script(this.port));
    });
    this.server.on('upgrade', (req, socket) => {
      const key = createHash('sha1').update(`${req.headers['sec-websocket-key']}258EAFA5-E914-47DA-95CA-C5AB0DC85B11`).digest('base64');
      socket.write(`HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: ${key}\r\n\r\n`);
      let left = Buffer.alloc(0);
      socket.on('data', data => {
        let texts;
        [texts, left] = unframe(Buffer.concat([left, data]));
        for (const { id, value } of texts.map(text => JSON.parse(text))) { this.waiting.get(id)?.(value); this.waiting.delete(id); }
      });
      socket.on('error', () => {});
      socket.on('close', () => { if (this.socket === socket) this.socket = null; });
      this.socket = socket;
    });
    this.server.listen(this.port, '127.0.0.1');
  }

  run(code) {
    if (!this.socket) return Promise.resolve('NO PAGE');
    const id = ++this.last;
    this.socket.write(frame(JSON.stringify({ id, code })));
    return new Promise(done => { this.waiting.set(id, done); setTimeout(() => done('NO ANSWER'), 8000); });
  }
}

export const portIn = text => /EngineFS server started at http:\/\/127\.0\.0\.1:(\d+)/.exec(text)?.[1];

const running = new Set();
export class Program {
  constructor(name, command, args, env, cwd) {
    this.name = name;
    this.text = '';
    const log = createWriteStream(`${T}/${name}.log`);
    this.process = spawn(command, args, { cwd, env: { ...process.env, WHO: name, ...env }, stdio: ['ignore', 'pipe', 'pipe'] });
    for (const out of [this.process.stdout, this.process.stderr]) out.on('data', data => { this.text += data; log.write(data); });
    this.process.on('exit', () => { this.gone = true; running.delete(this); });
    running.add(this);
  }

  // The port Stremio's server says it got.
  get port() { return portIn(this.text); }

  async close() {
    if (!this.gone) this.process.kill();
    await until(() => this.gone, 8000);
    this.page?.server.close();
    this.page?.socket?.destroy();
    await sleep(1500);
  }
}
export const closeAll = async () => { for (const program of [...running]) await program.close(); };

// Somebody who watches through 11470 while others come and go. Ends with what they got.
export function viewer() {
  let [good, bad, on] = [0, 0, true];
  const all = (async () => {
    while (on) {
      const ok = await fetch(FILM, { headers: { range: 'bytes=0-999', 'user-agent': 'viewer' }, signal: AbortSignal.timeout(5000) }).then(async r => (await r.arrayBuffer()).byteLength === 1000, () => false);
      if (ok) good++; else bad++;
      await sleep(100);
    }
  })();
  return async () => { on = false; await all; return { good, bad }; };
}
// What anybody else asked the service for. At its start each server tries out ffmpeg through itself, under names that begin with its own port.
export const askedByOthers = () => asked().filter(line => line.startsWith('service ') && !line.endsWith(' | viewer') && !line.includes('/11470-') && !line.includes('/samples/'));

const preload = `--require=${HERE}/web-inside.cjs --require=${BESIDE}/preload.cjs`;

// A streaming server alone, without the app: the one in `file`, or with `own` the app's, as ours starts it.
export async function server(name, file, home, { own = false } = {}) {
  mkdirSync(home, { recursive: true });
  const program = own ? await new Ours(name, { WT_SERVER_HOME: home }).start()
    : new Program(name, 'node', [file], { HOME: home, XDG_DATA_HOME: `${home}/data`, NODE_OPTIONS: preload }, home);
  await until(() => program.port);
  return program;
}
// The one the original StremioWT or its service runs. `docs/STREMIO.md` says where the file comes from.
export const service = () => server('service', `${T}/server.js`, `${T}/home-service`);

// A Stremio as anyone starts it.
export async function other() {
  const name = 'other';
  const page = new Page();
  const program = new Program(name, 'stremio', ['--url', 'http://127.0.0.1:11470/proxy/d=https%3A%2F%2Fweb.stremio.com/?wt=1'], {
    RUST_LOG: 'debug', WT_PAGE: `http://127.0.0.1:${page.port}/page.js`, NODE_OPTIONS: preload, GIO_USE_PROXY_RESOLVER: 'dummy',
  });
  program.page = page;
  program.run = code => page.run(code);
  if (!await until(() => page.socket || program.gone) || program.gone) {
    console.log(program.text.slice(-1500));
    throw new Error(`${name} did not open`);
  }
  await sleep(4000);
  return program;
}

// Ours, started by the real crate: see ../stremio.mjs.
class Ours {
  constructor(name, env = {}) {
    this.name = name;
    this.log = `${T}/${name}.log`;
    rmSync(this.log, { force: true });
    this.program = new Drive({ WHO: name, RUST_LOG: 'debug', NODE_OPTIONS: `--require=${BESIDE}/preload.cjs`, WT_STREMIO_LOG: this.log, ...env });
    running.add(this);
  }
  async start() {
    rmSync(`${T}/stremio.pid`, { force: true });
    await this.program.ask('start');
    await until(() => existsSync(`${T}/stremio.pid`) && (this.pid = +readFileSync(`${T}/stremio.pid`, 'utf8')));
    return this;
  }
  async open() {
    await this.start();
    await this.program.event('attached');
    this.proxy = +/http_proxy=http:\/\/127\.0\.0\.1:(\d+)/.exec(readFileSync(`/proc/${this.pid}/environ`, 'latin1'))[1];
    this.streaming = (await this.program.ask('streaming')).split(' ')[1];
    await sleep(4000);
    return this;
  }
  get text() { return existsSync(this.log) ? readFileSync(this.log, 'utf8') : ''; }
  get port() { return portIn(this.text); }
  get gone() { return !this.pid || !existsSync(`/proc/${this.pid}`); }
  async run(code) {
    const answer = await this.program.raw(code);
    return answer[0] === '!' ? 'THROWS ' + answer : JSON.parse(answer);
  }
  async close() {
    if (!this.gone) process.kill(this.pid);
    await until(() => this.gone, 8000);
    this.program.process.kill();
    running.delete(this);
    await sleep(1500);
  }
}
export const ours = () => new Ours('ours').open();
