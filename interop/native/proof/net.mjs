// The network between the computers of ../proof.sh, which have none: file sockets in a folder that they all see.
import { rmSync } from 'node:fs';
import http from 'node:http';
import net from 'node:net';
import zlib from 'node:zlib';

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
// Reads along with one side of a WebSocket of the fast protocol (docs/FAST.md, sections 2 and 3): `each` gets the kind and the
// contents of every frame of the protocol.
export const frames = each => {
  let arrived = Buffer.alloc(0), stream = arrived;
  return bytes => {
    arrived = Buffer.concat([arrived, bytes]);
    while (arrived.length > 1) {
      const short = arrived[1] & 127, mask = short === 126 ? 4 : 2, start = mask + (arrived[1] & 128 ? 4 : 0);
      if (short === 127) throw new Error('no WebSocket message of ours is that long');
      if (arrived.length < start) break;
      const end = start + (short === 126 ? arrived.readUInt16BE(2) : short);
      if (arrived.length < end) break;
      const contents = arrived.subarray(start, end);
      // 2 is binary, 0 the rest of one before. The others are about the connection.
      if ([0, 2].includes(arrived[0] & 15)) stream = Buffer.concat([stream, start > mask ? contents.map((byte, i) => byte ^ arrived[mask + i % 4]) : contents]);
      arrived = arrived.subarray(end);
    }
    while (stream.length > 2) {
      const end = 3 + stream.readUInt16BE(1);
      if (stream.length < end) break;
      each(stream[0], stream.subarray(3, end));
      stream = stream.subarray(end);
    }
  };
};
// What the relay tells over a stream is squeezed as one text. Read from its start each time: that is simple, and it is short.
export const unsqueeze = () => {
  let squeezed = Buffer.alloc(0), before = 0;
  return bytes => {
    squeezed = Buffer.concat([squeezed, bytes, Buffer.from([0, 0, 255, 255])]);
    const all = zlib.inflateRawSync(squeezed, { finishFlush: zlib.constants.Z_SYNC_FLUSH }), text = all.subarray(before).toString();
    before = all.length;
    return text;
  };
};
const MESSAGE = 1, TIME = 4;
// Our relay answers our program with a line about the messages, and then one line for each.
const numbered = answer => /^\d+;/.test(answer), plain = answer => numbered(answer) ? `[${answer.split('\n').slice(1).join()}]` : answer;
// A guest's side for our program, which only accepts an invite to a tunnel or to an address on a local network: a proxy that knows
// one such address. `heard` gets what the person posts and what the relay tells them, as text: `->` and `<-` in requests, `+>` and
// `<+` in those with numbers, `?>` and `<?` where only one side has them (as in our relay's first answer), `=>` and `<=` over a stream,
// and `==` when a stream opens or does not. `streams`: whether a WebSocket gets through.
export const proxy = (host, file, streams, heard) => new Promise(ready => {
  const server = http.createServer((req, res) => {
    const { host: name, pathname, search } = new URL(req.url, 'http://none');
    if (name !== host) return res.writeHead(502).end();
    const parts = [];
    req.on('data', part => parts.push(part)).on('end', () => {
      const body = Buffer.concat(parts);
      const asked = /&fast=\d+;/.test(search);
      if (req.method === 'POST') heard(!asked ? '->' : /\bnumber=/.test(search) ? '+>' : '?>', body.toString());
      const relay = http.request({ socketPath: file, method: req.method, path: pathname + search, headers: req.headers }, answer => {
        res.writeHead(answer.statusCode, answer.headers);
        const told = [];
        answer.on('data', part => told.push(part)).on('end', () => {
          const text = Buffer.concat(told).toString();
          if (text) heard(numbered(text) !== asked ? '<?' : asked ? '<+' : '<-', plain(text));
        }).pipe(res);
      });
      relay.on('error', () => res.destroy());
      // The relay has to see that someone gave up on a poll.
      res.on('close', () => relay.destroy());
      relay.end(body);
    });
  }).on('upgrade', (req, person, early) => {
    const { host: name, pathname } = new URL(req.url, 'http://none');
    person.on('error', () => {});
    const no = why => { heard('==', 'no stream: ' + why); person.end('HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\nConnection: close\r\n\r\n'); };
    if (name !== host || !streams) return no('the proxy lets none through');
    http.request({ socketPath: file, path: pathname, headers: req.headers }).on('error', e => no(e.message)).on('response', answer => { answer.resume(); no(answer.statusCode); }).on('upgrade', (answer, relay, first) => {
      heard('==', 'a stream opens');
      const names = answer.rawHeaders;
      person.write(`HTTP/1.1 101 Switching Protocols\r\n${names.map((it, i) => it + (i % 2 ? '\r\n' : ': ')).join('')}\r\n`);
      if (early.length) person.unshift(early);
      if (first.length) relay.unshift(first);
      const text = unsqueeze();
      person.on('data', frames((kind, contents) => kind === MESSAGE && heard('=>', contents.subarray(TIME).toString())));
      relay.on('data', frames((kind, contents) => kind === MESSAGE && heard('<=', text(contents.subarray(TIME)))));
      join(person, relay);
    }).end();
  }).listen(0, '127.0.0.1', () => ready(server.address().port));
});
