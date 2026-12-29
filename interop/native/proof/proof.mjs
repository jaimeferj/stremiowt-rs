// The rooms of ../proof.sh. Every person has a computer of their own (computers.mjs); here they act, one after the other, and
// after every act both players must have done exactly what was meant, once, and nothing may have gone back to the room.
import { LENGTH, Original, Ours, Windows, sleep, until } from './computers.mjs';
import { check, clear, evidence, goHome, say, seconds, verdict } from './judge.mjs';

const ACTIONS = ['play', 'pause', 'seek', 'open'];
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
let people = [];

// What somebody told the room since then. Our host talks to its own relay without a network: what the others hear is theirs, too.
function told(who, since) {
  const heard = who.posts ? who.posted : people.find(p => p !== who).heard.filter(m => m.msg.from === who.name);
  return heard.filter(m => m.at >= since && ACTIONS.includes(m.msg.type)).map(m => m.msg.type);
}

// What nobody meant since then: a change of a player, or something told to the room.
const unmeant = since => people.flatMap(p => [...['pause', 'film', 'clip'].flatMap(what => p.changes(what, since)), ...p.jumps(since), ...told(p, since)].map(it => [p.name, it]));

// `actor` does something and `other` has to follow. `wanted`: what the person tells the room (`type`), the changes of `pause`, how
// many jumps and how far (`by`), and where both are at the end (`near`). A film of its own, from its start: `film`.
// A key that was taken for `held` counts from its first press too: only how far the film has come meanwhile is let pass.
async function step(what, actor, other, act, { type, pauses = [], jumps = 0, by, film, near = film ? 0 : undefined }) {
  const since = Date.now(), wrong = {}, held = await act() === 'held';
  // Windows can take seven seconds to open a film, and only then everybody starts.
  await sleep(!film ? 6500 : people.some(p => p instanceof Windows) ? 12000 : 9000);
  const both = [actor, other], first = p => p.events.find(e => e.at >= since && (film ? e.what === 'film' : jumps ? e.jump : e.what === 'pause'))?.at;
  // The original's player is looked at ten times a second, but what it tells the room is noted at once.
  const begun = Math.min(first(actor), ...actor.posted.filter(m => m.at >= since && m.msg.type === type).map(m => m.at));
  for (const p of both) {
    const jumped = p.jumps(since), did = { pauses: p.changes('pause', since), jumps: jumped.map(j => [seconds(j.from), seconds(j.to)]) };
    // The script leaves the player before it opens another film.
    [did.films, did.clips] = ['film', 'clip'].map(what => p.changes(what, since).filter(Boolean));
    // Everybody waits until all have the film: pauses are part of it, but at the end both play.
    if (film ? p.paused !== false : !same(did.pauses, pauses)) wrong[p.name + ' pauses'] = did.pauses;
    const brought = held && p === other && jumped.length === 1 && jumped[0].to > jumped[0].from && jumped[0].to - jumped[0].from < 3000;
    if (!film && did.jumps.length !== jumps && !brought) wrong[p.name + ' jumps'] = did.jumps;
    if (by && p === actor && !jumped.every(j => Math.abs(j.to - j.from - by) < 1500)) wrong[p.name + ' jumps far'] = did.jumps;
    if (!same([did.films, did.clips], film ? [[film], [film]] : [[], []])) wrong[p.name + ' films'] = [did.films, did.clips];
    if (near !== undefined && !(p.position() > near - 1000 && p.position() < near + 12000)) wrong[p.name + ' is at'] = seconds(p.position());
    if (p.paused ? p.came() !== 0 : !p.plays) wrong[p.name + ' came in two seconds'] = seconds(p.came());
  }
  if (!same(told(actor, since), [type])) wrong[actor.name + ' tells'] = told(actor, since);
  if (told(other, since).length) wrong[other.name + ' tells'] = told(other, since);
  const apart = Math.abs(actor.position() - other.position());
  // As in the original, the host's regular `sync` corrects a player only from 2.5 s on, and what somebody does from 1 s on. That goes by the
  // time that was told, and the player of the person who paused still shows a picture or two after it.
  if (!(apart < (actor.paused && !held ? 1100 : 2500))) wrong.apart = seconds(apart);
  const ok = check(!Object.keys(wrong).length, `${what}: ${other.name} follows after ${first(other) - begun} ms; ${seconds(apart)} apart`, wrong);
  if (!ok) evidence(people, since);
}
// `guest` tries what only `host` may do: the film of the host goes on as if nothing were, and the guest is brought back.
async function refused(what, guest, host, act, tried) {
  const since = Date.now(), wrong = {};
  await act();
  await sleep(6500);
  if (host.changes('pause', since).length || host.jumps(since).length || host.changes('film', since).length || !host.plays) wrong[host.name] = 'did not go on';
  if (told(guest, since).length) wrong[guest.name + ' tells'] = told(guest, since);
  if (!tried(since)) wrong[guest.name] = 'has not done it at all';
  const apart = Math.abs(guest.position() - host.position());
  if (!guest.plays || !(apart < 2500)) wrong.end = { paused: guest.paused, came: seconds(guest.came()), apart: seconds(apart) };
  if (!check(!Object.keys(wrong).length, `${what}: ${host.name}'s film goes on, and ${guest.name} is back; ${seconds(apart)} apart`, wrong)) evidence(people, since);
}
// The keys of the chat are also keys of the player.
async function chat(from, to, text, way) {
  const since = Date.now();
  await from.say(text, way);
  await sleep(1500);
  const seen = { [to.name]: await to.lines(text), [from.name]: await from.lines(text), unmeant: unmeant(since) };
  if (!check(seen[to.name] === 1 && seen[from.name] === 1 && !seen.unmeant.length, `${from.name} writes in the chat: once in both pages, and no film notices`, seen)) evidence(people, since);
}
async function controls(host, guest, on) {
  const since = Date.now();
  await host.controls(on);
  await until(`${guest.name} knows`, async () => await guest.locked() === on, 10000);
  await sleep(1000); // what a player does is told a little later
  if (!check(!unmeant(since).length, `${host.name} turns the host controls ${on ? 'on' : 'off'}: ${guest.name} knows, and no film notices`, unmeant(since))) evidence(people, since);
}
// `from` offers the role of the host to `to`, who says yes or no, all in the middle of the film: it must not notice.
async function pass(from, to, yes = true) {
  const since = Date.now(), host = yes ? to : from, wrong = {};
  await from.offers();
  await until(`${to.name} is asked`, () => to.asked(), 10000);
  await to.picture('asked');
  await to.answers(yes);
  await until(`both know that ${host.name} is the host`, async () => await from.hostNow() === host.name && await to.hostNow() === host.name && !await to.asked(), 10000);
  await sleep(6500);
  const apart = Math.abs(from.position() - to.position());
  if (unmeant(since).length) wrong.unmeant = unmeant(since);
  // Nor may the room wait, or be told again where it is: the sync of every 5 s is all there is.
  const more = people.flatMap(p => [...p.posted, ...p.heard]).filter(({ at, msg }) => at >= since && (['wait', 'go'].includes(msg.type) || msg.type === 'sync' && msg.force));
  if (more.length) wrong.more = more.map(({ msg }) => msg);
  if (!from.plays || !to.plays || !(apart < 2500)) wrong.end = { [from.name]: seconds(from.came()), [to.name]: seconds(to.came()), apart: seconds(apart) };
  const what = `${from.name} offers the role of the host, and ${to.name} says ${yes ? 'yes' : 'no'}: both know that ${host.name} is the host, and no film notices`;
  if (!check(!Object.keys(wrong).length, `${what}; ${seconds(apart)} apart`, wrong)) evidence(people, since);
}

