// What our program can tell the page, one state for each thing that people see. `panel` is what `W.panel` gets. `then` runs in the page after
// it, to get to what is not the panel. `opened` are the parts of the panel that are open, all the others are closed.
const people = { connected: true, room: 'TEST12', members: ['Ana · 12:04', 'Bea · 12:04', 'Maximiliano-Alejandro de la Fuente · 12:03'],
  names: ['Ana', 'Bea', 'Maximiliano-Alejandro de la Fuente'], name: 'Ana', hostName: 'Ana', canHost: ['Bea'], loading: [], notWaited: [] };
const room = { mode: 'room', ...people, host: true, admin: false, gifs: true };
const guest = { ...room, name: 'Bea', host: false, admin: true };
const invite = { code: 'K7MQ2X9F', longCode: 'WT-' + 'a1B2c3D4'.repeat(12), link: 'https://example.invalid/j#K7MQ2X9F', hasPage: true, codeNote: 'The short code works for a day.' };
const call = { joined: 'yes', people: [{ n: 1, name: 'Bea', talks: true, camera: true, volume: 60 }, { n: 2, name: 'Maximiliano-Alejandro de la Fuente', talks: false, camera: false, lost: true, volume: 45 }],
  mic: true, microphones: ['Default', 'Built-in microphone of the computer', 'USB'], selectedMic: 1, camera: false, preview: true, hiddenCameras: true, codec: 'here', numbers: true, hint: '',
  quality: { upload: 1500, download: 3000, height: 720, fps: 30, bitrate: 0, hevc: false, adaptive: true, receive: true, paused: false, sending: '1280×720', voiceOver: false,
    budgets: [500, 1500, 3000], heights: [0, 360, 720], frameRates: [15, 30], videoRates: [0, 500, 1000] } };
const films = [['tt0083658', 'Blade Runner', 1982], ['tt0110912', 'Pulp Fiction', 1994], ['tt0057012', 'Dr. Strangelove or: How I Learned to Stop Worrying and Love the Bomb', 1964]]
  .map(([id, name, year]) => ({ id, name, year, by: 'Bea' }));
const status = `__wt.onNode({ type: 'status', connected: true, room: 'TEST12', members: ['Ana', 'Bea'], me: 'Ana', host: true });`;
const write = `document.activeElement.blur(); dispatchEvent(new KeyboardEvent('keydown', { key: 't' }));`;
const roulette = tab => `__wt.onNode(${JSON.stringify({ type: 'roulette-list', host: true, max: 50, films })}); document.querySelector('#wt-panel .wt-to-roulette').click(); document.querySelector('#wt-panel .wt-rbig').click(); document.querySelector('[data-src=${tab}]').click()`;

const chat = (from, text) => `__wt.onNode({ type: 'chat', from: '${from}', text: '${text}' });`;
// Our own, one of a computer, and one of a phone.
const cameras = [[0, 'Ana', 640, 360], [1, 'Bea', 640, 360], [2, 'Maximiliano-Alejandro de la Fuente', 360, 640]];
const line = `document.querySelector('.wt-tab-top').click();`;
// Without the seconds that it takes: every picture comes long after the one before.
const spin = more => `window.__raf ||= requestAnimationFrame; requestAnimationFrame = f => __raf(t => f(t + 20000)); __wt.onNode(${JSON.stringify({ type: 'roulette-spin', round: 1, by: 'Bea', mode: 'classic', host: true, winner: 1,
  items: [...films, ...films.map((f, i) => ({ ...f, id: 'tt123456' + i, name: 'Another film ' + i }))], picks: [1], reels: [[0, 1, 2, 3, 4, 5]], common: [], ...more })}); setTimeout(() => { requestAnimationFrame = __raf; }, 100);`;

