// Runs inside Stremio's own server, loaded by NODE_OPTIONS (see `start.rs`). It adds our script to one page, the one with
// our mark in its address, and lets everything else through. Whatever goes wrong here, Stremio must work as if we did not exist.
import http from 'node:http';

const PAGE = '/proxy/d=https%3A%2F%2Fweb.stremio.com/';
const MARK = '__WT_MARK__';
const SCRIPT = '__WT_SCRIPT__';
const TAG = `<script crossorigin src="${SCRIPT}"></script>`;

// Programs started by the server get neither this nor the secret in SCRIPT.
process.env.NODE_OPTIONS = (process.env.NODE_OPTIONS || '')
  .split(' ').filter(option => !(option.startsWith('--import=data:') && option.includes(MARK))).join(' ');

// A page waits for its scripts. If stremiowt-rs is gone or stuck, the page must not even ask for ours.
const answers = () => fetch(SCRIPT, { headers: { origin: 'http://127.0.0.1:11470' }, signal: AbortSignal.timeout(2000) })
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

const emit = http.Server.prototype.emit;
http.Server.prototype.emit = function (event, req, res) {
  try {
    if (event === 'request' && req.method === 'GET' && req.url === `${PAGE}?wt=${MARK}`) addTag(req, res);
  } catch {}
  return emit.apply(this, arguments);
};
