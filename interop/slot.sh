#!/usr/bin/env bash
# interop/slot.sh [--shared | --beside] <command...>
# --shared: two builds or ordinary crate checks at once. --beside: one quick edit alongside heavy work.
# For rooms, measurements and commands you do not know, leave out both options.
set -euo pipefail
root=${SLOT_TRY:-/tmp}
queue=$root/stremiowt-rs-queue lock=$root/stremiowt-rs-slot-1 turn=STREMIOWT_SLOT
case ${1-} in
  --shared) shift; turn=STREMIOWT_SHARED ;;
  --beside) shift; queue=$queue-beside lock=$root/stremiowt-rs-beside turn=STREMIOWT_BESIDE ;;
esac
[ $# -gt 0 ] || { sed -n '2,4s/^# \?//p' "$0" >&2; exit 2; }
[ -z "${STREMIOWT_SLOT-}${!turn-}" ] || exec "$@"
[ -z "${STREMIOWT_BESIDE-}" ] || { echo "a heavy command can't wait for its turn inside a quick one (--beside): $*" >&2; exit 2; }
if [ -n "${STREMIOWT_SHARED-}" ]; then
  [ "$turn" != STREMIOWT_SLOT ] || { echo 'cannot take an exclusive turn inside a shared turn' >&2; exit 2; }
  exec "$@"
fi
unset STREMIOWT_SLOT
export "$turn=1"
if [ "$turn" = STREMIOWT_SHARED ]; then
  [ "${CARGO_BUILD_JOBS-}" = 1 ] || export CARGO_BUILD_JOBS=2
  [ "${RUST_TEST_THREADS-}" = 1 ] || export RUST_TEST_THREADS=2
  weight=10
else
  export CARGO_BUILD_JOBS=${CARGO_BUILD_JOBS:-4} RUST_TEST_THREADS=${RUST_TEST_THREADS:-4}
  weight=20
fi

mkdir -p "$queue"
ticket=$queue/$(date +%s%N)-$$
trap 'rm -f "$ticket"' EXIT
: > "$ticket"
exec 9> "$lock"
# The desktop gives each program its share, however many processes it has, so `nice` alone changes little between programs. A program has
# 100 by default. With 20 the others notice as little as with `idle`, and with that the command took six times as long on a busy computer.
light=(nice -n 19)
scope=(systemd-run --user --scope --quiet --collect -p CPUWeight=$weight)
if systemd-run --help 2>/dev/null | grep -- --expand-environment >/dev/null; then scope+=(--expand-environment=no); fi
if "${scope[@]}" true 2>/dev/null; then light=("${scope[@]}" "${light[@]}"); fi

# Whoever was stopped while waiting has left a ticket behind, and a newer process can have its number by now.
waits() {
  local name=${1##*/} age now
  # Before `ps`: on a busy computer seconds pass between the two, and somebody who waits would look newer than their ticket.
  now=$(date +%s)
  age=$(ps -o etimes= -p "${name#*-}") && [ $((${name%-*} / 1000000000 + 2)) -ge $((now - age)) ]
}
my_turn() {
  local other
  for other in "$queue"-first/* "$queue"/*; do
    [ "$other" != "$ticket" ] || return 0
    [ -e "$other" ] || continue
    if waits "$other"; then return 1; fi
    rm -f "$other"
  done
}
take_turn() {
  local permit
  if [ "$turn" != STREMIOWT_SHARED ]; then flock --nonblock 9; return; fi
  for permit in 1 2; do
    exec 8> "$root/stremiowt-rs-build-$permit"
    if flock --nonblock 8; then
      flock --shared --nonblock 9 && return 0
      exec 8>&-
      return 1
    fi
  done
  return 1
}
said=''
until my_turn && take_turn; do
  [ -n "$said" ] || echo "waiting for whatever else runs on this computer: $(ls "$queue" | wc -l) in the queue" >&2
  said=1
  sleep 1
done
rm -f "$ticket"
# If only this script is stopped, the command goes on, so it keeps the place until that ends.
trap : TERM
# Without the lock's file, or whatever the command leaves running, such as a compile cache, would keep the place.
"${light[@]}" "$@" 8>&- 9>&-
