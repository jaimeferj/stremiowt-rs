#!/bin/bash
# interop/native/beside/original.sh: the original and ours, each with a room, a Stremio and a film at the same time, in the sandbox of
# ../run.sh. Ours has the real app; the original has windows/page.py, and one more streaming server for its service. The tunnel and
# the network at home are stand-ins. Takes about three minutes, after interop/side-by-side.sh has built the original.
set -eu
HERE=$(cd "$(dirname "$0")/.." && pwd)
INTEROP=$(cd "$HERE/.." && pwd)
export WT_NATIVE_DIR=${WT_NATIVE_DIR:-/tmp/stremiowt-rs-native}
for file in film.mp4 server.js; do [ -s "$WT_NATIVE_DIR/$file" ] || { echo "$WT_NATIVE_DIR/$file is missing: see docs/STREMIO.md"; exit 2; }; done
[ -x "$INTEROP/out/linux/StremioWT" ] || { echo "the original is missing: interop/side-by-side.sh builds it"; exit 2; }
cd "$INTEROP/.." && nice cargo build -q --release -p wt-app && cp target/release/stremiowt-rs "$WT_NATIVE_DIR/stremiowt-rs"
mkdir -p "$WT_NATIVE_DIR/original"
cp "$INTEROP/out/linux/StremioWT" "$INTEROP/windows/page.py" "$INTEROP/side-by-side/lan.py" "$WT_NATIVE_DIR/original/"
touch "$WT_NATIVE_DIR/original/never-started"
LIMIT=${LIMIT:-580} exec "$HERE/run.sh" node "$HERE/beside/original.mjs"
