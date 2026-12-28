// A server like the one in the Stremio app, as far as the hook can tell: it is started with the hook in NODE_OPTIONS.
//   node server.mjs <how the page is given: see below>     prints its port and what is left of NODE_OPTIONS
import http from 'node:http';

const [, , form] = process.argv;
const PAGE = '<!doctype html>\n<html><HEAD lang="fr"><title>é 漢</title><script src="main.js"></script></head></html>';
const html = { 'content-type': 'text/html; charset=utf-8' };
const forms = {
  'writeHead': res => res.writeHead(200, { ...html, 'content-length': Buffer.byteLength(PAGE), etag: '"1"' }).end(PAGE),
  'setHeader': res => { res.setHeader('Content-Type', html['content-type']); res.setHeader('ETag', '"1"'); res.end(PAGE); },
  // Cut in the middle of <HEAD> and of a letter, as a proxy may give it.
  'pieces': res => { res.writeHead(200, 'OK', html); const b = Buffer.from(PAGE); res.write(b.subarray(0, 24)); setTimeout(() => { res.write(b.subarray(24, 47)); res.end(b.subarray(47)); }, 20); },
  'flushed': res => { res.setHeader('content-type', 'text/html'); res.flushHeaders(); setTimeout(() => res.end(PAGE), 20); },
  'no head': res => res.writeHead(200, html).end('<p>é'),
  'not a page': res => res.writeHead(200, { 'content-type': 'application/json' }).end('"<head>"'),
  'compressed': res => res.writeHead(200, { ...html, 'content-encoding': 'x-own' }).end('<head>'),
  'error': res => res.writeHead(502, html).end('<head>'),
  'list': res => res.writeHead(200, ['content-type', 'text/html']).end('<head>'),
  'empty': res => res.writeHead(304).end(),
};
const server = http.createServer((req, res) => {
  res.setHeader('x-seen', req.url + ' ' + (req.headers['accept-encoding'] || '-'));
  forms[form](res);
});
server.listen(0, '127.0.0.1', () => console.log(server.address().port + ' ' + process.env.NODE_OPTIONS));
process.stdin.on('end', () => process.exit(0)).resume();
