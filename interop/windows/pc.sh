#!/usr/bin/env bash
# One PC of room.sh, inside its container: the original's Windows program, with a stand-in for Stremio's page.
#   pc.sh ARGUMENTS…       the program's own: --test-host --lan, --test-join CODE
#   pc.sh ours COMMAND…    COMMAND starts the program and brings the page; it is told this PC's address and the program's file
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)

refuse() { echo "refusing: $1. Use interop/windows/room.sh." >&2; exit 3; }
# First of all, because outside its container the page would take port 9333, where somebody's room may be open.
if awk 'NR > 1 && ($2 == "00000000" || $3 != "00000000")' /proc/net/route | grep -q .; then refuse "there is a router"; fi

python3 -I "$here/page.py" &
page=$!
until curl --silent --output /dev/null http://127.0.0.1:9333/json; do sleep 0.2; done

# It reports to its author's servers, so they and the Internet have to be out of reach. The names are only looked up:
# where there is a way out, this check must not be what contacts them. The page answered, so curl works.
for address in https://1.1.1.1 https://github.com; do
  why=0
  curl --silent --insecure --max-time 5 --output /dev/null "$address" || why=$?
  # 6 is no address for that name, 7 is no way to it. Any other failure means that something answered.
  case $why in 6 | 7) ;; *) refuse "$address can be reached (curl: $why)" ;; esac
done
for name in stremiowt-stats.stremiowt.workers.dev join.stremiowt.workers.dev; do
  if getent ahosts "$name" >/dev/null; then refuse "$name has an address here"; fi
done
echo "sealed: nothing outside can be reached"

user="$HOME/.wine/drive_c/users/$(id -un)/AppData/Local"
mkdir -p "$user/StremioWT" "$user/Programs/Stremio"
echo '{"telemetry":false}' > "$user/StremioWT/config.json"
# It wants to find Stremio, but starts it only when no page answers.
: > "$user/Programs/Stremio/stremio-shell-ng.exe"

original=$here/../out/windows/StremioWT.exe
result=0
if [ "$1" = ours ]; then
  shift
  kill "$page"
  wait "$page" || true
  "$@" "$(hostname -i)" "$original" || result=$?
else
  wine "$original" "$@" 2>&1 | stdbuf -oL tr -d '\r' || result=$?
fi
# beside.sh ends without the original.
if [ -e "$user/StremioWT/log.txt" ]; then sed 's/^/log: /' "$user/StremioWT/log.txt" | tr -d '\r'; fi
exit $result
