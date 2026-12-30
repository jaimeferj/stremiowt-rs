# `check` reads this file for `release`: everything that is for a release, in order, and at the end what became of each. See docs/TESTS.md.
#   ./check release                 all of it
#   ./check release list            only says what there is, what each needs, and what it leaves out
#   ./check release size 'real-*'   only these
# Ends with 0 only if all of it passed, with 1 if something failed, and with 2 if nothing failed but something was skipped.
notes=target/check-release
WT_NATIVE_DIR=${WT_NATIVE_DIR:-/tmp/stremiowt-rs-native}

# test_of NAME NEEDS COMMAND…, and left_out NAME COMMAND, which nobody runs from here.
everything() {
  local one needs linux='node stremio sealed' film='node ffmpeg stremio sealed'
  # Everything of `./check pr`, whatever has changed, and the whole workspace for Windows.
  for one in $parts; do
    needs=''
    [[ $one != windows* ]] || needs=docker
    test_of "$one" "$needs" ./check part "$one" recorded windows call
  done
  test_of size strip interop/slot.sh --shared interop/performance.sh --size
  # It takes its turns itself.
  test_of calls 'docker strip calls-image CALL_010 CALL_020 STREMIOWT_CODEC' python3 -B interop/calls/run.py

  # The whole program with a stand-in for Stremio.
  test_of stand-in 'node strip browser' interop/slot.sh interop/stand-in.sh
  # Our panel in the page that Stremio has today, without Stremio.
  test_of ui 'node openssl browser webkit' interop/slot.sh interop/ui.sh --new

  # The real Stremio, in a sandbox and never on the desktop of whoever uses this computer.
  test_of real-linux-app "$linux" interop/slot.sh interop/native/app.sh
  test_of real-linux-page "$linux" interop/slot.sh cargo test -p wt-privacy --test page -- --ignored
  test_of real-linux-film "$film" interop/slot.sh interop/native/film.sh
  test_of real-linux-subtitles "$film" interop/slot.sh interop/native/subtitles.sh
  test_of real-linux-subtitles-ana "$film" interop/slot.sh interop/native/subtitles.sh Ana
  test_of real-linux-subtitles-bruno "$film" interop/slot.sh interop/native/subtitles.sh Bruno
  for one in folder ports; do
    test_of real-linux-$one "$WT_NATIVE_DIR/film.mp4 $WT_NATIVE_DIR/server.js $linux" interop/slot.sh interop/native/beside/run.sh $one.mjs
  done
  for one in both requests pass; do
    test_of real-linux-$one "$film" interop/slot.sh interop/native/proof.sh $one
  done
  # It measures.
  test_of real-linux-apart "$film" interop/slot.sh flock /tmp/stremiowt-rs-beside interop/native/proof.sh apart
  # The same for Windows, in a container without a network.
  test_of real-windows-stremio 'docker node' interop/slot.sh interop/windows/stremio.sh
  test_of real-windows-app 'docker node' interop/slot.sh interop/windows/app.sh
  test_of real-windows-link 'docker node' interop/slot.sh interop/windows/link.sh
  for one in windows-linux linux-windows windows-linux-pass linux-windows-pass; do
    test_of real-$one "docker $film" interop/slot.sh interop/windows/proof.sh $one
  done

  # The original's code: docs/adr/original-only-when-asked.md.
  left_out original './check original'
  left_out beside './check beside'
  left_out windows-original 'interop/slot.sh interop/windows/room.sh ours'
  left_out windows-beside 'interop/slot.sh interop/windows/room.sh beside'
  left_out real-linux-original 'interop/slot.sh interop/native/proof.sh host guest'
  left_out real-linux-beside 'interop/slot.sh interop/native/beside/original.sh'
  left_out real-windows-original 'interop/slot.sh interop/windows/proof.sh windows-host windows-guest'
  # Long measurements, and nothing waits for their numbers: docs/adr/message-costs.md.
  left_out performance interop/performance.sh
  left_out real-linux-numbers 'interop/slot.sh interop/native/proof.sh numbers'
}

