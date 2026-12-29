// The program itself with the real app: see app.sh. A real mouse clicks in the panel, and the page is only asked where things are.
import { spawn } from 'node:child_process';
import { chmodSync, existsSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { app, check, click, clipboard, done, screenshot, shell, sleep, until } from './stremio.mjs';

const { T, HERE } = process.env;
const OURS = `${T}/stremiowt-rs`, DATA = `${T}/app-data`, FOLDER = `${DATA}/stremiowt-rs`;
rmSync(DATA, { recursive: true, force: true });
mkdirSync(FOLDER, { recursive: true });
writeFileSync(`${T}/spy.js`, app.spy);
// The tunnel: says an address, like the real one, that leads nowhere. With this file next to it, it never gets that far.
const SLOW = `${FOLDER}/slow`;
writeFileSync(`${FOLDER}/cloudflared`, '#!/bin/sh\n[ -e "${0%/*}/slow" ] && exec sleep 1000\necho "|  https://quiet-fake-name.trycloudflare.com  |" >&2\nexec sleep 1000\n');
chmodSync(`${FOLDER}/cloudflared`, 0o700);

const env = { ...process.env, LANG: 'en_US.UTF-8', LC_ALL: '', LANGUAGE: 'en', XDG_DATA_HOME: DATA, PATH: `${HERE}/stand-in:${process.env.PATH}`,
  NODE_OPTIONS: `--require=${HERE}/spy.cjs` };
function run(...args) {
  // Through a pipe, as from a shell, without the second end that bash keeps in 63. Node would give it a socket, and with that it takes itself for started from the desktop.
  const it = { text: '', process: spawn('bash', ['-c', 'exec "$0" "$@" > >(cat) 2>&1 63>&-', OURS, ...args], { env, stdio: ['ignore', 'pipe', 'pipe'] }) };
  for (const out of [it.process.stdout, it.process.stderr]) out.on('data', data => (it.text += data));
  it.ended = new Promise(end => it.process.on('close', code => { it.code = code ?? -1; end(it); }));
  return it;
}
const command = async (...args) => (await run(...args).ended).text.trim();
const status = async () => JSON.parse(await command('status', '--json'));
const processes = name => readdirSync('/proc').filter(pid => /^\d+$/.test(pid)).filter(pid => {
  try { return readFileSync(`/proc/${pid}/cmdline`, 'utf8').includes(name); } catch { return false; }
});
const memory = (pid, what) => +new RegExp(`^${what}:\\s+(\\d+)`, 'm').exec(readFileSync(`/proc/${pid}/smaps_rollup`, 'utf8'))[1] / 1024;
const hidden = text => text.replace(/WT-[\w-]+/g, 'WT-…');

const panel = () => app.ask(`document.querySelector('#wt-panel')?.innerText ?? ''`);
const says = text => until(`the panel says "${text}"`, async () => (await panel()).includes(text));
let left = 0, top = 0;
async function press(selector, text = '') {
  const at = await until(`${selector} ${text}`, () => app.ask(`(() => {
    const it = [...document.querySelectorAll(${JSON.stringify(selector)})].find(e => e.innerText.includes(${JSON.stringify(text)}) && e.offsetWidth);
    if (!it) return null; it.scrollIntoView({ block: 'center' }); const r = it.getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2]; })()`));
  await click(Math.round(at[0] + left), Math.round(at[1] + top));
}
const attached = () => until('our button is in the page', () => app.ask(`!!document.querySelector('#wt-fab') && document.querySelectorAll('#app a').length > 5`), 60000);

console.log('--- start');
check((await command('status')).includes('not running') && (await status()).running === false, 'nothing is running yet');
let ours = run();
await until('the program answers', async () => (await status()).running || ours.code !== undefined);
await attached();
check((await status()).stremio === 'open' && (await status()).place === 'start', 'Stremio is open, and there is no room');
check(!/stremiowt-rs \d/.test((await run('host', '--lan', '--name').ended).text) , 'a wrong command is not understood');
await app.ask(`(() => { window.addEventListener('mousedown', e => { window.__at = [e.clientX, e.clientY]; }, true); return 1; })()`);
// The first click only wakes the mouse of the shell up. It tells us where the page is on the screen.
await click(300, 700); await sleep(300); await click(300, 700);
[left, top] = await until('the mouse', () => app.ask('window.__at')).then(([x, y]) => [300 - x, 700 - y]);
if (!(await panel())) await press('#wt-fab');
await says('Host a room');
check(await app.ask(`[...document.querySelectorAll('#wt-panel input')].at(-1).placeholder`) === 'Paste or type the code you received (WT-…)', 'the field for the invite speaks of WT-… alone');
console.log(`      ${await command('status')}`.replace(/\n/g, '\n      '));
await screenshot('app-start');

console.log('\n--- giving up while a room opens');
writeFileSync(SLOW, '');
await press('#wt-panel button', 'Host a room');
await until('the tunnel', () => processes('sleep\x001000').length);
await says('Cancel');
check((await status()).place === 'opening', 'the room is still opening, and the panel has a button to give up');
await screenshot('app-opening');
await press('#wt-panel button', 'Cancel');
await until('the start', async () => (await status()).place === 'start');
await until('no tunnel', () => !processes('sleep\x001000').length);
await until('no button to give up', async () => !(await panel()).includes('Cancel'));
check(!(await app.ask(`[...document.querySelectorAll('#wt-panel button')].find(b => b.innerText.includes('Host a room')).disabled`)), 'nothing is left of it, and another room can be opened');
rmSync(SLOW);

console.log('\n--- a room from the panel');
await press('#wt-panel button', 'Host a room');
// It is there a moment later than the room: once the room can hear a friend.
await until('the room and its invite', async () => (await status()).invite, 60000);
let now = await status();
check(now.host && now.controls === false && now.friendsCanJoin === false, 'we are the host, "Host controls" are off, friends cannot get in yet', { ...now, invite: hidden(now.invite) });
await says('Host controls');
console.log('      ' + hidden(await panel()).replace(/\n+/g, ' | '));
await screenshot('app-room');
const gif = await app.ask(`document.body.innerHTML.includes('>GIF<')`);
check(!gif, 'no GIF button');

console.log('\n--- host controls');
const inPanel = () => app.ask(`document.querySelector('#wt-panel input.wt-sw').checked`);
const isOn = on => until(`controls ${on}`, async () => (await status()).controls === on);
check(await inPanel() === false, 'off in the panel too');
await press('#wt-panel input.wt-sw');
await isOn(true);
await until('the panel follows', inPanel);
check((await panel()).includes('On: only you can'), 'on, with the panel, and it says what that means');
await screenshot('app-controls');
console.log('      controls off: ' + await command('controls', 'off'));
await isOn(false);
await until('the panel follows', async () => !await inPanel());
check((await panel()).includes('Off: everyone can'), 'off, with the command, and the panel follows');

console.log('\n--- the invite');
await press('#wt-panel button', 'Copy code');
await sleep(500);
now = await status();
check((await clipboard()).includes(now.invite) && now.invite.startsWith('WT-'), 'the code is in the clipboard, and it is the invite of "status"');

console.log('\n--- what it uses while hosting');
await sleep(5000);
const pid = ours.process.pid;
console.log(`      memory: ${memory(pid, 'Rss').toFixed(1)} MB (Rss), ${memory(pid, 'Pss').toFixed(1)} MB (Pss), ${memory(pid, 'Private_Dirty').toFixed(1)} MB (private)`);
console.log(`      threads: ${readdirSync(`/proc/${pid}/task`).length}`);

console.log('\n--- leaving');
await press('#wt-panel button', 'Quit');
await until('no room', async () => (await status()).place === 'start');
await until('no tunnel', () => !processes('sleep\x001000').length);
check(true, 'the room and its tunnel are gone');
await attached();
if (!(await panel())) await press('#wt-fab');
await says('Host a room');
check(true, 'the page was loaded again, and the panel is back at the start');

console.log('\n--- Stremio is closed in a room, and opened again');
console.log('      host: ' + hidden(await command('host', '--name', 'Ana')).replace(/\n+/g, ' | '));
check((await status()).place === 'room' && (await status()).controls === false, 'a room with the command, "Host controls" off again');
const close = () => shell(`global.get_window_actors().map(a => a.meta_window).filter(w => /stremio/i.test(w.get_wm_class() + w.get_title())).map(w => (w.delete(global.get_current_time()), 1)).length`);
console.log('      windows closed: ' + (await close()).trim());
await until('Stremio is closed', async () => (await status()).stremio === 'closed');
check((await status()).place === 'room', 'the room goes on without it');
console.log('      ' + hidden(await command()).replace(/\n+/g, ' | '));
await until('Stremio is open again', async () => (await status()).stremio === 'open', 60000);
await attached();
if (!(await panel())) await press('#wt-fab');
await says('Ana');
check(true, 'Stremio is open again, with the room in its panel');
await screenshot('app-again');

console.log('\n--- quit in a room');
console.log('      quit: ' + await command('quit'));
await ours.ended;
check(ours.code === 0, 'the program has ended well', ours.code);
check(!processes('sleep\x001000').length, 'the tunnel has ended with it');
await until('the page without us', () => app.ask(`!document.querySelector('#wt-fab') && document.querySelectorAll('#app a').length > 5`), 60000);
check(true, 'Stremio is still open, without our button');
await screenshot('app-ended');
check((await command('status')).includes('not running'), 'nothing is running');
const log = readFileSync(`${FOLDER}/stremiowt-rs.log`, 'utf8');
check(log.includes('panel: host') && !log.includes('WT-') && !log.includes(now.invite.slice(3)), 'no invite in the log');
console.log('\n--- what the program said in its terminal\n' + hidden(ours.text) + '\n--- its log\n' + log);

console.log('\n--- started again, with the Stremio from last time still open');
const windows = async () => +/\d+/.exec(await shell(`global.get_window_actors().map(a => a.meta_window).filter(w => /stremio/i.test(w.get_wm_class() + w.get_title())).length`))[0];
ours = run('host', '--name', 'Bea');
await until('it says so', () => ours.text.includes('from last time'));
await sleep(6000);
now = await status();
check(now.stremio === 'waiting' && now.place === 'start' && await windows() === 1, 'it waits, and opens no second one', now);
console.log('      ' + ours.text.trim().replace(/\n+/g, ' | '));
await close();
await until('the room', async () => (await status()).place === 'room', 60000);
await attached();
check((await status()).people.includes('Bea') && await windows() === 1, 'once that is closed, ours opens by itself, with the room that was asked for');
await command('leave');
await until('no room', async () => (await status()).place === 'start');
await attached();

console.log('\n--- Stremio is closed without a room');
await close();
await ours.ended;
check(ours.code === 0, 'the program ends with it', ours.code);

check(existsSync(`${FOLDER}/settings.json`), 'the settings are kept');
done();
