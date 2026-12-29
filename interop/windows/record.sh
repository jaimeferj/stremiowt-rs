#!/usr/bin/env bash
# interop/windows/record.sh TEST FOLDER: runs a test of crates/wt-privacy/tests/program.rs under Wine, without a network, and leaves in
# FOLDER what every process sent. `cargo test -p wt-privacy --test program -- --ignored` runs it and reads that.
set -euo pipefail
test=$1 traces=$(cd "$2" && pwd)
cd "$(dirname "$0")/../.."
root=$PWD
windows/cargo.sh build --quiet -p wt-invite --example fake-cloudflared
built=$(windows/cargo.sh test --no-run --color never -p wt-privacy --test program 2>&1) || { echo "$built" >&2; exit 1; }
exe=$(sed -n 's/^ *Executable tests\/program\.rs (\(.*\.exe\))$/\1/p' <<< "$built")
[ -f "$exe" ] || { echo "no test was built: $built" >&2; exit 1; }
image=stremiowt-record-windows
windows/image.sh "$image" interop/windows/record

light=()
if pgrep -x stremiowt >/dev/null; then light=(--cpus 2); fi
name=stremiowt-record-$$
trap 'docker rm --force "$name" >/dev/null 2>&1 || true' EXIT
# Wine looks up the name of the computer.
docker run --rm --init --name "$name" --hostname localhost --network none --dns 127.0.0.1 "${light[@]}" \
  --volume "$root:$root:ro" --volume "$traces:/traces" --workdir "$root" \
  "$image" nice interop/windows/record/inside.sh "$exe" "$test"
