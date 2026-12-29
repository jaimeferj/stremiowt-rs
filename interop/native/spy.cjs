// Preloaded in Stremio's server for app.mjs and proof/ours.mjs: the page that gets our script also gets $T/spy.js, which only the test
// uses. With WT_ALONE it does so for Stremio without us.
const { readFileSync } = require('fs');
const http = require('http');
const PAGE = '/proxy/d=https%3A%2F%2Fweb.stremio.com/';
const emit = http.Server.prototype.emit;
http.Server.prototype.emit = function (event, req, res) {
  // The hook of wt-stremio has taken its mark away by now, and asked for a page that is not compressed.
  if (event === 'request' && req.method === 'GET' && req.url === PAGE) {
    const { write, end } = res, parts = [];
    if (process.env.WT_ALONE) {
      delete req.headers['accept-encoding'];
      const { writeHead } = res;
      res.writeHead = (status, ...rest) => {
        for (const headers of rest) for (const name in headers) if (name.toLowerCase() === 'content-length') delete headers[name];
        res.removeHeader('content-length');
        return writeHead.call(res, status, ...rest);
      };
    }
    res.write = part => parts.push(Buffer.from(part));
    res.end = part => {
      if (part) parts.push(Buffer.from(part));
      Object.assign(res, { write, end });
      res.end(Buffer.concat(parts).toString().replace('</head>', `<script>${readFileSync(process.env.T + '/spy.js', 'utf8')}</script></head>`));
    };
  }
  return emit.apply(this, arguments);
};
