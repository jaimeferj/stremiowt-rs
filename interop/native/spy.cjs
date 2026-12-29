// Preloaded in Stremio's server for app.mjs: the page that gets our script also gets $T/spy.js, which only the test uses.
const { readFileSync } = require('fs');
const http = require('http');
const PAGE = '/proxy/d=https%3A%2F%2Fweb.stremio.com/';
const emit = http.Server.prototype.emit;
http.Server.prototype.emit = function (event, req, res) {
  // The hook of wt-stremio has taken its mark away by now, and asked for a page that is not compressed.
  if (event === 'request' && req.method === 'GET' && req.url === PAGE) {
    const { write, end } = res, parts = [];
    res.write = part => parts.push(Buffer.from(part));
    res.end = part => {
      if (part) parts.push(Buffer.from(part));
      Object.assign(res, { write, end });
      res.end(Buffer.concat(parts).toString().replace('</head>', `<script>${readFileSync(process.env.T + '/spy.js', 'utf8')}</script></head>`));
    };
  }
  return emit.apply(this, arguments);
};
