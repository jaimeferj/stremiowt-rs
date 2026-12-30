// interop/ui/keeper.mjs SOCKET [--new]
// Keeps Stremio's page for the tests of how our panel looks: 18 MB, in the user's cache folder. It is outside the sandbox of the browser, and
// gets what is not there yet, from web.stremio.com only. Without --new the page is the one that was kept, whatever Stremio has now.
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, readFileSync, readdirSync, renameSync, rmSync, writeFileSync } from 'node:fs';
import http from 'node:http';
import { homedir } from 'node:os';

const FROM = 'https://web.stremio.com/';
const all = `${process.env.XDG_CACHE_HOME || homedir() + '/.cache'}/stremiowt-rs/stremio-page`;
const [socket, isNew] = process.argv.slice(2);

async function fetched(path) {
  const answer = await fetch(FROM + path, { signal: AbortSignal.timeout(60000) });
  if (!answer.ok) throw new Error(`${answer.status} for ${FROM}${path}`);
  // Another site's address for the same thing is not Stremio's page.
  if (!answer.url.startsWith(FROM)) throw new Error(`${FROM}${path} leads to ${answer.url}`);
  return { type: answer.headers.get('content-type') || 'application/octet-stream', body: Buffer.from(await answer.arrayBuffer()) };
}
// Another checkout may read it at the same moment.
function write(file, body) {
  writeFileSync(`${file}.${process.pid}`, body);
  renameSync(`${file}.${process.pid}`, file);
}

mkdirSync(all, { recursive: true });
if (isNew || !existsSync(`${all}/index.html`)) write(`${all}/index.html`, (await fetched('')).body);
const index = readFileSync(`${all}/index.html`);
// The files of one version of the page. The names of most have the version in them, but not of all.
const version = createHash('sha256').update(index).digest('hex').slice(0, 16), kept = `${all}/${version}`;
mkdirSync(kept, { recursive: true });
for (const name of readdirSync(all)) if (/^[\da-f]{16}$/.test(name) && name !== version) rmSync(`${all}/${name}`, { recursive: true, force: true });

async function get(path) {
  if (!path) return { type: 'text/html; charset=UTF-8', body: index };
  const file = `${kept}/${encodeURIComponent(path)}`;
  if (!existsSync(file)) {
    const { type, body } = await fetched(path);
    write(`${file}.type`, type);
    write(file, body);
  }
  return { type: readFileSync(`${file}.type`, 'utf8'), body: readFileSync(file) };
}

http.createServer(async (req, res) => {
  const path = req.url.slice(1);
  try {
    if (req.method !== 'GET' || !/^[\w@./-]*$/.test(path) || path.includes('..')) throw new Error('not a file of the page: ' + path);
    const { type, body } = await get(path);
    res.writeHead(200, { 'content-type': type }).end(body);
  } catch (e) {
    console.error('keeper:', e.message);
    res.writeHead(404).end();
  }
}).listen(socket);
