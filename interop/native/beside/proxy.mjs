// Prototype of the route in docs/adr/own-stremio-next-to-others.md, to be replaced by wt-stremio.
// Runs in the server of the Stremio we start, before it (NODE_OPTIONS). That server takes any free port instead of 11470, and a
// proxy on 127.0.0.1:WT_PROXY, which only this Stremio uses, answers for 127.0.0.1:11470 with this very server.
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import http from 'node:http';
import net from 'node:net';

const PORT = 11470;
const OURS = /^(127\.0\.0\.1|localhost):11470$/;
let main = null; // Stremio's server

// The server itself asks for things without the proxy. `ffmpeg`, which it may start, does not know this name and uses it.
process.env.NO_PROXY = '*';

// A folder of our own for films and settings: with one folder, two servers delete each other's films and undo each other's
// settings (folder.mjs). It begins with the settings of the person's own Stremio, except where that keeps its films.
const folder = `${process.env.XDG_DATA_HOME}/stremiowt-rs`;
const settings = `${folder}/server-settings.json`;
try {
  mkdirSync(folder, { recursive: true });
  process.env.APP_PATH = folder;
  if (!existsSync(settings)) {
    const { appPath, cacheRoot, cacheRootVersion, cacheRootsToClean, ...rest } = JSON.parse(readFileSync(`${process.env.HOME}/.stremio-server/server-settings.json`, 'utf8'));
    writeFileSync(settings, JSON.stringify(rest));
  }
} catch {} // no folder, or Stremio was never open: its server makes its own settings

const listen = http.Server.prototype.listen;
http.Server.prototype.listen = function (port, ...rest) {
  if (port !== PORT) return listen.call(this, port, ...rest);
  main = this;
  return listen.call(this, 0, ...rest);
};

// What the server asks 11470 is for itself too, not for whoever has that port.
const connect = net.Socket.prototype.connect;
net.Socket.prototype.connect = function (...args) {
  const to = Array.isArray(args[0]) ? args[0][0] : args[0];
  if (to && typeof to === 'object' && OURS.test(`${to.host || 'localhost'}:${to.port}`) && main?.listening) {
    to.port = main.address().port;
  }
  return connect.apply(this, args);
};

// A browser asks a proxy for whole addresses, and any other server for paths. So a website that guesses this port gets nothing.
function target(req) {
  const [, host, path] = /^(?:http|ws):\/\/([^/?#@\s]+)(.*)$/i.exec(req.url) || [];
  if (!host || (OURS.test(host) && req.headers.host !== host)) return null;
  const { hostname, port } = new URL(`http://${host}`);
  delete req.headers['proxy-connection'];
  delete req.headers['proxy-authorization'];
  return { ours: OURS.test(host), host: hostname.replace(/^\[|\]$/g, ''), port: +port || 80, path: path.startsWith('/') ? path : `/${path}` };
}

function guarded(action, refuse) {
  return (req, ...rest) => {
    try { action(req, ...rest); } catch { refuse(...rest); }
  };
}

function join(a, b) {
  a.pipe(b).pipe(a);
  for (const [one, other] of [[a, b], [b, a]]) one.on('error', () => other.destroy()).on('close', () => other.destroy());
}

const proxy = new http.Server(guarded((req, res) => {
  const to = target(req);
  if (!to) { res.writeHead(400); res.end(); return; }
  if (to.ours) {
    req.url = to.path;
    if (!main) { res.writeHead(503); res.end(); } else main.emit('request', req, res);
    return;
  }
  const { host, port, path } = to;
  const asked = http.request({ host, port, path, method: req.method, headers: req.headers, setHost: false }, answer => {
    res.writeHead(answer.statusCode, answer.statusMessage, answer.rawHeaders);
    answer.pipe(res);
    answer.on('error', () => res.destroy());
  });
  asked.on('error', () => res.destroy());
  res.on('close', () => asked.destroy());
  req.pipe(asked);
}, (res) => res.destroy()));

proxy.on('connect', guarded((req, socket, head) => {
  const [, host, port] = /^\[?([^\]\s/]+?)\]?:(\d+)$/.exec(req.url) || [];
  if (!host) { socket.destroy(); return; }
  if (process.env.WT_PROXY_LOG) console.error('[proxy] CONNECT', req.url);
  // For our own address, `connect` above leads to our own server.
  const out = net.connect({ host, port: +port }, () => {
    socket.write('HTTP/1.1 200 OK\r\n\r\n');
    out.write(head);
    join(socket, out);
  });
  out.on('error', () => socket.destroy());
  socket.on('error', () => out.destroy());
}, socket => socket.destroy()));

// WebSockets. WebKit does not use CONNECT for them: it asks for `ws://…`.
proxy.on('upgrade', guarded((req, socket, head) => {
  if (process.env.WT_PROXY_LOG) console.error('[proxy] UPGRADE', req.url);
  const to = target(req);
  if (!to) { socket.destroy(); return; }
  const lines = [`${req.method} ${to.path} HTTP/1.1`];
  for (let i = 0; i < req.rawHeaders.length; i += 2) {
    if (!/^proxy-/i.test(req.rawHeaders[i])) lines.push(`${req.rawHeaders[i]}: ${req.rawHeaders[i + 1]}`);
  }
  const out = net.connect({ host: to.host, port: to.port }, () => {
    out.write(`${lines.join('\r\n')}\r\n\r\n`);
    out.write(head);
    join(socket, out);
  });
  out.on('error', () => socket.destroy());
  socket.on('error', () => out.destroy());
}, socket => socket.destroy()));

proxy.on('error', error => console.error('[proxy]', error.code));
listen.call(proxy, +process.env.WT_PROXY, '127.0.0.1');
proxy.unref();
