#!/usr/bin/env -S node --experimental-websocket --no-warnings
// The real crate with the real Stremio 5 for Windows, and a film that plays: see ../link.sh.
// What a room does with the film is in ../../native/acts.mjs, the same as on Linux.
import { execFileSync, spawn } from 'node:child_process';
import { existsSync, mkdirSync, readFileSync } from 'node:fs';

process.env.T = '/tmp/link';
process.env.DRIVE = process.cwd() + '/target/windows/x86_64-pc-windows-gnu/debug/examples/drive.exe';
const { Program, check, done, player, screenshot, sleep, until } = await import('../../native/stremio.mjs');
const { acts, open, room } = await import('../../native/acts.mjs');

const wine = (...args) => execFileSync('wine', args, { stdio: ['ignore', 'pipe', 'ignore'] }).toString();
const may = (...args) => { try { return wine(...args); } catch { return null; } };
for (const [name, picture] of [['a', 'testsrc2'], ['b', 'smptehdbars']]) {
  mkdirSync('/tmp/link/clips', { recursive: true });
  wine('/opt/stremio/ffmpeg.exe', '-v', 'error', '-f', 'lavfi', '-i', `${picture}=size=640x360:rate=25:duration=120`, '-c:v', 'libx264', '-preset', 'ultrafast',
    '-pix_fmt', 'yuv420p', '-g', '25', '-movflags', '+faststart', `Z:\\tmp\\link\\clips\\${name}.mp4`);
}

const EXE = 'stremio-shell-ng.exe', APP = process.env.HOME + '/.wine/drive_c/users/dev/AppData/Local/Programs/Stremio';
const PROFILE = `${APP}/${EXE}.WebView2/EBWebView`, POLICY = 'HKLM\\Software\\Policies\\Microsoft\\Edge\\WebView2\\AdditionalBrowserArguments';
const policy = () => may('reg', 'query', POLICY, '/v', EXE);
const stremios = () => wine('tasklist').split('\n').filter(line => line.startsWith(EXE)).length;
const isOpen = () => existsSync(PROFILE + '/lockfile');
const one = () => until('there is one Stremio', () => stremios() === 1); // a second one says goodbye by itself
const closes = () => until('Stremio is gone', () => !isOpen() && !stremios(), 60000);
// Without a window manager there is no cross, and the keys go to the window under the mouse.
const cross = () => execFileSync('xdotool', ['mousemove', '640', '400', 'key', 'alt+F4']);
// In the settings, "Quit on close".
const setting = p => p.eval(`core.getState('ctx').then(c => c.profile.settings.quitOnClose)`);
const set = (p, quitOnClose) => p.eval(`core.getState('ctx').then(c => core.dispatch({ action: 'Ctx', args: { action: 'UpdateSettings', args: { ...c.profile.settings, quitOnClose: ${quitOnClose} } } })).then(() => 1)`);
const quit = p => p.eval(`chrome.webview.postMessage(JSON.stringify({ id: 1, type: 6, args: ['quit'] }))`); // as from its icon near the clock

