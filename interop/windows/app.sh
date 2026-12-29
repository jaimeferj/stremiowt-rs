#!/usr/bin/env bash
# interop/windows/app.sh: stremiowt-rs.exe as a person on Windows uses it, with the real Stremio 5, in the container of stremio.sh:
# installed, started from the Start menu, a room with a friend, its icon, a newer version, every way to end, and removed again.
# Takes about five minutes. The pictures stay in interop/out/windows/stremio/.
set -euo pipefail
cd "$(dirname "$0")/../.."
windows/cargo.sh build --quiet -p wt-app --bins --examples
windows/cargo.sh build --quiet -p wt-invite --example fake-cloudflared
exec interop/windows/stremio.sh interop/windows/stremio/app.mjs
