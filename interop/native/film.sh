#!/bin/bash
# interop/native/film.sh: the real crate with the real app and a film that plays, in the sandbox of run.sh.
# Needs ffmpeg the first time, for two clips of its own. Takes about three minutes.
set -eu
HERE=$(cd "$(dirname "$0")" && pwd)
export WT_NATIVE_DIR=${WT_NATIVE_DIR:-/tmp/stremiowt-rs-native}
mkdir -p "$WT_NATIVE_DIR/clips"
# "b" has the picture rate of most films, so its length is not a whole number of milliseconds. Made again when this script changes.
clip() { [ "$WT_NATIVE_DIR/clips/$1.mp4" -nt "$HERE/film.sh" ] || nice ffmpeg -v error -y -f lavfi -i "$2=size=320x180:rate=$3:duration=120" \
  -vf "drawtext=text='$1  %{pts\:hms}':fontsize=24:fontcolor=white:box=1:boxcolor=black:x=20:y=20" \
  -c:v libx264 -preset veryfast -pix_fmt yuv420p -g 25 -b:v 100k -maxrate 150k -bufsize 200k -movflags +faststart "$WT_NATIVE_DIR/clips/$1.mp4"; }
clip a testsrc2 25; clip b smptehdbars 24000/1001
cd "$HERE/../.." && nice cargo build -q -p wt-stremio --example drive && cp target/debug/examples/drive "$WT_NATIVE_DIR/drive"
LIMIT=${LIMIT:-420} exec "$HERE/run.sh" node "$HERE/film.mjs"
