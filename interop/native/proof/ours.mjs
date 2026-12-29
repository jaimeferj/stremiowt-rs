// A computer of ../proof.sh with our program and the real Stremio, in the sandbox of ../run.sh. Takes orders on stdin and answers on
// stdout, one JSON object per line. Whatever a person does, it does with a real mouse and real keys.
import { spawn } from 'node:child_process';
import { copyFileSync, existsSync, readFileSync, readdirSync, readlinkSync, rmSync, writeFileSync } from 'node:fs';
import { basename } from 'node:path';
import readline from 'node:readline';
import { FOLDER, TUNNEL, attached, command, env, findPage, memory, panel, prepare, press, run, status } from '../program.mjs';
import { WINDOWS, app, closeWindow, keys, player, screenshot, sleep, until } from '../stremio.mjs';
import { proxy, serve } from './net.mjs';

const [name] = process.argv.slice(2);
const tell = msg => console.log(JSON.stringify(msg));
// What the player does, from mpv itself, and not from our script in the page.
const WATCH = `(() => {
  const rows = [], note = (what, value) => rows.push([Date.now(), what, value]);
  // The player's own key for the next episode changes the address without an event.
  let hash;
  setInterval(() => location.hash === hash || note('hash', hash = location.hash), 20);
  const hook = setInterval(() => {
    const link = window.chrome?.webview;
    if (!link) return;
    clearInterval(hook);
    link.addEventListener('message', e => { try {
      const [event, about] = (typeof e.data === 'string' ? JSON.parse(e.data) : e.data).args;
      if (event === 'mpv-prop-change' && window.__watch.test(about.name)) note(about.name, about.data);
      if (event === 'mpv-event-ended') note('ended', about);
    } catch {} });
  }, 10);
  window.__watch = /^(time-pos|pause|path|duration|paused-for-cache|seeking|speed)$/;
  setInterval(() => rows.length && (${app.tell})(JSON.stringify(rows.splice(0))), 200);
})();`;
app.told = text => tell({ rows: JSON.parse(text) });
// The tunnel only notes where the relay is.
prepare('#!/bin/sh\necho "$@" >"${0%/*}/tunnel"\necho "|  https://quiet-fake-name.trycloudflare.com  |" >&2\nexec sleep 100000\n', app.spy + ';' + WATCH);
// The name for the room: the one of the account, and on Windows, where that is always the same, the one in the settings.
if (WINDOWS) writeFileSync(FOLDER + '/settings.json', JSON.stringify({ name }));
else Object.assign(env, { USER: name, LOGNAME: name });

// The container takes the program's log with it.
if (WINDOWS) process.on('exit', () => { try { copyFileSync(FOLDER + '/stremiowt-rs.log', '/out/stremiowt-rs.log'); } catch {} });

