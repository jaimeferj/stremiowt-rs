#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
unset STREMIOWT_SLOT STREMIOWT_SHARED STREMIOWT_BESIDE CARGO_BUILD_JOBS RUST_TEST_THREADS
SLOT_TRY=$(mktemp -d)
export SLOT_TRY
declare -A running=()
cleanup() {
  for pid in "${running[@]}"; do kill -- -"$pid" 2>/dev/null || true; done
  wait
  rm -rf "$SLOT_TRY"
}
trap cleanup EXIT
ln -s /bin/false "$SLOT_TRY/systemd-run"
export PATH="$SLOT_TRY:$PATH"
slot=interop/slot.sh
lock=$SLOT_TRY/stremiowt-rs-slot-1
beside=$SLOT_TRY/stremiowt-rs-beside

start() {
  local name=$1
  shift
  setsid "$@" bash -ec '
    [ ! -e /proc/$$/fd/8 ] && [ ! -e /proc/$$/fd/9 ] || exit 1
    echo "$1 ${STREMIOWT_SLOT-unset} ${STREMIOWT_SHARED-unset} ${CARGO_BUILD_JOBS-unset} ${RUST_TEST_THREADS-unset} ${STREMIOWT_BESIDE-unset}" >> "$SLOT_TRY/order"
    while [ ! -e "$SLOT_TRY/$1.finish" ]; do sleep 0.05; done
  ' hold "$name" > "$SLOT_TRY/$name.log" 2>&1 &
  running[$name]=$!
}
await() {
  local until=$((SECONDS + 15))
  until grep -qs "^$2" "$SLOT_TRY/$1"; do
    if (( SECONDS >= until )); then
      echo "timed out waiting for $2 in $1" >&2
      cat "$SLOT_TRY/order" "$SLOT_TRY"/*.log >&2
      exit 1
    fi
    sleep 0.05
  done
}
finish() {
  touch "$SLOT_TRY/$1.finish"
  wait "${running[$1]}"
  unset 'running[$1]'
}

priority=$SLOT_TRY/stremiowt-rs-queue-first
mkdir "$priority"
ticket=$priority/$(date +%s%N)-$$
touch "$ticket"
start first env STREMIOWT_SLOT= "$slot" --shared
await first.log waiting
rm "$ticket"
await order 'first unset 1 2 2 unset$'
start second env CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1 "$slot" --shared
await order 'second unset 1 1 1 unset$'
if flock -n "$lock" true; then exit 1; fi
start third env CARGO_BUILD_JOBS=8 RUST_TEST_THREADS=16 "$slot" --shared
await third.log waiting
start room "$slot"
await room.log waiting
finish first
await order 'third unset 1 2 2 unset$'
finish second
start later "$slot" --shared
await later.log waiting
finish third
await order 'room 1 unset 4 4 unset$'
if flock -sn "$lock" true; then exit 1; fi
start edit "$slot" --beside
await order 'edit unset unset 4 4 1$'
start another "$slot" --beside
await another.log waiting
finish edit
await order 'another '
finish another
finish room
await order 'later '
finish later

start measure "$slot" flock "$beside"
await order 'measure '
start warm "$slot" --beside
await warm.log waiting
finish measure
await order 'warm '
finish warm

start old flock "$lock"
await order 'old '
start cancelled "$slot" --shared
await cancelled.log waiting
kill -KILL "${running[cancelled]}"
wait "${running[cancelled]}" 2>/dev/null || [ "$?" = 137 ]
unset 'running[cancelled]'
start next "$slot" --shared
await next.log waiting
finish old
await order 'next '
kill -TERM -- -"${running[next]}"
wait "${running[next]}" 2>/dev/null || [ "$?" = 143 ]
unset 'running[next]'
diff -u <(printf '%s\n' first second third room edit another later measure warm old next) <(cut -d' ' -f1 "$SLOT_TRY/order")

if "$slot" --shared bash -c 'exit 37'; then exit 1; else [ "$?" = 37 ]; fi
timeout 10 "$slot" --shared "$slot" --shared true
timeout 10 "$slot" --beside "$slot" --beside true
if timeout 10 "$slot" --beside "$slot" --shared true 2> "$SLOT_TRY/heavy.log"; then exit 1; else [ "$?" = 2 ]; fi
if timeout 10 "$slot" --shared "$slot" true 2> "$SLOT_TRY/upgrade.log"; then exit 1; else [ "$?" = 2 ]; fi
grep -q 'cannot take an exclusive turn' "$SLOT_TRY/upgrade.log"
timeout 10 "$slot" "$slot" --shared "$slot" true
for file in "$lock" "$beside" "$SLOT_TRY"/stremiowt-rs-build-{1,2}; do flock -n "$file" true; done
for queue in "$SLOT_TRY"/stremiowt-rs-queue*; do [ -z "$(ls -A "$queue")" ]; done
echo 'ok    two builds, quick turns, queue order, exclusive and old locks, cancellation, failure and nesting'
