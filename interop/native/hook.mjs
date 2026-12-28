import http from 'node:http';
const page = '/proxy/d=https%3A%2F%2Fweb.stremio.com/', mark = '?wt=1', tag = '<script src="' + process.env.WT_PAGE + '"></script>';
const create = http.createServer;
http.createServer = function (...a) {
  const i = a.findIndex(x => typeof x === 'function'), app = a[i];
  if (i >= 0) a[i] = (req, res) => {
    if (req.method === 'GET' && req.url === page + mark) {
      req.url = page;                                   // the mark stays here: Stremio's site never sees it
      delete req.headers['accept-encoding'];
      const head = res.writeHead, write = res.write, end = res.end; const parts = []; let html = false;
      res.writeHead = (status, headers = {}) => {
        html = status === 200 && /text\/html/i.test(headers['content-type'] || '');
        if (html) { headers = { ...headers }; delete headers['content-length']; delete headers['transfer-encoding']; delete headers.etag; delete headers['last-modified']; headers['cache-control'] = 'no-store'; }
        return head.call(res, status, headers);
      };
      res.write = (c, ...r) => html ? (parts.push(Buffer.from(c)), true) : write.call(res, c, ...r);
      res.end = (c, ...r) => {
        if (!html) return end.call(res, c, ...r);
        if (c && typeof c !== 'function') parts.push(Buffer.from(c));
        return end.call(res, Buffer.concat(parts).toString('utf8').replace('<head>', '<head>' + tag));
      };
    }
    return app(req, res);
  };
  return create.apply(this, a);
};