// Two of our program talk over one stream all the time, or in numbered requests where none gets through. In the room of an original,
// ours does as an original guest does, and tries no stream.
function way(host, guest, through, since) {
  const all = [...guest.posted, ...guest.heard].filter(m => m.at >= since), { streams } = guest;
  const how = !(host instanceof Ours) ? 'plain requests' : through ? 'one stream' : 'numbered requests', otherwise = all.filter(m => m.how !== how).length;
  const tried = how === 'plain requests' ? !streams.length : how === 'one stream' ? streams.length === 1 : streams.length;
  check(tried && all.length && !otherwise, `${guest.name} and the relay talked in ${how} all the time: ${all.length} messages`, { streams, otherwise, all: all.length });
}

// What two people do in a room.
async function everything(host, guest) {
  const both = { host: [host, guest], guest: [guest, host] };
  await step(`${host.name} opens the first episode`, ...both.host, () => host.open('a'), { type: 'open', film: 'a' });
  for (const [who, [me, other]] of Object.entries(both)) {
    const next = who === 'host' ? 'b' : 'a';
    say(`--- ${me.name} (${who}) acts`);
    await pauses(me, other);
    await step(`${me.name} goes 10 s on`, me, other, () => me.on(), { type: 'seek', jumps: 1, by: 10000 });
    await step(`${me.name} goes to the middle`, me, other, () => me.middle(), { type: 'seek', jumps: 1, near: LENGTH / 2 });
    await step(`${me.name} opens the ${next === 'a' ? 'first' : 'next'} episode`, me, other, () => me.open(next), { type: 'open', film: next });
  }
  await chat(guest, host, 'nice film', 'page');
  await chat(host, guest, 'it is a good one', 'page');
  await host.picture('film'); await guest.picture('film');
  say('--- host controls');
  await locks(host, guest);
}
async function pauses(me, other, when = '') {
  await step(`${when}${me.name} pauses`, me, other, () => me.pause(), { type: 'pause', pauses: [true] });
  await step(`${when}${me.name} resumes`, me, other, () => me.play(), { type: 'play', pauses: [false] });
}
async function locks(host, guest) {
  await controls(host, guest, true);
  await refused(`on, and ${guest.name} pauses`, guest, host, () => guest.pause(), since => guest.changes('pause', since).includes(true));
  await refused(`on, and ${guest.name} goes to the middle`, guest, host, () => guest.middle(), since => guest.jumps(since).length);
  await pauses(host, guest, 'on, and ');
  await controls(host, guest, false);
  await pauses(guest, host, 'off again, and ');
}
// The role of the host goes to the guest and back, and at the end the guest has it.
async function passing(home, guest) {
  await step(`${home.name} opens the first episode`, home, guest, () => home.open('a'), { type: 'open', film: 'a' });
  await pass(home, guest);
  say(`--- ${guest.name} is the host`);
  await pauses(guest, home);
  await pauses(home, guest);
  await step(`${guest.name} goes to the middle`, guest, home, () => guest.middle(), { type: 'seek', jumps: 1, near: LENGTH / 2 });
  await step(`${guest.name} opens the next episode`, guest, home, () => guest.open('b'), { type: 'open', film: 'b' });
  await locks(guest, home);
  await pass(guest, home, false);
  await pass(guest, home);
  say(`--- ${home.name} is the host again`);
  await locks(home, guest);
  await step(`${guest.name} opens the first episode`, guest, home, () => guest.open('a'), { type: 'open', film: 'a' });
  await pass(home, guest);
}

