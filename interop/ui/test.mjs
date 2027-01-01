// interop/ui/test.mjs chromium|webkit [STATE…]
// Looks at our panel as a person does, in Stremio's real page. docs/adr/real-page-for-the-look.md has why.
import { readFileSync, writeFileSync } from 'node:fs';
import { read } from './png.mjs';
import { FILM, open } from './site.mjs';
import { states } from './states.mjs';

const { SHOTS, UI_LOOK = 'seats', UI_SIZE = '1280x800' } = process.env, [WIDTH, HEIGHT] = UI_SIZE.split('x').map(Number);
const [kind, ...wanted] = process.argv.slice(2);
for (const name of wanted) if (!states[name]) { console.error(`no state ${name}: ${Object.keys(states).join(' ')}`); process.exit(2); }

const wrong = [], started = Date.now();
let code = 1; // 1: something is wrong with the panel, 3: the test itself could not go on
await open();
const browser = await (await import(`./${kind}.mjs`)).start(WIDTH, HEIGHT);
const { ask, drag, move, key, picture } = browser;
const look = readFileSync(new URL('look.js', import.meta.url), 'utf8');

async function until(what, js) {
  for (const end = Date.now() + 30000; ; await new Promise(r => setTimeout(r, 50))) {
    if (await ask(js).catch(() => false)) return;
    if (Date.now() > end) { writeFileSync(`${SHOTS}/failed.png`, await picture()); throw new Error(`${what} does not come, see failed.png`); }
  }
}

const far = (a, b) => Math.max(...a.map((x, i) => Math.abs(x - b[i])));
// A slider is a line with a knob on it, and the line looks different up to the knob.
async function slider({ x, y, width, height, value }) {
  await move(5, 5);
  const { at } = read(await picture()), middle = y + height / 2;
  // The farthest from what is around the slider: the line can be thin.
  const line = part => {
    const around = at(x + width * part, y - 3);
    return [0, -1, 1, -2, 2].map(d => at(x + width * part, middle + d)).map(color => ({ color, far: far(color, around) })).sort((a, b) => b.far - a.far)[0];
  };
  const left = line(value / 200), right = line((1 + value / 100) / 2);
  if (left.far < 12 || right.far < 12) return 'has no line to be seen, only a knob';
  return far(left.color, right.color) < 12 ? 'looks the same before its knob and after it' : '';
}

async function control(state, i) {
  await ask(`ui.show(${JSON.stringify(state)})`);
  const it = await ask(`ui.at(${i})`);
  if (!it) return 'a control is there only sometimes';
  const middle = [it.x + it.width / 2, it.y + it.height / 2], say = why => why && `${it.name} ${why}`;
  await move(...middle);
  const hidden = await ask(`ui.seen(${i})`);
  if (hidden) return say(hidden);
  if (it.off) return '';
  if (it.slider) {
    const why = await slider(it), had = await ask('ui.volumes()');
    await drag([it.x + it.width * it.value / 100, middle[1]], [it.x + it.width * 0.35, middle[1]], [it.x + it.width * 0.2, middle[1]]);
    const now = Number(await ask(`ui.value(${i})`));
    if (now >= 35 || await ask('ui.volumes()') === had) return say(`does not follow the mouse: ${it.value} became ${now}`);
    return say(why);
  }
  const address = await ask('location.href');
  await drag(middle);
  if (it.text) {
    const had = await ask(`ui.value(${i})`);
    await key('w');
    if (await ask(`ui.value(${i})`) === had) return say('does not get what is typed');
  } else if (!it.chosen && !await ask('ui.didSomething()')) return say('does nothing when it is clicked');
  return await ask('location.href') === address ? '' : say("takes Stremio's page somewhere else");
}

try {
  await browser.open(browser.address);
  await until("Stremio's page with our script", `!!window.__wt && !!window.__ui && document.querySelectorAll('#app a').length >= 5`);
  await until('the connection to the program', `__ui.said.some(m => m.action === 'ready')`);
  await ask(look + '; 0');
  await ask(`ui.name = '${UI_LOOK}'`);
  for (const [name, state] of Object.entries(states)) {
    if (wanted.length && !wanted.includes(name)) continue;
    const at = Date.now(), found = new Set();
    if (state.film && !await ask('ui.film()')) {
      await ask(`location.hash = ${JSON.stringify(FILM)}`);
      await until('the film in the player', 'ui.film()');
    }
    if (!await ask(`ui.show(${JSON.stringify(state)})`)) found.add('nothing of it is on the screen');
    await move(5, 5);
    await ask('ui.top()');
    for (let i = 1; i < 12; i++) {
      writeFileSync(`${SHOTS}/${name}${i > 1 ? '-' + i : ''}.png`, await picture());
      if (!await ask('ui.scroll()')) break;
    }
    for (const text of await ask('ui.texts()')) found.add(text);
    if (state.film) for (const what of await ask('ui.covered()')) found.add(what);
    const count = await ask('ui.count()');
    for (let i = 0; i < count; i++) found.add(await control(state, i));
    found.delete('');
    console.log(`${found.size ? 'WRONG' : 'ok   '} ${name}: ${count} controls, ${((Date.now() - at) / 1000).toFixed(1)} s`);
    for (const what of found) { console.log(`      ${what}`); wrong.push(what); }
  }
  for (const error of await ask('__ui.errors')) { console.log(`WRONG an error in the page: ${error}`); wrong.push(error); }
} catch (e) {
  console.log(`WRONG ${e.message}`);
  wrong.push(e.message);
  code = 3;
}
console.log(`${kind}: ${wrong.length ? wrong.length + ' things are wrong' : 'all right'}, ${((Date.now() - started) / 1000).toFixed(0)} s`);
browser.end();
process.exit(wrong.length ? code : 0);
