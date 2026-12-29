#!/usr/bin/env bash
# Second half of `room.sh beside`, in its container, after pc.sh has shown that nothing outside can be reached.
#   beside.sh ADDRESS StremioWT.exe
# The original's real program and ours, whole, on one made-up computer. Stremio is crates/wt-interop/src/bin/stremio.rs:
# nothing plays. The tunnel is a stand-in too, and so is the Stremio of the friends.
set -euo pipefail
shopt -s inherit_errexit

refuse() { echo "refusing: $1. Use interop/windows/room.sh beside." >&2; exit 3; }
# First of all: outside, this would install and remove programs in somebody's own Wine.
[ -e /.dockerenv ] || refuse "this is no container"
if awk 'NR > 1 && ($2 == "00000000" || $3 != "00000000")' /proc/net/route | grep -q .; then refuse "there is a router"; fi

original=$2
built=$PWD/target/windows/x86_64-pc-windows-gnu/debug
said=$(mktemp -d)

failures=0
check() {
  local what=$1
  shift
  if "$@"; then echo "  ok    $what"; else echo "  FAIL  $what"; failures=$((failures + 1)); fi
}
same() { diff <(echo "$1") <(echo "$2") >&2; }
not() { ! "$@"; }
# until_so SECONDS COMMAND…
until_so() {
  local end=$((SECONDS + $1))
  shift
  until "$@"; do
    if [ $SECONDS -ge $end ]; then echo "not within its time: $*" >&2; return 1; fi
    sleep 0.3
  done
}

# A new person with a new computer: its Wine.
person() {
  name=$1
  export WINEPREFIX=$2
  home=$WINEPREFIX/drive_c/users/$(id -un)
  appdata=$home/AppData/Local
  stremio=$appdata/Programs/Stremio
  theirs_exe=$home/Downloads/StremioWT.exe
  ours_exe=$appdata/Programs/stremiowt-rs/stremiowt-rs.exe
  menu=$home/AppData/Roaming/Microsoft/Windows/Start\ Menu/Programs
  # The original's window needs no screen then. It counts from the next start of Wine on.
  wine reg add 'HKCU\Software\Wine\Drivers' /v Graphics /d null /f >/dev/null
  wineserver --wait
  wineserver --persistent
  # Wine's own services start with the first program and hold on to its pipes.
  wine cmd /c exit >/dev/null 2>&1
  mkdir -p "$home/Downloads" "$stremio"
  cp "$built/stremio.exe" "$stremio/stremio-shell-ng.exe"
  cp "$built/stremiowt-rs.exe" "$home/Downloads/"
  echo "$name:"
}
dos() { sed "s|^$WINEPREFIX/drive_c|C:|; s|^/|Z:/|; s|/|\\\\|g" <<<"$1"; }
# Through a file, because no two programs agree on what a quote is. And because of Wine, which can tell Linux a wrong exit code.
in_windows() {
  local file=$said/run-$BASHPID.cmd
  printf '%s\r\n' "$@" >"$file"
  timeout 120 wine cmd /c "$(dos "$file")" 2>&1 | tr -d '\r'
}
# It would hold on to our pipes for as long as it runs. And of a file that isn't there it tells a window that nobody sees.
open() { [ -e "$1" ] && timeout 60 wine start /unix "$1" >/dev/null 2>&1; }
pids() { wine tasklist | tr -d '\r' | awk -v name="$1" '$1 == name { print $2 }'; }
runs() { [ -n "$(pids "$1")" ]; }
is_ended() {
  wine taskkill /F /IM "$1" >/dev/null 2>&1 || true
  not runs "$1"
}
# Wine's taskkill takes one of them at a time.
end() { until_so 30 is_ended "$1"; }

# Every file and every key that is ours, or that is not: a file that was written, replaced or given another mode has another
# line. Stremio is neither's.
files() { find "$WINEPREFIX/drive_c" ! -type d ! -path "$stremio/*" ! -path '*/Temp/*' -printf '%p %M %i %s %C@ %l\n' | sort; }
keys() {
  local root
  for root in 'HKCU' 'HKLM\Software'; do
    wine reg export "$root" "$(dos "$said/keys")" /y >/dev/null
    iconv --from-code UTF-16 --to-code UTF-8 "$said/keys" | tr -d '\r'
  done
}
# Paragraphs of a key and its values, each on one line.
# Not those without a value, which stay when the last program in them is gone. Nor Wine's own, for its console.
lines_of_keys() { keys | awk 'BEGIN { RS = ""; FS = "\n" } NF > 1 && $1 != "[HKEY_CURRENT_USER\\Console]" { gsub("\n", " | "); print }'; }
ours() { { files; lines_of_keys; } | grep -F stremiowt-rs; }
theirs() { { files; lines_of_keys; } | grep -vF stremiowt-rs; }

