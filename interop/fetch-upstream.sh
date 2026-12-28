#!/usr/bin/env bash
# Clones the original StremioWT at the commit this port follows, into interop/upstream (git-ignored).
# Read-only reference and test peer: never push to it, never open issues there.
set -euo pipefail
cd "$(dirname "$0")"
commit=c29683a0f59e3093c366e18e7eb4a428c68357a9
if [ ! -e upstream/.git ]; then
  git clone --quiet https://github.com/ilysay/stremio-watch-together upstream
fi
git -C upstream checkout --quiet "$commit"
git -C upstream rev-parse HEAD
