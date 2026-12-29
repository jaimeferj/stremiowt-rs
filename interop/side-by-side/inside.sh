#!/usr/bin/env bash
# Second half of side-by-side.sh, in its sandbox.
set -euo pipefail
shopt -s inherit_errexit

refuse() { echo "refusing: $1. Use interop/side-by-side.sh." >&2; exit 3; }
# First of all: outside, this would install and remove the program that somebody is watching a film with.
[ "$(ip -brief addr | awk '{print $1}')" = lo ] || refuse "there is a network"
[ -z "$(ls -A /home /run /tmp | grep -v ':$' | grep .)" ] || refuse "somebody uses this computer"
[ "$(ps -e --no-headers | wc -l)" -lt 10 ] || refuse "other programs run here"
echo "sealed: no network, nobody's home, no other programs"

failures=0
check() {
  local what=$1
  shift
  if "$@"; then echo "  ok    $what"; else echo "  FAIL  $what"; failures=$((failures + 1)); fi
}
same() { diff <(echo "$1") <(echo "$2") >&2; }
wait_for() {
  local file=/opt/said/$1 text=$2
  for _ in $(seq 240); do
    if grep -qF -- "$text" "$file" 2>/dev/null; then return; fi
    sleep 0.25
  done
  echo "\"$text\" is not in $1" >&2
  return 1
}

# A new person with a new computer.
person() {
  name=$1
  export HOME=/home/$name XDG_RUNTIME_DIR=/run/$name
  mkdir "$HOME"
  mkdir -m 700 "$XDG_RUNTIME_DIR"
  bin=$HOME/.local/bin
  echo "$name:"
}

# Every file that is ours, or that is not: a file that was written, replaced or given another mode has another line.
files() { cd "$HOME" && find . ! -type d "$@" -printf '%p %M %i %s %C@ %l\n' | sort; }
ours() { files -path '*stremiowt-rs*'; }
# mimeinfo.cache, the desktop's list of what opens which link, is made anew from the menu entries of both.
theirs() { files ! -path '*stremiowt-rs*' ! -path ./.local/share/applications/mimeinfo.cache; }

install_theirs() {
  local data=$HOME/.local/share/StremioWT
  mkdir -p "$data/server"
  # It reports to its author from the first start, unless this is there.
  echo '{"telemetry":false}' >"$data/config.json"
  cp /opt/original/server.js "$data/server/"
  bash /opt/original/install.sh >"/opt/said/$name-install.log" 2>&1
}
# The words of its README.
remove_theirs() {
  systemctl --user disable --now stremiowt-server.service || return 1
  rm -rf ~/.local/bin/stremiowt ~/.local/bin/stremiowt-launch ~/.local/share/applications/stremiowt.desktop \
    ~/.config/systemd/user/stremiowt-server.service ~/.local/share/StremioWT
}
install_ours() { /opt/ours/stremiowt-rs install >"/opt/said/$name-ours.log"; }
remove_ours() { "$bin/stremiowt-rs" uninstall --yes "$@" >"/opt/said/$name-ours.log"; }
# After an evening with it.
use_ours() {
  local server=$HOME/.var/app/com.stremio.Stremio/data/stremiowt-rs
  mkdir -p ~/.local/share/stremiowt-rs "$server"
  echo '{}' | tee ~/.local/share/stremiowt-rs/settings.json >"$server/server-settings.json"
}

