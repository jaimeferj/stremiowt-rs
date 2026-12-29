// Runs inside Stremio's own server, loaded by NODE_OPTIONS (see `start.rs`). It does four things: it adds our script to one page, the
// one with our mark in its address, it has a page that did not come asked for again, it answers for 127.0.0.1:11470 without taking that
// port, and it gives the server a folder of its own. Whatever goes wrong here, Stremio must work as if we did not exist.
import { ChildProcess } from 'node:child_process';
import { accessSync, constants, existsSync, mkdirSync, promises, readFileSync, writeFileSync } from 'node:fs';
import http from 'node:http';
import net from 'node:net';
import { homedir } from 'node:os';
import { isAbsolute, join as inside } from 'node:path';

// ---- The page

const PAGE = '/proxy/d=https%3A%2F%2Fweb.stremio.com/';
const MARK = '__WT_MARK__';
const SCRIPT = '__WT_SCRIPT__';
const TAG = `<script crossorigin src="${SCRIPT}"></script>`;

// Programs started by the server get neither this nor the secret in SCRIPT.
process.env.NODE_OPTIONS = (process.env.NODE_OPTIONS || '')
  .split(' ').filter(option => !(option.startsWith('--import=data:') && option.includes(MARK))).join(' ');

// A page waits for its scripts. If stremiowt-rs is gone or stuck, the page must not even ask for ours.
const hello = { origin: 'http://127.0.0.1:11470' };
const answers = more => fetch(SCRIPT, { headers: { ...hello, ...more }, signal: AbortSignal.timeout(2000) })
  .then(async answer => { await answer.arrayBuffer(); return answer.ok; }, () => false);

// First in the head, before Stremio's scripts. latin1 keeps every byte as it is, whatever the page is written in.
const withTag = page => Buffer.from(page.toString('latin1').replace(/<head(\s[^>]*)?>/i, head => head + TAG), 'latin1');

function addTag(req, res) {
  // Stremio's site must not see the mark, and we have to be able to read the answer.
  req.url = PAGE;
  delete req.headers['accept-encoding'];

  const { writeHead, write, end, flushHeaders } = res;
  const restore = () => Object.assign(res, { writeHead, write, end, flushHeaders });
  let held = null; // the pieces of the page, once we know that it is one

  res.writeHead = function (status, ...rest) {
    if (held) return res;
    const headers = rest.find(x => x && typeof x === 'object');
    // The two forms nobody uses with a page: a list of names and values, and headers that are already sent.
    if (status !== 200 || Array.isArray(headers) || res.headersSent) { restore(); return res.writeHead(status, ...rest); }
    for (const name in headers) res.setHeader(name, headers[name]);
    if (!/^text\/html/i.test(res.getHeader('content-type') || '') || res.hasHeader('content-encoding')) {
      restore();
      return res.writeHead(status);
    }
    held = [];
    return res;
  };
  res.flushHeaders = function () {
    res.writeHead(res.statusCode);
    if (!held) res.flushHeaders();
  };
  res.write = function (piece, encoding, done) {
    if (!held) res.writeHead(res.statusCode);
    if (!held) return res.write(piece, encoding, done);
    held.push(typeof piece === 'string' ? Buffer.from(piece, typeof encoding === 'string' ? encoding : 'utf8') : piece);
    const callback = typeof encoding === 'function' ? encoding : done;
    if (callback) process.nextTick(callback);
    return true;
  };
  res.end = function (piece, encoding, done) {
    if (typeof piece === 'function') [piece, encoding, done] = [null, null, piece];
    if (typeof encoding === 'function') [encoding, done] = [null, encoding];
    if (piece) res.write(piece, encoding);
    else if (!held) res.writeHead(res.statusCode);
    if (!held) return res.end(done);
    restore();
    const page = Buffer.concat(held);
    answers().then(yes => {
      const body = yes ? withTag(page) : page;
      // Also without the tag: the next time this address is asked for, it may have to have it.
      for (const name of ['transfer-encoding', 'etag', 'last-modified', 'expires']) res.removeHeader(name);
      res.setHeader('cache-control', 'no-store');
      res.setHeader('content-length', body.length);
      res.writeHead(200);
      res.end(body, done);
    }).catch(() => res.destroy());
    return res;
  };
}

// When the server cannot reach Stremio's site, it answers with an error. The app would show that, without us and without Stremio, until it
// is started again: nobody can load a page again there. So the app is told to, after 1 second, then 2, 4, 8, 16 and 30, for four minutes.
let failed = 0;
function comesBack(res) {
  const { writeHead } = res;
  res.writeHead = function (status, ...rest) {
    res.writeHead = writeHead;
    if (status < 500) failed = 0;
    else {
      const pause = failed < 12 ? Math.min(2 ** failed++, 30) : 0;
      if (pause) res.setHeader('refresh', pause);
      const what = pause ? `asked for again in ${pause} s` : 'not asked for again';
      answers({ 'x-wt-no-page': `${status}, ${what}` }).catch(() => {}); // for the log of stremiowt-rs
    }
    return res.writeHead(status, ...rest);
  };
}

