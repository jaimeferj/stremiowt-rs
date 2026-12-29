// Part `apart` of ../proof.sh. A room of three of ours, for how far apart their players are after everything that a person does, and
// how long it takes until they are close again. Measured from outside of our script, by what each mpv says and when.
import { writeFileSync } from 'node:fs';
import { loadavg } from 'node:os';
import { BASE, Ours, sleep, until } from './computers.mjs';
import { check, clear, evidence, goHome, say, verdict } from './judge.mjs';

const PART = 'apart', LOOK = 25000, LONG = 60000, CLOSE = 100, AT = [1, 3, 5, 10, 15, 20, 25, 40, 55];
const middle = list => list.toSorted((a, b) => a - b)[Math.floor(list.length / 2)];
const least = (list, share) => list.toSorted((a, b) => a - b)[Math.min(list.length - 1, Math.floor(list.length * share))];

// Where somebody's film is against the clock: the middle of what mpv said within half a second around then. One time alone may be a
// picture old, or late on its way.
function against(person, at) {
  const told = person.events.filter(e => e.what === 'time' && Math.abs(e.at - at) <= 500).map(e => e.value - e.at);
  return told.length > 5 ? middle(told) : NaN;
}

const rows = [], close = [];
let people = [], host;
const frames = () => Promise.all(people.map(p => p.do('frames')));
// Looks for a while after `act`, and says how far apart every two of them are.
async function look(what, act, { ms = LOOK } = {}) {
  await act();
  const since = Date.now(), before = await frames();
  await sleep(ms + 1500);
  const after = await frames();
  say(`\n=== ${what}`);
  for (const [one, other] of [[0, 1], [0, 2], [1, 2]].filter(([, b]) => people[b])) {
    const [a, b] = [people[one], people[other]], gaps = [];
    for (let t = 500; t <= ms; t += 250) gaps.push([t, Math.round(against(a, since + t) - against(b, since + t))]);
    const known = gaps.filter(([, by]) => !Number.isNaN(by)), last = known.findLast(([, by]) => Math.abs(by) >= CLOSE);
    const at = AT.filter(s => s * 1000 <= ms).map(s => gaps.find(([t]) => t === s * 1000)[1]), from = last ? last[0] + 250 : 0;
    say(`      ${a.name.padEnd(5)} before ${b.name.padEnd(5)} ${at.map(by => String(by).padStart(6)).join('')} ms after ${AT.join(', ')} s; ${from >= ms ? 'never under' : `after ${(from / 1000).toFixed(1)} s for good under`} ${CLOSE} ms`);
    rows.push(...gaps.map(row => [what, a.name, b.name, ...row]));
    close.push({ what, pair: `${a.name}-${b.name}`, from: from >= ms ? null : from });
  }
  for (const [i, p] of people.entries()) {
    // A second around a moment against the second around the next one: another speed of ours comes to 60 ms at most, a jump to more.
    const jumps = [];
    for (let t = 500; t + 1100 <= ms; t += 100) { const by = Math.round(against(p, since + t + 1100) - against(p, since + t)); if (Math.abs(by) > 150) { jumps.push(by); t += 1100; } }
    const dropped = after[i].late + after[i].undecoded - before[i].late - before[i].undecoded;
    if (dropped > 0 || jumps.length) say(`      ${p.name}: ${dropped} pictures dropped of ${after[i].shown - before[i].shown}; jumps by ${jumps.join(', ') || 0} ms`);
  }
  check(people.every(p => p.plays), 'all of them play', people.map(p => [p.name, p.paused, p.came()]));
}
// Where everybody stands in a pause: the last picture that each mpv told of. Once soon after, and once after a regular message of the host.
const stood = {};
async function stands(what, act) {
  await act();
  say(`\n=== ${what}`);
  for (const [wait, when] of [[1000, 1], [6000, 7]]) {
    await sleep(wait);
    const at = people.map(p => p.events.findLast(e => e.what === 'time').value), off = at.map(t => Math.round(t - at[0]));
    say(`      after ${when} s: ${people.slice(1).map((p, i) => `${p.name} ${off[i + 1]} ms before ${people[0].name}`).join(', ')}`);
    (stood[when] ??= []).push(...off.slice(1).map(Math.abs));
    rows.push(...people.slice(1).map((p, i) => [what, p.name, people[0].name, `${when * 1000} standing`, off[i + 1]]));
  }
  check(people.every(p => p.paused), 'all of them stand', people.map(p => [p.name, p.paused, p.came()]));
  await host.play();
  await plays();
}
// A film that is being brought closer when something happens goes on at the person's own speed. The gap is too small for the room to
// meet instead, and it has to last for three of the host's messages.
async function ownSpeed(who, what, act) {
  await who.do('shift', { by: -250 });
  const speed = async () => (await who.do('frames')).speed;
  try { await until('a faster film', async () => await speed() > 1, 30000); } catch { return check(false, `the film of somebody ${what} was faster before`, await speed()); }
  await act();
  await sleep(1000);
  check(await speed() === 1, `somebody ${what}`, await speed());
}
const together = (...names) => until('all are in the room', async () => (await Promise.all(people.map(p => p.isWith(...names)))).every(Boolean), 60000);
const plays = () => until('all play', () => people.every(p => p.film === 'a' && p.plays), 60000);

