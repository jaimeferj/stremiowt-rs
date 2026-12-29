// Two real apps in one room, each with the real page, link and session, and the real relay: see subtitles.sh.
import http from 'node:http';
import { createReadStream, mkdirSync, rmSync, statSync } from 'node:fs';
import { deflateSync } from 'node:zlib';
import { Program, check, done, screenshot, shell, sleep, until } from './stremio.mjs';

const { T } = process.env, FILM = `${T}/clips/subtitles.mkv`, ID = 'tt0000012', ADDONS = 'http://127.0.0.1:8799';
const lasting = text => `1\n00:00:00,000 --> 00:03:00,000\n${text}\n`;
// As long as the one of a real film, with little that repeats.
const long = Array.from({ length: 1600 }, (_, i) => { const at = s => new Date(s * 1000).toISOString().slice(11, 19) + ',000';
  return `${i + 1}\n${at(i * 4)} --> ${at(i * 4 + 4)}\nLONG ${Array.from({ length: 9 }, (_, k) => (Math.imul(i * 9 + k + 1, 2654435761) >>> 0).toString(36)).join(' ')}\n`; }).join('\n');
const SUBTITLES = {
  spanish: { id: '1', lang: 'spa', file: 'es.srt', text: lasting('ESPAÑOL') },
  english: { id: '2', lang: 'eng', file: 'en.srt', text: lasting('ENGLISH') },
  rare: { id: '3', lang: 'eng', file: 'rare.srt', text: lasting('RARE') },
  long: { id: '4', lang: 'eng', file: 'long.srt', text: long },
  styled: { id: '5', lang: 'ger', file: 'styled.ass', text: '[Script Info]\nScriptType: v4.00+\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize\nStyle: Default,Arial,40\n\n[Events]\nFormat: Layer, Start, End, Style, Text\nDialogue: 0,0:00:00.00,0:03:00.00,Default,STYLED\n' },
};
const LISTS = { common: ['spanish', 'english'], anas: ['rare', 'long'], brunos: ['styled'] };

// The add-ons. Each person's address has a key of theirs, as with an account, and so have the subtitles they get.
const manifest = name => ({ id: name, version: '1.0.0', name, description: '', types: ['movie'], idPrefixes: ['tt'], resources: ['subtitles', ...(name === 'common' ? ['meta', 'stream'] : [])], catalogs: [] });
http.createServer((req, res) => {
  const [, key, addon, what, rest] = decodeURIComponent(req.url).split('?')[0].split('/');
  const give = (type, body) => res.writeHead(200, { 'access-control-allow-origin': '*', 'content-type': type }).end(typeof body === 'string' ? body : JSON.stringify(body));
  if (key === 'film') {
    const { size } = statSync(FILM), [, from, to] = /bytes=(\d+)-(\d*)/.exec(req.headers.range || '') || [], start = +(from || 0), end = to ? +to : size - 1;
    res.writeHead(from ? 206 : 200, { 'content-type': 'video/x-matroska', 'accept-ranges': 'bytes', 'content-length': end - start + 1, ...(from && { 'content-range': `bytes ${start}-${end}/${size}` }) });
    return createReadStream(FILM, { start, end }).on('error', () => res.destroy()).pipe(res);
  }
  if (!LISTS[addon]) return res.writeHead(404).end();
  if (what === 'manifest.json') return give('application/json', manifest(addon));
  if (what === 'meta') return give('application/json', { meta: { id: ID, type: 'movie', name: 'Film' } });
  if (what === 'stream') return give('application/json', { streams: [] });
  if (what === 'subtitles') return give('application/json', { subtitles: LISTS[addon].map(name => SUBTITLES[name]).map(({ id, lang, file }) => ({ id, lang, url: `${ADDONS}/${key}/${addon}/get/${file}` })) });
  give('text/plain', Object.values(SUBTITLES).find(s => s.file === rest).text);
}).listen(8799, '127.0.0.1').unref();

// Between Bruno and the relay: all that Ana's program tells Bruno's, and the other way round.
let relay, room = [];
const everything = [];
http.createServer((req, res) => {
  const note = parts => { try { const said = [JSON.parse(Buffer.concat(parts))].flat(); room.push(...said); everything.push(...said); } catch {} };
  const asked = [], got = [], on = http.request({ port: relay, host: '127.0.0.1', path: req.url, method: req.method, headers: req.headers }, answer => {
    res.writeHead(answer.statusCode, answer.headers);
    answer.on('data', part => { got.push(part); res.write(part); }).on('end', () => { note(got); res.end(); });
  }).on('error', () => res.destroy());
  res.on('close', () => on.destroy());
  req.on('data', part => { asked.push(part); on.write(part); }).on('end', () => { note(asked); on.end(); });
}).listen(8797, '127.0.0.1').unref();
const about = type => room.filter(m => m.type === 'rs-subtitle' + type);