const emit = http.Server.prototype.emit;
http.Server.prototype.emit = function (event, req, res) {
  try {
    // The mark is no secret: everybody on this computer can see how the app was started. So the tag, which has one in it, is only for
    // who comes through the proxy below, which knows whose connections it takes.
    if (event === 'request' && req.method === 'GET' && req.socket.localPort === PROXY) {
      const marked = req.url === `${PAGE}?wt=${MARK}`;
      if (marked || req.url === PAGE) comesBack(res); // without the mark once our program has ended
      if (marked) addTag(req, res);
    }
  } catch {}
  return emit.apply(this, arguments);
};

// ---- The folder
//
// For films and settings. With one folder for both, this server and the one of another Stremio delete each other's films and write over
// each other's settings: see docs/adr/own-stremio-next-to-others.md.

try {
  const data = process.env.XDG_DATA_HOME || '', folder = inside(data, 'stremiowt-rs'), settings = inside(folder, 'server-settings.json');
  if (!isAbsolute(data)) throw new Error('no XDG_DATA_HOME');
  mkdirSync(folder, { recursive: true });
  accessSync(folder, constants.W_OK);
  process.env.APP_PATH = folder; // the server reads it when it starts, after this
  if (!existsSync(settings)) {
    try {
      // The person's own, the first time, except what says where their server keeps its films.
      const theirs = JSON.parse(readFileSync(inside(homedir(), '.stremio-server/server-settings.json'), 'utf8'));
      const { appPath, cacheRoot, cacheRootVersion, cacheRootsToClean, ...rest } = theirs;
      writeFileSync(settings, JSON.stringify(rest));
    } catch {} // Stremio was never open here: the server makes its own
  }
} catch (error) {
  hello['x-wt-no-folder'] = error.code || error.message; // for the log of stremiowt-rs
}

// ---- The address
//
// Stremio's page lives at 127.0.0.1:11470 and has to stay there: the login belongs to that address. But another Stremio, or the
// original program, may have that port, or want it later. So we leave it alone. The app is started with a proxy (see `start.rs`), which is
// here: it answers for that address with this very server, whatever port this one has, and passes everything else on.

const PROXY = __WT_PORT__;
// The proxy settings of the person, whose places ours took for the app. This server and its programs get them back.
const THEIRS = __WT_THEIRS__;
delete process.env.http_proxy;
delete process.env.https_proxy;
Object.assign(process.env, THEIRS);
// The server's other port. Only televisions and phones ask for it, and they mean the other Stremio.
process.env.NO_HTTPS_SERVER = '1';

const { listen } = http.Server.prototype;
const { connect } = net.Socket.prototype;
const { spawn } = ChildProcess.prototype;
let main = null, own = 0; // Stremio's server, and the port that it really has
let begin;
const begun = new Promise(done => (begin = done));

http.Server.prototype.listen = function (port, ...rest) {
  if (port !== 11470) return listen.call(this, port, ...rest);
  main = this;
  this.once('listening', () => { own = this.address().port; begin(); });
  return listen.call(this, 0, ...rest);
};

const isStremio = (host, port) => +port === 11470 && /^(127\.0\.0\.1|localhost)$/i.test(host);

// What this server asks at its old address is for itself, and so is what its programs ask (ffmpeg gets films from it).
net.Socket.prototype.connect = function (...args) {
  try {
    const list = Array.isArray(args[0]) ? args[0] : args, to = list[0];
    if (own && to && isStremio(to.host || 'localhost', to.port)) list[0] = { ...to, port: own };
  } catch {}
  return connect.apply(this, args);
};
ChildProcess.prototype.spawn = function (options) {
  try {
    if (own) options.args = options.args.map(arg => arg.replace(/\b(127\.0\.0\.1|localhost):11470\b/g, `$1:${own}`));
  } catch {}
  return spawn.call(this, options);
};

