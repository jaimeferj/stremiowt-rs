// Which hosts our script contacts in Stremio's page: see page.sh. The person has a proxy here, and the app asks it for every address
// outside this computer. It writes them down and lets none through, so nothing ever answers.
import { spawn } from 'node:child_process';
import { rmSync } from 'node:fs';
import http from 'node:http';
import { Program, check, done, opened, until } from './stremio.mjs';

const { HERE, T } = process.env, PROXY = 8795;
rmSync(`${T}/opened.log`, { force: true });
const asked = []; // the hosts, in order
let last = 0; // when the latest was asked for
const note = host => { asked.push(host); last = Date.now(); };
http.createServer((req, res) => { note(new URL(req.url, 'http://no-proxy.example').hostname); res.writeHead(502).end(); })
  .on('connect', (req, socket) => { note(req.url.replace(/:\d+$/, '')); socket.on('error', () => {}).end('HTTP/1.1 502 Bad Gateway\r\n\r\n'); })
  .listen(PROXY, '127.0.0.1').unref();
const hosts = (from = 0) => [...new Set(asked.slice(from))].sort();
// Stremio's page tries again what did not work, for a while.
const quiet = () => {
  const start = Date.now();
  return until('nobody asks for anything', () => Date.now() - Math.max(last, start) > 8000, 120000);
};

console.log('--- Stremio without us');
// The same for both, or the comparison means nothing. Stremio's server also asks itself for a film, to try the graphics card.
const proxy = `http://127.0.0.1:${PROXY}`, settings = { http_proxy: proxy, https_proxy: proxy, no_proxy: '127.0.0.1,localhost' };
const alone = spawn(`${HERE}/stand-in/flatpak`, ['run', '--no-session-bus', 'com.stremio.Stremio'],
  { env: { ...process.env, GIO_USE_PROXY_RESOLVER: 'libproxy', ...settings }, stdio: 'ignore', detached: true });
await until('Stremio asks for something', () => asked.length, 90000);
await quiet();
const stremios = hosts();
const ended = new Promise(end => alone.on('close', end));
process.kill(-alone.pid);
await ended;
check(stremios.length > 0, 'it contacts these by itself', stremios);

console.log('\n--- with us');
let counted = asked.length; // what was asked before this has been looked at
const p = new Program(settings);
await until('found', () => p.lines.includes('found'));
await p.ask('start');
await p.event('attached');
await until('Stremio has drawn its page', () => p.eval('document.querySelectorAll("#app a").length > 5'), 60000);
await quiet();
const start = hosts(counted);
counted = asked.length;
check(start.length > 0 && start.every(host => stremios.includes(host)), 'the page opens, and our script adds no host', start);

// What happens in the page, and exactly the hosts that it may contact. Each step begins where the one before ended, so that nothing
// is asked for unseen. The browser is another way out, which no proxy sees.
const contacted = new Set();
async function step(what, expected, act) {
  await act();
  await until(what, () => expected.every(host => hosts(counted).includes(host)), 30000).catch(() => {});
  await quiet();
  const seen = hosts(counted);
  counted = asked.length;
  seen.forEach(host => contacted.add(host));
  check(JSON.stringify(seen) === JSON.stringify([...expected].sort()) && !opened().length, what, [...seen, ...opened()]);
}
const ELSEWHERE = 'https://elsewhere.example.net/x.jpg';
const film = (n, poster) => ({ id: 'tt000000' + n, name: 'Film ' + n, year: 2000 + n, genres: ['Drama'], rating: '7', poster });
const poster = (n, host = 'images') => `https://${host}.metahub.space/poster/small/tt000000${n}/img`;
// Pictures from other places that look a little like the right ones.
const bad = [ELSEWHERE, 'https://images.metahub.space.example.net/x.jpg', 'https://example.net/images.metahub.space/x.jpg', 'https://images.metahub.space@example.net/x.jpg',
  'http://images.metahub.space/x.jpg', 'https://images.metahub.space/x"), url("https://elsewhere.example.net/y.jpg'];
const drawn = (selector, n) => until(selector, () => p.eval(`document.querySelectorAll(${JSON.stringify(selector)}).length >= ${n}`));
const press = selector => p.eval(`(document.querySelector(${JSON.stringify(selector)}).click(), 1)`);
const panel = more => p.eval(`(window.__wt.panel(${JSON.stringify({ mode: 'room', connected: true, room: 'TEST12', host: true, admin: false, members: ['Ana', 'Bruno'], ...more })}), 1)`);
const spin = more => p.deliver({ type: 'roulette-spin', round: 1, by: 'Bruno', mode: 'classic', source: 'taste', winner: 0, picks: [0], host: true, common: ['Drama'], ...more });

