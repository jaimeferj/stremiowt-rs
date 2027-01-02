// What two people do in a room over the film, with a real mouse and real keys: the chat, whose keys are also the player's, the question who
// hosts, and leaving, after which Stremio's page is really loaded again. The film must not notice. ../stand-in.sh runs it.
import { until } from '../native/proof/computers.mjs';
import { check, evidence, goHome, seconds, verdict } from '../native/proof/judge.mjs';
import { Person } from './people.mjs';

const people = [new Person('Ana', 'p'), new Person('Bea', 'p')], [ana, bea] = people;
const both = test => people.every(test);
const where = () => people.map(p => `${p.name} ${p.paused ? 'is paused' : 'plays'} at ${seconds(p.position())}`);
// Bea is the guest, so everything that is said in the room goes to Bea or comes from Bea.
const said = since => [...bea.posted, ...bea.heard].filter(m => m.at >= since).map(m => m.msg);
// What a film did that nobody asked it for, and what the room was told of that.
const noticed = since => [
  ...people.flatMap(p => [...['pause', 'film', 'speed'].flatMap(what => p.changes(what, since)), ...p.jumps(since)]),
  ...said(since).filter(m => ['open', 'play', 'pause', 'seek', 'wait', 'go'].includes(m.type) || m.force)];
// Whoever hosts says every few seconds where the film is. What was done before that has arrived by then.
const nextSync = (since, from = bea.heard) => until('the next sync', () => from.some(m => m.at > since && m.msg.type === 'sync'));
// `plays` looks two seconds back, where the film's start can still be. A film that stopped since is in `noticed`, however long this waits.
const goesOn = async (since, what) => {
  const plays = await until('both play', () => both(p => p.plays)).catch(() => false);
  check(plays && !noticed(since).length, what, { noticed: noticed(since), where: where() }) || evidence(people, since);
};

const code = await ana.hosts();
await bea.joins(code, ana.file, true);
await until('both are in the room', async () => await ana.isWith('Ana', 'Bea') && await bea.isWith('Ana', 'Bea'));
await ana.open('a');
// While a film loads it plays, stops and starts again, for one and then for the other. With this `go` it begins for both.
await until('the film begins for both', () => bea.heard.some(({ msg }) => msg.type === 'go' && msg.exact) && both(p => p.plays));

// T opens the chat. A space is also the player's pause, and F its full screen.
let since = Date.now();
await bea.say('what a film');
const lines = () => Promise.all(people.map(p => p.lines('what a film')));
await until('both read it', async () => !(await lines()).includes(0)).catch(() => {});
await nextSync(Date.now());
const [hers, own] = await lines();
check(hers === 1 && own === 1, 'what somebody types in the chat is in both pages, once', [hers, own]);
await goesOn(since, '  and the film does not notice its keys');
const full = await bea.do('ask', { js: `document.body.classList.contains('full')` });
check(full === false, '  nor does the window', full);
await bea.pause();
check(await until('both pause', () => both(p => p.paused)).catch(() => false), 'afterwards they are keys of the player again: the space pauses for both', where());
await bea.play();
check(await until('both play', () => both(p => p.plays)).catch(() => false), '  and goes on', where());

since = Date.now();
await ana.offers();
await until('Bea is asked', () => bea.asked());
await bea.answers(true);
const know = await until('both know', async () => await ana.hostNow() === 'Bea' && await bea.hostNow() === 'Bea' && !await bea.asked()).catch(() => false);
check(know, 'the host offers their role in the panel, and the guest takes it with the card over the film', [await ana.hostNow(), await bea.hostNow()]);
check(await nextSync(Date.now(), bea.posted).catch(() => false), '  and from then on says where the film is');
await goesOn(since, '  and the film does not notice');

await bea.do('ask', { js: 'window.old = 1' });
since = Date.now();
const from = bea.position(), { clip } = bea;
await bea.leaves();
const fresh = await until('a new page', async () => await bea.do('ask', { js: `!window.old && !!document.querySelector('#wt-fab')` }) === true).catch(() => false);
check(fresh, 'whoever leaves gets a new page');
// All of the two seconds that `plays` looks back have to be the new page.
const back = Date.now() + 2500;
const on = await until('the film goes on', () => Date.now() > back && bea.plays && bea.position() - from).catch(() => NaN);
check(bea.clip === clip && on > -1500 && on < Date.now() - since + 1000, '  and their film goes on from where it was', { clip: bea.clip, on, where: where() });
const again = await until('Ana hosts again', async () => await ana.hostNow() === 'Ana').catch(() => false);
const other = [...ana.changes('pause', since), ...ana.jumps(since)];
if (!check(again && ana.plays && !other.length, '  and the other hosts again, with a film that does not notice', { other, where: where() })) evidence(people, since);
await goHome('log', 'p', people);
verdict();
