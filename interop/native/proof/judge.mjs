// What proof.mjs and numbers.mjs say, and how they end.
import { mkdirSync, rmSync, writeFileSync } from 'node:fs';
import { BASE, stopAll } from './computers.mjs';

export const say = text => console.log(text);
export const seconds = ms => Number.isNaN(ms) ? '?' : (ms / 1000).toFixed(1) + ' s';
let failed = 0;
export function check(ok, what, seen) {
  if (!ok) failed++;
  say((ok ? 'ok    ' : 'WRONG ') + what + (ok ? '' : ' · ' + JSON.stringify(seen)));
  return ok;
}
// Everything these people did and said since then, for what went wrong.
export function evidence(people, since) {
  const lines = people.flatMap(p => [
    ...p.events.filter(e => e.at >= since && e.what !== 'time').map(e => [e.at, `${p.name} ${e.what} ${e.value}`]),
    ...p.jumps(since).map(j => [j.at, `${p.name} jumps from ${seconds(j.from)} to ${seconds(j.to)}`]),
    ...p.posted.filter(m => m.at >= since).map(m => [m.at, `${p.name} -> ${JSON.stringify(m.msg)}`]),
    ...p.heard.filter(m => m.at >= since).map(m => [m.at, `${p.name} <- ${JSON.stringify(m.msg)}`])]);
  for (const [at, text] of lines.sort((a, b) => a[0] - b[0])) say(`        +${String(at - since).padStart(5)} ms  ${text.slice(0, 260)}`);
}
// A part has a folder of its own, with nothing from last time.
export function clear(part) {
  rmSync(`${BASE}/${part}`, { recursive: true, force: true, maxRetries: 5, retryDelay: 1000 });
  mkdirSync(`${BASE}/${part}`, { recursive: true });
}
// `log`: the file with everything they said.
export async function goHome(log, part, people) {
  for (const p of people) await p.ends();
  for (const p of people) for (const fault of p.faults) check(false, `${p.name}: ${fault}`, null);
  writeFileSync(`${BASE}/${part}/${log}.txt`, people.flatMap(p => p.log).sort((a, b) => a[0] - b[0]).map(([at, who, text]) => `${new Date(at).toISOString().slice(11, 23)} ${who.padEnd(8)} ${text}`).join('\n') + '\n');
  say(`      everything they said: ${BASE}/${part}/${log}.txt; pictures: ${BASE}/${part}/*/shots`);
}
export function verdict() {
  stopAll();
  say(failed ? `\n${failed} WRONG` : '\nall as expected');
  process.exit(failed ? 1 : 0);
}
