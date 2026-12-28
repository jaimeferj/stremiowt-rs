// Two Stremios open with the same profile: what is left of what each one saved? Nobody is logged in.
//   LIMIT=900 WT_NATIVE_DIR=/tmp/x interop/native/run.sh node $PWD/interop/native/beside/profile.mjs [minutes to wait]
import http from 'node:http';
import { FILM, closeAll, other, ours, play, say, sleep } from './lib.mjs';

const WAIT = (process.argv[2] ?? 2) * 60000;

// An add-on that knows any film, so that Stremio has something to remember the progress of.
const ADDON = 'http://127.0.0.1:18090/manifest.json';
const manifest = id => ({ id, version: '1.0.0', name: id, types: ['movie'], idPrefixes: ['tt'], resources: ['meta', 'stream'], catalogs: [] });
const answer = url => {
  const id = /\/(tt\w+)\.json/.exec(url)?.[1];
  if (url === '/manifest.json') return manifest('wt.films');
  if (url.startsWith('/meta/')) return { meta: { id, type: 'movie', name: id, videos: [] } };
  return { streams: [{ url: FILM, name: 'film' }] };
};
http.createServer((req, res) => {
  res.writeHead(200, { 'content-type': 'application/json', 'access-control-allow-origin': '*' });
  res.end(JSON.stringify(answer(req.url)));
}).listen(18090, '127.0.0.1');

const act = (app, action, args) => app.run(`core.dispatch(${JSON.stringify({ action: 'Ctx', args: { action, args } })}).then(() => 1)`);
const add = (app, id) => act(app, 'AddToLibrary', { id, type: 'movie', name: id });
const install = (app, id) => act(app, 'InstallAddon', { manifest: manifest(id), transportUrl: `http://127.0.0.1:18090/${id}/manifest.json`, flags: {} });
const set = (app, name, value) => app.run(`core.getState('ctx').then(ctx => core.dispatch({ action: 'Ctx', args: { action: 'UpdateSettings',
  args: { ...ctx.profile.settings, ...${JSON.stringify({ [name]: value })} } } })).then(() => 1)`);

// Leaving the player is when Stremio saves how far the film got.
async function watch(app, id) {
  const [film, addon] = [play(FILM).slice('#/player/'.length), encodeURIComponent(ADDON)];
  await app.run(`location.hash = ${JSON.stringify(`#/player/${film}/${addon}/${addon}/movie/${id}/${id}`)}`);
  await sleep(12000);
  say(`${app.name} plays:`, JSON.stringify(await app.run('document.body.innerText.slice(0, 40)')));
  await app.run('location.hash = "#/"');
  await sleep(3000);
}

const saved = app => app.run(`(() => {
  const read = key => JSON.parse(localStorage.getItem(key) || '{}');
  const { settings, addons } = read('profile');
  const items = Object.values({ ...read('library').items, ...read('library_recent').items });
  return JSON.stringify({
    library: items.filter(i => !i.removed).map(i => i._id).sort(),
    watched: Object.fromEntries(items.filter(i => i.state.timeOffset).map(i => [i._id, Math.round(i.state.timeOffset / 1000) + ' s'])),
    addons: addons.map(a => a.manifest.id).filter(id => id.startsWith('wt.')).sort(),
    subtitles: settings.subtitlesSize, seek: settings.seekTimeDuration });
})()`);

async function both(name, steps) {
  console.log(`== ${name}`);
  const [a, b] = [await other(), await ours()];
  say('at the start', await saved(a));
  await steps(a, b);
  say('other holds', await saved(a));
  say('ours holds ', await saved(b));
  await closeAll();
  const again = await other();
  say('after closing both and opening one:', await saved(again));
  await closeAll();
}

await both('ours saves, and the other one much later', async (a, b) => {
  await add(b, 'tt1_ours'); await install(b, 'wt.ours'); await set(b, 'subtitlesSize', 150);
  await sleep(WAIT);
  await add(a, 'tt2_other'); await install(a, 'wt.other'); await set(a, 'seekTimeDuration', 30000);
  await sleep(3000);
});
await both('the other one saves, and ours later', async (a, b) => {
  await add(a, 'tt3_other'); await install(a, 'wt.other2'); await set(a, 'subtitlesSize', 175);
  await sleep(5000);
  await add(b, 'tt4_ours');
  await sleep(3000);
});
await both('ours plays a film, and then the other one saves', async (a, b) => {
  await watch(b, 'tt5_film');
  say('ours holds ', await saved(b));
  await add(a, 'tt6_other');
  await sleep(3000);
});
process.exit(0);
