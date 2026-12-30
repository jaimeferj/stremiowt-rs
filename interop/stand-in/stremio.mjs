// A stand-in for Stremio's app on Linux: its server, the shell around its page, and mpv, in one program. The page is page.html, in a real
// browser without a window, because what we want to see is where our things are, and what is above what. The server is this process, so our
// hook runs in it as it does in the real one. docs/adr/stand-in-for-stremio.md says what it cannot tell.
import { spawn } from 'node:child_process';
import { appendFileSync, mkdirSync, readFileSync, rmSync } from 'node:fs';
import http from 'node:http';
import { PORT, PROFILE, connected } from './devtools.mjs';

const { T, WT_BROWSER, WT_PROXY } = process.env;
if (process.env.HOME !== T + '/home' || !WT_BROWSER) throw new Error('only for interop/stand-in.sh');
const address = process.argv[process.argv.indexOf('--url') + 1];
const FILM = { r: 20, g: 120, b: 60, a: 1 }, WINDOW = [1280, 720], SCREEN = [1920, 1080], LENGTH = 120;

// ---- The server

// With the script of the test that watches it, as ../native/spy.cjs does it in the real one.
const PAGE = readFileSync(new URL('page.html', import.meta.url), 'utf8').replace('</head>', () => `<script>${readFileSync(T + '/spy.js', 'utf8')}</script></head>`);
http.createServer((req, res) => {
  if (!req.url.startsWith('/proxy/d=https%3A%2F%2Fweb.stremio.com/')) return res.writeHead(404).end();
  res.writeHead(200, { 'content-type': 'text/html; charset=utf-8' }).end(PAGE);
}).listen(11470); // the hook takes another port and says that it is this one

// ---- mpv, which goes on while the page is loaded again

const mpv = { path: null, pause: false, speed: 1, duration: null, seeking: false, 'paused-for-cache': false, 'demuxer-cache-time': null };
let at = 0, since = 0; // where the film was, and when
const now = () => performance.now() / 1000;
Object.defineProperty(mpv, 'time-pos', {
  get: () => mpv.path && Math.min(LENGTH, at + (mpv.pause ? 0 : (now() - since) * mpv.speed)),
  set: time => { at = +time; since = now(); },
});
const observed = new Set();
const tell = name => { if (observed.has(name) && mpv[name] !== undefined) say('mpv-prop-change', { name, data: mpv[name] }); };
function command([what, ...args]) {
  if (what === 'stop') {
    if (mpv.path) say('mpv-event-ended', { error: null, reason: 'stop' });
    mpv.path = mpv.duration = null;
  }
  if (what === 'loadfile') setTimeout(() => {
    Object.assign(mpv, { path: args[0], duration: LENGTH, 'demuxer-cache-time': LENGTH, 'time-pos': /start=\+?([\d.]+)/.exec(args[3])?.[1] ?? 0 });
    ['path', 'duration', 'time-pos', 'pause', 'demuxer-cache-time'].forEach(tell);
  }, 20);
}
setInterval(() => { if (mpv.path && !mpv.pause) tell('time-pos'); }, 50);

// ---- The shell

const heard = {
  'mpv-observe-prop'(name) { observed.add(name); tell(name); },
  'mpv-set-prop'([name, value]) {
    mpv['time-pos'] = mpv['time-pos'] ?? 0; // what follows counts from here
    mpv[name] = value;
    tell(name);
  },
  'mpv-command': command,
  async 'win-set-visibility'({ fullscreen }) {
    await size(fullscreen ? SCREEN : WINDOW);
    say('win-visibility-changed', { visible: true, visibility: 1, isFullscreen: fullscreen });
  },
};
function onMessage(text) {
  const [what, args] = JSON.parse(text).args;
  // For the test: everything that came as far as the player.
  if (/^mpv-(set-prop|command)$/.test(what)) appendFileSync(T + '/mpv.log', JSON.stringify([what, ...args]) + '\n');
  heard[what]?.(args);
}

mkdirSync(PROFILE, { recursive: true });
rmSync(PORT, { force: true }); // of a Stremio that has ended
// Not the address of the page: our hook changes the arguments of what its server starts.
const browser = spawn(WT_BROWSER, ['--headless', '--no-sandbox', '--disable-gpu', '--mute-audio', '--no-first-run', `--user-data-dir=${PROFILE}`,
  '--remote-debugging-port=0', `--proxy-server=${WT_PROXY}`, '--proxy-bypass-list=<-loopback>', 'about:blank'], { stdio: ['ignore', 'inherit', 'inherit'] });
browser.on('exit', () => process.exit());
const call = await connected((method, params) => { if (method === 'Runtime.bindingCalled' && params.name === 'wtShell') onMessage(params.payload); });
const size = ([width, height]) => call('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: 1, mobile: false });
const say = (...args) => call('Runtime.evaluate', { expression: `window.wtHear?.(${JSON.stringify(JSON.stringify({ id: 1, type: 1, args }))})` }).catch(() => {});
await call('Page.enable');
await call('Runtime.enable');
await call('Runtime.addBinding', { name: 'wtShell' });
await call('Page.addScriptToEvaluateOnNewDocument', { source: `(() => {
  const hear = new Set(), shell = window.wtShell;
  (window.chrome ??= {}).webview = { postMessage: text => shell(text), addEventListener: (type, one) => hear.add(one), removeEventListener: (type, one) => hear.delete(one) };
  window.wtHear = data => hear.forEach(one => one({ data }));
})()` });
await size(WINDOW);
// mpv draws below the page, which has a hole there.
await call('Emulation.setDefaultBackgroundColorOverride', { color: FILM });
await call('Page.navigate', { url: address });
