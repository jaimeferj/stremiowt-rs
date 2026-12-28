// Prototype of the link (docs/STREMIO.md), run through run.sh: starts the stock Stremio with hook.mjs, serves the page script,
// and talks to the page over a WebSocket. To be replaced by wt-stremio.
import http from 'node:http'; import { createHash } from 'node:crypto'; import { spawn } from 'node:child_process'; import { readFileSync, writeFileSync } from 'node:fs';
const { T, HERE } = process.env, TOKEN = 'secret123'; let sock = null, id = 0; const wait = new Map(), log = (...a) => console.log(((performance.now() / 1000).toFixed(1) + 's').padStart(6), ...a);
const PAGE = `(() => { const q = []; let ws; const send = s => ws && ws.readyState === 1 ? ws.send(s) : q.push(s);
window.__wtSend = s => send(JSON.stringify({ m: s })); window.__early = { webview: !!(window.chrome && window.chrome.webview), scripts: document.scripts.length, ready: document.readyState };
const pm = chrome.webview.postMessage; window.__sent = []; chrome.webview.postMessage = m => { window.__sent.push(m); return pm(m); };
const go = () => { ws = new WebSocket('ws://127.0.0.1:18123/${TOKEN}'); ws.onopen = () => { while (q.length) ws.send(q.shift()); };
ws.onmessage = async e => { const { id, js } = JSON.parse(e.data); try { send(JSON.stringify({ id, value: await (0, eval)(js) })); } catch (x) { send(JSON.stringify({ id, error: String(x) })); } }; ws.onclose = () => setTimeout(go, 500); }; go(); })();`;
const srv = http.createServer((q, r) => { log('HTTP', q.method, q.url, 'origin', q.headers.origin, 'referer', q.headers.referer); if (q.url === '/' + TOKEN + '/page.js') { r.writeHead(200, { 'content-type': 'text/javascript; charset=utf-8', 'cache-control': 'no-store' }); r.end(PAGE); } else { r.writeHead(404); r.end(); } });
srv.on('upgrade', (q, s) => { log('WS', q.url, 'origin', q.headers.origin); const k = createHash('sha1').update(q.headers['sec-websocket-key'] + '258EAFA5-E914-47DA-95CA-C5AB0DC85B11').digest('base64');
  s.write('HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: ' + k + '\r\n\r\n'); sock = s; let b = Buffer.alloc(0); s.on('error', () => {});
  s.on('close', () => { log('WS closed'); if (sock === s) sock = null; });
  s.on('data', d => { b = Buffer.concat([b, d]); for (;;) { if (b.length < 2) return; let n = b[1] & 127, o = 2; if (n === 126) { if (b.length < 4) return; n = b.readUInt16BE(2); o = 4; } else if (n === 127) { if (b.length < 10) return; n = Number(b.readBigUInt64BE(2)); o = 10; }
    if (b.length < o + 4 + n) return; const mk = b.subarray(o, o + 4), p = Buffer.from(b.subarray(o + 4, o + 4 + n)); for (let i = 0; i < n; i++) p[i] ^= mk[i & 3]; const op = b[0] & 15; b = b.subarray(o + 4 + n);
    if (op === 1) { const m = JSON.parse(p); if (m.id) { wait.get(m.id)?.(m); wait.delete(m.id); } else log('PAGE', m.m); } } }); });
srv.listen(18123, '127.0.0.1');
const js = c => new Promise(ok => { if (!sock) return ok({ error: 'no page' }); const p = Buffer.from(JSON.stringify({ id: ++id, js: c })), h = p.length < 126 ? Buffer.from([0x81, p.length]) : p.length < 65536 ? Buffer.from([0x81, 126, p.length >> 8, p.length & 255]) : (() => { const x = Buffer.alloc(10); x[0] = 0x81; x[1] = 127; x.writeBigUInt64BE(BigInt(p.length), 2); return x; })(); wait.set(id, ok); sock.write(Buffer.concat([h, p])); setTimeout(() => ok({ error: 'timeout' }), 8000); });
const sleep = ms => new Promise(r => setTimeout(r, ms)); const shot = async n => { writeFileSync(T + '/shot.req', T + '/shots/' + n + '.png'); await sleep(2500); };
const hook = readFileSync(HERE + '/hook.mjs', 'utf8');
const st = spawn('stremio', ['--url', 'http://127.0.0.1:11470/proxy/d=https%3A%2F%2Fweb.stremio.com/?wt=1'], { env: { ...process.env, WT_PAGE: 'http://127.0.0.1:18123/' + TOKEN + '/page.js', RUST_LOG: 'debug', NODE_OPTIONS: '--import=data:text/javascript,' + encodeURIComponent(hook) + ' --require=' + HERE + '/web-inside.cjs' }, stdio: ['ignore', 'pipe', 'pipe'] });
let out = ''; st.stdout.on('data', d => out += d); st.stderr.on('data', d => out += d); st.on('exit', c => log('stremio ended', c));
for (let i = 0; i < 60 && !sock; i++) await sleep(500);
const show = async (n, c) => log(n, JSON.stringify(await js(c)).slice(0, 600));
await sleep(6000);
const all = async () => { await show('early', 'window.__early'); await show('where', 'location.href'); await show('ua', 'navigator.userAgent'); await show('body', 'document.body.innerText.slice(0,200)'); await show('sw', '(async()=>{const r=await navigator.serviceWorker?.getRegistrations();return {has:!!navigator.serviceWorker,controller:navigator.serviceWorker?.controller?.scriptURL,regs:(r||[]).map(x=>x.scope)}})()'); await show('sent', 'window.__sent.slice(0,40)'); await show('keys', 'Object.keys(localStorage)'); };
await all(); await shot('1'); log('--- reload'); await js('setTimeout(()=>location.reload(),100),1'); await sleep(9000); await all(); await show('big', '"x".repeat(3000000).length'); log('big reply', (await js('"x".repeat(3000000)')).value?.length); await shot('2');
writeFileSync(T + '/stremio.log', out); st.kill(); await sleep(500); process.exit(0);
