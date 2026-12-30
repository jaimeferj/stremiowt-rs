// A person's page is loaded again in the middle of a room. Stremio then opens the film again by itself, and plays it. For the room nobody has
// done anything: it waits for them, and goes on as it was. ../stand-in.sh runs it.
import { sleep, until } from '../native/proof/computers.mjs';
import { check, evidence, goHome, seconds, verdict } from '../native/proof/judge.mjs';
import { Person } from './people.mjs';

const people = [new Person('Ana', 'r'), new Person('Bea', 'r')], [ana, bea] = people;
const both = test => people.every(test);
// In ms, as in the rooms of crates/wt-interop.
const together = () => Math.abs(ana.position() - bea.position()) < 1100;
const where = () => people.map(p => `${p.name} ${p.paused ? 'is paused' : 'plays'} at ${seconds(p.position())}`);
const playing = what => until(what, () => both(p => p.plays) && together()).catch(() => false).then(ok => check(ok, what, where()));
// Bea is the guest, so everything that is said in the room goes to Bea or comes from Bea.
const said = since => [...bea.posted, ...bea.heard].filter(m => m.at >= since).map(m => m.msg.type);

async function reloads(who, what) {
  const since = Date.now(), { paused } = who, from = who.position(), other = people.find(p => p !== who);
  await who.do('ask', { js: 'window.old = 1; location.reload()' });
  await until('our button in the new page', () => who.do('ask', { js: `!window.old && !!document.querySelector('#wt-fab')` }));
  await until('the room goes on', () => said(since).includes('go')).catch(() => {});
  let ok;
  if (paused) {
    await until('both are paused', () => both(p => p.paused)).catch(() => {});
    await sleep(1500);
    ok = check(both(p => p.paused) && together() && !other.changes('pause', since).length, `${what}: the room stays paused, and the other never plays`, where());
  } else ok = await playing(`${what}: both go on together`);
  // Until our script has the player, Stremio plays for two seconds, and the room follows its host.
  const on = who.position() - from, most = paused ? 4000 : Date.now() - since + 1000;
  ok = check(on > -1500 && on < most, '  from where they were', { on, most }) && ok;
  ok = check(!said(since).some(type => ['open', 'play', 'pause', 'seek'].includes(type)), '  and nobody is said to have done anything', said(since)) && ok;
  await who.do('open_panel');
  const shown = await who.do('ask', { js: `document.querySelector('#wt-panel').innerText` });
  ok = check(both(p => shown.includes(p.name)), '  and the new page shows who is in the room', shown) && ok;
  await who.do('close_panel');
  if (!ok) evidence(people, since);
}

const code = await ana.hosts();
await bea.joins(code, ana.file, true);
await until('both are in the room', async () => await ana.isWith('Ana', 'Bea') && await bea.isWith('Ana', 'Bea'));
await ana.open('a');
await playing('both see the same film');

await reloads(bea, "the guest's page is loaded again");
await reloads(ana, "the host's page is loaded again");
await ana.pause();
check(await until('both pause', () => both(p => p.paused) && together()).catch(() => false), 'from the new page the host pauses for both', where());
await reloads(bea, "the guest's page is loaded again in a paused room");
await reloads(ana, "the host's page is loaded again in a paused room");
await reloads(ana, 'and once more');
await bea.play();
await playing('from the new page the guest plays for both');
await goHome('log', 'r', people);
verdict();
