// Starts the real Stremio app in the sandbox, ours and others, and runs code in its page.
import http from 'node:http';
import { spawn } from 'node:child_process';
import { createHash } from 'node:crypto';
import { createWriteStream, existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { deflateSync } from 'node:zlib';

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

const running = new Set();
class Program {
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
  get port() { return /EngineFS server started at http:\/\/127\.0\.0\.1:(\d+)/.exec(this.text)?.[1]; }

  async close() {
    if (!this.gone) this.process.kill();
    await until(() => this.gone, 8000);
    this.page?.server.close();
    this.page?.socket?.destroy();
    await sleep(1500);
  }
}
export const closeAll = async () => { for (const program of [...running]) await program.close(); };

const preload = `--require=${HERE}/web-inside.cjs --require=${BESIDE}/preload.cjs`;
const route = () => module(`${BESIDE}/proxy.mjs`);
const module = file => `--import=data:text/javascript,${encodeURIComponent(readFileSync(file, 'utf8'))}`;

// A streaming server alone, without the app.
export async function server(name, file, home, { own = false } = {}) {
  mkdirSync(home, { recursive: true });
  const env = { HOME: home, XDG_DATA_HOME: `${home}/data`, NODE_OPTIONS: preload };
  if (own) Object.assign(env, { NODE_OPTIONS: `${route()} ${preload}`, WT_PROXY: ports++ });
  const program = new Program(name, 'node', [file], env, home);
  await until(() => program.port);
  return program;
}
// The one the original StremioWT or its service runs. `docs/STREMIO.md` says where the file comes from.
export const service = () => server('service', `${T}/server.js`, `${T}/home-service`);

async function app(name, env, options = '') {
  const page = new Page();
  const program = new Program(name, 'stremio', ['--url', 'http://127.0.0.1:11470/proxy/d=https%3A%2F%2Fweb.stremio.com/?wt=1'], {
    RUST_LOG: 'debug', WT_PAGE: `http://127.0.0.1:${page.port}/page.js`, NODE_OPTIONS: `${options} ${preload}`, ...env,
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

// A Stremio as anyone starts it.
export const other = () => app('other', { GIO_USE_PROXY_RESOLVER: 'dummy' });

// Ours: the route, and without the session bus.
export async function ours(env = {}) {
  const proxy = ports++;
  const program = await app('ours', {
    GIO_USE_PROXY_RESOLVER: 'libproxy', http_proxy: `http://127.0.0.1:${proxy}`, https_proxy: 'direct://', WT_PROXY: proxy,
    DBUS_SESSION_BUS_ADDRESS: 'disabled:', ...env,
  }, route());
  program.proxy = proxy;
  return program;
}