clear(PART);
try {
  host = new Ours('Eva', PART);
  const guest = new Ours('Fran', PART), late = new Ours('Gus', PART);
  people = [host, guest];
  const room = await host.hosts();
  await guest.joins(room, host.file);
  await together('Eva', 'Fran');
  await host.open('a');
  await plays();
  await late.joins(room, host.file);
  people.push(late);
  await together('Eva', 'Fran', 'Gus');
  await look('a film has begun, and one more has come while it plays', plays);
  await look('the host pauses for three seconds', async () => { await host.pause(); await sleep(3000); await host.play(); });
  await look('a guest goes ten seconds on', () => guest.on());
  await look('the host goes to the middle', () => host.middle());
  // As after a jump that took long. Our script does not see this one, so nobody follows.
  await look('one guest falls 2 s back, the other gets 700 ms ahead', () => Promise.all([guest.do('shift', { by: -2000 }), late.do('shift', { by: 700 })]), { ms: LONG });
  // Too little for the original's rule to correct it: it leaves alone what is less than a second away.
  await stands('the host pauses while one guest is 900 ms behind, the other 900 ms ahead', async () => { await Promise.all([guest.do('shift', { by: -900 }), late.do('shift', { by: 900 })]); await sleep(1500); await host.pause(); });
  await stands('a guest who is 900 ms behind pauses', async () => { await guest.do('shift', { by: -900 }); await sleep(1500); await guest.pause(); });
  const settled = rows.filter(([what, , , t, by]) => t >= (/falls/.test(what) ? LONG - 10000 : 20000) && !Number.isNaN(by)).map(row => Math.abs(row[4]));
  say(`\n      20 s after each, and 50 s after the fall: half of the time under ${least(settled, .5)} ms, 95 % under ${least(settled, .95)} ms, at most ${Math.max(...settled)} ms`);
  say(`      in a pause: at most ${Math.max(...stood[1])} ms after a second, ${Math.max(...stood[7])} ms after seven`);
  check(least(settled, .95) < CLOSE, `everybody is within ${CLOSE} ms of everybody then`, close);
  check(Math.max(...stood[7]) < CLOSE, `and in a pause`, stood);

  say('\n=== nobody is left with a speed of ours');
  await ownSpeed(late, 'who leaves the room', () => late.leaves());
  await ownSpeed(guest, 'whose host goes to the next episode', async () => { await host.open('b'); await until('the next episode plays', () => [host, guest].every(p => p.film === 'b' && p.plays), 60000); });
  await ownSpeed(guest, 'whose page loads again', () => guest.do('ask', { js: 'setTimeout(() => location.reload(), 50) && 1' }));
  await until('the film is back', () => guest.film === 'b' && guest.plays, 60000);
  await ownSpeed(guest, 'whose program of ours dies', () => guest.do('die'));
  await sleep(3000);
  check(guest.plays, 'their film goes on', guest.came());
  say(`      load of the computer: ${loadavg()[0].toFixed(1)}`);
} catch (e) { check(false, 'came to an end: ' + e.stack, null); evidence(people, Date.now() - 20000); }
writeFileSync(`${BASE}/${PART}/apart.csv`, 'what,one,other,ms after,one before other in ms\n' + rows.map(([what, ...row]) => [`"${what}"`, ...row].join()).join('\n') + '\n');
await goHome('room', PART, people);
verdict();