// A second way into the page, for when our program is gone. The debugger is there for one question at a time.
async function ask(js) {
  const port = readFileSync(PROFILE + '/DevToolsActivePort', 'utf8').split('\n')[0];
  const page = (await fetch(`http://127.0.0.1:${port}/json`).then(r => r.json())).find(t => t.type === 'page' && t.url.startsWith('https://web.stremio.com/'));
  const link = new WebSocket(page.webSocketDebuggerUrl);
  await new Promise((ok, no) => { link.onopen = ok; link.onerror = no; });
  const answer = new Promise(ok => { link.onmessage = e => ok(JSON.parse(e.data)); });
  link.send(JSON.stringify({ id: 1, method: 'Runtime.evaluate', params: { expression: js, returnByValue: true, awaitPromise: true } }));
  const { result, error } = await answer;
  link.close();
  if (error || result.exceptionDetails) throw new Error(JSON.stringify(error ?? result.exceptionDetails) + ' in ' + js);
  return result.result.value;
}
const clock = `chrome.webview.addEventListener('message', e => { try { const [ev, x] = JSON.parse(e.data).args; if (x.name === 'time-pos') window.__t = x.data; } catch {} }), 1`;
const seen = () => ask(`({ time: window.__t, hash: location.hash, script: !!window.__wt, ours: [...document.querySelectorAll('[id^="wt-"]')].filter(e => e.tagName !== 'STYLE' && getComputedStyle(e).display !== 'none').length })`);
const drawn = p => until('Stremio has drawn its page', () => p.eval('document.querySelectorAll("#app a").length > 5'), 60000);
async function program() { const p = new Program(); await until('found', () => p.lines.includes('found')); return p; }

console.log('\n--- a Stremio that is open without us, with the port that the original StremioWT gives it');
wine('reg', 'add', POLICY, '/v', EXE, '/t', 'REG_SZ', '/d', process.env.WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS + ' --remote-debugging-port=9333', '/f');
spawn('wine', [EXE], { cwd: APP, stdio: 'ignore' });
await until('it is open', isOpen, 120000);
await sleep(10000);
check((await fetch('http://127.0.0.1:9333/json')).ok, 'its port is open');
let p = await program();
check(await p.raw('1') === '!Detached', 'no page: detached at once');
check(await p.ask('start') === 'start Err(AlreadyOpen)', 'it is not ours to use', p.lines.at(-1));
check(policy().includes('--no-sandbox'), "somebody else's policy is still there");
check(stremios() === 1 && isOpen(), 'and it is still open');
wine('taskkill', '/F', '/IM', EXE);
await closes();
wine('reg', 'delete', POLICY, '/v', EXE, '/f');

console.log('\n--- attach, eval, reload');
let from = Date.now();
check(await p.ask('start') === 'start Ok(())', 'it starts', p.lines.at(-1));
console.log(`      after ${(Date.now() - from) / 1000} s`);
await p.event('attached');
console.log(`      attached after ${(Date.now() - from) / 1000} s`);
check(policy() === null, 'the policy is gone again', policy());
check(await p.ask('start') === 'start Ok(())', 'started again, its window comes to the front', p.lines.at(-1));
await sleep(3000);
await one();
check(await p.eval('new Promise(r => setTimeout(r, 50, [1, "é", null]))').then(JSON.stringify) === '[1,"é",null]', 'a promise gives its value');
check(await p.raw('nothing.here') === '!Script("nothing is not defined")', 'an error in the script', await p.raw('nothing.here'));
check((await p.eval('"é".repeat(3000000)')).length === 3000000, 'a value of 6 MB');
check(await p.eval('window.__wt.shell') === 5 && await p.eval('window.__wt.needsReload') === false, 'the script knows the app, and was there before it');
check(/^\d+\.\d+\.\d+\/en$/.test(await p.eval('window.__wt.version')), 'its version', await p.eval('window.__wt.version'));
check(await p.state() === null, 'no film, no state');
await drawn(p);
await screenshot('page');
from = Date.now();
p.say('reload');
await p.event('detached false', from);
await p.event('attached', from);
await until('the script asks for the panel', () => p.since(from, ['panel']).length);
check(p.events.filter(e => e.at >= from && e.text).map(e => e.text).join() === 'detached false,attached', 'a reload is one end and one start');

console.log('\n--- a film');
await acts(p);

console.log('\n--- the person closes the window in the middle of the film, and opens Stremio again');
check(await setting(p) === true, 'closing the window ends Stremio, unless the person has changed that', await setting(p));
from = Date.now();
cross();
await p.event('detached true', from);
check(await p.raw('1') === '!Detached' && !isOpen() && !stremios(), 'closed: Stremio has ended, and we know', stremios());
from = Date.now();
check(await p.ask('start') === 'start Ok(())', 'it starts again', p.lines.at(-1));
await p.event('attached', from);
await drawn(p);
check(await p.eval('window.__wt.shell') === 5, 'with our script');

