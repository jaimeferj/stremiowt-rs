// The real crate with the real app, with a film really playing: see film.sh.
import { rmSync } from 'node:fs';
import { Program, app, check, click, clipboard, closeWindow, done, episode, opened, player, screen, screenshot, sleep, until } from './stremio.mjs';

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
const room = { mode: 'room', connected: true, room: 'abc123', host: true, admin: false, members: ['Ana', 'Bruno · Stremio 5'] };
await p.eval(`window.__wt.panel({ mode: 'idle', name: 'Ana', open: true })`);
const buttons = () => p.eval(`[...document.querySelectorAll('#wt-panel button')].map(b => b.textContent.trim()).filter(Boolean)`);
check(await p.eval(`!document.querySelector('#wt-panel [title="stremiowt-rs"]')`), 'no button for a window we do not have');
await p.eval(`window.__wt.panel(${JSON.stringify({ ...room, code: 'K7MQ2X9F' })})`);
check(!/invit/i.test(await buttons()), 'without an address for the invitation, no button for it', await buttons());
const LINK = 'https://example.org/j#WT-secret';
await p.eval(`window.__wt.panel(${JSON.stringify({ ...room, code: 'K7MQ2X9F', link: LINK, notice: 'Friends cannot get in yet' })})`);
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
check(JSON.stringify(told) === '[{"type":"panel","action":"copy-code","done":true}]' && (await clipboard()).includes('K7MQ2X9F'), 'the code is in the clipboard', told);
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
// What the app's player does, from what it tells the page.
const watch = () => p.eval(`(() => { const log = window.__log = []; chrome.webview.addEventListener('message', e => { try {
  const [ev, x] = JSON.parse(e.data).args; if (ev === 'mpv-prop-change' && ['pause', 'time-pos', 'path'].includes(x.name)) log.push([Date.now(), x.name, x.data]); } catch {} }); return 1; })()`);
await until('Stremio has drawn its page', () => p.eval('document.querySelectorAll("#app a").length > 5'));
await watch();
const ACTIONS = ['open', 'play', 'pause', 'seek', 'need-sync'];
// Does something and gives what followed: the messages of the page, and what the player did.
async function act(what, ms = 2500) {
  const before = await p.state(), at = Date.now();
  await p.eval('window.__log.length = 0');
  await what();
  await sleep(ms);
  const log = await p.eval('window.__log.splice(0)'), jumps = [];
  let last = before && [at, before.time / 1000];
  for (const [when, name, v] of log) if (name === 'time-pos') {
    if (last && (v < last[1] - 1 || v > last[1] + (when - last[0]) / 1000 + 1)) jumps.push(Math.round(v));
    last = [when, v];
  }
  return { sent: p.since(at, ACTIONS), jumps, pauses: log.filter(l => l[1] === 'pause').map(l => l[2]), paths: log.filter(l => l[1] === 'path' && l[2]).map(l => l[2].slice(-5)), state: await p.state() };
}
const near = (ms, s) => Math.abs(ms / 1000 - s) < 1;
const go = address => () => p.eval(`location.hash = ${JSON.stringify(address)}`);
let r = await act(go(player('a')), 6000);
check(r.sent.length === 1 && r.sent[0].type === 'open' && r.sent[0].hash === episode('a') && r.sent[0].v5 === player('a'), 'person opens an episode: one message', r.sent.map(m => m.type));
check(r.state && !r.state.paused && r.state.length === 120000 && r.state.time > 2000, 'it plays', r.state?.time);
await screenshot('film');
check(screen().join() === 'on stremiowt-rs: A film is playing (8)', 'the screen stays on', screen());

