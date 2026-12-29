// The films of the scripts in this folder: a series of two episodes, as an addon on this computer gives it (stremio.mjs is that addon).
import { deflateSync } from 'node:zlib';

export const CLIPS = 8798, ADDON = `http://127.0.0.1:${CLIPS}/manifest.json`, SERIES = 'tt0000009', EPISODES = { a: SERIES + ':1:1', b: SERIES + ':1:2' };
export const source = name => ({ name, url: `http://127.0.0.1:${CLIPS}/${name}.mp4`, behaviorHints: { bingeGroup: 'clips' } });
// Address of an episode in Stremio's player, as Stremio writes it (the source is JSON, compressed), and as the room names it.
export const player = name => ['#/player', deflateSync(JSON.stringify(source(name))).toString('base64'), ADDON, ADDON, 'series', SERIES, EPISODES[name]]
  .map((part, i) => i ? encodeURIComponent(part) : part).join('/');
export const episode = name => `#/player/series/${SERIES}/${EPISODES[name]}`;
// Which of them an address of either kind plays.
export const film = hash => Object.keys(EPISODES).find(name => decodeURIComponent(hash).endsWith('/' + EPISODES[name])) ?? null;
