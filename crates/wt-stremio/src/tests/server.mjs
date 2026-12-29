// A server like the one in the Stremio app, as far as the hook can tell: it is started with the hook in NODE_OPTIONS.
//   node server.mjs <how the page is given: see below>     prints its port and what is left of NODE_OPTIONS
import { execFile } from 'node:child_process';
import http from 'node:http';

const [, , form] = process.argv;
const PAGE = '<!doctype html>\n<html><HEAD lang="fr"><title>é 漢</title><script src="main.js"></script></head></html>';
const html = { 'content-type': 'text/html; charset=utf-8' };
// What Stremio's server says when it cannot reach the site.
const away = res => { res.statusCode = 500; res.setHeader('content-security-policy', "default-src 'none'"); res.setHeader('content-type', html['content-type']); res.end('<head>'); };
let asked = 0;
const forms = {
  'writeHead': res => res.writeHead(200, { ...html, 'content-length': Buffer.byteLength(PAGE), etag: '"1"' }).end(PAGE),
  'setHeader': res => { res.setHeader('Content-Type', html['content-type']); res.setHeader('ETag', '"1"'); res.end(PAGE); },
  'stranger': res => res.end(PAGE), // see guard.cjs
  // Cut in the middle of <HEAD> and of a letter, as a proxy may give it.
  'pieces': res => { res.writeHead(200, 'OK', html); const b = Buffer.from(PAGE); res.write(b.subarray(0, 24)); setTimeout(() => { res.write(b.subarray(24, 47)); res.end(b.subarray(47)); }, 20); },
  'flushed': res => { res.setHeader('content-type', 'text/html'); res.flushHeaders(); setTimeout(() => res.end(PAGE), 20); },
  'no head': res => res.writeHead(200, html).end('<p>é'),
  'not a page': res => res.writeHead(200, { 'content-type': 'application/json' }).end('"<head>"'),
  'compressed': res => res.writeHead(200, { ...html, 'content-encoding': 'x-own' }).end('<head>'),
  'error': res => res.writeHead(502, html).end('<head>'),
  'list': res => res.writeHead(200, ['content-type', 'text/html']).end('<head>'),
  'empty': res => res.writeHead(304).end(),
  'away': away,
  'away every other time': res => (asked++ % 2 ? forms.writeHead : away)(res),
  'folder': res => res.end(process.env.APP_PATH || 'none'),
  // What it asks at Stremio's address, itself and through a program, and the proxy settings that it sees.
  'asks': (res, req) => req.url === '/film' ? res.end('mine') : execFile(process.execPath, ['-p', 'process.argv[1]', 'http://127.0.0.1:11470/film?a=localhost:11470'], async (_, out) => {
    const answers = [fetch('http://127.0.0.1:11470/film').then(r => r.text())];
    answers.push(new Promise(done => http.get({ port: 11470, path: '/film' }, async r => done((await r.toArray()).join('')))));
    const { http_proxy, https_proxy, HTTP_PROXY, no_proxy, NO_HTTPS_SERVER } = process.env;
    res.end(JSON.stringify([...await Promise.all(answers), out.trim(), { http_proxy, https_proxy, HTTP_PROXY, no_proxy, NO_HTTPS_SERVER }]));
  }),
};
let others = 0; // how often the other Stremio was asked
globalThis.otherStremio = http.createServer((req, res) => { others++; res.end('the other Stremio'); }).listen(0, '127.0.0.1');
const server = http.createServer((req, res) => {
  res.setHeader('x-seen', req.url + ' ' + (req.headers['accept-encoding'] || '-'));
  res.setHeader('x-others', others);
  res.setHeader('x-from', [req.headers.host, req.headers['proxy-connection']].join());
  forms[form](res, req);
});
server.listen(11470, '127.0.0.1', () => console.log(server.address().port + ' ' + process.env.NODE_OPTIONS));
process.stdin.on('end', () => process.exit(0)).resume();
