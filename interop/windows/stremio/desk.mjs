// The mouse, the keys, the screen and a second way into Stremio's page in the container of ../stremio.sh, for
// ../../native/stremio.mjs. Nothing here holds the others up: a guest's way to the relay runs in the same process.
import { execFile } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { promisify } from 'node:util';

const run = promisify(execFile);
const PORT = `${process.env.HOME}/.wine/drive_c/users/dev/AppData/Local/Programs/Stremio/stremio-shell-ng.exe.WebView2/EBWebView/DevToolsActivePort`;

export const screenshot = name => run('import', ['-window', 'root', `/out/${name}.png`]);
export const click = (x, y) => run('xdotool', ['mousemove', String(x), String(y), 'sleep', '0.2', 'click', '1']);
// Names of X's keys, or single letters. xdotool holds Shift where a letter needs it.
export const keys = names => run('xdotool', ['key', '--delay', '40', ...names.map(name => name.length === 1 ? 'U' + name.codePointAt(0).toString(16).padStart(4, '0') : name)]);
// The keys go to the window under the mouse: no window manager runs there.
export const closeWindow = () => run('xdotool', ['mousemove', '640', '400', 'key', 'alt+F4']);

let page = null, script = '';
async function connect() {
  // A Stremio that has ended leaves the file behind, with a port where nobody answers.
  const port = readFileSync(PORT, 'utf8').split('\n')[0];
  const target = (await fetch(`http://127.0.0.1:${port}/json`).then(r => r.json())).find(t => t.type === 'page' && t.url.startsWith('https://web.stremio.com/'));
  const link = new WebSocket(target.webSocketDebuggerUrl), waiting = new Map();
  await new Promise((ok, no) => { link.onopen = ok; link.onerror = no; });
  let last = 0;
  link.onmessage = e => {
    const { id, method, params, ...rest } = JSON.parse(e.data);
    if (method === 'Runtime.bindingCalled' && params.name === 'wtTell') app.told(params.payload);
    waiting.get(id)?.(rest); waiting.delete(id);
  };
  link.onclose = () => { page = null; waiting.forEach(answer => answer({ error: 'Stremio is gone' })); };
  const call = (method, params) => new Promise(answer => { waiting.set(++last, answer); link.send(JSON.stringify({ id: last, method, params })); });
  // Without it a page that is loaded again does not get the binding.
  await call('Runtime.enable');
  await call('Runtime.addBinding', { name: 'wtTell' });
  await call('Page.enable');
  await call('Page.addScriptToEvaluateOnNewDocument', { source: script });
  await call('Runtime.evaluate', { expression: script });
  return call;
}
async function connected() {
  for (const end = Date.now() + 60000; ; await new Promise(r => setTimeout(r, 200)))
    try { return (page ??= await connect()); } catch (e) { if (Date.now() > end) throw new Error('no way into the page: ' + e.message); }
}
// As `app` in ../../native/stremio.mjs. A page from the Internet may have to ask before it reaches a server on this computer,
// so this way does not go through one.
export const app = {
  spy: '', tell: 'text => window.wtTell(text)',
  told() {},
  // To run in every page from now on.
  put(js) { script = `if (!window.__spied) { window.__spied = 1; ${js} }`; },
  async ask(js) {
    const { result, error } = await (await connected())('Runtime.evaluate', { expression: js, returnByValue: true });
    if (error) throw new Error(JSON.stringify(error));
    return result.exceptionDetails ? String(result.exceptionDetails.exception?.description) : result.result.value ?? null;
  },
};