async function room(part, title, host, guest, through = true, acts = everything) {
  say(`\n=== ${title}`);
  people = [host, guest];
  const begin = Date.now();
  try {
    const code = await host.hosts();
    say(`      ${host.name} hosts, after ${seconds(Date.now() - begin)}`);
    await guest.joins(code, host.file, through);
    await until('both are in the room', async () => await host.isWith(host.name, guest.name) && await guest.isWith(host.name, guest.name), 60000);
    check(true, `${guest.name} is in ${host.name}'s room, and both see that`);
    // Until then a guest does not know what kind of relay it is. What it said and asked before may still be on its way.
    if (host instanceof Ours && guest instanceof Ours) { await until('a stream is tried', () => guest.streams.length); await sleep(1000); }
    const talk = Date.now();
    await chat(host, guest, 'hello from the host');
    await chat(guest, host, 'hello from the guest');

    await acts(host, guest);

    say(`--- ${guest.name} goes`);
    const since = Date.now(), at = guest.position(), { clip } = guest;
    await guest.leaves();
    if (acts === passing) { await until(`${host.name} is the host again`, async () => await host.hostNow() === host.name, 5000); check(true, `${guest.name} was the host, and with that ${host.name} is it again`); }
    await until(`${host.name} sees that ${guest.name} is gone`, () => host.isWith(host.name), 70000);
    if (guest instanceof Ours) way(host, guest, through, talk);
    await sleep(8000); // our program loads the page again, and Stremio opens the film again
    check(await host.isWith(host.name) && host.plays && !host.jumps(since).length && !host.changes('pause', since).length, `${host.name}'s film goes on without ${guest.name}`, { pauses: host.changes('pause', since), jumps: host.jumps(since) });
    if (guest instanceof Ours) {
      await until(`${guest.name}'s film plays`, () => guest.plays, 20000);
      const now = guest.position(), late = Date.now() - since;
      if (!check(guest.clip === clip && now > at - 1000 && now < at + late + 1000, `${guest.name}'s film goes on from where it was: ${seconds(at)}, and ${seconds(late)} later ${seconds(now)}`, { clip: guest.clip })) evidence(people, since);
    }
  } catch (e) {
    check(false, 'the room came to an end: ' + e.message, people.map(p => ({ name: p.name, paused: p.paused, film: p.film, at: seconds(p.position()) })));
    evidence(people, Date.now() - 20000);
    for (const p of people) await p.picture('end').catch(() => {});
  }
  await goHome('log', part, people);
  say(`      took ${seconds(Date.now() - begin)}`);
}

