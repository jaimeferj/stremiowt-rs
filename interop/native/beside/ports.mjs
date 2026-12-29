// Ours next to whatever has port 11470, with the real Stremio app. Ends with 1 if something is not as it should be.
//   LIMIT=580 WT_NATIVE_DIR=/tmp/x interop/native/beside/run.sh ports.mjs [case...]
import http from 'node:http';
import https from 'node:https';
import net from 'node:net';
import { execFileSync } from 'node:child_process';
import { existsSync, readFileSync, statSync } from 'node:fs';
import { FILM, T, asked, closeAll, forget, other, ours, play, say, service, shot, sleep, until } from './lib.mjs';

let wrong = 0;
function check(what, ok, detail = '') {
  if (!ok) wrong++;
  say(ok ? 'ok  ' : 'FAIL', what, detail);
}

const seconds = async app => +(/00:00:(\d\d)/.exec(await app.run('document.body.innerText.slice(0, 200)'))?.[1] ?? -1);
async function plays(app, film = FILM) {
  await app.run(`location.hash = ${JSON.stringify(play(film))}`);
  const started = await until(async () => await seconds(app) > 0, 20000);
  const from = await seconds(app);
  await sleep(3000);
  const to = await seconds(app);
  check(`${app.name} plays`, started && to > from, `${from} s, then ${to} s`);
}
const askedOnly = (name, path) => {
  const who = [...new Set(asked().filter(line => line.includes(path)).map(line => line.split(' ')[0]))];
  check(`only ${name} was asked for ${path}`, who.length === 1 && who[0] === name, who.join(' '));
};

// Somebody who watches through 11470 while ours comes and goes.
function viewer() {
  let [good, bad, on] = [0, 0, true];
  (async () => {
    while (on) {
      const ok = await fetch(FILM, { headers: { range: 'bytes=0-999' } }).then(async r => (await r.arrayBuffer()).byteLength === 1000, () => false);
      if (ok) good++; else bad++;
      await sleep(100);
    }
  })();
  return () => { on = false; check('whoever watches through 11470 noticed nothing', good > 20 && !bad, `${good} answers, ${bad} failures`); };
}

const request = (port, path, headers = {}) => new Promise((done, fail) => {
  http.get({ host: '127.0.0.1', port, path, headers: { host: '127.0.0.1:11470', ...headers }, agent: false }, res => {
    res.resume();
    done([res.statusCode, res.headers['access-control-allow-origin'], res.headers['access-control-allow-headers']].join(' '));
  }).on('error', fail);
});
// What a raw request gets back, '' if the connection is just closed.
const raw = (port, text) => new Promise(done => {
  let got = '';
  const socket = net.connect(port, '127.0.0.1', () => socket.write(text));
  socket.on('data', data => { got += data; }).on('error', () => {}).on('close', () => done(got.split('\r\n')[0]));
  setTimeout(() => socket.destroy(), 3000);
});

