// The people of proof.mjs and their computers: one with our program and the real Stremio (ours.mjs), one with the original's
// program and a player that keeps time (original.mjs). Both kinds do the same things and tell the same things.
import { spawn, spawnSync } from 'node:child_process';
import { copyFileSync, createWriteStream, linkSync, mkdirSync, readFileSync } from 'node:fs';
import readline from 'node:readline';
import { film, player } from '../clips.mjs';

export const { BASE, HERE, OURS, OURS_WINDOWS, ORIGINAL, CLIPS } = process.env, LENGTH = +process.env.LENGTH;
// An address on a local network, as an invite may have it. Only the proxy in ours.mjs knows it.
const ADDRESS = '10.0.0.7:8787';
export const sleep = ms => new Promise(r => setTimeout(r, ms));
export async function until(what, test, ms = 20000) {
  for (const end = Date.now() + ms; Date.now() < end; await sleep(100)) { const x = await test(); if (x) return x; }
  throw new Error('timed out: ' + what);
}

const all = [];
export const stopAll = () => all.forEach(p => p.kill());
for (const signal of ['SIGINT', 'SIGTERM', 'SIGHUP']) process.on(signal, () => { stopAll(); process.exit(130); });
process.on('uncaughtException', e => { console.log('WRONG ' + e.stack); stopAll(); process.exit(1); });