# --- the original ---

# It starts its log anew each time.
its_window_opens() {
  rm -f "$appdata/StremioWT/log.txt"
  "$@"
  until_so 60 grep -qs "panneau Watch Together installé dans Stremio" "$appdata/StremioWT/log.txt"
}
# From its button in the taskbar or its cross, it ends the same way.
close_theirs() {
  wine taskkill /IM StremioWT.exe >/dev/null
  until_so 20 not runs StremioWT.exe
}
# It has no installer: a file that the person keeps somewhere, and opens.
install_theirs() {
  mkdir -p "$appdata/StremioWT"
  # It reports to its author from the first start, unless this is there.
  echo '{"telemetry":false}' >"$appdata/StremioWT/config.json"
  cp "$original" "$theirs_exe"
  # The original makes no shortcut. The person may.
  cp "$original" "$menu/StremioWT.lnk"
  its_window_opens open "$theirs_exe"
}
remove_theirs() {
  rm -r "$theirs_exe" "$menu/StremioWT.lnk" "$appdata/StremioWT"
  wine reg delete 'HKCU\Software\Classes\stremiowt' /f >/dev/null
}
their_command() { wine reg query 'HKCU\Software\Classes\stremiowt\shell\open\command' /ve 2>/dev/null | tr -d '\r' | sed -n 's/.*REG_SZ *//p'; }
links_are_theirs() { [ "$(their_command)" = "\"$(dos "$theirs_exe")\" \"%1\"" ]; }
# Wine doesn't look in the person's own classes, so it opens no such link. What Windows would start is done by hand.
a_link_opens_theirs() {
  local command
  command=$(their_command)
  printf '@start "" %s\r\n' "${command/\%1/stremiowt://join/WT-none}" >"$said/link.cmd"
  its_window_opens open "$said/link.cmd" && close_theirs
}
says() { grep -qF -- "$2" "$said/$1" 2>/dev/null; }
# Its test mode, for a room without somebody at its window. It invites first, and opens Stremio after that.
their_room() {
  theirs_said=$name-room-$SECONDS
  rm -f "$appdata/StremioWT/log.txt"
  wine "$theirs_exe" --test-host --lan >"$said/$theirs_said" 2>&1 &
  until_so 90 grep -qs "Connecté au salon" "$appdata/StremioWT/log.txt" || { cat "$said/$theirs_said" >&2; return 1; }
  their_invite=$(sed -n 's/.*INVITE \(WT-[A-Za-z0-9_-]*\).*/\1/p' "$said/$theirs_said" | head -n 1)
}

# --- ours ---

install_ours() { in_windows "@\"$(dos "$home/Downloads/stremiowt-rs.exe")\" install" >"$said/install"; }
a_newer_one() { echo newer >>"$home/Downloads/stremiowt-rs.exe"; }
is_newest() { cmp "$home/Downloads/stremiowt-rs.exe" "$ours_exe"; }
type_ours() { in_windows "@\"$(dos "$ours_exe")\" $*"; }
remove_ours() { type_ours uninstall --yes >"$said/uninstall"; }
# The friends have a folder each, with settings of their own.
only_our_settings() { ! ours | grep -vF -e "$appdata/stremiowt-rs/" -e "$home/Downloads/" -e "$WINEPREFIX/drive_c/Bea/" -e "$WINEPREFIX/drive_c/Cleo/" >&2; }
# status: what the program says of itself, and a question about it.
ours_is() { type_ours status --json 2>/dev/null | python3 -I -c "import json, sys; now = json.load(sys.stdin); sys.exit(not ($1))" 2>/dev/null; }
a_tunnel() {
  mkdir -p "$appdata/stremiowt-rs"
  cp "$built/examples/fake-cloudflared.exe" "$appdata/stremiowt-rs/cloudflared.exe"
  printf 'all night' >"$appdata/stremiowt-rs/behave"
}
our_room() {
  a_tunnel
  open "$menu/Watch Together (stremiowt-rs).lnk"
  until_so 60 ours_is "now['stremio'] == 'open'" || return 1
  type_ours host --name Ana >"$said/host" || { cat "$said/host" >&2; return 1; }
  until_so 30 ours_is "now['invite']" || return 1
  our_invite=$(type_ours status --json | python3 -I -c "import json, sys; print(json.load(sys.stdin)['invite'])")
}
opens_ours() { type_ours >"$said/ours"; }
ours_refuses() { ! type_ours "$@" >"$said/refused" && says refused "Stremio is already open."; }
quit_ours() {
  type_ours quit >/dev/null
  until_so 20 not runs stremiowt-rs.exe
}

