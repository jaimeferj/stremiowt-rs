// Inside the container: who asks for web.stremio.com comes here, and leaves through the file socket of ../../native/web-outside.mjs.
const net = require('node:net');
net.createServer(a => { const b = net.connect('/way/web.sock'); a.pipe(b).pipe(a); a.on('error', () => b.destroy()); b.on('error', () => a.destroy()); }).listen(443, '127.0.0.1');
