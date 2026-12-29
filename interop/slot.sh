#!/usr/bin/env bash
# interop/slot.sh [--beside] <command...>
# Runs a heavy command when nothing else heavy runs on this computer, for any checkout: first come, first served.
# While others want the processor too, it gets little of it. Inside a command that has its turn already, it just runs.
# --beside: for a command of seconds, such as `./check edit`. It waits only for others like it, not for what is heavy.
set -euo pipefail
queue=/tmp/stremiowt-rs-queue lock=/tmp/stremiowt-rs-slot-1 turn=STREMIOWT_SLOT
# A name of its own: scripts that need the whole computer look for the other one.
[ "${1-}" != --beside ] || { shift; queue=/tmp/stremiowt-rs-queue-beside lock=/tmp/stremiowt-rs-beside turn=STREMIOWT_BESIDE; }
[ $# -gt 0 ] || { sed -n '2,5s/^# \?//p' "$0" >&2; exit 2; }
[ -z "${STREMIOWT_SLOT-}${!turn-}" ] || exec "$@"
# It would keep every quick command waiting for the heavy ones. A heavy one that measures waits for the quick ones, so both could wait forever.
[ -z "${STREMIOWT_BESIDE-}" ] || { echo "a heavy command can't wait for its turn inside a quick one (--beside): $*" >&2; exit 2; }
export "$turn=1" CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS:-4} RUST_TEST_THREADS=${RUST_TEST_THREADS:-4}

# The desktop gives each program its share, however many processes it has, so `nice` alone changes little between programs. A program has
# 100 by default. With 20 the others notice as little as with `idle`, and with that the command took six times as long on a busy computer.
light=(nice -n 19)
scope=(systemd-run --user --scope --quiet --collect -p CPUWeight=20)
if systemd-run --help 2>/dev/null | grep -- --expand-environment >/dev/null; then scope+=(--expand-environment=no); fi
if "${scope[@]}" true 2>/dev/null; then light=("${scope[@]}" "${light[@]}"); fi

mkdir -p "$queue"
ticket=$queue/$(date +%s%N)-$$
trap 'rm -f "$ticket"' EXIT
: > "$ticket"
exec 9> "$lock"
# Whoever was stopped while waiting has left a ticket behind, and a newer process can have its number by now.
waits() {
  local name=${1##*/} age now
  # Before `ps`: on a busy computer seconds pass between the two, and somebody who waits would look newer than their ticket.
  now=$(date +%s)
  age=$(ps -o etimes= -p "${name#*-}") && [ $((${name%-*} / 1000000000 + 2)) -ge $((now - age)) ]
}
my_turn() {
  local other
  for other in "$queue"/*; do
    [ "$other" != "$ticket" ] || return 0
    if waits "$other"; then return 1; fi
    rm -f "$other"
  done
}
said=''
until my_turn && flock --nonblock 9; do
  [ -n "$said" ] || echo "waiting for whatever else runs on this computer: $(ls "$queue" | wc -l) in the queue" >&2
  said=1
  sleep 1
done
rm -f "$ticket"
# If only this script is stopped, the command goes on, so it keeps the place until that ends.
trap : TERM
# Without the lock's file, or whatever the command leaves running, such as a compile cache, would keep the place.
"${light[@]}" "$@" 9>&-