// Stremio's player and its menu, found as our script finds them.
const LOOK = `(() => { const app = document.getElementById('app'), fibers = [app[Object.keys(app).find(k => k.startsWith('__reactContainer$'))].stateNode.current], found = {};
  while (fibers.length) { const f = fibers.pop(); if (f.sibling) fibers.push(f.sibling); if (f.child) fibers.push(f.child);
    if ([0, 11, 14, 15].includes(f.tag)) for (let h = f.memoizedState; h && typeof h === 'object' && 'next' in h; h = h.next) { const s = h.memoizedState;
      if (s && s.current && s.current.containerRef && s.current.addLocalSubtitles) found.video = s.current;
      if (Array.isArray(s) && s[0] && s[0].onExtraSubtitlesTrackSelected) found.menu = s[0]; } }
  return found; })()`;

class Person {
  constructor(name, addons) { Object.assign(this, { name, addons, key: `key-of-${name}` }); }
  async open() {
    const own = `${T}/people/${this.name}`, dir = kind => { mkdirSync(`${own}/${kind}`, { recursive: true }); return `${own}/${kind}`; };
    rmSync(own, { recursive: true, force: true });
    this.program = new Program({ XDG_DATA_HOME: dir('data'), XDG_CONFIG_HOME: dir('config'), XDG_CACHE_HOME: dir('cache'), WT_STREMIO_LOG: `${T}/${this.name}.log` });
    await until('found', () => this.program.lines.includes('found'));
    await this.program.ask('start');
    await this.program.event('attached');
    await until('Stremio has drawn its page', () => this.eval('document.querySelectorAll("#app a").length > 5'), 40000);
    for (const addon of this.addons) await this.eval(`core.dispatch(${JSON.stringify({ action: 'Ctx', args: { action: 'InstallAddon', args: { manifest: manifest(addon), transportUrl: this.address(addon), flags: {} } } })}).then(() => 1)`);
  }
  eval(js) { return this.program.eval(js); }
  address(addon) { return `${ADDONS}/${this.key}/${addon}/manifest.json`; }
  async enter(line) { this.program.say(line); return +(await until(line, () => this.program.lines.find(l => /^(host|join) \d+$/.test(l)))).split(' ')[1]; }
  async film() {
    const stream = deflateSync(JSON.stringify({ name: 'film', url: `${ADDONS}/film` })).toString('base64');
    await this.eval(`(location.hash = '#/player/' + ${JSON.stringify([stream, this.address('common'), this.address('common'), 'movie', ID, ID])}.map(encodeURIComponent).join('/'), 1)`);
    await until(this.name + ' has the film', () => this.eval(`(() => { const { video: v, menu: m } = ${LOOK}; return !!v && v.state.time > 0 && v.state.subtitlesTracks.length === 2 && !!m && m.extraSubtitlesTracks.length > 0; })()`), 40000);
  }
  // As a click in Stremio's menu.
  pick(name) { return this.eval(`(() => { const { menu } = ${LOOK}; menu.onExtraSubtitlesTrackSelected(menu.extraSubtitlesTracks.find(t => t.addonSubtitleId === '${SUBTITLES[name].id}')); return 1; })()`); }
  pickInside(at) { return this.eval(`(() => { const { menu, video } = ${LOOK}; menu.onSubtitlesTrackSelected(video.state.subtitlesTracks[${at}]); return 1; })()`); }
  drop(name, text) { return this.eval(`(() => { const dataTransfer = new DataTransfer(); dataTransfer.items.add(new File([${JSON.stringify(text)}], '${name}')); window.dispatchEvent(new DragEvent('drop', { dataTransfer, bubbles: true, cancelable: true })); return 1; })()`); }
  uses() { return this.eval(`(() => { const { video } = ${LOOK}; if (!video) return {}; const s = video.state, track = (s.extraSubtitlesTracks || []).find(t => t.id === s.selectedExtraSubtitlesTrackId) || {};
    return { shown: video.containerRef.current.innerText.trim(), file: track.filename, from: track.addonTransportUrl, inside: s.selectedSubtitlesTrackId }; })()`).catch(() => ({})); } // no answer while the page is loaded again
  async shows(text, file) {
    const start = Date.now();
    let uses;
    await until(`${this.name} sees ${text}`, async () => (uses = await this.uses()).shown?.startsWith(text), 40000).catch(e => { throw Error(`${e.message}, but has ${JSON.stringify(uses)}`); });
    this.took = Date.now() - start;
    return uses;
  }
  notice() { return this.eval(`document.getElementById('wt-subtitle')?.innerText ?? null`); }
  // A button of our panel, which the program opens in a room.
  async press(text) {
    await this.eval(`(window.__wt.panel({ mode: 'room', connected: true, room: 'TEST12', host: ${this.name === 'Ana'}, admin: false, members: ['Ana', 'Bruno'] }), 1)`);
    if (!await this.eval(`!!document.querySelector('#wt-panel button')`)) await this.eval(`(document.querySelector('#wt-fab').click(), 1)`);
    await until('the button ' + text, () => this.eval(`(() => { const b = [...document.querySelectorAll('#wt-panel button')].find(b => b.textContent.includes('${text}')); if (b) b.click(); return !!b; })()`));
    await this.eval(`(document.querySelector('#wt-fab').click(), 1)`);
  }
  share() { room = []; return this.press('Use my subtitle for everyone'); }
}
const MINE = 'Back to mine';