console.log('\n--- guests act on it');
const film = name => ({ hash: episode(name), v5: player(name) });
const guest = (type, more) => () => p.deliver({ type, from: 'Bruno', ...film('a'), ...more });
async function follows(what, does, wanted, ms) {
  r = await act(does, ms);
  check(!r.sent.length, what + ': nothing goes back to the room', r.sent);
  check(wanted(r), what, { ...r, sent: undefined, state: { paused: r.state?.paused, time: r.state?.time } });
}
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
const now = async () => (await p.state()).time;
await follows('guest pauses', async () => guest('pause', { time: await now() })(), r => r.state.paused && same(r.pauses, [true]) && !r.jumps.length);
await follows('guest plays', async () => guest('play', { time: await now() })(), r => !r.state.paused && same(r.pauses, [false]) && !r.jumps.length);
await follows('guest goes to 60 s', guest('seek', { time: 60000, paused: false }), r => same(r.jumps, [60]) && near(r.state.time, 62.5) && !r.state.paused);
await follows('guest goes back to 20 s', guest('seek', { time: 20000, paused: false }), r => same(r.jumps, [20]) && near(r.state.time, 22.5) && !r.state.paused);
await follows('guest pauses again', async () => guest('pause', { time: await now() })(), r => r.state.paused && !r.jumps.length);
await follows('guest goes to 40 s, paused', guest('seek', { time: 40000, paused: true }), r => r.state.paused && r.state.time === 40000);
await follows('guest plays from there', guest('play', { time: 40000 }), r => !r.state.paused && near(r.state.time, 42.5));
await follows('the room is 1 s ahead', async () => guest('sync', { time: await now() + 1000, paused: false })(), r => !r.jumps.length && !r.pauses.length);
await follows('the room is 6 s ahead', async () => guest('sync', { time: await now() + 6000, paused: false })(), r => r.jumps.length === 1 && !r.pauses.length);
await follows('somebody is still loading', () => p.deliver({ type: 'wait', names: ['Bruno'] }), r => r.state.paused && same(r.pauses, [true]));
await follows('all are ready', async () => p.deliver({ type: 'go', time: await now(), paused: false, exact: true, hash: episode('a') }), r => !r.state.paused && same(r.pauses, [false]) && !r.jumps.length);
r = await act(() => p.deliver({ type: 'open', from: 'Bruno', ...film('b') }), 7000);
check(same(r.sent.map(m => m.type), ['need-sync']) && same(r.paths, ['b.mp4']) && r.state.hash === episode('b') && !r.state.paused,
  'guest opens another episode: it plays, the room is asked where it is, no "open" goes back', { sent: r.sent.map(m => m.type), paths: r.paths, state: r.state?.time });
await follows('and all start together', () => p.deliver({ type: 'go', time: 0, paused: false, exact: true, hash: episode('b') }), r => !r.state.paused && near(r.state.time, 2.5));
await screenshot('guest-opened');

console.log('\n--- the person acts on it');
const key = (key, code = key, shiftKey = false) => () => p.key(key, code, shiftKey);
async function tells(what, does, type, wanted, ms) {
  r = await act(does, ms);
  check(r.sent.length === 1 && r.sent[0].type === type && wanted(r), `${what}: one "${type}"`, { sent: r.sent.map(m => [m.type, m.time]), state: { paused: r.state?.paused, time: r.state?.time } });
}
await tells('space', key(' ', 'Space'), 'pause', r => r.state.paused);
await tells('space', key(' ', 'Space'), 'play', r => !r.state.paused);
await tells('right', key('ArrowRight'), 'seek', r => r.jumps.length === 1 && near(r.sent[0].time, r.jumps[0]));
await tells('left', key('ArrowLeft'), 'seek', r => r.jumps.length === 1 && near(r.sent[0].time, r.jumps[0]));
check(screen().length === 1, 'the screen has stayed on all the time', screen());
await go('#/')();
await sleep(2000);
await tells('the other episode', go(player('a')), 'open', r => r.sent[0].hash === episode('a') && r.state?.hash === episode('a'), 6000);
// What it plays may be told twice, because our script asks again: see mpv-observe-prop in inject.js.
await tells('"next episode" in the player', key('N', 'KeyN', true), 'open', r => r.sent[0].hash === episode('b') && r.paths.length && r.paths.every(path => path === 'b.mp4') && r.state?.hash === episode('b'), 6000);

console.log('\n--- only the host may act');
await p.deliver({ type: 'status', ...room, host: false, admin: true });
r = await act(key(' ', 'Space'));
check(same(r.sent.map(m => m.type), ['need-sync']), 'space of a guest who may not: only asks where the room is', r.sent.map(m => m.type));
await p.deliver({ type: 'sync', force: true, ...film('b'), time: await now(), paused: false });
await sleep(500);
check(!(await p.state()).paused, 'and the room puts it right');
await p.deliver({ type: 'status', ...room });

console.log('\n--- leaving a room, with the film open');
await guest('seek', { ...film('b'), time: 60000, paused: false })();
await sleep(3000);
from = Date.now();
p.say('reload');
await p.event('attached', from);
await until('Stremio opens the film again', () => p.state());
await sleep(1000);
r = await p.state();
check(r.hash === episode('b') && r.time > 55000 && r.time < 70000, 'the page is new, and Stremio itself goes on with the film', r.time);
const after = p.since(from, ACTIONS).map(m => m.type);
check(after.length && after.every(type => type === 'need-sync'), 'and nobody is told that somebody chose it', after);
await screenshot('after-reload');

console.log('\n--- the person closes the window, and Stremio is opened again');
check(screen().length === 1, 'the screen is still kept on', screen());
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
await go(player('a'))();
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
await go(player('b'))();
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
