// The hands and the eyes of a person at the stand-in, for ../native/stremio.mjs, as ../windows/stremio/desk.mjs is in Windows. To the page
// the mouse and the keys are real ones, and a point is where the page says that it is: the window has no frame.
import { writeFileSync } from 'node:fs';
import { inflateSync } from 'node:zlib';
import { connected } from './devtools.mjs';

let page = null;
const call = async (...what) => (await (page ??= connect()))(...what);
async function connect() {
  const call = await connected((method, params) => { if (method === 'Runtime.bindingCalled' && params.name === 'wtTell') app.told(params.payload); }, () => { page = null; });
  await call('Runtime.enable');
  await call('Runtime.addBinding', { name: 'wtTell' });
  return call;
}
export const app = {
  // For a script that watches the page: stremio.mjs puts it there, and what it tells comes here.
  spy: '', tell: 'text => window.wtTell(text)',
  told() {},
  async ask(js) {
    const { result, exceptionDetails: wrong } = await call('Runtime.evaluate', { expression: js, returnByValue: true, awaitPromise: true });
    return wrong ? String(wrong.exception?.description) : result.value ?? null;
  },
};

const picture = async clip => Buffer.from((await call('Page.captureScreenshot', { format: 'png', ...(clip && { clip: { ...clip, scale: 1 } }) })).data, 'base64');
export const screenshot = async name => writeFileSync(`${process.env.SHOTS}/${name}.png`, await picture());
// The colour of one point of the window, as [red, green, blue]: a PNG of one pixel, which is a byte for its filter and then the colour.
export async function colour(x, y) {
  const png = await picture({ x, y, width: 1, height: 1 }), data = [];
  for (let at = 8; at < png.length; at += 12 + png.readUInt32BE(at))
    if (png.toString('latin1', at + 4, at + 8) === 'IDAT') data.push(png.subarray(at + 8, at + 8 + png.readUInt32BE(at)));
  return [...inflateSync(Buffer.concat(data))].slice(1, 4);
}

const mouse = (type, x, y, more) => call('Input.dispatchMouseEvent', { type, x, y, ...more });
const LEFT = { button: 'left', clickCount: 1 };
export const move = (x, y) => mouse('mouseMoved', x, y);
export const press = (x, y) => mouse('mousePressed', x, y, LEFT);
export const pull = (x, y) => mouse('mouseMoved', x, y, { button: 'left', buttons: 1 });
export const wheel = (x, y) => mouse('mouseWheel', x, y, { deltaX: 0, deltaY: 100 });
export const release = (x, y) => mouse('mouseReleased', x, y, LEFT);
export async function click(x, y) { await move(x, y); await press(x, y); await release(x, y); }
export async function twice(x, y) {
  await click(x, y);
  for (const type of ['mousePressed', 'mouseReleased']) await mouse(type, x, y, { ...LEFT, clickCount: 2 });
}
export async function drag([x, y], [toX, toY]) {
  await move(x, y);
  await press(x, y);
  for (const part of [.3, .7, 1]) await pull(x + (toX - x) * part, y + (toY - y) * part);
  await release(toX, toY);
}
const NAMES = { space: ' ', Right: 'ArrowRight', Return: 'Enter' }; // as the scripts in ../native/ call them
export async function keys(names) {
  for (let name of names) {
    name = NAMES[name] ?? name;
    const key = { key: name, code: name === ' ' ? 'Space' : name.length === 1 ? 'Key' + name.toUpperCase() : name, ...(name.length === 1 && { text: name }) };
    await call('Input.dispatchKeyEvent', { type: 'keyDown', ...key });
    await call('Input.dispatchKeyEvent', { type: 'keyUp', ...key, text: undefined });
  }
}
export const closeWindow = () => call('Browser.close');
