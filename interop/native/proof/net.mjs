// The network between the computers of ../proof.sh, which have none: file sockets in a folder that they all see.
import { rmSync } from 'node:fs';
import http from 'node:http';
import net from 'node:net';

const join = (a, b) => { a.pipe(b).pipe(a); a.on('error', () => b.destroy()); b.on('error', () => a.destroy()); a.on('close', () => b.destroy()); b.on('close', () => a.destroy()); };
// The host's side: the relay on `port` of this computer, for the others. Of a room before this one the file is still there.
export const serve = (port, file) => new Promise(ready => {
  rmSync(file, { force: true });
  net.createServer(a => join(a, net.connect(port, '127.0.0.1'))).listen(file, ready);
});
// A guest's side: that relay, on a port of this computer.
export const reach = file => new Promise(ready => {
  const server = net.createServer(a => join(a, net.connect(file))).listen(0, '127.0.0.1', () => ready(server.address().port));
});
// A guest's side for our program, which only accepts an invite to a tunnel or to an address on a local network: a proxy that knows
// one such address. `heard` gets what the person posts and what the relay tells them, as text.
export const proxy = (host, file, heard) => new Promise(ready => {
  const server = http.createServer((req, res) => {
    const { host: name, pathname, search } = new URL(req.url, 'http://none');
    if (name !== host) return res.writeHead(502).end();
    const parts = [];
    req.on('data', part => parts.push(part)).on('end', () => {
      const body = Buffer.concat(parts);
      if (req.method === 'POST') heard('->', body.toString());
      const relay = http.request({ socketPath: file, method: req.method, path: pathname + search, headers: req.headers }, answer => {
        res.writeHead(answer.statusCode, answer.headers);
        const told = [];
        answer.on('data', part => told.push(part)).on('end', () => told.length && heard('<-', Buffer.concat(told).toString())).pipe(res);
      });
      relay.on('error', () => res.destroy());
      // The relay has to see that someone gave up on a poll.
      res.on('close', () => relay.destroy());
      relay.end(body);
    });
  }).listen(0, '127.0.0.1', () => ready(server.address().port));
});
