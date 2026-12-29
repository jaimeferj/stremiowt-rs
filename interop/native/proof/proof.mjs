// The rooms of ../proof.sh. Every person has a computer of their own (computers.mjs); here they act, one after the other, and
// after every act both players must have done exactly what was meant, once, and nothing may have gone back to the room.
import { mkdirSync, rmSync, writeFileSync } from 'node:fs';
import { BASE, LENGTH, Original, Ours, Windows, sleep, stopAll, until } from './computers.mjs';

const ACTIONS = ['play', 'pause', 'seek', 'open'];
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
const seconds = ms => ms === null ? '?' : (ms / 1000).toFixed(1) + ' s';
let failed = 0, people = [];
const say = text => console.log(text);
function check(ok, what, seen) {
  if (!ok) failed++;
  say((ok ? 'ok    ' : 'WRONG ') + what + (ok ? '' : ' · ' + JSON.stringify(seen)));
  return ok;
}

// What somebody told the room since then. Our host talks to its own relay without a network: what the others hear is theirs, too.
function told(who, since) {
  const heard = who.posts ? who.posted : people.find(p => p !== who).heard.filter(m => m.msg.from === who.name);
  return heard.filter(m => m.at >= since && ACTIONS.includes(m.msg.type)).map(m => m.msg.type);
}
// Everything of both since then, for a step that went wrong.
function evidence(since) {
  const lines = people.flatMap(p => [
    ...p.events.filter(e => e.at >= since && e.what !== 'time').map(e => [e.at, `${p.name} ${e.what} ${e.value}`]),
    ...p.jumps(since).map(j => [j.at, `${p.name} jumps from ${seconds(j.from)} to ${seconds(j.to)}`]),
    ...p.posted.filter(m => m.at >= since).map(m => [m.at, `${p.name} -> ${JSON.stringify(m.msg)}`]),
    ...p.heard.filter(m => m.at >= since).map(m => [m.at, `${p.name} <- ${JSON.stringify(m.msg)}`])]);
  for (const [at, text] of lines.sort((a, b) => a[0] - b[0])) say(`        +${String(at - since).padStart(5)} ms  ${text.slice(0, 260)}`);
}

// `actor` does something and `other` has to follow. `wanted`: what the person tells the room (`type`), the changes of `pause`, how
// many jumps, and where both are at the end. A film of its own: `film`.
async function step(what, actor, other, act, { type, pauses = [], jumps = 0, film, near }) {
  const since = Date.now(), wrong = {};
  await act();
  await sleep(film ? 9000 : 6500);
  const both = [actor, other], first = p => p.events.find(e => e.at >= since && (film ? e.what === 'film' : jumps ? e.jump : e.what === 'pause'))?.at;
  // The original's player is looked at ten times a second, but what it tells the room is noted at once.
  const begun = Math.min(first(actor), ...actor.posted.filter(m => m.at >= since && m.msg.type === type).map(m => m.at));
  for (const p of both) {
    const did = { pauses: p.changes('pause', since), jumps: p.jumps(since).map(j => [seconds(j.from), seconds(j.to)]), films: p.changes('film', since).filter(Boolean) }; // the script leaves the player before it opens another film
    // Everybody waits until all have the film: pauses are part of it, but at the end both play.
    if (film ? p.paused : !same(did.pauses, pauses)) wrong[p.name + ' pauses'] = did.pauses;
    if (!film && did.jumps.length !== jumps) wrong[p.name + ' jumps'] = did.jumps;
    if (!same(did.films, film ? [film] : [])) wrong[p.name + ' films'] = did.films;
    if (near !== undefined && Math.abs(p.position() - near) > 12000) wrong[p.name + ' is at'] = seconds(p.position());
  }
  if (!same(told(actor, since), [type])) wrong[actor.name + ' tells'] = told(actor, since);
  if (told(other, since).length) wrong[other.name + ' tells'] = told(other, since);
  const apart = Math.abs(actor.position() - other.position());
  // The original corrects a player that plays only from 2.5 s on.
  if (!(apart < (actor.paused ? 1000 : 2500))) wrong.apart = seconds(apart);
  const ok = check(!Object.keys(wrong).length, `${what}: ${other.name} follows after ${first(other) - begun} ms; ${seconds(apart)} apart`, wrong);
  if (!ok) evidence(since);
}
// `guest` tries what only `host` may do: the film of the host goes on as if nothing were, and the guest is brought back.
async function refused(what, guest, host, act) {
  const since = Date.now(), wrong = {};
  await act();
  await sleep(6500);
  if (host.changes('pause', since).length || host.jumps(since).length || host.changes('film', since).length) wrong[host.name] = 'did not go on';
  if (told(guest, since).length) wrong[guest.name + ' tells'] = told(guest, since);
  const did = guest.changes('pause', since).length + guest.jumps(since).length;
  if (!did) wrong[guest.name] = 'has done nothing at all';
  const apart = Math.abs(guest.position() - host.position());
  if (guest.paused || !(apart < 2500)) wrong.end = { paused: guest.paused, apart: seconds(apart) };
  if (!check(!Object.keys(wrong).length, `${what}: ${host.name}'s film goes on, and ${guest.name} is back; ${seconds(apart)} apart`, wrong)) evidence(since);
}
async function chat(from, to, text, way) {
  await from.say(text, way);
  await sleep(1500);
  const [there, here] = [await to.lines(text), await from.lines(text)];
  check(there === 1 && here === 1, `${from.name} writes in the chat: once in both pages`, { [to.name]: there, [from.name]: here });
}

