# `./check edit` and `./check commit`: what to look at while you work. `check` reads this file, it does not run by itself. See docs/TESTS.md.

# Test programs that need many seconds, however small the change. `./check edit` leaves them to `./check commit`, unless you changed them.
slow=' wt-app/program wt-relay/conformance wt-privacy/network wt-privacy/program wt-privacy/rooms '
# What passed before, and what has been built. `target/check` is emptied after each edit.
memory=target/check-edit

# cargo_for CRATE: how cargo is told about it. One at a time: several together get other features of the libraries, and those are compiled again.
cargo_for() {
  if [ "$1" = wt-call ]; then one=(--locked --manifest-path crates/wt-call/Cargo.toml --target-dir target); else one=(-p "$1"); fi
}
# Its tests in `src/`.
inside() { if [ -e "crates/$1/src/lib.rs" ]; then echo --lib; else echo --bins; fi; }
# Its programs in `tests/`.
programs() {
  local file
  for file in "crates/$1"/tests/*.rs "crates/$1"/tests/*/main.rs; do
    [ ! -e "$file" ] || sed 's|.*/tests/||; s|\.rs$||; s|/main$||' <<< "$file"
  done
}
passed_tests() { awk '/^test result: ok/ { n += $4 } END { printf "      %d tests passed\n", n }' "$notes/$1.log"; }
can_build_voice() {
  pkg-config --exists alsa 2>/dev/null || { echo "note  the voice program is not looked at: it needs ALSA's headers, see docs/CALLS.md"; return 1; }
}

mine=()
for crate in $(sed -n 's|^crates/\([^/]*\)/.*|\1|p' <<< "$changed" | sort -u); do
  [ ! -e "crates/$crate/Cargo.toml" ] || mine+=("$crate")
done

# `./check edit NAME`: which test programs have a test with that name.
declare -A wanted=()
if [ -n "$name" ]; then
  test_named="test\b[^\n]*\]\n(\s*(#\[|//)[^\n]*\n)*\s*(async )?fn \w*${name##*::}"
  has() { grep -rqPz --include='*.rs' "$test_named" "$@"; }
  mine=()
  for crate in $(ls crates); do
    [ ! -e "crates/$crate/src" ] || ! has "crates/$crate/src" || wanted[$crate]=$(inside "$crate")
    for program in $(programs "$crate"); do
      ! has $(ls -d "crates/$crate/tests/$program" "crates/$crate/tests/$program.rs" 2>/dev/null) || wanted[$crate]+=" --test $program"
    done
    [ -z "${wanted[$crate]-}" ] || mine+=("$crate")
  done
  [ ${#mine[@]} -gt 0 ] || { echo "no test has $name in its name" >&2; exit 1; }
fi

# With only documents changed there is nothing to compile.
code=$(sed -n '\,^\(crates/\|Cargo\.\|\.cargo/\),{p;q}' <<< "$changed")
# The libraries of a new checkout take minutes of the whole processor, so that build waits like anything heavy. After it, an edit takes seconds.
turn=(--beside)
[ -z "$code" ] || [ -n "$name" ] || [ -e "$memory/$mode.built" ] || turn=()
for crate in "${mine[@]}"; do [ -e "$memory/$crate.built" ] || turn=(); done
[ "$mode" = edit ] || [ ${#mine[@]} -le 1 ] || turn=()
if [ -n "$code$name" ] && [ -z "${STREMIOWT_SLOT-}${STREMIOWT_BESIDE-}" ]; then
  # Without the state from before: what counts is what is there when its turn comes.
  exec interop/slot.sh "${turn[@]}" ./check "$mode" ${name:+"$name"}
fi

mkdir -p "$memory"
start_notes

if [ -n "$name" ]; then
  for crate in "${mine[@]}"; do
    cargo_for "$crate"
    stage "edit-$crate" cargo test "${one[@]}" ${wanted[$crate]} -- "$name"
    touch "$memory/$crate.built"
    passed_tests "edit-$crate"
  done
  exit
fi

stage fmt cargo fmt --all --check
[ -z "$voice" ] || stage call-fmt cargo fmt --manifest-path crates/wt-call/Cargo.toml --check
[ -z "$voice" ] || can_build_voice || voice=''
if [ -z "$voice" ]; then for i in "${!mine[@]}"; do [ "${mine[i]}" != wt-call ] || unset "mine[i]"; done; fi
cargo_for wt-call

if [ "$mode" = commit ]; then
  # All of the workspace, also the crates that use yours. What did not change is not looked at again.
  [ -z "$code" ] || stage commit-clippy cargo clippy --workspace --all-targets -- -D warnings
  [ -z "$voice" ] || stage commit-call-clippy cargo clippy "${one[@]}" --all-targets -- -D warnings
  touch "$memory/commit.built"
  for crate in "${mine[@]}"; do
    cargo_for "$crate"
    if [ "$(inside "$crate")" = --lib ]; then
      stage "commit-$crate" interop/tests.sh "${one[@]}"
      stage "commit-$crate-doc" cargo test "${one[@]}" --doc
    else
      stage "commit-$crate" cargo test "${one[@]}"
    fi
    touch "$memory/$crate.built"
    passed_tests "commit-$crate"
  done
  exit
fi

[ -z "$code" ] || stage edit-check cargo check --workspace --all-targets
[ -z "$voice" ] || stage edit-call-check cargo check "${one[@]}" --all-targets
touch "$memory/edit.built"
! grep -q '^docs/adr/' <<< "$changed" || stage edit-adr cargo test -p wt-protocol --test adr

# A test can read any file that is not Rust while it runs.
files() { git ls-files -s -- "${not[@]}"; git diff HEAD -- "${not[@]}"; git ls-files -z --others --exclude-standard -- "${not[@]}" | xargs -0r sha256sum --; }
not=(':!*.rs' ':!*.md' ':!docs' ':!.github')
files=$(files | sha256sum)
left=()
for crate in "${mine[@]}"; do
  cargo_for "$crate"
  tests=("$(inside "$crate")")
  for program in $(programs "$crate"); do
    if [[ $slow == *" $crate/$program "* ]] && ! grep -q "^crates/$crate/tests/$program[./]" <<< "$changed"; then left+=("$crate/$program")
    else tests+=(--test "$program"); fi
  done
  stage "edit-$crate-build" cargo test "${one[@]}" "${tests[@]}" --no-run
  touch "$memory/$crate.built"
  # Also our own programs, which some tests start.
  mapfile -t built < <(sed -n 's/^ *Executable .*(\(.*\))$/\1/p' "$notes/edit-$crate-build.log"; find target/debug -maxdepth 1 -type f -executable)
  now=$({ echo "$files"; stat -c '%n %y %s' "${built[@]}"; } | sha256sum)
  # This one reads the sources of all the others.
  [ "$crate" != wt-privacy ] || now+=$state
  if [ "$now" = "$(cat "$memory/$crate.passed" 2>/dev/null)" ]; then echo "ok    edit-$crate-tests: nothing they use changed since they passed"; continue; fi
  stage "edit-$crate-tests" cargo test "${one[@]}" "${tests[@]}"
  echo "$now" > "$memory/$crate.passed"
  passed_tests "edit-$crate-tests"
done
[ ${#mine[@]} = 0 ] || echo "note  ./check commit also runs clippy${left[*]:+ and the slow tests: ${left[*]}}"
