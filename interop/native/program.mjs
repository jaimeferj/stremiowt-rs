// The program itself with the real app, for app.mjs and proof/ours.mjs: its commands, and a real mouse in its panel.
import { spawn } from 'node:child_process';
import { chmodSync, copyFileSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { STAND_IN, WINDOWS, app, click, sleep, until } from './stremio.mjs';

const { T, HERE } = process.env;
const OURS = `${T}/stremiowt-rs`, DATA = WINDOWS ? `${process.env.HOME}/.wine/drive_c/users/dev/AppData/Local` : `${T}/app-data`;
export const FOLDER = `${DATA}/stremiowt-rs`;
// What the script in the place of cloudflared was started with. On Windows that is a program: crates/wt-invite/examples/fake-cloudflared.rs.
export const TUNNEL = FOLDER + (WINDOWS ? '/args' : '/tunnel');
// Nothing from last time. `tunnel` is a script in the place of cloudflared, and `spy` runs in the page.
export function prepare(tunnel, spy) {
  rmSync(WINDOWS ? FOLDER : DATA, { recursive: true, force: true });
  mkdirSync(FOLDER, { recursive: true });
  if (WINDOWS) {
    copyFileSync(`${T}/fake-cloudflared.exe`, `${FOLDER}/cloudflared.exe`);
    writeFileSync(`${FOLDER}/behave`, 'all night');
    return app.put(spy);
  }
  writeFileSync(`${T}/spy.js`, spy);
  writeFileSync(`${FOLDER}/cloudflared`, tunnel);
  chmodSync(`${FOLDER}/cloudflared`, 0o700);
}

export const env = { ...process.env, LANG: 'en_US.UTF-8', LC_ALL: '', LANGUAGE: 'en' };
if (!WINDOWS) Object.assign(env, { XDG_DATA_HOME: DATA, PATH: `${HERE}/stand-in:${process.env.PATH}`, ...(!STAND_IN && { NODE_OPTIONS: `--require=${HERE}/spy.cjs` }) });
export function run(...args) {
  // Through a pipe, as from a shell, without the second end that bash keeps in 63. Node would give it a socket, and with that it takes itself for started from the desktop.
  const it = { text: '', process: spawn('bash', ['-c', `exec ${WINDOWS ? 'wine' : ''} "$0" "$@" > >(cat) 2>&1 63>&-`, OURS + (WINDOWS ? '.exe' : ''), ...args], { env, stdio: ['ignore', 'pipe', 'pipe'] }) };
  for (const out of [it.process.stdout, it.process.stderr]) out.on('data', data => (it.text += data));
  // On Windows the Stremio it has started keeps the pipe open, and stays.
  it.ended = new Promise(end => it.process.on(WINDOWS ? 'exit' : 'close', code => setTimeout(() => { it.code = code ?? -1; end(it); }, WINDOWS ? 200 : 0)));
  return it;
}
export const command = async (...args) => (await run(...args).ended).text.trim();
export async function status() {
  // Wine sometimes says something of its own after it.
  return JSON.parse((await command('status', '--json')).split('\n')[0]);
}
export const memory = (pid, what) => +new RegExp(`^${what}:\\s+(\\d+)`, 'm').exec(readFileSync(`/proc/${pid}/smaps_rollup`, 'utf8'))[1] / 1024;

export const attached = () => until('our button is in the page', () => app.ask(`!!document.querySelector('#wt-fab') && document.querySelectorAll('#app a').length > 5`), 60000);
// Empty while it is closed: it is still in the page then, hidden.
export const panel = () => app.ask(`(it => it?.offsetWidth ? it.innerText : '')(document.querySelector('#wt-panel'))`);
export const says = text => until(`the panel says "${text}"`, async () => (await panel()).includes(text));
let left = 0, top = 0;
// Where the page is on the screen. The first click only wakes the mouse of the shell up.
export async function findPage() {
  await app.ask(`(() => { window.addEventListener('mousedown', e => { window.__at = [e.clientX, e.clientY]; }, true); return 1; })()`);
  // Low in the window, which fills the screen on Linux and not on Windows.
  const x = 300, y = WINDOWS ? 690 : 700;
  await click(x, y);
  // More than once on Windows, where the picture Stremio starts with may still be in front.
  [left, top] = await until('the mouse', async () => { await sleep(300); await click(x, y); return app.ask('window.__at'); }).then(at => [x - at[0], y - at[1]]);
}
export async function press(selector, text = '') {
  const at = await until(`${selector} ${text}`, () => app.ask(`(() => {
    const it = [...document.querySelectorAll(${JSON.stringify(selector)})].find(e => e.innerText.includes(${JSON.stringify(text)}) && e.offsetWidth);
    if (!it) return null; it.scrollIntoView({ block: 'center' }); const r = it.getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2]; })()`));
  await click(Math.round(at[0] + left), Math.round(at[1] + top));
}
// Over a film, a room has no button of its own: its line at the top opens, and has one.
export async function openPanel() {
  if (await panel()) return;
  if (await app.ask(`!!document.querySelector('#wt-fab')?.offsetWidth`)) await press('#wt-fab');
  else {
    if (!await app.ask(`!!document.querySelector('.wt-pop.open')`)) await press('.wt-tab-top');
    await press('.wt-pop.open button');
  }
  await until('the panel is open', () => app.ask(`!!document.querySelector('#wt-panel')?.offsetWidth && document.querySelector('#wt-panel').getAnimations().length === 0`));
}
export const closePanel = () => press('#wt-panel .wt-close');
