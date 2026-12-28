#!/usr/bin/env bash
# Asks the original relay and the Rust one the same things over raw sockets and shows where they differ (about 2 min).
#   relay.sh            compares both, the committed recording of the original included
#   relay.sh --record   also writes that recording: crates/wt-relay/tests/golden/relay.txt
#   ROUNDS=5000 SEED=7  how many random requests follow, and which
# Everything runs in a sandbox without a network, where any port is free.
set -euo pipefail
cd "$(dirname "$0")"
[ -d upstream ] || ./fetch-upstream.sh
export DOTNET=${DOTNET:-$(command -v dotnet || echo "$HOME/.dotnet/dotnet")}
export DOTNET_CLI_TELEMETRY_OPTOUT=1
"$DOTNET" build dotnet/relay -c Release --nologo -v q -o out/relay
cargo build --quiet -p wt-relay --examples
examples=$(cargo metadata --no-deps --format-version 1 | sed 's/.*"target_directory":"\([^"]*\)".*/\1/')/debug/examples
recording=../crates/wt-relay/tests/golden/relay.txt

XDG_DATA_HOME=$(mktemp -d)
export XDG_DATA_HOME
trap 'rm -rf "$XDG_DATA_HOME"' EXIT
sandbox=(bwrap --dev-bind / / --unshare-net --unshare-pid --proc /proc --die-with-parent)
if [ "$("${sandbox[@]}" ip -brief addr | awk '{print $1}')" != lo ]; then
  echo "The sandbox has a network. Nothing was run." >&2
  exit 2
fi

"${sandbox[@]}" "$examples/conformance" record "$DOTNET" out/relay/relay.dll > out/relay/original.txt &
original=$!
"${sandbox[@]}" "$examples/conformance" record "$examples/relay" > out/relay/rust.txt &
rust=$!
wait $original
wait $rust
[ "${1:-}" != --record ] || cp out/relay/original.txt "$recording"

result=0
compare() {
  if diff -u "$2" "$3"; then echo "same: $1"; else echo "DIFFERENT: $1"; result=1; fi
}
compare "the original and its recording" "$recording" out/relay/original.txt
compare "the original and the Rust relay ($(grep -c '^> ' out/relay/original.txt) requests)" out/relay/original.txt out/relay/rust.txt
"${sandbox[@]}" "$examples/conformance" fuzz "${ROUNDS:-3000}" "${SEED:-1}" out/relay/relay.dll "$examples/relay" || result=1
exit $result
