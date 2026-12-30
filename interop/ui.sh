#!/usr/bin/env bash
# Our panel in Stremio's real page, without Stremio: docs/adr/real-page-for-the-look.md.
#   ./check ui [chromium | webkit] [STATE…]     both browsers and every state of interop/ui/states.mjs if none is named
#   ./check ui --new …                          with the page that Stremio has today, not the one that was kept
# It says what is wrong with a control, and leaves a picture of every state in target/ui/. Another language: UI_LANG=ar.
set -euo pipefail
cd "$(dirname "$0")"
new=() browsers=() states=()
for word; do
  case $word in
    --new) new=(--new) ;;
    chromium | webkit) browsers+=("$word") ;;
    -*) sed -n '2,5s/^# \?//p' "$0" >&2; exit 2 ;;
    *) states+=("$word") ;;
  esac
done
[ ${#browsers[@]} -gt 0 ] || browsers=(chromium webkit)
target=$(cargo metadata --format-version 1 --no-deps | sed 's/.*"target_directory":"\([^"]*\)".*/\1/')

# The program itself: what a version manager puts in its place wants a network.
PATH=$(dirname "$(node -p process.execPath)"):$PATH

# With a short name, because a socket's path has to be short.
work=$(mktemp -d /var/tmp/stremiowt-ui.XXXXXX)
trap 'kill $(jobs -p) 2>/dev/null || true; wait; rm -rf "$work"' EXIT
export UI_LANG=${UI_LANG:-en} UI_SCRIPTS=$work/scripts.json
./slot.sh --beside cargo test --quiet -p wt-stremio --lib -- --ignored --exact tests::page::writes_the_scripts >"$work/build.log" 2>&1 || { cat "$work/build.log" >&2; exit 1; }

# The only one with a network, and only for Stremio's page.
node ui/keeper.mjs "$work/keeper" "${new[@]}" &
keeper=$!
until [ -S "$work/keeper" ]; do kill -0 $keeper 2>/dev/null || exit 1; sleep 0.05; done

# Web browsers have certificates for this address, and ours is for the one without a network.
openssl req -x509 -newkey rsa:2048 -nodes -days 2 -subj /CN=web.stremio.com -keyout "$work/key.pem" -out "$work/cert.pem" 2>/dev/null

failed=0
for browser in "${browsers[@]}"; do
  shots=$target/ui/$browser
  rm -rf "$shots"
  mkdir -p "$shots" "$work/$browser/home"
  mkdir -m 700 "$work/$browser/run"
  # Nothing of the person's session gets in, their screen least of all.
  clean=(env -i PATH="$PATH" HOME="$work/$browser/home" XDG_RUNTIME_DIR="$work/$browser/run" LANG=en_US.UTF-8 T="$work/$browser" WORK="$work" SHOTS="$shots")
  echo "== $browser"
  case $browser in
    chromium) run=(./sandbox.sh "${clean[@]}" WT_BROWSER="$(stand-in/browser.sh)" node ui/test.mjs) ;;
    webkit)
      from=$(ui/webkit.sh --find) || { failed=1; continue; }
      run=("${clean[@]}" FROM="$from" ui/webkit.sh) ;;
  esac
  timeout -k 5 300 "${run[@]}" "$browser" "${states[@]}" 2>"$work/$browser.err" || {
    [ $? = 1 ] || tail -n 15 "$work/$browser.err" >&2
    failed=1
  }
  echo "   pictures: $shots"
done
exit "$failed"