const cases = {
  async 'nothing else is open'() {
    const theirs = await other();
    await theirs.run('localStorage.setItem("wt_login", "kept"), 1');
    await sleep(2000);
    await theirs.close();
    forget();
    const settings = `${process.env.HOME}/.stremio-server/server-settings.json`;
    const before = [statSync(settings).mtimeMs, readFileSync(settings, 'utf8')].join();
    const app = await ours();
    check('ours did not take 11470', app.port !== '11470', app.port);
    check('ours left the folder of Stremio\'s server alone', before === [statSync(settings).mtimeMs, readFileSync(settings, 'utf8')].join());
    check('ours has a folder of its own', existsSync(`${process.env.XDG_DATA_HOME}/stremiowt-rs/server-settings.json`), process.env.XDG_DATA_HOME.replace(T, ''));
    check('ours has the profile that was there', await app.run('localStorage.getItem("wt_login")') === 'kept');
    await plays(app);
    askedOnly('ours', '/wt-film.mp4');
    await shot('ours-alone');
  },

  async 'the streaming service was there first'() {
    const first = await service();
    check('the service has 11470', first.port === '11470');
    const stop = viewer();
    forget();
    const app = await ours();
    await plays(app);
    // ffmpeg, started by the server for films that the app cannot play as they are, asks 11470 for the film too.
    const probe = await app.run(`fetch('http://127.0.0.1:11470/hlsv2/probe?mediaURL=' + encodeURIComponent(${JSON.stringify(FILM)})).then(r => r.text())`);
    say('probe:', String(probe).slice(0, 160));
    const ffmpeg = asked().filter(line => line.includes('/wt-film.mp4') && line.includes('Lavf'));
    check('the ffmpeg of ours asked ours', ffmpeg.length && ffmpeg.every(line => line.startsWith('ours ')), `${ffmpeg.length} requests`);
    // At its start each server tries out ffmpeg through itself, under names that begin with its own port.
    const theirs = asked().filter(line => line.startsWith('service ') && !line.includes('/wt-film.mp4 ') && !line.includes('/11470-') && !line.includes('/samples/'));
    check('ours asked the service for nothing', !theirs.length, theirs.slice(0, 3).join('\n'));
    await app.close();
    await sleep(2000);
    stop();
    check('the service goes on', !first.gone);
  },

  async 'what the session asks about a torrent'() {
    const first = await service();
    forget();
    const app = await ours();
    const hash = 'ab'.repeat(20), before = asked().length;
    const answers = [];
    for (const path of [`/${hash}/-1/stats.json`, `/${hash}/remove`]) answers.push(await fetch(app.streaming + path).then(async r => `${r.status} ${await r.text()}`, String));
    const who = asked().slice(before).filter(line => line.includes(hash)).map(line => line.split(' ').slice(0, 3).join(' '));
    check('ours answers, and only ours is asked', who.join() === `ours GET /${hash}/-1/stats.json,ours GET /${hash}/remove` && answers.every(a => a.startsWith('200 ')), `${answers.join(' / ')} / ${who}`);
    check('the service goes on', !first.gone);
  },

  async 'another Stremio was there first'() {
    const first = await other();
    check('the other one has 11470', first.port === '11470');
    const stop = viewer();
    const app = await ours();
    await plays(app);
    stop();
    check('the other one goes on', !first.gone);
    await plays(first);
    await first.close();
    await plays(app);
  },

  async 'ours was there first'() {
    const app = await ours();
    const second = await service();
    check('the service that came later has 11470', second.port === '11470');
    await second.close();
    const third = await other();
    check('the Stremio that came later has 11470', third.port === '11470');
    await plays(app);
    await plays(third);
    const stop = viewer();
    await app.close();
    await sleep(3000);
    stop();
    check('the Stremio that came later goes on', !third.gone && await seconds(third) > 0);
  },

  async 'a film from an https address'() {
    execFileSync('openssl', ['req', '-x509', '-newkey', 'rsa:2048', '-nodes', '-days', '2', '-subj', '/CN=film', '-keyout', `${T}/key.pem`, '-out', `${T}/cert.pem`], { stdio: 'ignore' });
    const film = readFileSync(`${T}/film.mp4`);
    https.createServer({ key: readFileSync(`${T}/key.pem`), cert: readFileSync(`${T}/cert.pem`) }, (req, res) => {
      const start = +(/bytes=(\d+)-/.exec(req.headers.range || '')?.[1] ?? 0);
      res.writeHead(206, { 'content-type': 'video/mp4', 'access-control-allow-origin': '*', 'accept-ranges': 'bytes',
        'content-length': film.length - start, 'content-range': `bytes ${start}-${film.length - 1}/${film.length}` });
      res.end(req.method === 'HEAD' ? undefined : film.subarray(start));
    }).listen(8444, '127.0.0.1');
    const app = await ours();
    await plays(app, 'https://127.0.0.1:8444/film.mp4');
  },

  // Any program, and any website open in a browser, can reach a port on 127.0.0.1.
  async 'the proxy is of no use to websites'() {
    const app = await ours();
    const whole = 'http://127.0.0.1:11470/settings';
    for (const origin of ['https://evil.example', 'https://web.stremio.com', 'http://127.0.0.1:11470', null]) {
      const headers = origin ? { origin } : {};
      const [straight, through] = [await request(app.port, '/settings', headers), await request(app.proxy, whole, headers)];
      check(`Stremio answers the same through the proxy to ${origin ?? 'no site'}`, straight === through, `${straight} / ${through}`);
    }
    for (const [what, text] of Object.entries({
      'a path': 'GET /settings HTTP/1.1\r\nHost: 127.0.0.1:11470\r\n\r\n',
      'a path, by a name of their own': 'GET /settings HTTP/1.1\r\nHost: evil.example\r\n\r\n',
      'another Host': `GET ${whole} HTTP/1.1\r\nHost: evil.example\r\n\r\n`,
      'an odd address': 'GET http://[::bad/ HTTP/1.1\r\nHost: x\r\n\r\n',
      'a WebSocket for a path': 'GET / HTTP/1.1\r\nHost: x\r\nConnection: Upgrade\r\nUpgrade: websocket\r\n\r\n',
      'CONNECT to nowhere': 'CONNECT nonsense HTTP/1.1\r\nHost: x\r\n\r\n',
      'CONNECT to a wrong port': 'CONNECT 127.0.0.1:99999 HTTP/1.1\r\nHost: x\r\n\r\n',
    })) {
      const got = await raw(app.proxy, text);
      check(`refused: ${what}`, !/ [123]\d\d /.test(got), got);
    }
    check('Stremio is still there', !app.gone && /^200/.test(await request(app.port, '/settings')));
    await plays(app);
  },
};

const wanted = process.argv.slice(2);
for (const [name, run] of Object.entries(cases)) {
  if (wanted.length && !wanted.some(word => name.includes(word))) continue;
  console.log(`== ${name}`);
  try { await run(); } catch (error) { check('no error', false, error.message); }
  await closeAll();
}
console.log(wrong ? `${wrong} wrong` : 'all as it should be');
process.exit(wrong ? 1 : 0);