let ours = null, alone = null, killed = false;
// An order for mpv, as the page gives them.
const mpv = (...order) => app.ask(`window.chrome.webview.postMessage(${JSON.stringify(JSON.stringify({ id: 9000, type: 6, object: 'transport', method: 'onEvent', args: ['mpv-command', order] }))}) ?? 1`);
// This computer has no sound, and without it mpv ends every film with an error, and Stremio stays there. This output only keeps the time.
const silent = () => WINDOWS || mpv('set', 'ao', 'null');
// The programs of this computer that belong to a film, each with the time of a processor it has used, in ms, and its memory, in MB.
function programs() {
  const all = [];
  for (const pid of readdirSync('/proc').filter(name => /^\d+$/.test(name))) {
    let name;
    try {
      name = basename(readlinkSync(`/proc/${pid}/exe`));
      if (name === 'node') name = /server\.js/.test(readFileSync(`/proc/${pid}/cmdline`, 'utf8')) ? "Stremio's server" : '';
      if (!/^(stremio|WebKit|gnome-shell)|Stremio/.test(name)) continue;
      const stat = readFileSync(`/proc/${pid}/stat`, 'utf8').replace(/.*\) /, '').split(' ');
      all.push({ id: `${pid} since ${stat[19]}`, name, cpu: (+stat[11] + +stat[12]) * 10, rss: memory(pid, 'Rss'), pss: memory(pid, 'Pss') });
    } catch (e) { if (!['ENOENT', 'ESRCH'].includes(e.code)) throw e; } // these two: it has just ended
  }
  return all;
}
const does = {
  // The network first: only a guest needs the proxy.
  async start({ args = [], address, file, streams }) {
    if (address) {
      env.http_proxy = 'http://127.0.0.1:' + await proxy(address, file, streams, (way, text) => tell({ at: Date.now(), log: `${name} relay ${way}`, text }));
      // On Windows Stremio's player inherits it, and the film is on this computer.
      env.no_proxy = 'localhost,127.0.0.1';
    }
    ours = run(...args);
    ours.ended.then(() => tell({ ended: killed ? 0 : ours.code, text: ours.text }));
    await until('the program answers', async () => ours.code !== undefined || (await status()).running);
    await attached();
    await findPage();
    await silent();
    if (!await panel()) await press('#wt-fab');
  },
  // Stremio as it is without us, to compare with.
  async alone() {
    alone = spawn('flatpak', ['run', 'com.stremio.Stremio'], { env: { ...env, WT_ALONE: '1' }, stdio: 'ignore' });
    await until('Stremio has drawn its page', () => app.ask(`document.querySelectorAll('#app a').length > 5`), 60000);
    if (await app.ask('!!window.__wt')) throw new Error('our script is in this page');
    await silent();
  },
  // As in a crash: it can do nothing more.
  async die() { killed = true; ours.process.kill('SIGKILL'); await ours.ended; },
  // Our relay, for the others.
  async serve({ file }) {
    const [, port] = await until('the tunnel', () => existsSync(TUNNEL) && /:(\d+)/.exec(readFileSync(TUNNEL, 'utf8')));
    await serve(+port, file);
    return +port;
  },
  status,
  ask: ({ js }) => app.ask(js),
  async open_panel() { if (!await panel()) await press('#wt-fab'); await until('the panel', panel); },
  // On a busy laptop a click can get lost.
  async close_panel() {
    for (let left = 3; await panel(); ) {
      await press('#wt-fab');
      try { await until('no panel', async () => !await panel(), 5000); } catch (e) { if (!--left) throw e; tell({ rows: [[Date.now(), 'the panel is still open, once more', left]] }); }
    }
  },
  press: ({ selector, text }) => press(selector, text),
  // The film goes on somewhere else, and our script does not see it: it only looks at what sets a property.
  shift: ({ by }) => mpv('seek', String(by / 1000), 'relative+exact'),
  keys: ({ names, held }) => keys(names, held),
  open: ({ film }) => app.ask(`location.hash = ${JSON.stringify(player(film))}`),
  screenshot: ({ as }) => screenshot(as),
  uses: () => ({ at: Date.now(), programs: programs() }),
  // The app does not pass these counts on, and our script keeps a speed of ours to itself, but mpv can write them down.
  async frames() {
    const file = process.env.T + '/frames', counts = ['estimated-frame-number', 'frame-drop-count', 'decoder-frame-drop-count', 'vo-delayed-frame-count', 'speed', 'hwdec-current'];
    rmSync(file, { force: true });
    const order = ['expand-properties', 'run', '/bin/sh', '-c', 'echo "$1" >"$0.part" && mv "$0.part" "$0"', file, counts.map(name => '${' + name + '}').join(' ')];
    await mpv(...order);
    await until('the counts of mpv', () => existsSync(file));
    const [shown, late, undecoded, delayed, speed, decoder] = readFileSync(file, 'utf8').trim().split(' ');
    return { shown: +shown, late: +late, undecoded: +undecoded, delayed: +delayed, speed: +speed, decoder };
  },
};
tell({ ready: true });
for await (const line of readline.createInterface({ input: process.stdin })) {
  const { id, order, ...rest } = JSON.parse(line);
  try { tell({ id, answer: await does[order](rest) ?? null }); } catch (e) { tell({ id, error: e.message }); }
}
// Whatever does not end now is a fault: `until` throws.
if (ours && ours.code === undefined) { await command('quit'); await until('our program ends', () => ours.code !== undefined, 10000); }
if (alone) { await closeWindow(); await until('Stremio ends well', () => alone.exitCode === 0, 10000); }
process.exit(0);
