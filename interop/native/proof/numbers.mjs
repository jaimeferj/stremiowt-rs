// Part `numbers` of ../proof.sh. The same film from its start to its end: with Stremio alone, with Stremio and our program (it hosts, and
// the guest is the original, which shows no picture), each twice and in turns; then two of ours together, for how far apart they are.
// The difference between the first two is what we cost. Everything is counted from outside of our program: by mpv and by the kernel.
import { writeFileSync } from 'node:fs';
import { loadavg } from 'node:os';
import { BASE, LENGTH, Original, Ours, sleep, until } from './computers.mjs';
import { check, clear, evidence, goHome, say, verdict } from './judge.mjs';

const PART = 'numbers', RUNS = +(process.env.RUNS ?? 2), OURS = 'stremiowt-rs';
const least = (list, share) => list.toSorted((a, b) => a - b)[Math.min(list.length - 1, Math.floor(list.length * share))];

// From ten seconds after its start to ten seconds before its end: what it takes to open a film is another matter.
async function film(what, person, others = []) {
  await until('the film plays', () => person.film === 'a' && person.paused === false && person.position() > 10000, 90000);
  const read = async () => ({ ...await person.do('uses'), ...await person.do('frames'), load: loadavg()[0] });
  const begin = await read(), since = Date.now();
  await until('the film is nearly over', () => person.position() > LENGTH - 10000, LENGTH + 60000);
  const end = await read(), time = end.at - begin.at;
  const programs = {}, gone = begin.programs.filter(it => !end.programs.some(({ id }) => id === it.id)).map(it => it.name);
  for (const { id, name, cpu, rss, pss } of end.programs) {
    const all = programs[name] ??= { cpu: 0, rss: 0, pss: 0 };
    all.cpu += 100 * (cpu - (begin.programs.find(it => it.id === id)?.cpu ?? 0)) / time; all.rss += rss; all.pss += pss;
  }
  check(time > LENGTH - 25000, 'the whole film was measured', time);
  check(!gone.length && programs.stremio, 'the same programs run from the start to the end', { gone, there: Object.keys(programs) });
  const it = { what, seconds: time / 1000, load: [begin.load, end.load], shown: end.shown - begin.shown, late: end.late - begin.late,
    undecoded: end.undecoded - begin.undecoded, delayed: end.delayed - begin.delayed, decoder: end.decoder, programs };
  say(`      ${what}, ${it.seconds.toFixed(0)} s: ${it.shown} pictures, ${it.late + it.undecoded} dropped, ${it.delayed} late (${it.decoder}); load of the computer ${it.load.map(x => x.toFixed(1)).join(' to ')}`);
  for (const [name, { cpu, rss, pss }] of Object.entries(programs)) say(`        ${name.padEnd(22)} ${cpu.toFixed(2).padStart(6)} % of a core  ${rss.toFixed(1).padStart(6)} MB (${pss.toFixed(1)} of its own)`);
  for (const p of [person, ...others]) {
    const seen = { clip: p.clip, pauses: p.changes('pause', since), jumps: p.jumps(since), came: where(p, since + time) - where(p, since) - time };
    check(seen.clip === 'a' && !seen.pauses.length && !seen.jumps.length && Math.abs(seen.came) < 1000, `${p.name}'s film goes on, without a pause or a jump`, seen);
  }
  return it;
}

let number = 0, here = [];
async function alone() {
  const [person] = here = [new Ours('Alone' + ++number, PART)];
  await person.do('alone');
  await person.do('open', { film: 'a' });
  const it = await film('Stremio alone', person);
  await home();
  return it;
}
async function hosting() {
  const [person, guest] = here = [new Ours('Host' + ++number, PART), new Original('Guest' + number, PART)];
  await enter(person, guest);
  const it = await film('Stremio with ours', person, [guest]);
  await home();
  return it;
}
async function enter(host, guest) {
  await guest.joins(await host.hosts(), host.file);
  await until('both are in the room', async () => await host.isWith(host.name, guest.name) && await guest.isWith(host.name, guest.name), 60000);
  await host.open('a');
}