class Person {
  events = []; // { at, what: 'film' | 'clip' | 'pause' | 'time', value }, and `jump` where the time is not what it should be
  posted = []; heard = []; // { at, msg, how }: to the relay and from it, as far as we can see that, and which way it went
  streams = []; // when one opened, or did not
  log = [];
  faults = [];
  #last = {};
  constructor(name, part) {
    Object.assign(this, { name, dir: `${BASE}/${part}/${name}`, file: `${BASE}/${part}/net.sock` });
    mkdirSync(this.dir, { recursive: true });
    all.push(this);
  }
  begin(program, args, env) {
    this.process = spawn(program, args, { env: { ...process.env, ...env }, stdio: ['pipe', 'pipe', 'pipe'] });
    this.process.stderr.pipe(createWriteStream(this.dir + '/stderr.txt'));
    this.process.stdin.on('error', () => {});
    // Not `exit`: what it said last may still be on its way then.
    this.gone = new Promise(end => this.process.on('close', code => { this.code = code ?? -1; end(); }));
    readline.createInterface({ input: this.process.stdout }).on('line', line => {
      let msg;
      try { msg = JSON.parse(line); } catch { return this.note(Date.now(), line); }
      this.line(msg);
    });
  }
  note(at, text) { this.log.push([at, this.name, text]); }
  order(msg) { this.process.stdin.write(JSON.stringify(msg) + '\n'); }
  tap(at, log, text) {
    this.note(at, `${log} ${text}`);
    const [, way] = /relay (..)/.exec(log) ?? [];
    if (!way) return;
    if (way === '==') return this.streams.push(text);
    let msgs = [];
    try { msgs = [JSON.parse(text)].flat(); } catch {}
    const how = way.includes('=') ? 'one stream' : way.includes('+') ? 'numbered requests' : way.includes('-') ? 'plain requests' : 'requests with numbers on one side';
    (way[1] === '>' ? this.posted : this.heard).push(...msgs.map(msg => ({ at, msg, how })));
  }
  // What the player does, noted when it changes.
  event(at, what, value) {
    const before = this.#last[what];
    if (what !== 'time') {
      if (before?.value === value) return;
      this.note(at, `${what} ${value}`);
      if (what === 'film') delete this.#last.time;
    }
    const it = { at, what, value };
    if (what === 'time' && before) {
      const by = value - before.value;
      // Back, or further on than time has passed: not what a player does by itself.
      if (by < -1000 || by > at - before.at + 1000) { it.jump = { at, from: before.value, to: value }; this.note(at, `time from ${before.value} to ${value}`); }
    }
    this.events.push(it);
    this.#last[what] = it;
  }
  changes(what, since) { return this.events.filter(e => e.at >= since && e.what === what).map(e => e.value); }
  jumps(since) { return this.events.filter(e => e.at >= since && e.jump).map(e => e.jump); }
  get paused() { return this.#last.pause?.value; }
  get film() { return this.#last.film?.value ?? null; }
  get clip() { return this.#last.clip?.value; } // what the player really has
  position() {
    const last = this.#last.time;
    return last ? last.value + (this.paused ? 0 : Math.min(Date.now() - last.at, 1000)) : NaN;
  }
  // How far the film has come in the last two seconds, as the player told it. NaN: it told nothing.
  came() { return this.#told(Date.now()) - this.#told(Date.now() - 2000); }
  #told(at) { return this.events.findLast(e => e.what === 'time' && e.at <= at)?.value; }
  get plays() { const came = this.came(); return this.paused === false && came > 1000 && came < 3000; }
  // Whether these people, and nobody else, are in the room as this person sees it.
  async isWith(...names) {
    const people = await this.people();
    return people.length === names.length && names.every(name => people.some(who => who.startsWith(name)));
  }
  async ends() {
    if (!this.process) return;
    this.process.stdin.end();
    await Promise.race([this.gone, sleep(60000)]);
    if (this.code === undefined) { this.faults.push('did not end by itself'); this.kill(); }
    else if (this.code) this.faults.push(`its computer ended with ${this.code}, see ${this.dir}/stderr.txt`);
  }
  // `timeout` in run.sh has a process group of its own and takes everything of the sandbox with it.
  kill() { if (this.process && this.code === undefined) { spawnSync('pkill', ['-TERM', '-P', String(this.process.pid)]); this.process.kill(); } }
}

// Our program. What this person does, they do with a mouse and a keyboard.
export class Ours extends Person {
  posts = false;
  #number = 0; #answers = {};
  constructor(name, part) {
    super(name, part);
    if (CLIPS) { // a stand-in for Stremio plays none
      mkdirSync(this.dir + '/clips');
      for (const clip of ['a.mp4', 'b.mp4']) linkSync(`${CLIPS}/${clip}`, `${this.dir}/clips/${clip}`);
    }
    this.on_a_computer(['node', HERE + '/proof/ours.mjs', name], { WT_NATIVE_DIR: this.dir, WT_SHARE: `${BASE}/${part}`, LIMIT: process.env.LIMIT || '1500' });
    this.gone.then(() => Object.values(this.#answers).forEach(([, no]) => no(new Error(`${name}'s computer is gone (${this.code}): ${this.log.at(-1)?.[2]}`))));
  }
  on_a_computer(command, env) {
    copyFileSync(OURS, this.dir + '/stremiowt-rs');
    this.begin(HERE + '/run.sh', command, env);
  }
  line({ id, answer, error, rows, at, log, text, ended, ready }) {
    if (id !== undefined) { const [yes, no] = this.#answers[id]; delete this.#answers[id]; return error === undefined ? yes(answer) : no(new Error(`${this.name}: ${error}`)); }
    if (log) return this.tap(at, log, text);
    if (ended !== undefined) { this.note(Date.now(), `the program has ended with ${ended}: ${text}`); if (ended) this.faults.push(`the program has ended with ${ended}: ${text}`); }
    if (ready) this.note(Date.now(), 'the computer is ready');
    for (const [when, what, value] of rows ?? []) {
      if (what === 'hash') this.event(when, 'film', film(value));
      else if (what === 'path') { if (value) this.event(when, 'clip', /([ab])\.mp4$/.exec(value)?.[1] ?? value); }
      else if (what === 'pause' || what === 'speed') this.event(when, what, value);
      else if (what === 'time-pos') { if (typeof value === 'number' && this.film) this.event(when, 'time', Math.round(value * 1000)); }
      else this.note(when, `${what} ${JSON.stringify(value)}`);
    }
  }
  do(order, more) {
    if (this.code !== undefined) return Promise.reject(new Error(`${this.name}'s computer is gone (${this.code})`));
    const id = ++this.#number;
    this.order({ id, order, ...more });
    return new Promise((yes, no) => (this.#answers[id] = [yes, no]));
  }
  async hosts() {
    await this.do('start');
    await this.do('press', { selector: '#wt-panel button', text: 'Host a room' });
    const { room } = await until('the room', async () => { const now = await this.do('status'); return now.place === 'room' && now; }, 60000);
    await this.do('serve', { file: this.file });
    await this.do('close_panel');
    return room;
  }
  async joins(room, file, streams = true) {
    this.posts = true;
    await this.do('start', { address: ADDRESS, file, streams });
    const invite = 'WT-' + Buffer.from(JSON.stringify({ s: 'http://' + ADDRESS, r: room })).toString('base64url');
    await this.do('press', { selector: '#wt-panel input[data-key="code"]' });
    await this.do('keys', { names: [...invite] });
    await until('the code is typed', () => this.do('ask', { js: `document.querySelector('#wt-panel input[data-key="code"]').value === ${JSON.stringify(invite)}` }), 10000);
    await this.do('press', { selector: '#wt-panel button', text: 'Join' });
    await until('the room', async () => (await this.do('status')).place === 'room', 60000);
    await this.do('close_panel');
  }
  async people() { return (await this.do('status')).people; }
  async locked() { return (await this.do('status')).controls; }
  pause() { return this.do('keys', { names: ['space'] }); }
  play() { return this.pause(); }
  on() { return this.do('keys', { names: ['Right'] }); }
  middle() { return this.do('press', { selector: '[class*="seek-bar"] [class*="slider-container"]' }); }
  // The one after this with the player's own key, any other from a list of episodes.
  open(name) { return this.film === 'a' && name === 'b' ? this.do('keys', { names: ['N'], held: 'Shift_L' }) : this.do('open', { film: name }); }
  async say(text) {
    await this.do('keys', { names: ['t'] });
    await until('the field of the chat', () => this.do('ask', { js: `!!document.querySelector('#wt-chatbar')?.contains(document.activeElement)` }), 5000);
    await this.do('keys', { names: [...text, 'Return'] });
  }
  async lines(text) { return (await this.do('ask', { js: `document.querySelector('#wt-chat')?.innerText ?? ''` })).split(text).length - 1; }
  async controls(on) {
    await this.do('open_panel');
    await this.do('press', { selector: '#wt-panel input.wt-sw' });
    await until('the switch', async () => (await this.do('status')).controls === on, 5000);
    await this.do('close_panel');
  }
  // Who has the role of the host, as this person sees it. The panel offers it, and a card over the film asks for an answer.
  async hostNow() { return (await this.do('status')).hostName; }
  async offers() {
    await this.do('open_panel');
    await this.do('press', { selector: '#wt-panel button', text: 'Make host' });
    await this.do('close_panel');
  }
  asked() { return this.do('ask', { js: `!!document.querySelector('#wt-host')?.offsetWidth` }); }
  answers(yes) { return this.do('press', { selector: '#wt-host button', text: yes ? 'Accept' : 'Decline' }); }
  async leaves() {
    await this.do('open_panel');
    await this.do('press', { selector: '#wt-panel button', text: 'Quit' });
  }
  picture(as) { return this.do('screenshot', { as }); }
  // A crash of Stremio itself is not a fault of the room, but without its name the room only looks as if it had timed out.
  async ends() {
    await super.ends();
    let log = '';
    try { log = readFileSync(this.dir + '/app-data/stremiowt-rs/stremiowt-rs.log', 'utf8'); } catch {} // it has not even started
    for (const [, how] of log.matchAll(/Stremio has ended: (signal.*)/g)) this.faults.push('Stremio itself has ended: ' + how);
  }
}

// The same program for Windows, with the real Stremio 5, on a PC of ../../windows/stremio.sh.
export class Windows extends Ours {
  on_a_computer([node, ...args], env) {
    for (const file of ['stremiowt-rs.exe', 'fake-cloudflared.exe']) copyFileSync(`${OURS_WINDOWS}/${file}`, `${this.dir}/${file}`);
    this.begin(HERE + '/../windows/stremio.sh', [node, '--experimental-websocket', '--no-warnings', ...args], env);
  }
  // Stremio plays at twice the speed while the space bar is held. Without a graphics card the page is sometimes late with a key, and takes a
  // short press for that. Only then it is pressed once more, and the step is told, for the film has come too far by then.
  async pause() {
    const since = Date.now();
    await super.pause();
    await sleep(1500);
    // A page that stood still tells of the key only after that: first it has to answer, and then to tell.
    await this.do('ask', { js: '1' });
    await sleep(500);
    if (this.changes('pause', since).length || !this.changes('speed', since).includes(2)) return;
    console.log(`      ${this.name}'s space bar was taken for held: once more`);
    await super.pause();
    return 'held';
  }
}

// The original's own session, from its C# sources.
export class Original extends Person {
  posts = true;
  #seen = [];
  line({ at, log, text, fault, relay, paused, time, hash }) {
    if (relay) this.relay = relay;
    if (fault) this.faults.push(fault);
    if (log) {
      this.tap(at, log, text);
      if (/page +<-/.test(log)) try { this.#seen.push(JSON.parse(text)); } catch {}
    }
    if (hash === undefined) return;
    // Its player has no clips: it plays what the address says.
    for (const what of ['film', 'clip']) this.event(at, what, film(hash));
    this.event(at, 'pause', paused);
    if (time !== null) this.event(at, 'time', time);
  }
  do(what, more) { this.order({ do: what, ...more }); }
  async on_a_computer(kind, room, file) {
    this.begin(HERE + '/../sandbox.sh', [
      'node', HERE + '/proof/original.mjs', ORIGINAL, file, kind, this.name, room, String(LENGTH), this.dir], { DOTNET_CLI_TELEMETRY_OPTOUT: '1' });
    await until('the original', () => { if (this.code !== undefined) throw new Error(`the original has ended (${this.code}), see ${this.dir}/stderr.txt`); return this.relay; }, 60000);
    this.do('join');
  }
  async hosts() { const room = 'C0FFEE'; await this.on_a_computer('host', room, this.file); return room; }
  joins(room, file) { return this.on_a_computer('guest', room, file); }
  #last(test) { return this.#seen.findLast(test); }
  people() { return this.#last(m => m.type === 'status')?.members ?? []; }
  locked() { const last = this.#last(m => m.type === 'status' || m.type === 'admin'); return last?.type === 'admin' ? last.on : last?.admin; }
  pause() { this.do('pause'); }
  play() { this.do('play'); }
  on() { this.do('seek', { time: Math.round(this.position()) + 10000 }); }
  middle() { this.do('seek', { time: LENGTH / 2 }); }
  open(name) { this.do('go', { hash: player(name) }); }
  say(text, way) { this.do(way === 'page' ? 'page-chat' : 'chat', { text }); }
  lines(text) { return this.#seen.filter(m => m.type === 'chat' && m.text === text).length; }
  controls(on) { this.do('controls', { on }); }
  leaves() { return this.ends(); }
  async picture() {}
}
