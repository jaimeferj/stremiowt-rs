// What two streaming servers do to each other's films and settings, with real torrents from a peer in this file:
// first with one folder for both, as two Stremio apps have it, then with a folder of our own.
//   WT_NATIVE_DIR=/tmp/x interop/native/run.sh node $PWD/interop/native/beside/folder.mjs
// Ends with 1 if something is wrong with a folder of our own. The first half only tells what happens.
import http from 'node:http';
import net from 'node:net';
import { createHash, randomBytes } from 'node:crypto';
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { T, closeAll, say, server, sleep, until } from './lib.mjs';

const SERVER = process.env.SERVER_PATH;
const [PEER, TRACKER] = [18200, 18201];
const PART = 1 << 18;
const LIMIT = 10 << 20; // of the film cache: Stremio's own is 2 GB, and most films are bigger than that
const SIZE = (16 << 20) + 12345; // not whole parts: of such a film Stremio cannot read the last part back from the disk
const sha1 = data => createHash('sha1').update(data).digest();

let wrong = 0;
let must = false;
function check(what, ok, detail = '') {
  if (must && !ok) wrong++;
  say(ok ? 'ok   ' : must ? 'FAIL ' : 'LOST ', what, detail);
}

const films = new Map();
function film(name, size) {
  const bytes = randomBytes(size);
  const parts = Array.from({ length: Math.ceil(size / PART) }, (_, i) => sha1(bytes.subarray(i * PART, (i + 1) * PART)));
  const info = Buffer.concat([Buffer.from(`d6:lengthi${size}e4:name${name.length}:${name}12:piece lengthi${PART}e6:pieces${parts.length * 20}:`), ...parts, Buffer.from('e')]);
  const announce = `http://127.0.0.1:${TRACKER}/announce`;
  const torrent = Buffer.concat([Buffer.from(`d8:announce${announce.length}:${announce}4:info`), info, Buffer.from('e')]);
  const made = { hash: sha1(info).toString('hex'), bytes, parts: parts.length, torrent: torrent.toString('hex'), sent: 0, pace: 0 };
  films.set(made.hash, made);
  return made;
}

// The one peer there is, which has every film.
http.createServer((req, res) => res.end(Buffer.concat([
  Buffer.from('d8:intervali5e5:peers6:'), Buffer.from([127, 0, 0, 1, PEER >> 8, PEER & 255]), Buffer.from('e'),
]))).listen(TRACKER, '127.0.0.1');
net.createServer(socket => {
  let [left, film] = [Buffer.alloc(0), null];
  let due = 0;
  const send = (id, ...body) => {
    const size = Buffer.alloc(5);
    size.writeUInt32BE(1 + body.reduce((sum, part) => sum + part.length, 0));
    size[4] = id;
    if (!socket.destroyed) socket.write(Buffer.concat([size, ...body]));
  };
  socket.on('error', () => {}).on('data', data => {
    left = Buffer.concat([left, data]);
    if (!film) {
      if (left.length < 68) return;
      film = films.get(left.subarray(28, 48).toString('hex'));
      if (!film) { socket.destroy(); return; }
      socket.write(Buffer.concat([Buffer.from([19]), Buffer.from('BitTorrent protocol'), Buffer.alloc(8), left.subarray(28, 48), Buffer.from('-WT0001-'), randomBytes(12)]));
      const all = Buffer.alloc(Math.ceil(film.parts / 8));
      for (let i = 0; i < film.parts; i++) all[i >> 3] |= 128 >> (i & 7);
      send(5, all);
      send(1);
      left = left.subarray(68);
    }
    while (left.length >= 4 && left.length >= 4 + left.readUInt32BE(0)) {
      const message = left.subarray(4, 4 + left.readUInt32BE(0));
      left = left.subarray(4 + message.length);
      if (message[0] !== 6) continue;
      const [part, from, size] = [1, 5, 9].map(at => message.readUInt32BE(at));
      due = Math.max(due, Date.now()) + film.pace;
      const head = Buffer.from(message.subarray(1, 9));
      setTimeout(() => {
        film.sent += size;
        send(7, head, film.bytes.subarray(part * PART + from, part * PART + from + size));
      }, due - Date.now());
    }
  });
}).listen(PEER, '127.0.0.1');

const at = (stremio, path) => `http://127.0.0.1:${stremio.port}${path}`;
const json = (stremio, path, body) => fetch(at(stremio, path), {
  method: body ? 'POST' : 'GET', headers: { 'content-type': 'application/json' }, body: body && JSON.stringify(body),
}).then(answer => answer.json());

