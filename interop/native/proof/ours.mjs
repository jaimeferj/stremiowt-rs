// A computer of ../proof.sh with our program and the real Stremio, in the sandbox of ../run.sh. Takes orders on stdin and answers on
// stdout, one JSON object per line. Whatever a person does, it does with a real mouse and real keys.
import { existsSync, readFileSync, readdirSync, writeFileSync } from 'node:fs';
import readline from 'node:readline';
import { FOLDER, TUNNEL, attached, command, env, findPage, memory, panel, prepare, press, run, says, status } from '../program.mjs';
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
  window.__watch = /^(time-pos|pause|duration|paused-for-cache|seeking)$/;
  setInterval(() => rows.length && (${app.tell})(JSON.stringify(rows.splice(0))), 200);
})();`;
app.told = text => tell({ rows: JSON.parse(text) });
// The tunnel only notes where the relay is.
prepare('#!/bin/sh\necho "$@" >"${0%/*}/tunnel"\necho "|  https://quiet-fake-name.trycloudflare.com  |" >&2\nexec sleep 100000\n', app.spy + ';' + WATCH);
// The name for the room: the one of the account, and on Windows, where that is always the same, the one in the settings.
if (WINDOWS) writeFileSync(FOLDER + '/settings.json', JSON.stringify({ name }));
else Object.assign(env, { USER: name, LOGNAME: name });

let ours = null;
const ticks = pid => readFileSync(`/proc/${pid}/stat`, 'utf8').replace(/.*\) /, '').split(' ').slice(11, 13).reduce((a, b) => a + +b, 0);
const does = {
  // The network first: only a guest needs the proxy.
  async start({ args = [], address, file }) {
    if (address) env.http_proxy = 'http://127.0.0.1:' + await proxy(address, file, (way, text) => tell({ at: Date.now(), log: `${name} relay ${way}`, text }));
    ours = run(...args);
    ours.ended.then(() => tell({ ended: ours.code, text: ours.text }));
    await until('the program answers', async () => ours.code !== undefined || (await status()).running);
    await attached();
    await findPage();
    if (!await panel()) await press('#wt-fab');
  },
  // Our relay, for the others.
  async serve({ file }) {
    const [, port] = await until('the tunnel', () => existsSync(TUNNEL) && /:(\d+)/.exec(readFileSync(TUNNEL, 'utf8')));
    await serve(+port, file);
    return +port;
  },
  status,
  command: ({ args }) => command(...args),
  ask: ({ js }) => app.ask(js),
  attached,
  panel,
  async open_panel() { if (!await panel()) await press('#wt-fab'); await until('the panel', panel); },
  async close_panel() { if (await panel()) await press('#wt-fab'); await until('no panel', async () => !await panel()); },
  press: ({ selector, text }) => press(selector, text),
  says: ({ text }) => says(text),
  keys: ({ names, held }) => keys(names, held),
  open: ({ film }) => app.ask(`location.hash = ${JSON.stringify(player(film))}`),
  screenshot: ({ as }) => screenshot(as),
  closeWindow,
  uses: () => ({ at: Date.now(), cpu: ticks(ours.process.pid) * 10, rss: memory(ours.process.pid, 'Rss'), threads: readdirSync(`/proc/${ours.process.pid}/task`).length }),
  log: () => readFileSync(`${FOLDER}/stremiowt-rs.log`, 'utf8'),
};
tell({ ready: true });
for await (const line of readline.createInterface({ input: process.stdin })) {
  const { id, order, ...rest } = JSON.parse(line);
  try { tell({ id, answer: await does[order](rest) ?? null }); } catch (e) { tell({ id, error: e.message }); }
}
if (ours && ours.code === undefined) { await command('quit'); await Promise.race([ours.ended, sleep(10000)]); }
process.exit(0);
