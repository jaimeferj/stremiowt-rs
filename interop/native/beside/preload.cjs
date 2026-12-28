// Runs in every streaming server of these tests: serves a film, notes who asked for what, and, with WT_PAGE, puts our test
// script in the page that has our mark.
const fs = require('fs');
const http = require('http');

const { T, WHO, WT_PAGE } = process.env;
const FILM = `${T}/film.mp4`;
const PAGE = '/proxy/d=https%3A%2F%2Fweb.stremio.com/';

function film(req, res) {
  const { size } = fs.statSync(FILM);
  const range = /bytes=(\d+)-(\d*)/.exec(req.headers.range || '');
  const start = range ? +range[1] : 0;
  const end = range?.[2] ? +range[2] : size - 1;
  res.writeHead(range ? 206 : 200, {
    'content-type': 'video/mp4', 'accept-ranges': 'bytes', 'content-length': end - start + 1,
    ...(range && { 'content-range': `bytes ${start}-${end}/${size}` }),
  });
  fs.createReadStream(FILM, { start, end }).pipe(res);
}

function addScript(req, res) {
  req.url = PAGE;
  delete req.headers['accept-encoding'];
  const { writeHead, end } = res;
  const parts = [];
  res.writeHead = (status, { 'content-length': _, ...headers } = {}) => writeHead.call(res, status, { ...headers, 'cache-control': 'no-store' });
  res.write = part => parts.push(Buffer.from(part));
  res.end = part => {
    if (part) parts.push(Buffer.from(part));
    end.call(res, Buffer.concat(parts).toString().replace('<head>', `<head><script src="${WT_PAGE}"></script>`));
  };
}

const emit = http.Server.prototype.emit;
http.Server.prototype.emit = function (event, req, res) {
  // A whole address is a request to our proxy, which comes back here as a path.
  if (event !== 'request' || !req.url.startsWith('/')) return emit.apply(this, arguments);
  fs.appendFileSync(`${T}/asked.log`, `${WHO} ${req.method} ${req.url.slice(0, 200)} | ${(req.headers['user-agent'] || 'none').slice(0, 12)}\n`);
  if (req.url === '/wt-film.mp4') { film(req, res); return true; }
  if (WT_PAGE && req.url === `${PAGE}?wt=1`) addScript(req, res);
  return emit.apply(this, arguments);
};