// Where somebody's film was at a moment, from the last time that mpv told before it.
function where(person, at) {
  const last = person.events.findLast(e => e.what === 'time' && e.at <= at);
  return last && at - last.at < 1000 ? last.value + at - last.at : NaN;
}
async function together() {
  const [host, guest] = here = [new Ours('Eva', PART), new Ours('Fran', PART)];
  await enter(host, guest);
  const { seconds } = await film('two of ours, the host', host, [guest]);
  const over = Date.now(), apart = [];
  for (let at = over - seconds * 1000; at < over; at += 1000) apart.push([Math.round(where(host, at) / 1000), Math.round(where(host, at) - where(guest, at))]);
  writeFileSync(`${BASE}/${PART}/apart.csv`, 'second of the film,host before guest in ms\n' + apart.map(row => row.join()).join('\n') + '\n');
  const far = apart.map(([, by]) => Math.abs(by));
  say(`      apart, once a second: half of the time under ${least(far, .5)} ms, 95 % under ${least(far, .95)} ms, at most ${Math.max(...far)} ms (${BASE}/${PART}/apart.csv)`);
  const thirds = [0, 1, 2].map(i => apart.slice(i * apart.length / 3, (i + 1) * apart.length / 3)).map(part => Math.round(part.reduce((sum, [, by]) => sum + by, 0) / part.length));
  say(`      the host is before the guest by ${thirds.join(', ')} ms on average in the three thirds of the film`);
  check(far.length > LENGTH / 1000 - 30 && far.every(by => by < 1000), 'they are never a second apart', far);

  // The end: Stremio goes on with the next episode by itself, for both at nearly the same time.
  const end = Date.now();
  await sleep(40000);
  const both = here;
  const ok = check(both.every(p => p.clip === 'b' && p.plays && JSON.stringify(p.changes('film', end).filter(Boolean)) === '["b"]'), 'after the end both are in the next episode, and it plays', both.map(p => ({ name: p.name, films: p.changes('film', end), paused: p.paused })));
  check(Math.abs(host.position() - guest.position()) < 2500, `and there ${Math.round(Math.abs(host.position() - guest.position()))} ms apart`, both.map(p => p.position()));
  if (!ok) evidence(both, end);
  for (const p of both) await p.picture('next');
  await home();
}
const home = () => goHome(here[0].name, PART, here.splice(0));

function compare() {
  const [without, using] = ['Stremio alone', 'Stremio with ours'].map(what => results.filter(it => it.what === what));
  const mean = (list, of) => list.reduce((sum, it) => sum + of(it), 0) / list.length, dropped = it => it.late + it.undecoded;
  say('\n=== with us and without us, on average');
  for (const name of new Set(results.flatMap(it => Object.keys(it.programs)))) {
    const [a, b] = [without, using].map(list => ['cpu', 'rss'].map(key => mean(list, it => it.programs[name]?.[key] ?? 0)));
    say(`      ${name.padEnd(22)} ${a[0].toFixed(2).padStart(6)} -> ${b[0].toFixed(2).padStart(6)} % of a core   ${a[1].toFixed(0).padStart(4)} -> ${b[1].toFixed(0).padStart(4)} MB`);
  }
  say(`      dropped pictures: ${without.map(dropped).join(', ')} -> ${using.map(dropped).join(', ')}; late: ${without.map(it => it.delayed).join(', ')} -> ${using.map(it => it.delayed).join(', ')}`);
  check(using.every(it => it.programs[OURS].rss < 40), 'our program takes less than 40 MB', using.map(it => it.programs[OURS].rss));
  check(using.every(it => it.programs[OURS].cpu < .1), 'our program takes less than 0.1 % of a core', using.map(it => it.programs[OURS].cpu));
  check(mean(using, dropped) <= mean(without, dropped) + 5, 'as many dropped pictures as without us', [without, using].map(list => list.map(dropped)));
}

clear(PART);
const results = [];
try {
  for (let i = 0; i < RUNS; i++) results.push(await alone(), await hosting());
  if (RUNS) compare();
  say('\n=== two of ours, to the end of the film');
  await together();
} catch (e) { check(false, 'came to an end: ' + e.stack, null); if (here.length) { evidence(here, Date.now() - 20000); await home(); } }
writeFileSync(`${BASE}/${PART}/numbers.json`, JSON.stringify(results, null, 1));
verdict();
