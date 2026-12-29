#!/usr/bin/env bash
# interop/tests.sh [cargo's words for a crate, such as -p wt-session]
# The tests of every crate. Most of them wait for something, so several test programs run at once, where `cargo test` runs them one
# after another. Each program starts only once, because some computers look at all of it every time.
set -euo pipefail
if [ "${1-}" = --later ]; then
  # Cargo starts each test program with this. It writes down what to run, with the folder and the variables that cargo gives it.
  shift
  { declare -px; printf 'cd %q\nexec' "$PWD"; printf ' %q' "$@"; echo; } > "$TESTS/$(stat -c %s "$1")-${1##*/}"
  exit
fi
cd "$(dirname "$0")/.."
TESTS=$(mktemp -d)
export TESTS RUST_TEST_THREADS=16
trap 'rm -rf "$TESTS"' EXIT
cargo --config "target.'cfg(all())'.runner = ['$PWD/interop/tests.sh', '--later']" test --offline "${@:---workspace}" --lib --bins --tests

run() {
  local start=$SECONDS how=ok
  bash "$TESTS/$1" > "$TESTS/$1.said" 2>&1 || how=failed
  echo "$how  ${1#*-}, $((SECONDS - start)) s" >> "$TESTS/$1.said"
  [ $how = ok ]
}
export -f run
# The biggest first: they have the whole program in them, and take longest. With all of them at once, those that compute would take
# the processors from those that have to answer in time.
bad=0
ls "$TESTS" | sort -rn | xargs -P 8 -I{} bash -c 'run "$1"' run {} || bad=1
cat "$TESTS"/*.said
exit $bad
