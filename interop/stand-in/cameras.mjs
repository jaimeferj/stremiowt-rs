// The cameras of a call above the film: docs/adr/cameras-in-stremio.md and docs/adr/small-cameras.md. What crates/wt-stremio/page/cameras.js does with places, sizes
// and the mouse, which the tests in Node cannot see, and at the end a volume slider that is dragged while people talk. ../stand-in.sh runs it.
import { existsSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { FOLDER, TUNNEL, attached, closePanel, command, env, openPanel, panel, prepare, press as pressIn, run, status } from '../native/program.mjs';
import { app, check, click, done, keys, player, screenshot, sleep, until } from '../native/stremio.mjs';
import { colour, drag, move, press, pull, release, twice, wheel } from './desk.mjs';

const { T } = process.env;
const lines = name => existsSync(`${T}/${name}`) ? readFileSync(`${T}/${name}`, 'utf8').split('\n').slice(0, -1).map(line => JSON.parse(line)) : [];
const near = (a, b, by = 1) => !!a && !!b && a.length === b.length && a.every((v, i) => Math.abs(v - b[i]) <= by);
const OWN = 0, FRIEND = 1, FILM = [20, 120, 60];

// [left, top, width, height] of what is in the page, or null without it.
const place = selector => app.ask(`(it => it && it.offsetWidth ? (r => [r.left, r.top, r.width, r.height])(it.getBoundingClientRect()) : null)(document.querySelector('${selector}'))`);
const box = n => place('#wt-cam-' + n);
const inside = ([left, top, width, height], x, y) => [left + width * x, top + height * y];
const by = ([left, top, width, height], x, y) => [left + x, top + y, width, height];
// What the program that carries the call was told of the last picture: how wide it is shown.
const drawn = n => lines('call.log').findLast(msg => msg.do === 'drawn' && msg.of === n)?.width;
const isDrawn = async (n, width, what) => check(await until(what, () => drawn(n) === width).catch(() => false), what, { told: drawn(n), wanted: width });
// It gets there, and nothing moves it afterwards.
async function settles(n, wanted, what) {
  await until(what, async () => near(await box(n), wanted), 5000).catch(() => {});
  await sleep(150);
  const is = await box(n);
  check(near(is, wanted), what, { is, wanted });
}
const goes = (n, what) => until(what, async () => !await box(n), 10000).then(() => sleep(300)).then(() => box(n)).catch(() => 'still there').then(is => check(!is, what, is));
// Nothing of ours is above the line that shows where the film is, or above the player's buttons.
const free = async what => check(await app.ask(`[...document.querySelectorAll('.track, .buttons')].every(it => { const r = it.getBoundingClientRect();
  for (let x = r.left + 2; x < r.right; x += 10) if (!it.contains(document.elementFromPoint(x, r.top + r.height / 2))) return false;
  return true; })`), what);
// To full screen or back. The page hears of it after it has the size, and only then does the key do the opposite.
async function full(on) {
  await keys(['f']);
  await until(on ? 'full screen' : 'the window again', async () => near(await app.ask(`[innerWidth, innerHeight, +document.body.matches('.full')]`), on ? [1920, 1080, 1] : [1280, 720, 0], 0));
}
// What the player was told of `name` until now.
const told = name => lines('mpv.log').filter(line => line[0] === 'mpv-set-prop' && line[1] === name).length;

prepare('#!/bin/sh\necho "$@" >"${0%/*}/tunnel"\necho "|  https://quiet-fake-name.trycloudflare.com  |" >&2\nexec sleep 100000\n', '');
Object.assign(env, { USER: 'Ana', LOGNAME: 'Ana' });
const ours = run('host');
await until('the room', async () => ours.code !== undefined || (await status()).room);
await attached();
await app.ask(`location.hash = ${JSON.stringify(player('a'))}`);
await until('the film', () => place('.thumb'));
await command('call', 'on');
await command('camera', 'on');

// A square with the face, 8.2 % of the window. The call has to send the whole picture, which is wider: 16 to 9.
const side = 1280 * .082, whole = side => side * 16 / 9;
await isDrawn(FRIEND, Math.ceil(whole(side)), "a friend's picture is shown, and the call knows how wide all of it is");
await isDrawn(OWN, Math.ceil(whole(side)), 'so is ours');
let friend = [1256 - side, 80, side, side], own = [1256 - side, 80 + side + 8, side, side];
await settles(FRIEND, friend, "the friend's is at the top right");
await settles(OWN, own, 'ours is under it');
await until('the film can be seen', async () => near(await colour(300, 300), FILM, 12));
const colours = [await colour(...inside(friend, .5, .5)), await colour(...inside(own, .3, .5)), await colour(...inside(own, .7, .5)), await colour(300, 300)];
check([[230, 210, 20], [30, 30, 220], [220, 30, 30], FILM].every((wanted, i) => near(colours[i], wanted, 12)), 'they are above the film, and ours is as in a mirror', colours);
await free('the bar of the player is free');

let before = told('pause');
await click(300, 300);
await until('the player pauses', () => told('pause') > before);
await click(300, 300);
await until('the player goes on', () => told('pause') > before + 1);
before = [told('pause'), told('speed'), told('volume')];
await click(...inside(friend, .5, .5));
await press(...inside(own, .5, .5));
await sleep(600); // held down on the film, it would go faster
await release(...inside(own, .5, .5));
await wheel(...inside(friend, .5, .5));
await sleep(200);
check(near([told('pause'), told('speed'), told('volume')], before, 0), 'what the mouse does on a picture is not for the film');
await settles(FRIEND, friend, 'and a click does not move it');

await openPanel();
const beside = (await place('#wt-panel'))[0] - 12 - side;
await settles(FRIEND, [beside, ...friend.slice(1)], 'with the panel open they are beside it');
await settles(OWN, by(own, beside - friend[0], 0), 'as they were to each other');
await drag(inside([beside, ...friend.slice(1)], .5, .5), [300, 250]);
friend = [300 - side / 2, 250 - side / 2, side, side];
await settles(FRIEND, friend, 'the one that is moved meanwhile stays where it is put');
await full(true);
await full(false);
await settles(FRIEND, friend, 'also when the window changes');
await closePanel();
await settles(OWN, own, 'with the panel closed the other one is back');
await settles(FRIEND, friend, 'and that one is still there');

await drag(inside(own, .5, .5), by(inside(own, .5, .5), -500, 200));
own = by(own, -500, 200);
await settles(OWN, own, 'ours goes where the mouse takes it');
await drag(inside(own, .5, .5), by(inside(own, .5, .5), 3, 0));
await settles(OWN, own, 'a hand that trembles does not move it');
await drag([friend[0] + 2, friend[1] + 2], [friend[0] - 58, friend[1] - 58]);
friend = [friend[0] - 60, friend[1] - 60, side + 60, side + 60];
await settles(FRIEND, friend, 'pulled by a corner it grows, and the opposite one stays');
const wide = whole(side + 60);
await isDrawn(FRIEND, Math.ceil(wide), 'and the call knows that it is wider');
await drag([friend[0] + friend[2] - 1, friend[1] + 80], [friend[0] + friend[2] + 29, friend[1] + 80]);
friend[2] += 30;
await settles(FRIEND, friend, 'pulled by an edge it shows more of the picture');
await drag([friend[0] + 60, friend[1] + friend[3] - 1], [friend[0] + 60, friend[1] + friend[3] - 41]);
friend[3] -= 40;
await settles(FRIEND, friend, 'or less of it');
await isDrawn(FRIEND, Math.ceil(wide), 'which is not another size');
await screenshot('cut');

await full(true);
await settles(FRIEND, friend.map(v => v * 1.5), 'in full screen it is in the same part of the window, and as much of it');
const large = ([left, top, width, height]) => [(left + width / 2) * 1.5 - 65, (top + height / 2) * 1.5 - 65, 130, 130];
await settles(OWN, large(own), 'ours too, as large as it is without a choice');
await isDrawn(FRIEND, Math.ceil(wide * 1.5), 'and still shown');
await isDrawn(OWN, Math.ceil(whole(130)), 'both of them');
await free('there too the bar is free');
await full(false);
await settles(FRIEND, friend, 'without it they are back');

await app.ask('window.old = 1; location.reload()');
await until('the page is another', () => app.ask('!window.old && !!document.querySelector("#wt-fab")'));
await settles(FRIEND, friend, 'after the page was loaded again they are where they were');
await settles(OWN, own, 'ours too');

// Around its middle: all of the picture, and then only the face.
const around = ([left, top, width, height], w, h) => [left + (width - w) / 2, top + (height - h) / 2, w, h];
before = [told('pause'), told('time-pos')];
await twice(...inside(friend, .5, .5));
friend = around(friend, wide, side + 60);
await settles(FRIEND, friend, 'a double click shows all of the picture');
await twice(...inside(friend, .5, .5));
friend = around(friend, side + 60, side + 60);
await settles(FRIEND, friend, 'and another one only the face');
await app.ask(`document.querySelector('#wt-cam-1').focus()`);
await keys(['Right', 'Right']);
friend = by(friend, 20, 0);
await settles(FRIEND, friend, 'the arrow keys move it');
await keys(['+']);
friend = [friend[0], friend[1], friend[2] + 10, friend[3] + 10];
await settles(FRIEND, friend, 'and a plus makes it larger');
check(near([told('pause'), told('time-pos')], before, 0), 'nothing of that is for the film');
await app.ask('document.activeElement.blur()');

await move(...inside(own, .5, .5));
await pressIn('#wt-cam-0 .wt-cam-do button:last-child');
await isDrawn(OWN, 1, 'our own is hidden, and the sign that our camera is on stays');
await settles(OWN, around(own, 26, 26), 'as a point, where the picture was');
check((await app.ask(`document.querySelector('#wt-cam-0').ariaLabel`)).includes('camera'), 'it says so');
check(near(await box(FRIEND), friend), "the friend's is still there");
await screenshot('hidden');
await app.ask(`document.body.insertAdjacentHTML('beforeend', '<div id="cover" style="position: fixed; inset: 0; z-index: 2147483647"></div>')`);
await isDrawn(OWN, 0, 'if something covers the sign, the call knows');
await app.ask(`document.querySelector('#cover').remove()`);
await pressIn('#wt-cam-0 .wt-cam-back');
await isDrawn(OWN, Math.ceil(whole(side)), 'a click on the point shows it again');
await settles(OWN, own, 'where it was');
await app.ask(`document.body.insertAdjacentHTML('beforeend', '<div id="wt-roulette"></div>')`);
const answers = () => lines('call.log').filter(msg => msg.do === 'drawn' && msg.of === OWN).length, already = answers();
await until('the page has drawn more', () => answers() > already + 1); // the first may be of a picture from before the roulette
await isDrawn(OWN, Math.ceil(whole(side)), 'the roulette does not cover it');
await app.ask(`document.querySelector('#wt-roulette').remove()`);

await move(...inside(friend, .5, .5));
await pressIn('#wt-cam-1 .wt-cam-do button');
await goes(FRIEND, "the friend's is closed");
check(lines('call.log').some(msg => msg.do === 'close' && msg.of === FRIEND), 'and the call knows');
await command('camera', 'show');
await settles(FRIEND, friend, 'it is shown again where it was');
await screenshot('cameras');

// The slider of a friend who starts and stops talking meanwhile: docs/adr/turn-each-person-down.md. Two people come in by hand.
const { room } = await status(), [, port] = /:(\d+)/.exec(readFileSync(TUNNEL, 'utf8'));
async function comes(name) {
  const ask = (what, body) => fetch(`http://127.0.0.1:${port}/r/${room}/${what}?id=${name}&name=${name}&v=3.6`, body && { method: 'POST', body: JSON.stringify(body) });
  await ask('poll');
  await ask('send', { type: 'rs-call-here', id: name[0].toLowerCase().repeat(64), asks: false });
}
await comes('Bea');
await until('nobody loads', async () => !(await status()).loading.length); // the page was loaded again, and the panel is drawn when that is over
await openPanel();
await pressIn('#wt-panel .wt-to-call');
const SLIDER = '[data-key="call-volume-1"]';
await until('the friend talks', () => app.ask(`!!document.querySelector('.wt-caller.talks ${SLIDER}')`));
await app.ask(`document.querySelector('${SLIDER}').scrollIntoView({ block: 'center' })`);
let rail = await place(SLIDER);
const cut = () => app.ask(`[...document.querySelectorAll('.wt-caller small')].filter(it => it.scrollWidth > it.clientWidth).map(it => it.innerText)`);
const volume = () => app.ask(`+document.querySelector('${SLIDER}').value`);
const heard = () => lines('call.log').findLast(msg => msg.do === 'people').volumes;
// How often they start or stop talking on the page.
await app.ask(`(it => { window.slider = it; window.turns = 0; new MutationObserver(() => window.turns++).observe(it.closest('.wt-member'), { attributeFilter: ['class'] }); })(document.querySelector('${SLIDER}'))`);
const same = () => app.ask(`window.slider === document.querySelector('${SLIDER}')`);
async function talk() { const turns = await app.ask('window.turns'); await until('they start and stop talking', async () => await app.ask('window.turns') >= turns + 2); }
// Its knob is white, and what is under it is filled up to there.
const [filled, rest] = [await colour(...inside(rail, .5, .5)), await colour(...inside(rail, .5, .2))];
check(!near(filled, rest, 40), 'the slider has a track to be seen', { filled, rest });
const fast = told('speed');
await move(...inside(rail, .9, .5));
await press(...inside(rail, .9, .5));
await pull(...inside(rail, .7, .5));
await talk();
await pull(...inside(rail, .5, .5));
const half = await volume();
check(half > 40 && half < 60 && await same(), 'a slider follows the mouse while the friend starts and stops talking', half);
await comes('Cleo');
await until('the call has another one', () => heard().length === 2);
await sleep(900); // they start and stop talking, both of them
await pull(...inside(rail, .3, .5));
const low = await volume();
check(low > 15 && low < 35 && await same(), 'and while somebody else comes in', low);
await screenshot('slider');
await release(...inside(rail, .3, .5));
await until('the other one is in the panel', async () => (await panel()).includes('Cleo')).catch(() => {});
check((await panel()).includes('Cleo'), 'who is in the panel once the mouse lets go');
await sleep(2200); // by then only what the program says counts
check(await volume() === low && near(heard(), [low, 100], 0), 'the friend is as loud as it says, and nobody else is', { shown: await volume(), heard: heard(), wanted: low });
check(told('speed') === fast, 'and holding the slider is not holding the mouse on the film');
rail = await place(SLIDER); // it is lower now, under one more person
check(near(await colour(...inside(rail, .15, .5)), filled, 12) && !near(await colour(...inside(rail, .6, .5)), filled, 40), 'the track is filled up to the knob only');
await click(...inside(rail, .8, .5));
const high = await volume();
check(high > 70 && high < 90, 'a click on the track puts the knob there', high);
await keys(['Right', 'Right']);
check(await volume() === high + 2, 'and the arrow keys move it from there', await volume());
await until('the call hears of it', () => near(heard(), [high + 2, 100], 0)).catch(() => {});
check(near(heard(), [high + 2, 100], 0), 'which changes the volume of the call too', heard());
const logged = () => readFileSync(`${FOLDER}/stremiowt-rs.log`, 'utf8').split('\n').flatMap(line => /volume of person .*/.exec(line) ?? []);
await until('the last one is in the log', () => logged().length > 3).catch(() => {});
check(logged().join() === [low, high, high + 1, high + 2].map(volume => `volume of person 1 at ${volume} %`).join(), 'the log has a line for each change, not for each step of it', logged());
check(!(await cut()).length, 'and what is written beside a slider is all there', await cut());
await screenshot('slider-after');
await closePanel();

await command('camera', 'off');
await goes(OWN, 'without our camera, neither picture nor sign');
check(near(await box(FRIEND), friend), "the friend's stays");
await command('call', 'off');
await goes(FRIEND, 'after the call there is none');
await command('call', 'on');
await until('the call', () => box(FRIEND));
writeFileSync(`${T}/no-pictures`, '');
await goes(FRIEND, 'nor when no new picture comes');
rmSync(`${T}/no-pictures`);
await until('new pictures', () => box(FRIEND));
ours.process.kill('SIGKILL');
await goes(FRIEND, 'nor when our program is gone');
done();