// Plays like the app: one open request for the whole film, read little by little.
async function open(stremio, film) {
  await json(stremio, '/create', { blob: film.torrent });
  const answer = await fetch(at(stremio, `/${film.hash}/0`), { headers: { range: 'bytes=0-' } });
  const reader = answer.body.getReader();
  let got = Buffer.alloc(0);
  return {
    async to(size) {
      for (const end = Date.now() + 40000; got.length < size && Date.now() < end;) {
        const { value, done } = await Promise.race([reader.read(), sleep(15000).then(() => ({ done: true }))]);
        if (done) break;
        got = Buffer.concat([got, value]);
      }
      return got.length >= size && got.equals(film.bytes.subarray(0, got.length));
    },
    got: () => `${got.length >> 20} of ${film.bytes.length >> 20} MB`,
    close: () => reader.cancel().catch(() => {}),
  };
}
const whole = film => film.bytes.length;
const cleaned = stremio => (stremio.text.match(/by deleting (\d+) files/g) ?? []).map(line => +/\d+/.exec(line)[0]);

async function both(own) {
  must = own;
  const home = `${T}/home-folder`;
  rmSync(home, { recursive: true, force: true });
  const [shared, ourFolder] = [`${home}/.stremio-server`, `${home}/data/stremiowt-rs`];
  mkdirSync(shared, { recursive: true });
  writeFileSync(`${shared}/server-settings.json`, JSON.stringify({ cacheSize: LIMIT }));
  const theirs = await server('theirs', SERVER, home);
  const mine = await server('mine', SERVER, home, { own });
  say(`theirs on ${theirs.port}, ours on ${mine.port}`);

  // They are in the middle of a film when ours opens another one.
  const [first, second] = [film('first.mp4', SIZE), film('second.mp4', SIZE)];
  first.pace = 5;
  const watched = await open(theirs, first);
  await watched.to(12 << 20);
  first.pace = 60;
  const other = await open(mine, second);
  await until(() => cleaned(mine).length, 10000);
  await sleep(1000);
  check('their film is still on the disk', existsSync(`${shared}/stremio-cache/${first.hash}/0`), `ours deleted ${cleaned(mine)} files`);
  check('ours plays its film', await other.to(whole(second)), other.got());
  first.pace = 0;
  check('they see their film to the end', await watched.to(whole(first)), watched.got());
  watched.close();
  other.close();

  // They stop it, as the app does when it closes the player, and go back to it.
  await json(theirs, `/${first.hash}/remove`);
  await json(mine, `/${second.hash}/remove`);
  await sleep(1000);
  const before = first.sent;
  const again = await open(theirs, first);
  check('they go back to their film', await again.to(whole(first)), again.got());
  check('without downloading it again', first.sent - before < 1 << 20, `${(first.sent - before) >> 20} MB again`);
  again.close();

  // Ours goes on with the film they saw.
  const after = await open(mine, first);
  check('ours plays the film they had', await after.to(whole(first)), after.got());
  after.close();

  // The same film in both at once.
  const third = film('third.mp4', SIZE);
  third.pace = 10;
  const [one, two] = await Promise.all([open(theirs, third), open(mine, third)]);
  const good = await Promise.all([one.to(whole(third)), two.to(whole(third))]);
  check('both play the same film', good[0] && good[1], `${one.got()}, ${two.got()}`);
  one.close();
  two.close();

  // Each changes a setting, then theirs starts again.
  await json(theirs, '/settings', { btMaxConnections: 77 });
  await json(mine, '/settings', { transcodeMaxWidth: 1280 });
  await sleep(500);
  await theirs.close();
  const later = await server('theirs', SERVER, home);
  const { values } = await json(later, '/settings');
  check('they keep the setting they changed', values.btMaxConnections === 77, values.btMaxConnections);
  check('they do not get the one ours changed', values.transcodeMaxWidth !== 1280, values.transcodeMaxWidth);
  const file = JSON.parse(readFileSync(`${own ? ourFolder : shared}/server-settings.json`));
  if (own) check('ours began with their settings, and its own place for films', file.cacheSize === LIMIT && file.cacheRoot === ourFolder, file.cacheRoot);
  await closeAll();
}

for (const own of [false, true]) {
  console.log(own ? '== a folder of our own' : '== one folder for both');
  try { await both(own); } catch (error) { must = true; check('no error', false, error.stack); }
  await closeAll();
}
console.log(wrong ? `${wrong} wrong` : 'with a folder of our own, all as it should be');
process.exit(wrong ? 1 : 0);
