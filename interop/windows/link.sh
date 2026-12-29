#!/usr/bin/env bash
# interop/windows/link.sh: our link to Stremio (crates/wt-stremio) with the real Stremio 5 for Windows and a film that plays, in
# the container of stremio.sh. Takes about ten minutes. The pictures stay in interop/out/windows/stremio/.
set -euo pipefail
cd "$(dirname "$0")/../.."
windows/cargo.sh build --quiet -p wt-stremio --example drive
exec interop/windows/stremio.sh interop/windows/stremio/link.mjs
