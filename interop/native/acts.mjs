// A film that plays in the real app, and what a room does with it: the same for the app of Linux (film.mjs) and of Windows
// (../windows/stremio/link.mjs). Stremio is open with our script in it, and its page is drawn.
import { check, episode, player, screenshot, sleep, until } from './stremio.mjs';

export const room = { mode: 'room', connected: true, room: 'abc123', host: true, admin: false, members: ['Ana', 'Bruno · Stremio 5'] };
export const open = (p, address) => p.eval(`location.hash = ${JSON.stringify(address)}`);

export async function acts(p) {
  // What the app's player does, from what it tells the page.
  const watch = () => p.eval(`(() => { const log = window.__log = []; chrome.webview.addEventListener('message', e => { try {
    const [ev, x] = JSON.parse(e.data).args; if (ev === 'mpv-prop-change' && ['pause', 'time-pos', 'path'].includes(x.name)) log.push([Date.now(), x.name, x.data]); } catch {} }); return 1; })()`);
  await until('Stremio has drawn its page', () => p.eval('document.querySelectorAll("#app a").length > 5'));
  await watch();
  const ACTIONS = ['open', 'play', 'pause', 'seek', 'need-sync'];
  // Does something and gives what followed: the messages of the page, and what the player did.
  async function act(what, ms = 2500) {
    const before = await p.state(), at = Date.now();
    await p.eval('window.__log.length = 0');
    await what();
    await sleep(ms);
    const log = await p.eval('window.__log.splice(0)'), jumps = [];
    let last = before && [at, before.time / 1000];
    for (const [when, name, v] of log) if (name === 'time-pos') {
      if (last && (v < last[1] - 1 || v > last[1] + (when - last[0]) / 1000 + 1)) jumps.push(Math.round(v));
      last = [when, v];
    }
    return { sent: p.since(at, ACTIONS), jumps, pauses: log.filter(l => l[1] === 'pause').map(l => l[2]), paths: log.filter(l => l[1] === 'path' && l[2]).map(l => l[2].slice(-5)), state: await p.state() };
  }
  const near = (ms, s) => Math.abs(ms / 1000 - s) < 1;
  const go = address => () => open(p, address);
  let from, r = await act(go(player('a')), 6000);
  check(r.sent.length === 1 && r.sent[0].type === 'open' && r.sent[0].hash === episode('a') && r.sent[0].v5 === player('a'), 'person opens an episode: one message', r.sent.map(m => m.type));
  check(r.state && !r.state.paused && r.state.length === 120000 && r.state.time > 2000, 'it plays', r.state?.time);
  await screenshot('film');

  console.log('\n--- guests act on it');
  const film = name => ({ hash: episode(name), v5: player(name) });
  const guest = (type, more) => () => p.deliver({ type, from: 'Bruno', ...film('a'), ...more });
  async function follows(what, does, wanted, ms) {
    r = await act(does, ms);
    check(!r.sent.length, what + ': nothing goes back to the room', r.sent);
    check(wanted(r), what, { ...r, sent: undefined, state: { paused: r.state?.paused, time: r.state?.time } });
  }
  const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
  // What mpv plays may be told twice, because our script asks again: see mpv-observe-prop in inject.js.
  const plays = (r, file) => r.paths.length > 0 && r.paths.every(path => path === file);
  const now = async () => (await p.state()).time;
  await follows('guest pauses', async () => guest('pause', { time: await now() })(), r => r.state.paused && same(r.pauses, [true]) && !r.jumps.length);
  await follows('guest plays', async () => guest('play', { time: await now() })(), r => !r.state.paused && same(r.pauses, [false]) && !r.jumps.length);
  await follows('guest goes to 60 s', guest('seek', { time: 60000, paused: false }), r => same(r.jumps, [60]) && near(r.state.time, 62.5) && !r.state.paused);
  await follows('guest goes back to 20 s', guest('seek', { time: 20000, paused: false }), r => same(r.jumps, [20]) && near(r.state.time, 22.5) && !r.state.paused);
  await follows('guest pauses again', async () => guest('pause', { time: await now() })(), r => r.state.paused && !r.jumps.length);
  await follows('guest goes to 40 s, paused', guest('seek', { time: 40000, paused: true }), r => r.state.paused && r.state.time === 40000);
  await follows('guest plays from there', guest('play', { time: 40000 }), r => !r.state.paused && near(r.state.time, 42.5));
  await follows('the room is 1 s ahead', async () => guest('sync', { time: await now() + 1000, paused: false })(), r => !r.jumps.length && !r.pauses.length);
  await follows('the room is 6 s ahead', async () => guest('sync', { time: await now() + 6000, paused: false })(), r => r.jumps.length === 1 && !r.pauses.length);
  await follows('somebody is still loading', () => p.deliver({ type: 'wait', names: ['Bruno'] }), r => r.state.paused && same(r.pauses, [true]));
  await follows('all are ready', async () => p.deliver({ type: 'go', time: await now(), paused: false, exact: true, hash: episode('a') }), r => !r.state.paused && same(r.pauses, [false]) && !r.jumps.length);
  r = await act(() => p.deliver({ type: 'open', from: 'Bruno', ...film('b') }), 7000);
  check(same(r.sent.map(m => m.type), ['need-sync']) && plays(r, 'b.mp4') && r.state.hash === episode('b') && !r.state.paused,
    'guest opens another episode: it plays, the room is asked where it is, no "open" goes back', { sent: r.sent.map(m => m.type), paths: r.paths, state: r.state?.time });
  await follows('and all start together', () => p.deliver({ type: 'go', time: 0, paused: false, exact: true, hash: episode('b') }), r => !r.state.paused && near(r.state.time, 2.5));
  await screenshot('guest-opened');

  console.log('\n--- the person acts on it');
  const key = (key, code = key, shiftKey = false) => () => p.key(key, code, shiftKey);
  async function tells(what, does, type, wanted, ms) {
    r = await act(does, ms);
    check(r.sent.length === 1 && r.sent[0].type === type && wanted(r), `${what}: one "${type}"`, { sent: r.sent.map(m => [m.type, m.time]), state: { paused: r.state?.paused, time: r.state?.time } });
  }
  await tells('space', key(' ', 'Space'), 'pause', r => r.state.paused);
  await tells('space', key(' ', 'Space'), 'play', r => !r.state.paused);
  await tells('right', key('ArrowRight'), 'seek', r => r.jumps.length === 1 && near(r.sent[0].time, r.jumps[0]));
  await tells('left', key('ArrowLeft'), 'seek', r => r.jumps.length === 1 && near(r.sent[0].time, r.jumps[0]));
  await go('#/')();
  await sleep(2000);
  await tells('the other episode', go(player('a')), 'open', r => r.sent[0].hash === episode('a') && r.state?.hash === episode('a'), 6000);
  await tells('"next episode" in the player', key('N', 'KeyN', true), 'open', r => r.sent[0].hash === episode('b') && plays(r, 'b.mp4') && r.state?.hash === episode('b'), 6000);

  console.log('\n--- only the host may act');
  await p.deliver({ type: 'status', ...room, host: false, admin: true });
  r = await act(key(' ', 'Space'));
  check(same(r.sent.map(m => m.type), ['need-sync']), 'space of a guest who may not: only asks where the room is', r.sent.map(m => m.type));
  await p.deliver({ type: 'sync', force: true, ...film('b'), time: await now(), paused: false });
  await sleep(500);
  check(!(await p.state()).paused, 'and the room puts it right');
  await p.deliver({ type: 'status', ...room });

  console.log('\n--- leaving a room, with the film open, after a friend has gone back in it');
  await guest('seek', { ...film('b'), time: 90000, paused: false })();
  await sleep(3000);
  // Not a whole number, as a friend's player often tells it: mpv's 24.560000000000002 s are 24560.000000000004 ms.
  await guest('seek', { ...film('b'), time: 60000.00000000001, paused: false })();
  await sleep(3000);
  from = Date.now();
  p.say('reload');
  await p.event('attached', from);
  await until('Stremio opens the film again', () => p.state());
  await sleep(1000);
  r = await p.state();
  check(r.hash === episode('b') && r.time > 55000 && r.time < 70000, 'the page is new, and Stremio itself goes on with the film, not from its furthest point', r.time);
  const after = p.since(from, ACTIONS).map(m => m.type);
  check(after.length && after.every(type => type === 'need-sync'), 'and nobody is told that somebody chose it', after);
  await screenshot('after-reload');
}
