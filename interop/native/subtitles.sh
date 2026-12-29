#!/bin/bash
# interop/native/subtitles.sh [Ana|Bruno]: two real apps in one room, and a subtitle that goes from one to the other, in the sandbox
# of run.sh. With a name, that person has the program itself: Ana opens the room, Bruno joins it.
# For docs/SUBTITLES.md. Worth running when Stremio's page changes: ours looks for its player inside it.
# Needs ffmpeg the first time, for a film of its own. Takes about two minutes.
set -eu
HERE=$(cd "$(dirname "$0")" && pwd)
export WT_NATIVE_DIR=${WT_NATIVE_DIR:-/tmp/stremiowt-rs-native}
FILM=$WT_NATIVE_DIR/clips/subtitles.mkv
if [ ! "$FILM" -nt "$HERE/subtitles.sh" ]; then
  mkdir -p "$WT_NATIVE_DIR/clips"
  made=$(mktemp -d); trap 'rm -rf "$made"' EXIT
  for n in 1 2; do printf '1\n00:00:00,000 --> 00:03:00,000\nINSIDE %s\n' $n >"$made/$n.srt"; done
  nice ffmpeg -v error -f lavfi -i testsrc2=size=320x180:rate=25:duration=180 -i "$made/1.srt" -i "$made/2.srt" -map 0 -map 1 -map 2 \
    -c:v libx264 -preset veryfast -pix_fmt yuv420p -g 25 -b:v 100k -maxrate 150k -bufsize 200k -c:s srt -metadata:s:s:0 language=eng -metadata:s:s:0 title=One \
    -metadata:s:s:1 language=spa -metadata:s:s:1 title=Two "$made/film.mkv"
  mv "$made/film.mkv" "$FILM"
fi
cd "$HERE/../.." && nice cargo build -q -p wt-stremio --example drive && cp target/debug/examples/drive "$WT_NATIVE_DIR/drive"
[ -z "${1:-}" ] || { nice cargo build -q --release -p wt-app && cp target/release/stremiowt-rs "$WT_NATIVE_DIR/stremiowt-rs"; }
LIMIT=${LIMIT:-900} "$HERE/run.sh" node "$HERE/subtitles.mjs" "$@"