export const states = {
  start: { panel: { mode: 'idle', name: 'Ana', shortCodes: true, window: true, message: 'The room is closed.', error: true } },
  busy: { panel: { mode: 'busy', name: 'Ana', shortCodes: true, message: 'Opening the room…' } },
  link: { panel: { mode: 'idle', name: 'Ana', shortCodes: true, invite: 'K7MQ2X9F', asks: true } },
  room: { panel: { ...room, ...invite, notice: 'Friends cannot get in yet.', loading: ['Bea'], notWaited: ['Maximiliano-Alejandro de la Fuente'] } },
  guest: { panel: guest },
  'call-offer': { panel: { ...room, call: { ...call, joined: 'no', codec: 'offered', hint: 'Two people are in the call.' } }, page: 'call' },
  call: { panel: { ...room, call }, page: 'call' },
  'call-settings': { panel: { ...room, call }, page: 'call', opened: true },
  'roulette-page': { panel: room, page: 'roulette' },
  looks: { panel: room, page: 'look' },
  'host-card': { panel: { ...guest, asksMe: true }, only: '#wt-host' },
  chat: { panel: room, then: `${status} ${write} document.querySelector('.wt-gifbtn').click()`, only: '#wt-chatbar' },
  roulette: { panel: room, then: roulette('taste'), only: '#wt-roulette' },
  'roulette-genres': { panel: room, then: roulette('genres'), only: '#wt-roulette' },
  'roulette-list': { panel: room, then: roulette('list'), only: '#wt-roulette' },
  // With a film behind.
  film: { film: true, panel: room, closed: true, then: status, only: '.wt-line' },
  'film-cameras': { film: true, panel: { ...room, call }, closed: true, cameras, then: status + chat('Bea', 'he is going to regret that') + chat('Ana', 'shh, it gets better'), only: '.wt-cam', wait: 300 },
  'film-cameras-line': { film: true, panel: { ...room, call }, closed: true, cameras, then: status + chat('Ana', 'shh, it gets better') + line, only: '.wt-line', wait: 300 },
  'film-camera-touched': { film: true, panel: { ...room, call }, closed: true, cameras, then: status, only: '.wt-cam', touched: '#wt-cam-1', wait: 300 },
  'film-camera-own-touched': { film: true, panel: { ...room, call }, closed: true, cameras, then: status, only: '.wt-cam', touched: '#wt-cam-0', wait: 300 },
  'film-camera-hidden': { film: true, panel: { ...room, call }, closed: true, cameras: cameras.slice(0, 2), hidden: true, then: status, only: '.wt-cam', wait: 300 },
  'film-cameras-call': { film: true, panel: { ...room, call }, page: 'call', cameras, then: status + chat('Bea', 'he is going to regret that') + chat('Ana', 'shh, it gets better, and then the long part begins'), wait: 300 },
  'film-room': { film: true, panel: { ...room, call } },
  'film-chat': { film: true, panel: room, closed: true, then: `${status} ${write} __wt.onNode({ type: 'chat', from: 'Bea', text: 'Wait, I have to get something from the kitchen.' })`, only: '#wt-chatbar' },
  'film-line': { film: true, panel: room, closed: true, then: status + line, only: '.wt-line' },
  'film-lost': { film: true, panel: room, closed: true, then: status.replace('connected: true', 'connected: false') + line, only: '.wt-line' },
  'film-said': { film: true, panel: room, closed: true, then: status + chat('Bea', 'he is going to regret that') + chat('Maximiliano-Alejandro de la Fuente', 'nobody says that on a bridge, and nobody ever will') + chat('Ana', 'shh, it gets better') + `__wt.onNode({ type: 'toast', text: 'Bea has joined the room' })`, only: '.wt-line' },
  'roulette-spin': { film: true, panel: room, closed: true, then: spin(), only: '#wt-roulette', wait: 60 },
  'roulette-cameras': { film: true, panel: { ...room, call }, closed: true, cameras, then: spin(), only: '#wt-roulette', wait: 300 },
  'roulette-result': { film: true, panel: room, closed: true, then: spin(), only: '#wt-roulette', wait: 1500 },
  'film-roulette': { film: true, panel: room, then: roulette('taste'), only: '#wt-roulette' },
  'film-host-card': { film: true, panel: { ...guest, asksMe: true }, closed: true, only: '#wt-host' },
};
