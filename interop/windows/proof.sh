#!/usr/bin/env bash
# interop/windows/proof.sh PART…: the rooms of ../native/proof.sh, where one of the computers is a Windows PC with the program and the
# real Stremio 5, in the container of stremio.sh; all parts without a name.
#   windows-host    ours on Windows hosts, and the guest has the original's program
#   windows-guest   the original hosts, and the guest has ours on Windows
#   windows-linux   ours on Windows hosts, and the guest has ours on Linux
#   linux-windows   the other way round
#   windows-linux-pass, linux-windows-pass   the same two pass the role of the host to each other in the middle of a film
# Takes about four minutes for each part, and six for one with the role. Needs what ../native/proof.sh needs, and Docker.
set -euo pipefail
cd "$(dirname "$0")/../.."
windows/cargo.sh build --quiet --release -p wt-app
windows/cargo.sh build --quiet -p wt-invite --example fake-cloudflared
built=$PWD/target/windows/x86_64-pc-windows-gnu
export OURS_WINDOWS=$built/for-the-proof
mkdir -p "$OURS_WINDOWS"
cp "$built/release/stremiowt-rs.exe" "$built/debug/examples/fake-cloudflared.exe" "$OURS_WINDOWS/"
[ $# -gt 0 ] || set -- windows-host windows-guest windows-linux linux-windows windows-linux-pass linux-windows-pass
exec interop/native/proof.sh "$@"
