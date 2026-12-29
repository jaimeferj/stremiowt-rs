#!/bin/bash
# interop/native/app.sh: the program itself, as people get it, with the real app, in the sandbox of run.sh. The tunnel is a
# stand-in and nobody else is in the room. Takes about two minutes.
set -eu
HERE=$(cd "$(dirname "$0")" && pwd)
export WT_NATIVE_DIR=${WT_NATIVE_DIR:-/tmp/stremiowt-rs-native}
mkdir -p "$WT_NATIVE_DIR"
cd "$HERE/../.." && nice cargo build -q --release -p wt-app && cp target/release/stremiowt-rs "$WT_NATIVE_DIR/stremiowt-rs"
LIMIT=${LIMIT:-300} exec "$HERE/run.sh" node "$HERE/app.mjs"
