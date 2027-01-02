// Runs in the page before all else: Stremio's app as its page knows it, `chrome.webview`, with an mpv that shows a film without playing one.
// The page has a hole where the film is, so the film is what is behind the page. It has a bright half and a dark one.
(() => {
  const FILM = 'html { background: linear-gradient(100deg, #f4efe2 0 50%, #14202b 50%) !important; }', LENGTH = 5400;
  const hears = new Set(), observed = new Set(), film = document.createElement('style');
  const say = message => setTimeout(() => hears.forEach(hear => hear({ data: JSON.stringify(message) })));
  const tell = (...args) => say({ id: 1, type: 1, args });
  const mpv = { path: null, duration: null, 'time-pos': null, pause: false, volume: 100, mute: false, speed: 1, seeking: false, 'paused-for-cache': false,
    'demuxer-cache-time': null, 'track-list': [], 'video-params': { w: 1920, h: 1080, gamma: 'bt.1886' }, 'chapter-list': [], 'mpv-version': 'mpv 0.40.0', 'ffmpeg-version': '7.1' };
  const set = values => { Object.assign(mpv, values); for (const name in values) if (observed.has(name)) tell('mpv-prop-change', { name, data: mpv[name] }); };
  const does = {
    'mpv-observe-prop': name => { observed.add(name); if (name in mpv) set({ [name]: mpv[name] }); },
    'mpv-set-prop': ([name, value]) => set({ [name]: value }),
    'mpv-command'([what, path]) {
      if (what === 'loadfile') {
        film.textContent = FILM;
        document.head.append(film);
        set({ path, 'video-params': mpv['video-params'], 'paused-for-cache': false, duration: LENGTH, 'time-pos': LENGTH / 3, 'demuxer-cache-time': LENGTH / 2, pause: false });
      }
      if (what === 'stop' && mpv.path) {
        film.remove();
        set({ path: null, duration: null, 'time-pos': null });
        tell('mpv-event-ended', { error: null, reason: 'stop' });
      }
    },
  };
  // A film that goes on by a hair: a slider of Stremio's stays where it is, and our script sees that it plays.
  setInterval(() => { if (mpv.path && !mpv.pause) set({ 'time-pos': mpv['time-pos'] + 0.1 }); }, 100);
  (window.chrome ??= {}).webview = {
    postMessage(text) {
      const { type, args } = JSON.parse(text);
      if (type === 3) say({ id: 0, type: 3, data: { transport: { properties: [[], [1, 'shellVersion', null, '5.0.0']] } } });
      if (type === 6) does[args[0]]?.(args[1]);
    },
    addEventListener: (type, hear) => hears.add(hear),
    removeEventListener: (type, hear) => hears.delete(hear),
  };
})();
