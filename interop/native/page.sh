#!/bin/bash
# interop/native/page.sh: which hosts our script contacts in the page of the real app, in the sandbox of run.sh. Takes about four
# minutes. `cargo test -p wt-privacy --test page -- --ignored` runs it and compares the hosts with the list of the README.
set -eu
HERE=$(cd "$(dirname "$0")" && pwd)
export WT_NATIVE_DIR=${WT_NATIVE_DIR:-/tmp/stremiowt-rs-native}
mkdir -p "$WT_NATIVE_DIR"
cd "$HERE/../.." && nice cargo build -q -p wt-stremio --example drive && cp "${CARGO_TARGET_DIR:-target}/debug/examples/drive" "$WT_NATIVE_DIR/drive"
LIMIT=${LIMIT:-600} exec "$HERE/run.sh" node "$HERE/page.mjs"
