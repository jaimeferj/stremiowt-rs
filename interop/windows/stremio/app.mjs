#!/usr/bin/env -S node --no-warnings
// See ../app.sh.
import { spawn, spawnSync } from 'node:child_process';
import { appendFileSync, copyFileSync, existsSync, mkdirSync, openSync, readFileSync, readdirSync, writeFileSync } from 'node:fs';

const BUILT = process.cwd() + '/target/windows/x86_64-pc-windows-gnu/debug';
const HOME = process.env.HOME + '/.wine/drive_c/users/dev', LOCAL = HOME + '/AppData/Local', ROAMING = HOME + '/AppData/Roaming';
const PROGRAM = LOCAL + '/Programs/stremiowt-rs/stremiowt-rs.exe', DATA = LOCAL + '/stremiowt-rs', LOG = DATA + '/stremiowt-rs.log', BEA = process.env.HOME + '/.wine/drive_c/bea';
const MENU = ROAMING + '/Microsoft/Windows/Start Menu/Programs/Watch Together (stremiowt-rs).lnk';
const LIST = 'HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\stremiowt-rs';

let wrong = 0;
const check = (good, what, seen = '') => { if (!good) wrong++; console.log(good ? 'ok  ' : 'FAIL', what, good ? '' : seen); };
const sleep = ms => new Promise(r => setTimeout(r, ms));
async function until(what, test, ms = 90000) {
  for (const end = Date.now() + ms; Date.now() < end; await sleep(200)) { const x = await test(); if (x) return x; }
  screenshot('stuck');
  if (existsSync('/tmp/bea')) console.log('the friend said:', readFileSync('/tmp/bea', 'utf8'));
  throw new Error(`timed out: ${what}\n${existsSync(LOG) ? readFileSync(LOG, 'utf8') : 'no log'}`);
}
const screenshot = name => spawnSync('import', ['-window', 'root', `/out/${name}.png`]);
const xdotool = (...args) => spawnSync('xdotool', args.map(String)).stdout.toString().trim();
const dos = file => file.replace(process.env.HOME + '/.wine/drive_c', 'C:').replace(/^\//, 'Z:/').replaceAll('/', '\\');
// Through `cmd`, because of Wine: if a program's threads end just when `main` returns 1, Linux can see their 0 instead. Ours did it
// in 1 of 10 cases, and ten lines that do nothing else in 146 of 150. What runs inside Windows saw the 1 every time.
function wine(args, env = {}) {
  const { status, stdout, stderr } = spawnSync('wine', ['cmd', '/c', ...args], { env: { ...process.env, ...env }, stdio: ['ignore', 'pipe', 'pipe'], timeout: 120000 });
  return { status, out: stdout.toString().replaceAll('\r', ''), err: stderr.toString().replaceAll('\r', '') };
}
const types = (...args) => wine([dos(PROGRAM), ...args]);
const status = () => { try { return JSON.parse(types('status', '--json').out); } catch { return {}; } };
const running = () => wine(['tasklist']).out.split('\n').filter(line => line.startsWith('stremiowt-rs.exe')).length;
const files = dir => existsSync(dir) ? readdirSync(dir).sort() : [];
async function start_from_the_menu() {
  // It would hold on to our pipes for as long as it runs.
  spawnSync('wine', ['start', '/unix', MENU], { stdio: 'ignore', timeout: 120000 });
  return until('Stremio is open', () => { const now = status(); return now.stremio === 'open' && now; }, 120000);
}
async function has_ended(how) {
  await until('its end', () => !running(), 20000);
  check(!existsSync(DATA + '/stremiowt-rs.pipe'), `${how}: it cleaned up`);
  check(/over: Ok/.test(readFileSync(LOG, 'utf8').split('\n').slice(-5).join('\n')), `${how}: it ended in order`, readFileSync(LOG, 'utf8').slice(-600));
}

// What the original and the person have there.
mkdirSync(LOCAL + '/StremioWT', { recursive: true });
writeFileSync(LOCAL + '/StremioWT/config.json', '{"telemetry":false}');

console.log('--- installed');
mkdirSync(HOME + '/Downloads', { recursive: true });
const download = HOME + '/Downloads/stremiowt-rs.exe';
copyFileSync(BUILT + '/stremiowt-rs.exe', download);
let said = wine([dos(download), 'install']);
console.log(said.out + said.err);
check(said.status === 0 && existsSync(PROGRAM) && existsSync(MENU), 'the program and its menu entry are there');
check(wine(['reg', 'query', LIST]).out.includes('Watch Together'), 'and it is in the list of installed apps');
check(types('--version').out.startsWith('stremiowt-rs '), 'it prints in a terminal');
check(types('status').status === 1, 'nothing runs yet');

console.log('--- a room');
mkdirSync(DATA, { recursive: true });
copyFileSync(BUILT + '/examples/fake-cloudflared.exe', DATA + '/cloudflared.exe');
writeFileSync(DATA + '/behave', 'good');
await start_from_the_menu();
check(running() === 1, 'one program runs');
screenshot('app-1-started');
said = types('host', '--name', 'Ana');
check(said.status === 0, 'host', said.out + said.err);
let now = await until('the invite', () => { const now = status(); return now.invite && now; });
check(now.host && now.people.length === 1, 'the host is in the room', JSON.stringify(now));
// The panel and the icon's menu show a call only if this is not null.
said = types('call', 'on');
check(now.call === null && said.status === 1 && said.err.includes('stremiowt-rs-call'), 'nothing of calls: their program is not there', said.out + said.err);
const { r } = JSON.parse(Buffer.from(now.invite.slice(3), 'base64url'));
const invite = 'WT-' + Buffer.from(JSON.stringify({ s: 'http://10.77.0.1:8787', r })).toString('base64url');
// Wine sets these folders itself for a program that Linux starts.
mkdirSync(BEA, { recursive: true });
writeFileSync(BEA + '/join.cmd', `@set LOCALAPPDATA=C:\\bea\r\n@set APPDATA=C:\\bea\r\n@"Z:${(BUILT + '/examples/without-stremio.exe').replaceAll('/', '\\')}" join ${invite} --name Bea\r\n`);
const friend = spawn('wine', ['cmd', '/c', 'C:\\bea\\join.cmd'], { stdio: ['pipe', openSync('/tmp/bea', 'w'), openSync('/tmp/bea', 'a')] });
now = await until('a friend', () => { const now = status(); return now.people?.length === 2 && now; });
check(true, 'a friend joined: ' + JSON.stringify(now.people));
said = types('controls', 'on');
check(said.status === 0 && status().controls, 'controls on', said.out + said.err);
said = types('status');
console.log(said.out);
screenshot('app-2-room');

console.log('--- the friend is the host for a while');
const clicks = msg => friend.stdin.write(JSON.stringify({ type: 'panel', ...msg }) + '\n');
await until('a friend who can be the host', () => status().canHost?.join() === 'Bea');
said = types('pass', 'Bea');
check(said.status === 0, 'pass Bea', said.out + said.err);
now = await until('her yes', () => { clicks({ action: 'answer-host', yes: true }); const now = status(); return now.host === false && now; });
check(now.hostName === 'Bea' && now.controls && now.invite, 'Bea is the host, and the room stays here', JSON.stringify(now));
said = types('controls', 'off');
check(said.status === 1 && status().controls, 'only she decides about the controls', said.out + said.err);
screenshot('app-2-friend-is-host');
clicks({ action: 'pass-host', to: 'Ana' });
await until('her question', () => status().asksMe);
await sleep(1000);
screenshot('app-2-question');
said = types('accept');
check(said.status === 0, 'accept', said.out + said.err);
now = await until('the role is back', () => { const now = status(); return now.host && now; });
check(now.hostName === 'Ana' && now.controls && now.people.length === 2, 'and back, with everyone still there', JSON.stringify(now));

said = types('leave');
check(said.status === 0 && status().place === 'start', 'leave', said.out + said.err);
wine(['taskkill', '/F', '/IM', 'without-stremio.exe']);
friend.kill();

console.log('--- its icon');
screenshot('app-3-icon');
// Without a taskbar, Wine puts the icons in a small window. Ours came first, before Stremio's.
const visible = () => xdotool('search', '--onlyvisible', '--name', '.*').split('\n')
  .map(id => Object.fromEntries(xdotool('getwindowgeometry', '--shell', id).split('\n').map(line => line.split('='))));
// The last line before "Quit", or `above` lines higher.
async function before_quit(picture, above = 0) {
  xdotool('mousemove', 13, 39, 'click', 3);
  const menu = await until('the menu', () => visible().find(w => w.X === '13' && w.Y === '39'), 10000);
  await sleep(500);
  screenshot(picture);
  xdotool('mousemove', 60, 39 + Number(menu.HEIGHT) - 36 - 18 * above, 'click', 1);
}
const always_tunnel = () => { try { return JSON.parse(readFileSync(DATA + '/settings.json', 'utf8')).alwaysTunnel; } catch { return undefined; } };
await before_quit('app-3-menu-tick');
check(await until('the tick', () => always_tunnel() === true), 'its menu turns "always use the tunnel" on');
await before_quit('app-3-menu-ticked');
check(await until('no tick', () => always_tunnel() === false), 'and off again');
await before_quit('app-3-menu', 1);
check(await until('a room from the menu', () => status().people?.length === 1), 'its menu opens a room');
await before_quit('app-3-menu-room');
check(await until('the start', () => status().place === 'start'), 'and leaves it');

console.log('--- a newer version, while the old one runs');
appendFileSync(download, 'newer');
said = wine([dos(download), 'install']);
console.log(said.out + said.err);
check(said.status === 0 && readFileSync(PROGRAM).equals(readFileSync(download)), 'it is in its place');
check(status().running, 'and the old one still answers');

console.log('--- every way to end');
check(types('quit').status === 0, 'quit');
await has_ended('quit');
await start_from_the_menu();
wine(['taskkill', '/IM', 'stremiowt-rs.exe']);
await has_ended('taskkill');
await start_from_the_menu();
wine(['wineboot', '--end-session']);
await has_ended('the end of the session');

console.log('--- removed');
await start_from_the_menu();
said = types('uninstall', '--yes');
check(said.status === 1 && existsSync(PROGRAM), 'not while it runs', `ended with ${said.status}: ${said.out}${said.err}`);
types('quit');
await has_ended('quit');
writeFileSync(DATA + '/settings.json', '{"name":"Ana"}');
const command = /UninstallString\s+REG_SZ\s+"(.*?)" (.*)/.exec(wine(['reg', 'query', LIST, '/v', 'UninstallString']).out);
const removing = spawn('wine', [command[1], ...command[2].trim().split(' ')], { stdio: 'ignore' });
const gone = new Promise(end => removing.on('exit', end));
const box = await until('its question', () => xdotool('search', '--onlyvisible', '--name', 'Watch Together').split('\n')[0], 30000);
await sleep(1000);
screenshot('app-4-question');
check(existsSync(PROGRAM), 'it asks first');
xdotool('windowfocus', '--sync', box, 'key', 'alt+y');
check(await Promise.race([gone, sleep(30000)]) === 0, 'and ends well after a yes');
await until('the program is gone', () => !existsSync(PROGRAM), 20000);
check(!existsSync(LOCAL + '/Programs/stremiowt-rs') || !files(LOCAL + '/Programs/stremiowt-rs').length, 'nothing is left where it was', files(LOCAL + '/Programs/stremiowt-rs').join());
check(!existsSync(MENU) && wine(['reg', 'query', LIST]).status !== 0, 'nor in the menu and the list');
check(files(DATA).join() === 'args,behave,running,settings.json', 'the settings stay, and what we do not know', files(DATA).join());
check(readFileSync(LOCAL + '/StremioWT/config.json', 'utf8') === '{"telemetry":false}' && files(LOCAL + '/StremioWT').length === 1, "the original's folder is as it was");

console.log(wrong ? `${wrong} wrong` : 'all good');
process.exit(wrong ? 1 : 0);