# Whether this computer has it, and in `missing` what to say if not.
has() {
  missing="no $1"
  case $1 in
    docker) docker info ;;
    calls-image) missing='no image: see interop/calls/README.md'; docker image inspect "${CALL_IMAGE:-wt-call-checks}" ;;
    browser) missing='no Chromium: see interop/stand-in/browser.sh'; interop/stand-in/browser.sh ;;
    webkit) missing='no WebKitGTK to look at our panel with: see interop/ui/webkit.sh'; interop/ui/webkit.sh --find ;;
    stremio) [ -d "$HOME/.local/share/flatpak/app/com.stremio.Stremio" ] || [ -d /var/lib/flatpak/app/com.stremio.Stremio ] ;;
    # Whether the sandbox keeps everything in. Asked every time something is to start in it, not once for this commit: it depends on
    # this computer.
    sealed)
      if [ -z "$sealed" ]; then
        rm -f "$notes/sealed.passed"
        if (scheduled sealed interop/native/run.sh bash "$PWD/interop/native/check.sh") >&3; then sealed=yes
        else sealed=no result=1; row FAILED sealed "$notes/sealed.failed"; fi
      fi
      missing='the sandbox lets something through, or does not start'
      [ $sealed = yes ] ;;
    */*) [ -s "$1" ] ;;
    [A-Z]*) missing="$1 is not set"; [ -n "${!1-}" ] ;;
    *) command -v "$1" ;;
  esac 3>&1 > /dev/null 2>&1
}

wanted() {
  local pattern
  [ ${#asked[@]} -gt 0 ] || return 0
  for pattern in "${asked[@]}"; do
    # shellcheck disable=SC2053 # It is a pattern.
    if [[ $1 == $pattern ]]; then return 0; fi
  done
  return 1
}

# The first time only their names, to know before anything runs whether each word means something.
naming=1 found=() table=() result=0 sealed='' missing=''
row() { table+=("$(printf '%-9s%-28s%s' "$@")"); }
skip() { row skipped "$@"; [ $result = 1 ] || result=2; }
test_of() {
  local name=$1 need before='' code=0
  if [ "$naming" ]; then found+=("$name"); return; fi
  wanted "$name" || return 0
  if [ "$listing" ]; then row '' "$name" "${2:+needs $2}"; return; fi
  same
  if [ -e "$notes/$name.passed" ]; then before='before, for this same commit'
  else
    for need in $2; do
      has "$need" && continue
      echo "skip  $name: $missing"
      skip "$name" "$missing"
      return
    done
    if [ -e "$notes/$name.failed" ]; then before="but it failed before, with nothing changed since: $notes/$name.failed"; fi
  fi
  (stage "$name" "${@:3}") || code=$?
  case $code in
    0) row passed "$name" "$before" ;;
    2) skip "$name" "$(cat "$notes/$name.skipped")" ;;
    *) row FAILED "$name" "$notes/$name.failed"; result=1 ;;
  esac
}
left_out() {
  if [ -z "$naming" ] && [ ${#asked[@]} = 0 ]; then row 'not run' "$1" "nobody asked: $2"; fi
}

parts=$(./check parts recorded windows call 2> /dev/null)
listing=''
if [ "${asked[*]}" = list ]; then listing=1 asked=(); fi
everything
naming=''
for word in "${asked[@]}"; do
  known=''
  for name in "${found[@]}"; do
    # shellcheck disable=SC2053
    if [[ $name == $word ]]; then known=1; fi
  done
  [ "$known" ] || { echo "nothing for a release is called $word: see ./check release list" >&2; exit 2; }
done
if [ -z "$listing" ]; then
  start_notes
  # What `./check part` does is about this state too.
  export CHECK_STATE=$state
fi
everything
if [ -z "$listing" ]; then
  same
  printf '\nFor a release, at %s:\n' "${commit:0:7}${uncommitted:+, with changes that have no commit}"
fi
printf '%s\n' "${table[@]}"
exit $result