// Only what a program says to its proxy: a whole address. A website open in a browser can only say a path, and gets nothing.
function target({ url, headers }) {
  const [, host, port, path] = /^(?:http|ws):\/\/(\[[\da-f:.]+\]|[^/?#@:[\]]+)(?::(\d+))?([/?].*)?$/i.exec(url);
  if (isStremio(host, port) && headers.host !== `${host}:${port}`) throw new Error('it is for somebody else');
  return { host: host.replace(/[[\]]/g, ''), port: +(port || 80), path: (path || '').replace(/^(?!\/)/, '/') };
}

// The person's own proxy, for what goes further than this computer.
const setting = name => THEIRS[name] || THEIRS[name.toUpperCase()] || '';
const without = setting('no_proxy').toLowerCase().split(',').map(name => name.trim().replace(/^\*?\./, '')).filter(Boolean);
function further(host, secure) {
  const name = host.toLowerCase();
  const proxy = secure && setting('https_proxy') || setting('http_proxy') || setting('all_proxy');
  if (!proxy || /^(127\.|localhost$|::1$)/.test(name) || without.some(x => x === '*' || x === name || name.endsWith('.' + x))) return null;
  const { protocol, hostname, port, username, password } = new URL(proxy.includes('://') ? proxy : 'http://' + proxy);
  if (protocol !== 'http:') return null;
  const login = Buffer.from(`${decodeURIComponent(username)}:${decodeURIComponent(password)}`).toString('base64');
  return { host: hostname, port: +(port || 80), headers: username ? ['Proxy-Authorization', `Basic ${login}`] : [] };
}

const lines = headers => headers.map((x, i) => x + (i % 2 ? '\r\n' : ': ')).join('');
// What is said to a proxy is not for the one behind it.
const passed = req => req.rawHeaders.filter((_, i, all) => !/^proxy-/i.test(all[i - (i % 2)]));

function answer(req, res) {
  const to = target(req);
  if (isStremio(to.host, to.port)) {
    req.url = to.path;
    for (const name in req.headers) if (name.startsWith('proxy-')) delete req.headers[name];
    begun.then(() => main.emit('request', req, res));
    return;
  }
  const via = further(to.host);
  const out = http.request({
    ...(via || to), path: via ? req.url : to.path, method: req.method, headers: [...passed(req), ...(via?.headers || [])],
    agent: false, insecureHTTPParser: true,
  }, got => {
    got.on('error', () => res.destroy());
    // Node reads more than it writes: a sign that is not allowed in a header is an error only here, and it would end the server.
    try { res.writeHead(got.statusCode, got.statusMessage, got.rawHeaders); } catch { return res.destroy(); }
    got.pipe(res);
  });
  // The app sees what it would see without us: a connection that fails.
  out.on('error', () => res.destroy());
  res.on('close', () => out.destroy());
  req.on('error', () => out.destroy()).pipe(out);
}

// From here on two connections are one.
function join(socket, to, hello) {
  const other = net.connect({ host: to.host, port: to.port }, () => {
    hello();
    socket.pipe(other).pipe(socket);
  });
  for (const [one, two] of [[socket, other], [other, socket]]) one.on('error', () => two.destroy()).on('close', () => two.end());
  return other;
}

function tunnel(req, socket, head) {
  const [, host, port] = /^\[?([^/?#@[\]]+)\]?:(\d+)$/.exec(req.url);
  const to = { host, port: +port }, via = further(host, true);
  const open = () => {
    const other = join(socket, via || to, () => {
      if (via) other.write(`CONNECT ${req.url} HTTP/1.1\r\n${lines(['Host', req.url, ...via.headers])}\r\n`);
      else socket.write('HTTP/1.1 200 OK\r\n\r\n');
      other.write(head);
    });
  };
  if (isStremio(host, port)) begun.then(open); else open();
}

function upgrade(req, socket, head) {
  const to = target(req), via = further(to.host);
  const open = () => {
    const other = join(socket, via || to, () => {
      other.write(`${req.method} ${via ? req.url : to.path} HTTP/1.1\r\n${lines([...passed(req), ...(via?.headers || [])])}\r\n`);
      other.write(head);
    });
  };
  if (isStremio(to.host, to.port)) begun.then(open); else open();
}

const guarded = act => (req, to, head) => {
  to.on('error', () => to.destroy()); // one that nobody hears would end the server
  try { act(req, to, head); } catch { to.destroy(); }
};
// Everybody on this computer can reach 127.0.0.1, but only the person's own programs may use the proxy. `server.rs` does the same.
async function isOurs({ remotePort }) {
  const at = port => '0100007F:' + port.toString(16).toUpperCase().padStart(4, '0');
  try {
    const [, line] = (await promises.readFile('/proc/net/tcp', 'latin1')).split(`: ${at(remotePort)} ${at(PROXY)} `);
    return +line.split(/\s+/)[4] === process.getuid();
  } catch { return false; }
}
const proxy = new http.Server();
proxy.on('request', guarded(answer)).on('connect', guarded(tunnel)).on('upgrade', guarded(upgrade));
// The proxy does not listen itself. Who knocks waits here, unheard, until we know who it is, and the films go on meanwhile.
const door = new net.Server({ pauseOnConnect: true, allowHalfOpen: true, noDelay: true }, async socket => {
  socket.on('error', () => socket.destroy());
  if (!await isOurs(socket) || socket.destroyed) return socket.destroy();
  proxy.emit('connection', socket);
  socket.resume();
});
const open = () => { if (!door.listening) door.listen(PROXY, '127.0.0.1'); };
door.on('error', () => setTimeout(open, 500).unref());
door.unref(); // the server ends when it would end without us
open();