# --- friends, with our program and a Stremio that isn't there ---

# somebody_joins NAME INVITE [PORT]: without a router and with a stand-in for the tunnel, no invite leads here by itself.
somebody_joins() {
  local folder=$WINEPREFIX/drive_c/$1 invite
  invite=$(python3 -I - "$2" "${3-}" <<'E'
import base64, json, sys

code, port = sys.argv[1][3:], sys.argv[2]
invite = json.loads(base64.urlsafe_b64decode(code + "=" * (-len(code) % 4)))
port = port or invite["s"].rsplit(":", 1)[1].strip("/")
invite = {"s": f"http://10.77.0.1:{port}", "r": invite["r"]}
print("WT-" + base64.urlsafe_b64encode(json.dumps(invite).encode()).decode().rstrip("="))
E
  )
  mkdir -p "$folder"
  # Wine sets these folders itself for a program that Linux starts.
  printf '%s\r\n' "@set LOCALAPPDATA=C:\\$1" "@set APPDATA=C:\\$1" "@\"$(dos "$built/examples/without-stremio.exe")\" %*" >"$folder/run.cmd"
  wine cmd /c "C:\\$1\\run.cmd" join "$invite" --name "$1" >"$folder/said" 2>&1 &
  until_so 60 is_in_a_room "$1" || { cat "$folder/said" >&2; return 1; }
}
people_of() { wine cmd /c "C:\\$1\\run.cmd" status --json 2>/dev/null | python3 -I -c 'import json, sys; print(*json.load(sys.stdin)["people"], sep="\n")' 2>/dev/null; }
is_in_a_room() { people_of "$1" | grep -qF "$1"; }
# is_with NAME PEOPLE: NAME sees that many, itself included.
is_with() { [ "$(people_of "$1" | wc -l)" = "$2" ]; }

# --- Stremio ---

happened() { tail -n "+$((${1:-0} + 1))" "$stremio/stremio.txt"; }
so_far() { wc -l <"$stremio/stremio.txt"; }
opened_with() { happened "$1" | grep -q "opened with port $2$"; }
is_let_alone() {
  local since
  [ -n "$1" ] && [ "$(pids stremio-shell-ng.exe)" = "$1" ] && since=$(happened "$2") && ! grep "/devtools/browser" <<<"$since" >&2
}

