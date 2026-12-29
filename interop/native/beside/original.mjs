// The original and ours on one computer, each with a room, a Stremio and a film: see original.sh.
import { execFile } from 'node:child_process';
import { chmodSync, existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { networkInterfaces } from 'node:os';
import { app, check, closeWindow, done, sleep, until } from '../stremio.mjs';
import { FILM, HERE, Program, T, askedByOthers, closeAll, forget, play, portIn, service, viewer } from './lib.mjs';

// The rule for all that runs the original's code: docs/INTEROP.md. The way out that Stremio's page has is not one that the original knows.
const outside = Object.keys(networkInterfaces()).filter(name => name !== 'lo');
if (outside.length || existsSync('/run/systemd/resolve')) {
  console.log('refusing: the original could reach the Internet from here', outside.join(' '));
  process.exit(2);
}

const DATA = `${T}/app-data`, FOLDER = `${DATA}/stremiowt-rs`, ORIGINAL = `${T}/original`;
for (const folder of [DATA, `${T}/original-data`]) rmSync(folder, { recursive: true, force: true });
mkdirSync(FOLDER, { recursive: true });
writeFileSync(`${T}/spy.js`, app.spy);
// The tunnel: says an address, like the real one, and writes down where it leads.
writeFileSync(`${FOLDER}/cloudflared`, '#!/bin/sh\necho "$*" >"${0%/*}/tunnel"\necho "|  https://quiet-fake-name.trycloudflare.com  |" >&2\nexec sleep 1000\n');
chmodSync(`${FOLDER}/cloudflared`, 0o700);

// Ours. Through a pipe, as from a shell: see ../app.mjs.
const PIPE = ['-c', 'exec "$0" "$@" > >(cat) 2>&1 63>&-', `${T}/stremiowt-rs`];
const env = { LANG: 'en_US.UTF-8', LC_ALL: '', LANGUAGE: 'en', XDG_DATA_HOME: DATA, PATH: `${HERE}/stand-in:${process.env.PATH}`, WHO: 'ours',
  RUST_LOG: 'debug', NODE_OPTIONS: `--require=${HERE}/spy.cjs --require=${HERE}/beside/preload.cjs` }; // debug: Stremio prints its server's port
const command = (...args) => new Promise(end => execFile('bash', [...PIPE, ...args], { env: { ...process.env, ...env } }, (_, said) => end(said.trim())));
const status = async () => JSON.parse(await command('status', '--json'));

// The original, which finds a page at its usual port and so starts no Stremio. Everybody has a computer of their own, as far as it can tell.
let people = 0;
function original(...args) {
  const name = `original-${++people}`, data = `${T}/original-data/${name}`;
  mkdirSync(`${data}/StremioWT`, { recursive: true });
  // It reports to its author from the first start, unless this is there.
  writeFileSync(`${data}/StremioWT/config.json`, JSON.stringify({ telemetry: false, stremioPath: `${ORIGINAL}/never-started` }));
  return new Program(name, `${ORIGINAL}/StremioWT`, args, { XDG_DATA_HOME: data, DOTNET_BUNDLE_EXTRACT_BASE_DIR: `${ORIGINAL}/net`, NODE_OPTIONS: '',
    http_proxy: 'http://127.0.0.1:3128', no_proxy: '127.0.0.1' });
}
// The invite as somebody in the same house would get it.
function atHome(invite, port) {
  const { r } = JSON.parse(Buffer.from(invite.replace(/^WT-/, ''), 'base64url'));
  return 'WT-' + Buffer.from(JSON.stringify({ s: `http://192.168.7.1:${port}`, r })).toString('base64url');
}

const alive = (...programs) => programs.every(program => !program.gone);
// Nobody was out for a moment either: the original says so when it has to connect again. Everybody has just been told who is there.
const stayed = guests => until('everybody knows of everybody', () => alive(...guests) && guests.every(({ text }) =>
  !text.includes('Connexion au salon perdue') && text.match(/^MEMBRES .+/gm)?.at(-1).split(', ').length === guests.length + 1), 5000).catch(() => false);
function undisturbed({ good, bad }) {
  check(good > 20 && !bad, 'who watched through 11470 noticed nothing', `${good} answers, ${bad} failures`);
  check(!askedByOthers().length, 'and nobody else asked the service for anything', askedByOthers().slice(0, 3));
}
async function seconds() {
  const [, minutes, seconds] = /00:(\d\d):(\d\d)/.exec(await app.ask('document.body.innerText.slice(0, 200)')) ?? [];
  return minutes ? minutes * 60 + +seconds : -1;
}
async function goesOn(what) {
  const from = await seconds();
  await sleep(3000);
  const to = await seconds();
  check(from > 0 && to > from, what, `${from} s, then ${to} s`);
}

// A room of the original, and people who come into it.
async function theirRoom() {
  const host = original('--test-host', '--lan');
  await until('their invite', () => /INVITE (WT-[\w-]+)/.test(host.text) || host.gone);
  const invite = /INVITE (WT-[\w-]+)/.exec(host.text)[1];
  const port = +new URL(JSON.parse(Buffer.from(invite.slice(3), 'base64url')).s).port;
  const guests = [];
  return { host, port, guests, async somebodyJoins(what) {
    await sleep(1000); // the host says hello to everybody who comes, but the original drops a message within 0.7 s of the last one
    const guest = original('--test-join', atHome(invite, port));
    guests.push(guest);
    check(await until('hello', () => guest.text.includes('CHAT Hote-Linux : hello from Linux'), 60000).catch(() => false), what);
  } };
}
// Ours, with a film in it.
async function ourRoom() {
  rmSync(`${T}/stremio.log`, { force: true });
  const host = new Program('ours', 'bash', [...PIPE, 'host', '--name', 'Ana'], env);
  await until('our room', async () => !host.gone && (await status()).place === 'room', 60000);
  await until('our Stremio', async () => (await status()).stremio === 'open' && await app.ask(`!!document.querySelector('#wt-fab')`), 60000);
  const port = +/:(\d+)/.exec(await until('the tunnel', () => existsSync(`${FOLDER}/tunnel`) && readFileSync(`${FOLDER}/tunnel`, 'utf8')))[1];
  const streaming = await until('its streaming server', () => portIn(readFileSync(`${T}/stremio.log`, 'utf8')));
  await app.ask(`location.hash = ${JSON.stringify(play(FILM))}`);
  check(await until('the film', async () => await seconds() > 0).catch(() => false), 'a film plays in ours');
  const guests = [];
  return { host, port, streaming, guests, async somebodyJoins(what) {
    const guest = original('--test-join', atHome((await status()).invite, port));
    guests.push(guest);
    check(await until('two people', () => guest.text.includes('Ana'), 60000).catch(() => false) && (await status()).people.length === guests.length + 1, what, (await status()).people);
  } };
}
async function closeOurs() {
  await closeWindow();
  await until('Stremio is closed', async () => (await status()).stremio === 'closed');
  await command('quit');
}

const page = new Program('page', 'python3', ['-I', `${ORIGINAL}/page.py`], {});
const lan = new Program('lan', 'python3', ['-I', `${ORIGINAL}/lan.py`], {});
await sleep(1000);
check(alive(page, lan), 'the page and the network of the original are there');

console.log('\n--- the original has a room and a film, and then ours comes');
{
  const streaming = await service();
  check(streaming.port === '11470', 'the streaming service has 11470');
  const watched = viewer();
  const theirs = await theirRoom();
  check(theirs.port === 8787, 'the original has 8787', theirs.port);
  await theirs.somebodyJoins('somebody is in the room of the original');
  forget();
  const mine = await ourRoom();
  check(mine.port !== 8787, 'ours has another port for its room', mine.port);
  check(mine.streaming !== '11470', 'and another one for its films', mine.streaming);
  await mine.somebodyJoins('somebody with the original joins ours');
  await theirs.somebodyJoins('somebody else joins the original');
  await goesOn('the film in ours goes on');
  await closeOurs();
  await theirs.somebodyJoins('ours is gone, and one more joins the original');
  check(alive(streaming, theirs.host) && await stayed(theirs.guests), 'the service and the room are still there, and nobody was ever out of it');
  undisturbed(await watched());
  for (const program of [...mine.guests, ...theirs.guests, theirs.host, streaming]) await program.close();
}

console.log('\n--- ours has a room and a film, and then the original comes');
{
  const mine = await ourRoom();
  check(mine.port === 8787, 'ours has 8787', mine.port);
  await mine.somebodyJoins('somebody is in our room');
  forget();
  const streaming = await service();
  check(streaming.port === '11470', 'the streaming service gets 11470');
  const watched = viewer();
  const theirs = await theirRoom();
  check(theirs.port !== 8787, 'the original takes another port for its room', theirs.port);
  await theirs.somebodyJoins('somebody joins the original');
  await mine.somebodyJoins('somebody else joins ours');
  await goesOn('the film in ours goes on');
  undisturbed(await watched());
  for (const program of [...theirs.guests, theirs.host, streaming]) await program.close();
  await goesOn('the original is gone, and the film in ours goes on');
  await mine.somebodyJoins('and one more joins ours');
  check(alive(mine.host) && await stayed(mine.guests), 'our room is still there, and nobody was ever out of it');
  await closeOurs();
}
await closeAll();
done();
