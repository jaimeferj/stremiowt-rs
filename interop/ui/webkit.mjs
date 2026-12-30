// WebKitGTK, which Stremio's app on Linux is made of, through WebDriver.
import { spawn } from 'node:child_process';
import { ON_LINUX } from './site.mjs';

const PORT = 4999; // of the sandbox's own network

export async function start(width, height) {
  const driver = spawn('WebKitWebDriver', [`--port=${PORT}`, '--host=127.0.0.1'], { stdio: ['ignore', 2, 2] });
  const call = async (method, path, body) => {
    const { value } = await (await fetch(`http://127.0.0.1:${PORT}${path}`, { method, body: body && JSON.stringify(body), signal: AbortSignal.timeout(20000) })).json();
    if (value?.error) throw new Error(`${value.error}: ${value.message}`);
    return value;
  };
  for (const end = Date.now() + 20000; ; await new Promise(r => setTimeout(r, 50)))
    try { await call('GET', '/status'); break; } catch (e) { if (Date.now() > end) throw e; }
  const { sessionId } = await call('POST', '/session', { capabilities: { alwaysMatch: { 'webkitgtk:browserOptions': { binary: process.env.WT_WEBKIT, args: ['--automation'] } } } });
  const at = '/session/' + sessionId;
  await call('POST', at + '/window/rect', { x: 0, y: 0, width, height });
  const hand = actions => call('POST', at + '/actions', { actions: [{ type: 'pointer', id: 'mouse', parameters: { pointerType: 'mouse' }, actions }] });
  const to = ([x, y]) => ({ type: 'pointerMove', x: Math.round(x), y: Math.round(y), duration: 0 });
  return {
    address: ON_LINUX,
    open: url => call('POST', at + '/url', { url }),
    async ask(expression) {
      const [value, error] = await call('POST', at + '/execute/async', { script: 'const done = arguments[1]; (async () => (0, eval)(arguments[0]))().then(value => done([value ?? null]), e => done([null, String(e)]))', args: [expression] });
      if (error) throw new Error(error);
      return value;
    },
    drag: (from, ...more) => hand([to(from), { type: 'pointerDown', button: 0 }, ...more.map(to), { type: 'pointerUp', button: 0 }]),
    move: (x, y) => hand([to([x, y])]),
    key: value => call('POST', at + '/actions', { actions: [{ type: 'key', id: 'keys', actions: [{ type: 'keyDown', value }, { type: 'keyUp', value }] }] }),
    picture: async () => Buffer.from(await call('GET', at + '/screenshot'), 'base64'),
    end: () => driver.kill('SIGKILL'),
  };
}
