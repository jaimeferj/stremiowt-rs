// The real crate with the real app, with a film really playing: see film.sh.
import { rmSync } from 'node:fs';
import { acts, open, room } from './acts.mjs';
import { Program, app, check, click, clipboard, closeWindow, done, opened, player, screen, screenshot, sleep, until } from './stremio.mjs';

rmSync(process.env.T + '/opened.log', { force: true });
let p = new Program();
await until('found', () => p.lines.includes('found'));

console.log('\n--- attach, eval, reload');
check(await p.ask('presence') === 'presence Closed' && await p.ask('ours') === 'ours Ok(false)', 'Stremio is closed');
check(await p.raw('1') === '!Detached', 'no page yet: detached at once');
await p.ask('start');
await p.event('attached');
check(await p.ask('ours') === 'ours Ok(true)', 'ours is open');
check(await p.ask('presence') === 'presence Closed', 'and it does not count as another one');
const first = Program.stremio;
check(await p.ask('start') === 'start Ok(())' && Program.stremio === first, 'it is not started twice');
check(await p.eval('new Promise(r => setTimeout(r, 50, [1, "é", null]))').then(JSON.stringify) === '[1,"é",null]', 'a promise gives its value');
check(await p.raw('nothing.here') === `!Script("Can't find variable: nothing")`, 'an error in the script', await p.raw('nothing.here'));
check((await p.eval('"é".repeat(3000000)')).length === 3000000, 'a value of 6 MB');
check(await p.eval('window.__wt.shell') === 5 && await p.eval('window.__wt.needsReload') === false, 'the script knows the app, and was there before it');
check(/^\d+\.\d+\.\d+\/en$/.test(await p.eval('window.__wt.version')), 'its version', await p.eval('window.__wt.version'));
check(await p.state() === null, 'no film, no state');
await until('Stremio has drawn its page', () => p.eval('document.querySelectorAll("#app a").length > 5'));
let from = Date.now();
p.say('reload');
await p.event('detached false', from);
await p.event('attached', from);
await until('the script asks for the panel', () => p.since(from, ['panel']).length);
check(p.events.filter(e => e.at >= from && e.text).map(e => e.text).join() === 'detached false,attached', 'a reload is one end and one start');

console.log('\n--- the panel copies by itself');
await p.eval(`window.addEventListener('mousedown', e => { window.__at = [e.clientX, e.clientY]; }, true) || 1`);
await p.eval(`window.__wt.panel({ mode: 'idle', name: 'Ana', open: true })`);
const buttons = () => p.eval(`[...document.querySelectorAll('#wt-panel button')].map(b => b.textContent.trim()).filter(Boolean)`);
check(await p.eval(`!document.querySelector('#wt-panel [title="stremiowt-rs"]')`), 'no button for a window we do not have');
const LINK = 'stremiowt-rs://join/K7MQ2X9F01', LONG = 'WT-secret';
const invite = { ...room, code: LONG, longCode: LONG, link: LINK };
await p.eval(`window.__wt.panel(${JSON.stringify(invite)})`);
check((await buttons()).filter(b => b.startsWith('Copy')).join() === 'Copy invite link,Copy long code', 'without a short code, no button for it', await buttons());
await p.eval(`window.__wt.panel(${JSON.stringify({ ...invite, code: 'K7MQ2-X9F01', notice: 'Friends cannot get in yet' })})`);
check(await p.eval(`document.querySelector('#wt-panel').textContent.includes('Friends cannot get in yet')`), 'the notice is there');
// The first click only wakes the shell's mouse up. It tells us where the page is on the screen.
await click(300, 700);
await sleep(300);
await click(300, 700);
const [left, top] = await until('the mouse', () => p.eval('window.__at')).then(([x, y]) => [300 - x, 700 - y]);
async function press(text) {
  const [x, y] = await p.eval(`(() => { const b = [...document.querySelectorAll('#wt-panel button')].find(b => b.textContent.includes('${text}'));
    b.scrollIntoView({ block: 'center' }); const r = b.getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2]; })()`);
  const at = Date.now();
  await click(Math.round(x + left), Math.round(y + top));
  await until('the panel tells', () => p.since(at, ['panel']).length);
  return p.since(at, ['panel']);
}
if (!await p.eval(`!!document.querySelector('#wt-panel button')`)) await p.eval(`document.querySelector('#wt-fab').click()`);
let told = await press('link');
check(JSON.stringify(told) === '[{"type":"panel","action":"copy-link","done":true}]' && (await clipboard()).includes(LINK), 'the link is in the clipboard', told);
told = await press('code');
check(JSON.stringify(told) === '[{"type":"panel","action":"copy-code","done":true}]' && (await clipboard()).includes('K7MQ2-X9F01'), 'the code is in the clipboard', told);
told = await press('long');
check(JSON.stringify(told) === '[{"type":"panel","action":"copy-long","done":true}]' && (await clipboard()).includes(LONG), 'and the long one', told);
await screenshot('panel');
await p.eval(`(navigator.clipboard.writeText = () => Promise.reject(new Error('no'))) && 1`);
told = await press('link');
check(told[0].done === true && (await clipboard()).includes(LINK), 'the same if WebKit refuses navigator.clipboard', told);
from = Date.now();
p.say('reload');
await p.event('attached', from);

