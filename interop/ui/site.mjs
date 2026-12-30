// What the browser finds at the two addresses of Stremio's page, inside the sandbox: the page that keeper.mjs has, with our script where the
// program puts it, and a few lines for Stremio's own server, which is not here.
import { readFileSync } from 'node:fs';
import http from 'node:http';
import https from 'node:https';
import { deflateSync } from 'node:zlib';

const { WORK } = process.env;
const PROXIED = '/proxy/d=https%3A%2F%2Fweb.stremio.com/'; // as in hook.mjs
export const ON_LINUX = 'http://127.0.0.1:11470' + PROXIED + '?wt=ui';
export const ON_WINDOWS = 'https://web.stremio.com/', TLS_PORT = 11443;
// The player with a film, as Stremio writes it: the source is JSON, compressed.
const addon = 'http://127.0.0.1:11470/addon/manifest.json';
export const FILM = ['#/player', ...[deflateSync(JSON.stringify({ name: 'film', url: 'http://127.0.0.1:11470/film.mp4' })).toString('base64'), addon, addon, 'series', 'tt0000009', 'tt0000009:1:1']
  .map(encodeURIComponent)].join('/');

const scripts = JSON.parse(readFileSync(`${WORK}/scripts.json`, 'utf8'));

// Before our script: the app around the page, and our program. What our script says to that is in `__ui.said`.
const app = `${readFileSync(new URL('mpv.js', import.meta.url), 'utf8')}
{
  const said = [], errors = [];
  window.__ui = { said, errors };
  addEventListener('error', e => { if (/page\\.js|^$/.test(e.filename || '')) errors.push(e.message); });
  const hear = text => { const [, sent] = /^send ([^]*)$/.exec(text) || []; if (sent) said.push(JSON.parse(sent)); };`;
// The connection to the program is a WebSocket on Linux (linux.js) …
const linux = `${app}
  const Real = WebSocket;
  window.WebSocket = class extends EventTarget {
    static OPEN = 1;
    constructor(address, ...more) {
      if (!address.includes('/ui/link')) return new Real(address, ...more);
      super();
      this.readyState = 0;
      setTimeout(() => { this.readyState = 1; this.onopen(); });
    }
    send(text) { hear(text); }
  };
}`;
// … and two functions on Windows (windows.js).
const windows = `${app}
  const answer = text => window[${JSON.stringify(scripts.hear)}]?.(text);
  window[${JSON.stringify(scripts.say)}] = text => { if (/^hello/.test(text)) setTimeout(answer, 0, 'welcome'); else hear(text); };
  setInterval(answer, 1000, 'beat');
}
${scripts.windows}`;

const file = path => new Promise((done, failed) => http.get({ socketPath: `${WORK}/keeper`, path: '/' + path }, async res => {
  const parts = [];
  for await (const part of res) parts.push(part);
  done({ status: res.statusCode, type: res.headers['content-type'], body: Buffer.concat(parts) });
}).on('error', failed));
async function page(path, tag) {
  const got = await file(path);
  if (!path) got.body = got.body.toString('latin1').replace(/<head(\s[^>]*)?>/i, head => head + tag);
  return got;
}
const json = value => ({ type: 'application/json', body: JSON.stringify(value) });

const serve = answer => async (req, res) => {
  const { pathname } = new URL(req.url, 'http://x');
  const { status = 200, type = 'text/plain', body = '' } = await answer(pathname).catch(e => ({ status: 502, body: e.message })) || { status: 404 };
  // The page on Windows comes from another address than Stremio's server.
  res.writeHead(status, { 'content-type': type, 'access-control-allow-origin': '*', 'access-control-allow-headers': '*', 'cache-control': 'no-store' });
  res.end(typeof body === 'string' ? Buffer.from(body, type.includes('html') ? 'latin1' : 'utf8') : body);
};

export async function open() {
  const local = http.createServer(serve(async path => {
    if (path.startsWith(PROXIED)) return page(path.slice(PROXIED.length), `<script>${linux}</script><script crossorigin src="/ui/page.js"></script>`);
    if (path === '/ui/page.js') return { type: 'text/javascript', body: scripts.linux };
    if (path === '/settings') return json({ options: [], values: { serverVersion: '4.20.12', appPath: '/', cacheRoot: '/', cacheSize: 0, btMaxConnections: 55, btHandshakeTimeout: 20000, btRequestTimeout: 4000, btDownloadSpeedSoftLimit: 0, btDownloadSpeedHardLimit: 0, btMinPeersForStable: 5, remoteHttps: '', localAddonEnabled: false, transcodeHorsepower: 0, transcodeMaxBitRate: 0, transcodeConcurrency: 1, transcodeTrackConcurrency: 1, transcodeHardwareAccel: false, transcodeProfile: null, allTranscodeProfiles: [], transcodeMaxWidth: 1920, proxyStreamsEnabled: false }, baseUrl: 'http://127.0.0.1:11470' });
    if (path === '/device-info') return json({ availableHardwareAccelerations: [] });
    if (path === '/network-info') return json({ availableInterfaces: [] });
    if (path === '/addon/meta/series/tt0000009.json') return json({ meta: { id: 'tt0000009', type: 'series', name: 'A series with a name that is not short', videos: [1, 2].map(episode => ({ id: `tt0000009:1:${episode}`, season: 1, episode, title: `Episode ${episode}`, released: '2020-01-01T00:00:00Z' })) } });
    if (path === '/casting') return json([]);
  }));
  const remote = https.createServer({ key: readFileSync(`${WORK}/key.pem`), cert: readFileSync(`${WORK}/cert.pem`) }, serve(path => page(path.slice(1), '')));
  await Promise.all([[local, 11470], [remote, TLS_PORT]].map(([server, port]) => new Promise((done, failed) => server.on('error', failed).listen(port, '127.0.0.1', done))));
}
export const beforeWindows = windows;
