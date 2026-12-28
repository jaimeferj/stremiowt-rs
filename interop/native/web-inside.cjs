// Inside, two uses. Run: port 8443 leads to the file socket. Preloaded in Stremio's server (--require): HTTPS goes to port 8443.
const net = require('net');
if (require.main === module) {
  net.createServer(a => { const b = net.connect(process.env.T + '/web.sock'); a.pipe(b).pipe(a); a.on('error', () => b.destroy()); b.on('error', () => a.destroy()); }).listen(8443, '127.0.0.1');
} else {
  const connect = net.Socket.prototype.connect;
  net.Socket.prototype.connect = function (...a) {
    const o = Array.isArray(a[0]) ? a[0][0] : a[0];
    if (o && typeof o === 'object' && +o.port === 443) { o.host = '127.0.0.1'; o.port = 8443; }
    return connect.apply(this, a);
  };
}