await step('a room, its panel, a notice and a line of chat', [], async () => {
  await panel({});
  await p.deliver({ type: 'status', text: 'Ana, Bruno', members: ['Ana', 'Bruno'], count: 2 });
  await p.deliver({ type: 'toast', text: 'hello' });
  await p.deliver({ type: 'chat', from: 'Bruno', text: `look ${ELSEWHERE}` });
  await press('#wt-fab');
  await drawn('#wt-panel button', 1);
});
await press('#wt-fab');
await step('GIFs in the chat', ['i.giphy.com', 'media.giphy.com', 'media.tenor.com'], async () => {
  for (const gif of ['https://media.giphy.com/media/a/giphy.gif', 'https://i.giphy.com/a.gif', 'https://media.tenor.com/a/b.gif']) await p.deliver({ type: 'chat', from: 'Bruno', text: '', gif });
  await drawn('#wt-chat img', 3);
});
await step('GIFs from elsewhere', [], async () => {
  for (const gif of [ELSEWHERE, 'https://media.giphy.com.example.net/a.gif', 'https://media.giphy.com@example.net/a.gif']) await p.deliver({ type: 'chat', from: 'Bruno', text: 'a GIF', gif });
});
await step('the search for GIFs', ['media1.giphy.com'], async () => {
  await panel({ gifs: true });
  await p.key('t', 'KeyT');
  await drawn('#wt-chatbar .wt-gifbtn', 1);
  await press('#wt-chatbar .wt-gifbtn');
  const { id } = await until('the search', () => p.since(0, ['gif-search'])[0]);
  const gif = 'https://media1.giphy.com/media/a/giphy.gif';
  await p.deliver({ type: 'gifs', id, results: [{ gif, preview: gif }, { gif, preview: ELSEWHERE }] });
  await drawn('#wt-chatbar .wt-grid img', 1);
});
for (let i = 0; i < 2; i++) await p.key('Escape'); // the search, and then the line of chat
await step('the roulette, up to the film', ['images.metahub.space'], async () => {
  await spin({ items: [film(1, poster(1)), film(2, poster(2)), film(3, ELSEWHERE)], reels: [[0, 1, 2]] });
  await until('the film', () => p.eval(`!!document.querySelector('#wt-roulette .wt-r-result')`));
});
await step('the roulette with posters from elsewhere', [], async () => {
  await spin({ round: 2, battle: true, picks: [0, 1, 2], eliminated: [1, 2], items: bad.map((address, i) => film(i + 1, address)), reels: [[0, 3, 4], [1, 4, 5], [2, 5, 0]] });
  await until('the film', () => p.eval(`!!document.querySelector('#wt-roulette .wt-r-result')`), 90000);
});
await step('the roulette with hidden posters, and one from elsewhere behind the winner', [], async () => {
  await spin({ round: 3, mystery: true, items: [film(1, ELSEWHERE), film(2, poster(2))], reels: [[0, 1]] });
  await until('the film', () => p.eval(`!!document.querySelector('#wt-roulette .wt-r-result')`));
});
await step("the room's list", ['live.metahub.space'], async () => {
  await press('#wt-fab');
  await drawn('#wt-panel .wt-rlist', 1);
  await press('#wt-panel .wt-rlist');
  await p.deliver({ type: 'roulette-list', host: true, max: 50, films: [film(4, poster(4, 'live')), ...bad.map((address, i) => film(i + 5, address))] });
  await drawn('#wt-roulette .wt-tile', 1 + bad.length);
});
await step('a search for a film', ['v3-cinemeta.strem.io'], () => p.eval(`(() => { const s = document.querySelector('#wt-roulette .wt-search'); s.value = 'dune'; s.oninput(); return 1; })()`));
await step('a closer look at one from elsewhere', ['v3-cinemeta.strem.io'], async () => {
  await p.eval(`(document.querySelectorAll('#wt-roulette .wt-tile')[1].click(), 1)`);
  await drawn('#wt-roulette .wt-prev-pic', 1);
});

check(counted === asked.length && !hosts().some(host => /example/.test(host)), 'nobody was sent elsewhere, at any time');
console.log(`contacted: ${[...contacted].sort().join(' ')}`);
done();
