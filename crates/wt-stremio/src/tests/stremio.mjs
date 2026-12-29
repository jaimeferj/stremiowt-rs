// The part of Stremio's page that keeps subtitles, where `subtitles.js` looks for it: in React's state. Seen in the real one.
export class Stremio {
  files = {};    // address: what is there
  asked = [];    // every address the page fetched
  picks = [];    // what was chosen in the menu, by a click or by the script
  lists = [];    // what the add-ons list
  refuses = false;
  hangs = false;    // nothing of the add-ons ever finishes loading
  then = null;      // what the person does the moment one has loaded, once
  isDrawn = true;
  #listeners = {};
  #video = { current: null };

  // A film begins, with these subtitles inside it.
  open(inside = []) {
    const on = (name, f) => (this.#listeners[name] ??= new Set()).add(f), off = (name, f) => this.#listeners[name]?.delete(f);
    this.#video.current = { containerRef: { current: {} }, events: { on, off }, addLocalSubtitles: (...file) => this.#add(...file),
      state: { stream: {}, subtitlesTracks: inside, selectedSubtitlesTrackId: null, extraSubtitlesTracks: [], selectedExtraSubtitlesTrackId: null, extraSubtitlesPreview: [] } };
  }
  close() { this.#video.current = null; }
  get #state() { return this.#video.current.state; }
  // Never the same object twice, as in React.
  #set(change) { this.#video.current = { ...this.#video.current, state: { ...this.#state, ...change } }; }
  #emit(name, what) { this.#listeners[name]?.forEach(f => f(what)); }

  get inUse() { const s = this.#video.current?.state; return s && (s.selectedExtraSubtitlesTrackId ?? s.selectedSubtitlesTrackId); }
  // Files the person dropped, or that the script gave.
  get local() { return this.#state.extraSubtitlesTracks.map(t => [t.filename, new TextDecoder().decode(t.buffer)]); }

  drop(filename, bytes) { this.#add(filename, Uint8Array.from(bytes).buffer); }
  // As a click in the menu.
  pick(track) {
    this.picks.push(track ? track.id : null);
    if (track && track.id === this.inUse) return; // also when it did not load
    this.#set({ selectedSubtitlesTrackId: null, selectedExtraSubtitlesTrackId: track ? track.id : null, extraSubtitlesPreview: [] });
    if (track) setTimeout(() => this.#load(track));
  }
  pickInside(track) {
    this.picks.push(track.id);
    this.#set({ selectedSubtitlesTrackId: track.id, selectedExtraSubtitlesTrackId: null });
  }
  #load(track) {
    if (this.inUse !== track.id || (this.hangs && !track.buffer)) return;
    if (!this.refuses && (track.buffer || track.url in this.files)) {
      this.#set({ extraSubtitlesPreview: [{}] });
      this.#emit('extraSubtitlesTrackLoaded', track);
      const { then } = this;
      this.then = null;
      return then?.();
    }
    // It stays chosen, with nothing on the screen.
    this.#emit('error', { code: 70, track });
  }
  #add(filename, buffer) {
    const track = { id: 'LOCAL_' + this.#state.extraSubtitlesTracks.length, url: null, buffer, filename, lang: 'local', label: filename, origin: 'LOCAL', local: true, embedded: false,
      ass: filename.endsWith('.ass') };
    this.#set({ extraSubtitlesTracks: [...this.#state.extraSubtitlesTracks, track] });
    this.#emit('extraSubtitlesTrackAdded', track);
    setTimeout(() => this.pick(track));
  }

  // One subtitle of an add-on, as Stremio lists it. Its own server gives it as VTT, `original` is what the add-on has.
  listed({ id, lang = 'eng', origin = 'Subs', addon = 'https://key-of-an-account@subs.example/manifest.json', vtt, original = vtt, ass = false }) {
    const from = `https://subs.example/key-of-an-account/${id}`, url = 'http://127.0.0.1:11470/subtitles.vtt?from=' + encodeURIComponent(from);
    if (vtt != null) this.files[url] = vtt;
    if (original != null) this.files[from] = original;
    return { id: `${addon}_${id}`, lang, url, addonSubtitleId: id, addonTransportUrl: addon, origin, label: from, fallbackUrl: from, ass };
  }

  fetch = async address => {
    this.asked.push(String(address));
    if (!(address in this.files)) throw new TypeError('Failed to fetch');
    const file = this.files[address];
    return { ok: true, arrayBuffer: async () => (typeof file === 'string' ? new TextEncoder().encode(file) : Uint8Array.from(file)).buffer };
  };

  get root() {
    const menu = { subtitlesTracks: [], extraSubtitlesTracks: this.lists, onSubtitlesTrackSelected: t => this.pickInside(t), onExtraSubtitlesTrackSelected: t => this.pick(t) };
    const hooks = (...states) => states.reduceRight((next, memoizedState) => ({ memoizedState, next }), null);
    // A class keeps its state in the same place, and it is no list of hooks.
    const player = { tag: 0, memoizedState: hooks('x', this.#video, null, [menu, []]) };
    const current = { tag: 3, memoizedState: { element: {} }, child: { tag: 1, memoizedState: { next: 1 }, child: { tag: 5, memoizedState: null, sibling: player } } };
    return { childElementCount: +this.isDrawn, __reactContainer$x: { stateNode: { current } } };
  }
}