ours_starts() { "$bin/stremiowt-rs" --help >/dev/null; }
service_answers() { curl --silent --fail --max-time 5 --output /dev/null http://127.0.0.1:11470/settings; }
links_are_theirs() { [ "$(xdg-mime query default x-scheme-handler/stremiowt)" = stremiowt.desktop ]; }
# There is no screen: it writes its log, looks for one and gives up.
a_link_opens_theirs() {
  local log=$HOME/.local/share/StremioWT/log.txt
  rm -f "$log"
  gio open "stremiowt://join/WT-none" >/dev/null 2>&1 || true
  for _ in $(seq 80); do
    if grep -q "StremioWT 4" "$log" 2>/dev/null; then sleep 2; return; fi
    sleep 0.25
  done
  return 1
}

open_room() {
  "$bin/stremiowt-launch" --test-host --lan 2>"/opt/said/$name-host.log" &
  host=$!
  wait_for "$name-host.log" "INVITE WT-" || return 1
  invite=$(sed -n 's/^INVITE WT-\([^ ]*\).*/\1/p' "/opt/said/$name-host.log" | tr -- -_ +/ | base64 --decode --ignore-garbage 2>/dev/null |
    sed 's/127\.0\.0\.1/192.168.7.1/' | base64 --wrap 0 | tr -d = | tr +/ -_)
  guests=()
  service=$(cat "/tmp/$name.service")
  # Somebody watches: the film comes from this service, all the time.
  : >"/tmp/$name.gaps"
  while sleep 0.5; do service_answers || echo gap >>"/tmp/$name.gaps"; done &
  watch=$!
}
# Somebody else, with the original too, comes into the room and hears from the host.
somebody_joins() {
  local log=$name-guest-$((${#guests[@]} + 1)).log
  local data=/tmp/$log.data
  mkdir -p "$data/StremioWT"
  echo '{"telemetry":false}' >"$data/StremioWT/config.json"
  sleep 1 # the host says hello to everybody who comes, but the original drops a message within 0.7 s of the last one
  http_proxy=http://127.0.0.1:3128 no_proxy=127.0.0.1 XDG_DATA_HOME=$data "$bin/stremiowt" --test-join "WT-$invite" 2>"/opt/said/$log" &
  guests+=($!)
  wait_for "$log" "CHAT Hote-Linux : hello from Linux"
}
room_goes_on() {
  local pid
  for pid in "$host" "$service" "${guests[@]}"; do kill -0 "$pid" || return 1; done
  [ ! -s "/tmp/$name.gaps" ]
}
close_room() {
  kill "$watch" "${guests[@]}" "$host"
  wait "$watch" "${guests[@]}" "$host" 2>/dev/null || true
  kill "$(cat /tmp/page.pid)"
}

python3 -I /opt/side-by-side/lan.py &

person original-first
check "the original installs" install_theirs
check "its service answers" service_answers
check "its links are its own" links_are_theirs
sleep 5 # its service writes its settings
before=$(theirs)
check "ours installs" install_ours
check "ours is three files" test "$(ours | wc -l)" = 3
check "and nothing of the original changes" same "$before" "$(theirs)"
check "its links are its own" links_are_theirs
check "ours starts" ours_starts
use_ours
check "ours can be removed" remove_ours --everything
check "and nothing is left of it" test -z "$(ours)"
check "and nothing of the original changes" same "$before" "$(theirs)"
check "a link opens the original" a_link_opens_theirs

check "the original opens a room" open_room
check "somebody joins it" somebody_joins
check "ours installs meanwhile" install_ours
check "ours starts meanwhile" ours_starts
check "somebody else joins the room" somebody_joins
check "ours can be removed meanwhile" remove_ours
check "one more joins the room" somebody_joins
check "the room and the service went on all the time" room_goes_on
close_room

install_ours
use_ours
before=$(ours)
check "the original can be removed" remove_theirs
check "and nothing of ours changes" same "$before" "$(ours)"
check "ours starts" ours_starts
echo "  left in the home by the original:" $(theirs | cut -d' ' -f1)

person ours-first
check "ours installs" install_ours
use_ours
before=$(ours)
check "the original installs" install_theirs
check "and nothing of ours changes" same "$before" "$(ours)"
check "ours starts" ours_starts
check "its links are its own" links_are_theirs
check "a link opens the original" a_link_opens_theirs
check "the original opens a room" open_room
check "somebody joins it" somebody_joins
check "the room and the service went on all the time" room_goes_on
close_room
sleep 5
before=$(theirs)
check "ours can be removed" remove_ours
check "and nothing of the original changes" same "$before" "$(theirs)"
check "its service answers" service_answers
check "its links are its own" links_are_theirs
check "the original opens a room" open_room
check "somebody joins it" somebody_joins
close_room

[ "$failures" = 0 ] || { echo "$failures failed" >&2; exit 1; }
echo "all good"