console.log('\n--- the same where the window only hides');
await set(p, false);
await until('it is set', async () => await setting(p) === false);
await open(p, player('a'));
await until('it plays', async () => (await p.state())?.time > 1000);
from = Date.now();
cross();
await sleep(5000);
check((await p.state())?.time > 3000 && !p.events.some(e => e.at > from && e.text), 'the film goes on, and so do we', p.events.filter(e => e.at > from && e.text));
await screenshot('hidden');
check(await p.ask('start') === 'start Ok(())', 'started again, the window is back', p.lines.at(-1));
await sleep(3000);
await one();
await screenshot('shown-again');
await set(p, true);
from = Date.now();
await quit(p);
await p.event('detached true', from);
check(await p.raw('1') === '!Detached', 'quit from its icon: detached at once');
from = Date.now();
check(await p.ask('start') === 'start Ok(())', 'it starts again', p.lines.at(-1));
await p.event('attached', from);

console.log('\n--- our program is killed in the middle of the film');
await drawn(p);
await open(p, player('a'));
await until('it plays', async () => (await p.state())?.time > 1000);
await p.deliver({ type: 'status', ...room, host: false, admin: true });
await p.eval(`window.__wt.panel(${JSON.stringify(room)})`);
await p.deliver({ type: 'wait', names: ['Bruno'] });
await sleep(500);
check((await p.state()).paused, 'the film waits for somebody');
await ask(clock);
check((await seen()).ours > 0, 'our things are in the page');
await screenshot('killed-before');
p.process.kill('SIGKILL');
await sleep(9000);
await screenshot('killed-after'); // to be looked at: the film, with nobody to keep the page transparent
let then = await seen();
check(then.ours === 0 && then.hash === player('a'), 'nothing of ours is seen any more, the film is still open', then);
await sleep(3000);
check((await seen()).time - then.time > 2, 'and it goes on', (await seen()).time);
await screenshot('killed-later');

console.log('\n--- a new run of our program, with that film still open');
from = Date.now();
p = await program();
check(await p.ask('start') === 'start Ok(())', 'it takes over the Stremio of the one before', p.lines.at(-1));
await p.event('attached');
console.log(`      after ${(Date.now() - from) / 1000} s`);
await one();
await until('Stremio opens the film again', () => p.state());
await sleep(4000);
let film = await p.state();
check(!film.paused && film.time > then.time * 1000 && film.time < 60000, 'which goes on with the film', film);
await screenshot('taken-over');

console.log('\n--- killed again: the page is loaded again once no film is open');
p.process.kill('SIGKILL');
await sleep(9000);
check((await seen()).script, 'our script is still in the page');
await ask(`location.hash = '#/'; 1`);
await until('the page without it', async () => !(await seen().catch(() => ({ script: true }))).script);
check(true, 'out of the player, the page is loaded again without it');
await sleep(4000);
await screenshot('killed-clean');

console.log('\n--- a goodbye');
p = await program();
await p.ask('start');
await p.event('attached');
await drawn(p);
await open(p, player('b'));
await until('it plays', async () => (await p.state())?.time > 1000);
await p.eval(`window.__wt.panel({ mode: 'idle', name: 'Ana' })`);
from = Date.now();
await p.ask('release');
await p.event('detached false', from);
await sleep(8000);
await screenshot('released'); // to be looked at: the film, without our button
await ask(clock);
await sleep(1000);
then = await seen();
check(!then.script && then.hash === player('b') && then.time > 0, 'the page is loaded again without us, and the film goes on', then);
check(!p.events.some(e => e.at > from && e.text === 'attached') && stremios() === 1, 'Stremio stays open');
done();
