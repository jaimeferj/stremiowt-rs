#!/bin/bash
# interop/native/beside/run.sh <script here> [its arguments]
# Ours, started by the real crate, next to other Stremios, in the sandbox of ../run.sh. The folder WT_NATIVE_DIR needs a film and the
# original's streaming server: see docs/STREMIO.md.
set -eu
HERE=$(cd "$(dirname "$0")/.." && pwd)
export WT_NATIVE_DIR=${WT_NATIVE_DIR:-/tmp/stremiowt-rs-native}
for file in film.mp4 server.js; do [ -s "$WT_NATIVE_DIR/$file" ] || { echo "$WT_NATIVE_DIR/$file is missing: see docs/STREMIO.md"; exit 2; }; done
cd "$HERE/../.." && nice cargo build -q -p wt-stremio --example drive && cp target/debug/examples/drive "$WT_NATIVE_DIR/drive"
script=$1; shift
LIMIT=${LIMIT:-580} exec "$HERE/run.sh" node "$HERE/beside/$script" "$@"
