// A test reaches the page of the real Stremio 5 through its debugging port, and plays a film with it.
import { spawn, execFileSync } from 'node:child_process';
import { openSync, readFileSync, statSync } from 'node:fs';
import http from 'node:http';
import { deflateSync } from 'node:zlib';

// As every new PC: nobody is logged in.
const app = process.env.HOME + '/.wine/drive_c/users/dev/AppData/Local/Programs/Stremio';
const film = '/tmp/film/film.mp4', size = statSync(film).size;
const sleep = ms => new Promise(done => setTimeout(done, ms));
async function until(what, test, seconds = 120) {
  for (const end = Date.now() + seconds * 1000; Date.now() < end; await sleep(200)) { const x = await test(); if (x) return x; }
  throw new Error('waited in vain for: ' + what);
}
let failed = 0;
const check = (ok, what, seen) => { if (!ok) failed++; console.log(`${ok ? 'ok   ' : 'WRONG'} ${what} · ${seen}`); };

http.createServer((asked, answer) => {
  const [, from, to] = /bytes=(\d+)-(\d*)/.exec(asked.headers.range ?? 'bytes=0-');
  const [a, b] = [Number(from), to ? Number(to) : size - 1];
  answer.writeHead(asked.headers.range ? 206 : 200, { 'content-type': 'video/mp4', 'accept-ranges': 'bytes', 'content-length': b - a + 1, 'content-range': `bytes ${a}-${b}/${size}` });
  answer.end(asked.method === 'HEAD' ? undefined : readFileSync(film).subarray(a, b + 1));
}).listen(8088, '127.0.0.1');

const said = openSync('/out/stremio.log', 'w');
spawn('wine', ['stremio-shell-ng.exe'], { cwd: app, stdio: ['ignore', said, said] });
// Chromium takes a free port and writes it here, with the way to the browser itself.
const port = await until('the debugging port', () => { try { return readFileSync(app + '/stremio-shell-ng.exe.WebView2/EBWebView/DevToolsActivePort', 'utf8').split('\n')[0]; } catch { return null; } });
const target = await until('the page', async () => {
  const targets = await fetch(`http://127.0.0.1:${port}/json`).then(r => r.json(), () => []);
  return targets.find(t => t.type === 'page' && t.url.startsWith('https://web.stremio.com/'));
});
console.log(`Stremio's page is open, port ${port}`);

const link = new WebSocket(target.webSocketDebuggerUrl), waiting = new Map();
await new Promise((ok, no) => { link.onopen = ok; link.onerror = no; });
link.onmessage = e => { const { id, ...rest } = JSON.parse(e.data); waiting.get(id)?.(rest); waiting.delete(id); };
let last = 0;
async function js(expression) {
  const id = ++last;
  link.send(JSON.stringify({ id, method: 'Runtime.evaluate', params: { expression, returnByValue: true, awaitPromise: true } }));
  const { result, error } = await new Promise(done => waiting.set(id, done));
  if (error || result.exceptionDetails) throw new Error(JSON.stringify(error ?? result.exceptionDetails));
  return result.result.value;
}
const tell = (...args) => js(`chrome.webview.postMessage(${JSON.stringify(JSON.stringify({ id: 1, type: 6, args }))})`);
const player = name => js(`player[${JSON.stringify(name)}]`);
const position = () => player('time-pos');

await until('the app in the page', () => js(`document.readyState === 'complete' && document.title.includes('Stremio') && !!window.chrome?.webview`));
await js(`window.player = {}; chrome.webview.addEventListener('message', e => {
  const [what, change] = JSON.parse(e.data).args ?? []; if (what === 'mpv-prop-change') player[change.name] = change.data; }); 0`);
await js(`location.hash = ${JSON.stringify('#/player/' + encodeURIComponent(deflateSync(JSON.stringify({ url: 'http://127.0.0.1:8088/film.mp4' })).toString('base64')))}`);
await until('the film', async () => await position() > 0.5);
execFileSync('import', ['-window', 'root', '/out/film.png']);

const [a] = [await position(), await sleep(4000)], b = await position();
check(b > a, 'the film runs', `${a} s, then ${b} s`);
await tell('mpv-set-prop', ['pause', true]);
await until('pause', () => player('pause'));
await sleep(2000);
const [c] = [await position(), await sleep(3000)], d = await position();
check(c === d, 'it stops on pause', `${c} s, then ${d} s`);
await tell('mpv-set-prop', ['time-pos', 60]);
await sleep(5000);
const e = await position();
check(Math.abs(e - 60) < 1, 'it jumps to 60 s, still paused', `${e} s`);
await tell('mpv-set-prop', ['pause', false]);
await sleep(5000);
const f = await position();
check(f > e, 'it goes on', `${f} s`);
process.exit(failed ? 1 : 0);