const parts = {
  host: ['ours hosts, the original is the guest', Ours, 'Ana', Original, 'Bea'],
  guest: ['the original hosts, ours is the guest', Original, 'Carla', Ours, 'Dani'],
  both: ['ours hosts, and ours is the guest', Ours, 'Eva', Ours, 'Fran'],
  requests: ['ours hosts, and ours is the guest, where no stream gets through', Ours, 'Ida', Ours, 'Jon', false],
  pass: ['two of ours, and the role of the host goes from one to the other', Ours, 'Kim', Ours, 'Lou', true, passing],
  // For ../../windows/proof.sh.
  'windows-host': ['ours on Windows hosts, the original is the guest', Windows, 'Ines', Original, 'Jan'],
  'windows-guest': ['the original hosts, ours on Windows is the guest', Original, 'Kim', Windows, 'Leo'],
  'windows-linux': ['ours on Windows hosts, ours on Linux is the guest', Windows, 'Mara', Ours, 'Nils'],
  'linux-windows': ['ours on Linux hosts, ours on Windows is the guest', Ours, 'Olga', Windows, 'Pau'],
  'windows-linux-pass': ['the same, and the role of the host goes from Windows to Linux and back', Windows, 'Quim', Ours, 'Rita', true, passing],
  'linux-windows-pass': ['the same, and the role of the host goes from Linux to Windows and back', Ours, 'Sam', Windows, 'Tere', true, passing],
  original: ['the original with itself', Original, 'Gil', Original, 'Hana'],
};
const wanted = process.argv.slice(2);
for (const part of wanted.length ? wanted : ['host', 'guest', 'both']) {
  if (!parts[part]) throw new Error('no such part: ' + part);
  const [title, Host, host, Guest, guest, ...how] = parts[part];
  clear(part);
  await room(part, title, new Host(host, part), new Guest(guest, part), ...how);
}
verdict();
