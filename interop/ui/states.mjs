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
  'film-room': { film: true, panel: { ...room, call } },
  'film-chat': { film: true, panel: room, closed: true, then: `${status} ${write} __wt.onNode({ type: 'chat', from: 'Bea', text: 'Wait, I have to get something from the kitchen.' })`, only: '#wt-chatbar' },
  'film-roulette': { film: true, panel: room, then: roulette('taste'), only: '#wt-roulette' },
  'film-host-card': { film: true, panel: { ...guest, asksMe: true }, closed: true, only: '#wt-host' },
};
