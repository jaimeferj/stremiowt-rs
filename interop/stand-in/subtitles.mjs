// One person's subtitle for everyone in the room: docs/SUBTITLES.md. The whole way, from one page through both programs and the relay to the
// other page, and the notice under a real mouse. Stremio's own player and menu are the made-up ones of the tests in Node. ../stand-in.sh runs it.
import { readFileSync } from 'node:fs';
import { until } from '../native/proof/computers.mjs';
import { check, evidence, goHome, verdict } from '../native/proof/judge.mjs';
import { Person } from './people.mjs';

const STREMIO = readFileSync(new URL('../../crates/wt-stremio/src/tests/stremio.mjs', import.meta.url), 'utf8').replace('export class', 'window.stremio = new class');
const people = [new Person('Ana', 's'), new Person('Bea', 's')], [ana, bea] = people;
const vtt = text => `WEBVTT\n\n00:01.000 --> 00:02.000\n${text}`;
// Like the one of a whole film, with little that repeats: more pieces than are sent at once.
const long = vtt(Array.from({ length: 60000 }, (_, i) => (Math.imul(i + 1, 2654435761) >>> 0).toString(36)).join(' '));
const COMMON = { id: 'common', lang: 'spa', vtt: vtt('Hola') };
const LISTS = new Map([[ana, [COMMON, { id: 'long', lang: 'eng', vtt: long }]], [bea, [{ id: 'own', lang: 'fre', vtt: vtt('Salut') }, COMMON]]]);
const ask = (who, js) => who.do('ask', { js });
// An error in the page comes back as its text.
const is = async (who, js) => await ask(who, js) === true;
const pick = (who, id) => ask(who, `stremio.pick(stremio.lists.find(s => s.addonSubtitleId === '${id}')), 0`);
const uses = (who, id) => is(who, `(stremio.inUse ?? '').endsWith('_${id}')`);
// Bea is the guest, so everything that is said in the room goes to Bea or comes from Bea.
const said = (type, since = 0) => [...bea.posted, ...bea.heard].filter(m => m.at >= since && m.msg.type === type).length;

async function shares(who, other, what, arrives) {
  const heard = `${other.name}: same subtitle as you`, hears = () => is(who, `document.body.innerText.includes('${heard}')`);
  await until('what it said last time is gone', async () => !await hears());
  const since = Date.now();
  await who.do('open_panel');
  await who.do('press', { selector: '#wt-panel button', text: 'Use my subtitle for everyone' });
  await who.do('close_panel');
  const ok = check(await until(what, arrives).catch(() => false), what, await ask(other, `[stremio.inUse, stremio.local.map(([name, text]) => [name, text.length])]`));
  if (!check(await until(heard, hears).catch(() => false), `  and ${who.name} reads that it worked`) || !ok) evidence(people, since);
  return since;
}

const code = await ana.hosts();
await bea.joins(code, ana.file, true);
await until('both are in the room', async () => await ana.isWith('Ana', 'Bea') && await bea.isWith('Ana', 'Bea'));
await ana.open('a');
await until('both see the same film', () => people.every(p => p.plays));
for (const who of people) await ask(who, `${STREMIO}; stremio.lists = ${JSON.stringify(LISTS.get(who))}.map(s => stremio.listed(s)); stremio.open(); window.fetch = stremio.fetch;
  Object.defineProperty(document.getElementById('app'), '__reactContainer$x', { enumerable: true, get: () => stremio.root.__reactContainer$x }); 0`);

await pick(bea, 'own');
await pick(ana, 'common');
const since = await shares(ana, bea, "a subtitle of the host's is used by the guest, from their own list", () => uses(bea, 'common'));
check(!said('rs-subtitle-get', since) && !said('rs-subtitle-part', since), '  and no file is sent for it');
const notice = await ask(bea, `document.querySelector('#wt-subtitle')?.innerText`);
check(notice?.startsWith('Ana shared a subtitle: Spanish'), '  and the guest reads whose it is', notice);
await bea.do('press', { selector: '#wt-subtitle button', text: 'Back to mine' });
check(await until('their own', async () => await uses(bea, 'own') && !await ask(bea, `!!document.querySelector('#wt-subtitle')`)).catch(() => false), 'a click on the notice gives the guest their own again');

await pick(ana, 'long');
await shares(ana, bea, 'one that is not in the list of the guest arrives as a file', () => is(bea, `stremio.local[0]?.[1] === ${JSON.stringify(long)} && stremio.inUse === 'LOCAL_0'`));
await pick(bea, 'own');
await shares(bea, ana, "and one of the guest's reaches the host", () => is(ana, `stremio.local[0]?.[1] === ${JSON.stringify(vtt('Salut'))} && stremio.inUse === 'LOCAL_0'`));
const all = JSON.stringify([...bea.posted, ...bea.heard]);
check(said('rs-subtitle') > 2 && !/subs\.example|key-of/.test(all), 'nothing that was said has the address of a subtitle, which may hold a key');
await goHome('log', 's', people);
verdict();