async function room(title, host, guest) {
  say(`\n=== ${title}`);
  people = [host, guest];
  const begin = Date.now();
  try {
    const code = await host.hosts();
    say(`      ${host.name} hosts, after ${seconds(Date.now() - begin)}`);
    await guest.joins(code, host.file);
    await until('both are in the room', async () => await host.sees(guest.name) && await guest.sees(host.name), 60000);
    check(true, `${guest.name} is in ${host.name}'s room, and both see that`);
    await chat(host, guest, 'hello from the host');
    await chat(guest, host, 'hello from the guest');

    const both = { host: [host, guest], guest: [guest, host] };
    await step(`${host.name} opens the first episode`, ...both.host, () => host.open('a'), { type: 'open', film: 'a' });
    for (const [who, [me, other]] of Object.entries(both)) {
      const next = who === 'host' ? 'b' : 'a';
      say(`--- ${me.name} (${who}) acts`);
      await step(`${me.name} pauses`, me, other, () => me.pause(), { type: 'pause', pauses: [true] });
      await step(`${me.name} resumes`, me, other, () => me.play(), { type: 'play', pauses: [false] });
      await step(`${me.name} goes 10 s on`, me, other, () => me.on(), { type: 'seek', jumps: 1 });
      await step(`${me.name} goes to the middle`, me, other, () => me.middle(), { type: 'seek', jumps: 1, near: LENGTH / 2 });
      await step(`${me.name} opens the ${next === 'a' ? 'first' : 'next'} episode`, me, other, () => me.open(next), { type: 'open', film: next });
    }
    await chat(guest, host, 'nice film', 'page');
    await host.picture('film'); await guest.picture('film');

    say('--- host controls');
    await host.controls(true);
    await until(`${guest.name} knows`, () => guest.locked(), 10000);
    await refused(`on, and ${guest.name} pauses`, guest, host, () => guest.pause());
    await refused(`on, and ${guest.name} goes to the middle`, guest, host, () => guest.middle());
    await step(`on, and ${host.name} pauses`, host, guest, () => host.pause(), { type: 'pause', pauses: [true] });
    await step(`on, and ${host.name} resumes`, host, guest, () => host.play(), { type: 'play', pauses: [false] });
    await host.controls(false);
    await until(`${guest.name} knows`, async () => !await guest.locked(), 10000);
    await step(`off again, and ${guest.name} pauses`, guest, host, () => guest.pause(), { type: 'pause', pauses: [true] });
    await step(`off again, and ${guest.name} resumes`, guest, host, () => guest.play(), { type: 'play', pauses: [false] });

    say(`--- ${guest.name} goes`);
    const since = Date.now();
    await guest.leaves();
    await until(`${host.name} sees that ${guest.name} is gone`, async () => !await host.sees(guest.name), 70000);
    await sleep(2000);
    check(!host.paused && !host.jumps(since).length && !host.changes('pause', since).length && host.film, `${host.name}'s film goes on without ${guest.name}`, { pauses: host.changes('pause', since), jumps: host.jumps(since) });
  } catch (e) {
    check(false, 'the room came to an end: ' + e.message, people.map(p => ({ name: p.name, paused: p.paused, film: p.film, at: seconds(p.position()) })));
    evidence(Date.now() - 20000);
    for (const p of people) await p.picture('end').catch(() => {});
  }
  for (const p of people) await p.ends();
  for (const p of people) for (const fault of p.faults) check(false, `${p.name}: ${fault}`, null);
  say(`      took ${seconds(Date.now() - begin)}`);
}

const parts = {
  host: () => room('ours hosts, the original is the guest', new Ours('Ana', 'host'), new Original('Bea', 'host')),
  guest: () => room('the original hosts, ours is the guest', new Original('Carla', 'guest'), new Ours('Dani', 'guest')),
  both: () => room('ours hosts, and ours is the guest', new Ours('Eva', 'both'), new Ours('Fran', 'both')),
  // For ../../windows/proof.sh.
  'windows-host': () => room('ours on Windows hosts, the original is the guest', new Windows('Ines', 'windows-host'), new Original('Jan', 'windows-host')),
  'windows-guest': () => room('the original hosts, ours on Windows is the guest', new Original('Kim', 'windows-guest'), new Windows('Leo', 'windows-guest')),
  'windows-linux': () => room('ours on Windows hosts, ours on Linux is the guest', new Windows('Mara', 'windows-linux'), new Ours('Nils', 'windows-linux')),
  'linux-windows': () => room('ours on Linux hosts, ours on Windows is the guest', new Ours('Olga', 'linux-windows'), new Windows('Pau', 'linux-windows')),
  original: () => room('the original with itself', new Original('Gil', 'original'), new Original('Hana', 'original')),
};
const wanted = process.argv.slice(2);
for (const name of wanted.length ? wanted : ['host', 'guest', 'both']) {
  if (!parts[name]) throw new Error('no such part: ' + name);
  rmSync(`${BASE}/${name}`, { recursive: true, force: true, maxRetries: 5, retryDelay: 1000 });
  mkdirSync(`${BASE}/${name}`, { recursive: true });
  await parts[name]();
  writeFileSync(`${BASE}/${name}/log.txt`, people.flatMap(p => p.log).sort((a, b) => a[0] - b[0]).map(([at, who, text]) => `${new Date(at).toISOString().slice(11, 23)} ${who.padEnd(8)} ${text}`).join('\n') + '\n');
  say(`      everything they said: ${BASE}/${name}/log.txt; pictures: ${BASE}/${name}/*/shots`);
}
stopAll();
say(failed ? `\n${failed} WRONG` : '\nall as expected');
process.exit(failed ? 1 : 0);
