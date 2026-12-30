// The way into the browser of the stand-in: its debugging port, on this computer only. Both ends of a test use it: stremio.mjs, which is
// the app around the page, and desk.mjs, which has the hands and the eyes of a person.
import { readFileSync } from 'node:fs';

export const PROFILE = `${process.env.T}/browser`, PORT = `${PROFILE}/DevToolsActivePort`;

// Gives a function that calls a method. `heard` gets what the browser says by itself, and `gone` runs when it has ended.
export async function connect(heard, gone = () => {}) {
  const port = readFileSync(PORT, 'utf8').split('\n')[0];
  const target = (await fetch(`http://127.0.0.1:${port}/json`).then(r => r.json())).find(t => t.type === 'page');
  const link = new WebSocket(target.webSocketDebuggerUrl), waiting = new Map();
  await new Promise((ok, no) => { link.onopen = ok; link.onerror = () => no(new Error('nobody answers')); });
  let last = 0;
  link.onmessage = ({ data }) => {
    const { id, method, params, result, error } = JSON.parse(data);
    if (method) return heard(method, params);
    const { ok, no } = waiting.get(id);
    waiting.delete(id);
    if (error) no(new Error(error.message)); else ok(result);
  };
  link.onclose = () => { waiting.forEach(({ no }) => no(new Error('Stremio is gone'))); gone(); };
  return (method, params) => new Promise((ok, no) => { waiting.set(++last, { ok, no }); link.send(JSON.stringify({ id: last, method, params })); });
}

// The browser takes a moment to start: four seconds the first time after the computer did.
export async function connected(...how) {
  for (const end = Date.now() + 30000; ; await new Promise(r => setTimeout(r, 50)))
    try { return await connect(...how); } catch (e) { if (Date.now() > end) throw new Error('no way into the browser: ' + e.message); }
}
