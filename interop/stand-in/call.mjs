// In the place of stremiowt-rs-call: no sound, no camera and no connection, but the program can't tell. The words are those of
// crates/wt-call/src/wire.rs. Our own picture is red at the left and blue at the right, and a friend's is yellow; they are there as soon
// as the call is, until there is a file `no-pictures`. Whoever else is in the call talks and stops all the time. What it is told goes to
// `call.log`, for the test.
import { appendFileSync, existsSync } from 'node:fs';
import readline from 'node:readline';

const OWN = '/9j/4AAQSkZJRgABAQAAAQABAAD/2wBDAA0JCgsKCA0LCgsODg0PEyAVExISEyccHhcgLikxMC4pLSwzOko+MzZGNywtQFdBRkxOUlNSMj5aYVpQYEpRUk//2wBDAQ4ODhMREyYVFSZPNS01T09PT09PT09PT09PT09PT09PT09PT09PT09PT09PT09PT09PT09PT09PT09PT09PT0//wAARCAAkAEADASIAAhEBAxEB/8QAFQABAQAAAAAAAAAAAAAAAAAAAAX/xAAUEAEAAAAAAAAAAAAAAAAAAAAA/8QAFwEBAQEBAAAAAAAAAAAAAAAAAAYHBf/EABQRAQAAAAAAAAAAAAAAAAAAAAD/2gAMAwEAAhEDEQA/AIwDmrYABJAaQgAAFYBm6/AASQGkIAABWAZuvwAEkBpCAAAf/9k=';
const FRIEND = '/9j/4AAQSkZJRgABAQAAAQABAAD/2wBDAA0JCgsKCA0LCgsODg0PEyAVExISEyccHhcgLikxMC4pLSwzOko+MzZGNywtQFdBRkxOUlNSMj5aYVpQYEpRUk//2wBDAQ4ODhMREyYVFSZPNS01T09PT09PT09PT09PT09PT09PT09PT09PT09PT09PT09PT09PT09PT09PT09PT09PT0//wAARCAAkAEADASIAAhEBAxEB/8QAFQABAQAAAAAAAAAAAAAAAAAAAAb/xAAUEAEAAAAAAAAAAAAAAAAAAAAA/8QAFgEBAQEAAAAAAAAAAAAAAAAAAAQG/8QAFBEBAAAAAAAAAAAAAAAAAAAAAP/aAAwDAQACEQMRAD8AqQGHXAAAAAAAAAAAAAAAAAAAAAAP/9k=';
const say = (is, about) => console.log(JSON.stringify({ is, ...about }));
const input = readline.createInterface({ input: process.stdin }).on('close', () => process.exit());

if (process.argv[2] === 'relay') say('relay', { port: 9 }); // nobody connects to it
else {
  let name = '', camera = false, preview = true, people = [], talks = false, last = 0;
  const hidden = new Set(), waiting = new Map(); // whose picture was closed, and of whom is the picture that the page has not answered yet
  const show = (of, about) => { if (![...waiting.values()].includes(of)) { waiting.set(++last, of); say('picture', { id: last, of, ...about }); } };
  setInterval(() => {
    if (existsSync(process.env.T + '/no-pictures')) return;
    if (camera) show(0, { name, ...(preview && { jpeg: OWN }) });
    if (!hidden.has(1)) show(1, { name: 'Bea', jpeg: FRIEND });
  }, 100);
  setInterval(() => { talks = !talks; people.forEach(id => say('person', { id, way: 'direct', talks, camera: true, paused: false })); }, 400);
  const does = {
    join(msg) { ({ name, preview } = msg); say('ready', { id: 'a'.repeat(64), quality: true, volumes: true }); },
    people({ list }) { people = list; },
    mic({ on }) { say('mic', { on, error: null }); },
    camera({ on }) { camera = on; say('camera', { on, error: null }); if (!on) say('no-picture', { of: 0 }); },
    preview({ shown }) { preview = shown; say('preview', { shown }); },
    close({ of }) { hidden.add(of); say('no-picture', { of }); say('pictures', { shown: false, error: null }); },
    pictures() { hidden.clear(); say('pictures', { shown: true, error: null }); },
    drawn(msg) { msg.of = waiting.get(msg.id); waiting.delete(msg.id); },
    leave() { process.exit(); },
  };
  input.on('line', line => {
    const msg = JSON.parse(line);
    does[msg.do]?.(msg);
    appendFileSync(process.env.T + '/call.log', JSON.stringify(msg) + '\n');
  });
}
