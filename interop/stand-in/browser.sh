#!/usr/bin/env bash
# Says where a Chromium is that runs without a window, for the tests with the stand-in for Stremio: the one in WT_BROWSER, the one that is
# installed, or one that Playwright has downloaded for something else. It downloads nothing.
set -euo pipefail
if [ -n "${WT_BROWSER:-}" ]; then echo "$WT_BROWSER"; exit; fi
for name in google-chrome google-chrome-stable chromium chromium-browser; do
  # Not Ubuntu's: a snap starts only through its own service, which is not in the sandbox.
  if at=$(command -v "$name") && [[ $(readlink -f "$at") != */snap ]] && ! grep -qs /snap/bin/ "$(readlink -f "$at")"; then echo "$at"; exit; fi
done
at=$(find "${XDG_CACHE_HOME:-$HOME/.cache}/ms-playwright" -name chrome-headless-shell -type f 2>/dev/null | sort -V | tail -n 1) || true
if [ -n "$at" ]; then echo "$at"; exit; fi
echo "no Chromium: install google-chrome, or name one in WT_BROWSER (a snap doesn't work here)" >&2
exit 1