listening() { awk '$4 == "0A" { split($2, at, ":"); print at[2] }' /proc/net/tcp /proc/net/tcp6 | while read -r port; do echo $((16#$port)); done; }
none_of_their_ports() { ! listening | grep -xE '9333|11470|12470' >&2; }
none_of_their_names() {
  ! find "$WINEPREFIX/drive_c" -iname '*stremiowt*' ! -path '*stremiowt-rs*' | grep . >&2 &&
    ! lines_of_keys | grep -i -e 'stremiowt' -e 'stremiowatchtogether' | grep -v 'stremiowt-rs' >&2
}

# Before anything has run in the first.
cp -a "$HOME/.wine" "$HOME/.wine-2"
rm -r "$HOME/.wine-2/drive_c/users/$(id -un)/AppData/Local"/{StremioWT,Programs}

person original-first "$HOME/.wine"
check "the original starts, and opens Stremio" install_theirs
check "with its own port" opened_with 0 9333
check "its links are its own" links_are_theirs
check "it closes" close_theirs
end stremio-shell-ng.exe
before=$(theirs)
check "ours installs" install_ours
check "and nothing of the original changes" same "$before" "$(theirs)"
check "ours opens Stremio and a room" our_room
check "somebody joins it" somebody_joins Bea "$our_invite" 8787
a_newer_one
check "a newer one installs meanwhile" install_ours
check "and is in its place" is_newest
end without-stremio.exe
check "ours ends" quit_ours
end stremio-shell-ng.exe
rm -r "$WINEPREFIX/drive_c/Bea"
check "and nothing of the original changes" same "$before" "$(theirs)"
check "ours can be removed" remove_ours
check "and nothing is left but its settings" only_our_settings
check "and nothing of the original changes" same "$before" "$(theirs)"
check "a link opens the original" a_link_opens_theirs
end stremio-shell-ng.exe

from=$(so_far)
check "the original opens a room and Stremio" their_room
their_stremio=$(pids stremio-shell-ng.exe)
check "somebody joins it" somebody_joins Bea "$their_invite"
check "ours installs meanwhile" install_ours
check "ours does not start, and says why" ours_refuses host --name Ana
check "the original's Stremio is let alone" is_let_alone "$their_stremio" "$from"
check "somebody else joins the room" somebody_joins Cleo "$their_invite"
a_newer_one
check "a newer one installs meanwhile" install_ours
check "and is in its place" is_newest
check "ours can be removed meanwhile" remove_ours
check "and nothing is left but its settings" only_our_settings
check "one more joins the room" somebody_joins Dan "$their_invite"
check "nobody has left it" until_so 10 is_with Bea 4
check "its links are its own" links_are_theirs
end without-stremio.exe
end StremioWT.exe
end stremio-shell-ng.exe
rm -r "$WINEPREFIX"/drive_c/{Bea,Cleo,Dan}

install_ours
from=$(so_far)
check "ours opens Stremio and a room" our_room
check "with any port" opened_with "$from" 0
check "somebody joins it" somebody_joins Bea "$our_invite" 8787
from=$(so_far)
check "the original opens a room meanwhile" their_room
check "and closes our Stremio for its own" opened_with "$from" 9333
check "somebody joins that room" somebody_joins Cleo "$their_invite"
check "ours has seen that its Stremio is gone" until_so 30 ours_is "now['stremio'] == 'closed' and now['place'] == 'room'"
their_stremio=$(pids stremio-shell-ng.exe)
from=$(so_far)
check "ours cannot open it again, and says why" ours_refuses
check "the original's Stremio is let alone" is_let_alone "$their_stremio" "$from"
check "somebody else joins our room" somebody_joins Dan "$our_invite" 8787
check "nobody has left it" until_so 10 is_with Bea 3
check "nor the original's" is_with Cleo 2
end StremioWT.exe
end stremio-shell-ng.exe
from=$(so_far)
check "without the original, ours opens Stremio again" opens_ours
check "with any port" opened_with "$from" 0
check "in the same room" until_so 30 ours_is "now['stremio'] == 'open' and len(now['people']) == 3"
end without-stremio.exe
quit_ours
end stremio-shell-ng.exe
rm -r "$WINEPREFIX"/drive_c/{Bea,Cleo,Dan}

before=$(ours)
remove_theirs
check "the original can be removed, and nothing of ours changes" same "$before" "$(ours)"
wineserver --kill

person ours-first "$HOME/.wine-2"
check "ours installs" install_ours
check "ours opens Stremio and a room" our_room
check "it listens on no port of the original's" none_of_their_ports
quit_ours
end stremio-shell-ng.exe
check "and uses no name of the original's" none_of_their_names
before=$(ours)
check "the original starts, and opens Stremio" install_theirs
check "its links are its own" links_are_theirs
check "it closes" close_theirs
end stremio-shell-ng.exe
check "and nothing of ours changes" same "$before" "$(ours)"
check "ours opens Stremio and a room" our_room
quit_ours
end stremio-shell-ng.exe
before=$(theirs)
check "ours can be removed" remove_ours
check "and nothing of the original changes" same "$before" "$(theirs)"
check "a link opens the original" a_link_opens_theirs
end stremio-shell-ng.exe
check "the original opens a room and Stremio" their_room
check "somebody joins it" somebody_joins Bea "$their_invite"
wineserver --kill

[ "$failures" = 0 ] || { echo "$failures failed" >&2; exit 1; }
echo "all good"