const ana = new Person('Ana', ['common', 'anas']), bruno = new Person('Bruno', ['common', 'brunos']);
await ana.open();
await bruno.open();
await shell(`global.get_window_actors().map(a => a.meta_window).sort((a, b) => a.get_stable_sequence() - b.get_stable_sequence()).forEach((w, i) => { w.unmaximize(3); w.move_resize_frame(false, i * 640, 30, 640, 770); }); 1`);
relay = await ana.enter('host Ana');

console.log('\n--- shared before Bruno is there, and in the list of both');
await ana.film();
await ana.pick('spanish');
await ana.shows('ESPAÑOL');
await ana.share();
await bruno.enter('join 8797 Bruno');
await bruno.film();
const same = await bruno.shows('ESPAÑOL');
check(same.from === bruno.address('common'), 'Bruno gets it from the own add-on', same);
check((await until('the notice', () => bruno.notice())) === `Ana shared a subtitle: Spanish · common\n${MINE}`, 'Bruno is told', await bruno.notice());
check(about('').length === 1 && !about('-part').length, 'no file was sent');
await screenshot('subtitles-list');

console.log('\n--- the way back');
await bruno.eval(`(document.querySelector('#wt-subtitle button').click(), 1)`);
// The one Stremio had chosen by itself: in the language of the app, and inside the video before any of an add-on.
const chosen = () => bruno.uses().then(u => u.shown === '' && u.inside);
await until('Bruno has the one from before', chosen);
await sleep(3000);
check(await chosen(), 'Bruno has the one from before, and keeps it', await bruno.uses());
await bruno.press('Use the one from Ana');
await bruno.shows('ESPAÑOL');
check(true, 'and can take the one of Ana again');

console.log('\n--- in no list of Bruno');
await ana.pick('rare');
await ana.shows('RARE');
await ana.share();
check((await bruno.shows('RARE')).file === 'anas.vtt', `the file comes, in ${bruno.took} ms`, await bruno.uses());
await ana.pick('long');
await ana.shows('LONG');
await ana.share();
await bruno.shows('LONG');
check(about('-part').length > 1, `one as long as a film's, ${long.length} letters: ${about('-part').length} pieces, ${bruno.took} ms`);

console.log('\n--- a file from disk');
await ana.drop('Film [2003].srt', lasting('FROM DISK'));
await ana.shows('FROM DISK');
await ana.share();
check((await bruno.shows('FROM DISK')).file === 'Film [2003].srt', `it comes with its name, in ${bruno.took} ms`);
await sleep(1200);
await screenshot('subtitles-file');
room = [];
const since = Date.now();
bruno.program.say('reload');
await bruno.program.event('attached', since);
await bruno.shows('FROM DISK');
check(!about('-get').length, 'after a reload of the page it is there again, and nobody was asked');

console.log('\n--- from the guest, with styles');
await bruno.pick('styled');
await sleep(2500);
await bruno.share();
check((await ana.shows('STYLED')).file === 'brunos.ass', 'Ana gets it as it is');

console.log('\n--- inside the video');
await ana.pickInside(1);
await sleep(1500);
await ana.share();
const { inside } = await ana.uses();
check(!!await until('Bruno has it', async () => (await bruno.uses()).inside === inside), 'Bruno gets the same one', inside);
check(await until('the notice', async () => (await bruno.notice())?.startsWith('Ana shared a subtitle: Spanish · Two')), 'by its name', await bruno.notice());
check(!about('-part').length, 'no file was sent');
await screenshot('subtitles-inside');

const said = everything.filter(m => m.type?.startsWith('rs-subtitle'));
check(said.length > 20 && !said.some(m => /key-of|127\.0\.0\.1|8799/.test(JSON.stringify(m))), `no address and no key in ${said.length} messages about subtitles`);
done();