console.log('\n--- links to other sites');
await until('Stremio has drawn its page', () => p.eval('document.querySelectorAll("#app a").length > 5'));
await p.eval(`location.hash = '#/settings/help'`);
// The first link to another site that the person can see, wherever Stremio has it now.
const link = await until('a link', () => p.eval(`(() => { for (const a of document.querySelectorAll('a[href^="http"]')) { if (new URL(a.href).origin === location.origin) continue;
  a.scrollIntoView({ block: 'center' }); const r = a.getBoundingClientRect(), at = [r.left + r.width / 2, r.top + r.height / 2]; if (r.width && a.contains(document.elementFromPoint(...at))) return [a.href, ...at]; } return null; })()`));
await click(Math.round(link[1] + left), Math.round(link[2] + top));
await until('the browser', () => opened().length);
check(opened().join() === link[0], 'a click on a link opens it in the browser', opened());
await p.eval(`window.open('https://example.org/a?b#c', '_blank') || 1`);
await p.eval(`window.open('file:///etc/passwd') || 1`);
await sleep(1000);
check(opened().slice(1).join() === 'https://example.org/a?b#c', 'what Stremio opens itself too, but only sites', opened().slice(1));
check(p.events.every(e => e.at < from || !e.text || e.text === 'attached' || e.text === 'detached false'), 'and Stremio stays where it was');
await p.eval(`location.hash = '#/'`);
check(!screen().length, 'without a film the screen may go dark', screen());

console.log('\n--- a film');
await acts(p);
check(screen().join() === 'on stremiowt-rs: A film is playing (8)', 'the screen has stayed on all the time', screen());

console.log('\n--- the person closes the window, and Stremio is opened again');
from = Date.now();
await closeWindow();
await p.event('detached true', from);
check(await p.ask('ours') === 'ours Ok(false)', 'nothing of it is left');
check(await p.raw('1') === '!Detached', 'detached at once');
await sleep(500);
check(screen().slice(1).join() === 'off', 'the screen may go dark at once', screen().slice(1));
from = Date.now();
check(await p.ask('start') === 'start Ok(())', 'it starts again', p.lines.at(-1));
await p.event('attached', from);
check(await p.eval('window.__wt.shell') === 5, 'with our script');

console.log('\n--- our program is killed in the middle of the film');
await until('Stremio has drawn its page', () => p.eval('document.querySelectorAll("#app a").length > 5'));
await open(p, player('a'));
await until('it plays', async () => (await p.state())?.time > 1000);
await until('the screen is kept on', () => screen().length === 3);
await p.deliver({ type: 'status', ...room, host: false, admin: true });
await p.eval(`window.__wt.panel(${JSON.stringify(room)})`);
await p.deliver({ type: 'wait', names: ['Bruno'] });
await sleep(500);
check((await p.state()).paused, 'the film waits for somebody');
// From here on the page is asked by a line of our own in it, which a reload ends.
await p.eval(app.spy);
const seen = () => app.ask(`({ time: window.__wt.duration() && window.__t, hash: location.hash, ours: [...document.querySelectorAll('[id^="wt-"]')].filter(e => e.tagName !== 'STYLE' && getComputedStyle(e).display !== 'none').length })`);
await app.ask(`chrome.webview.addEventListener('message', e => { try { const [ev, x] = JSON.parse(e.data).args; if (x.name === 'time-pos') window.__t = x.data; } catch {} })`);
check((await seen()).ours > 0, 'our things are in the page');
await screenshot('killed-before');
p.process.kill('SIGKILL');
await sleep(1000);
check(screen().slice(3).join() === 'off', 'the desktop has forgotten our wish', screen().slice(2));
await sleep(4000);
let then = await seen();
check(then.ours === 0 && then.hash === player('a'), 'nothing of ours is seen any more, the film is still open', then);
await sleep(3000);
check((await seen()).time - then.time > 2, 'and it goes on', (await seen()).time);
await screenshot('killed-after');
await app.ask(`location.hash = '#/'`);
check(await app.ends(10000), 'out of the player, the page is loaded again');
await sleep(4000);
await screenshot('killed-clean');

console.log('\n--- a new run of our program, and a goodbye');
p = new Program();
await until('found', () => p.lines.includes('found'));
check(await p.ask('ours') === 'ours Ok(true)', 'it sees that the Stremio of the one before is still open');
process.kill(Program.stremio);
await until('it closes', async () => await p.ask('ours') === 'ours Ok(false)');
check(true, 'and that it is closed');
await p.ask('start');
await p.event('attached');
await until('Stremio has drawn its page', () => p.eval('document.querySelectorAll("#app a").length > 5'));
await open(p, player('b'));
await until('it plays', async () => (await p.state())?.time > 1000);
await p.eval(`window.__wt.panel({ mode: 'idle', name: 'Ana' })`);
await p.eval(app.spy);
from = Date.now();
await p.ask('release');
await p.event('detached false', from);
check(await app.ends(3000), 'the page is loaded again');
await sleep(5000);
check(!p.events.some(e => e.at > from && e.text === 'attached'), 'without us');
check(await p.ask('ours') === 'ours Ok(true)', 'Stremio stays open');
await screenshot('released'); // to be looked at: the film, without our button
done();
