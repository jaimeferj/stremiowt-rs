#!/bin/bash
# interop/native/film.sh: the real crate with the real app and a film that plays, in the sandbox of run.sh.
# Needs ffmpeg the first time, for two clips of its own. Takes about three minutes.
set -eu
HERE=$(cd "$(dirname "$0")" && pwd)
export WT_NATIVE_DIR=${WT_NATIVE_DIR:-/tmp/stremiowt-rs-native}
mkdir -p "$WT_NATIVE_DIR/clips"
clip() { [ -s "$WT_NATIVE_DIR/clips/$1.mp4" ] || nice ffmpeg -v error -f lavfi -i "$2=size=640x360:rate=25:duration=120" \
  -vf "drawtext=text='$1  %{pts\:hms}':fontsize=48:fontcolor=white:box=1:boxcolor=black:x=20:y=20" \
  -c:v libx264 -preset veryfast -pix_fmt yuv420p -g 25 -movflags +faststart "$WT_NATIVE_DIR/clips/$1.mp4"; }
clip a testsrc2; clip b smptehdbars
cd "$HERE/../.." && nice cargo build -q -p wt-stremio --example drive && cp target/debug/examples/drive "$WT_NATIVE_DIR/drive"
LIMIT=${LIMIT:-420} exec "$HERE/run.sh" node "$HERE/film.mjs"
