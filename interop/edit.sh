# `check` reads this file for edit and commit. See docs/TESTS.md.
declare -A targets=() whole=()
mine=()
add_target() {
  local crate=$1 target=$2
  if [ -z "${targets[$crate]-}" ]; then mine+=("$crate"); fi
  [[ " ${targets[$crate]-} " == *" $target "* ]] || targets[$crate]+=" $target"
}

select_target() {
  local crate=$1 file=$2 target program
  case $file in
    tests/* | examples/* | src/bin/*)
      program=${file#src/}; program=${program#*/}; program=${program%%/*}; program=${program%.rs}
      case $file in
        tests/*)
          if [ -f "crates/$crate/tests/$program.rs" ] || [ -f "crates/$crate/tests/$program/main.rs" ]; then target=--test=$program
          else target=--tests; fi ;;
        examples/*) target=--example=$program ;;
        src/bin/*) target=--bin=$program ;;
      esac ;;
    src/main.rs) target=--bins ;;
    *)
      if [ ! -f "crates/$crate/src/lib.rs" ]; then target=--bins
      elif [ "$crate" = wt-protocol ]; then target=--tests
      else target=--lib; fi ;;
  esac
  add_target "$crate" "$target"
}

files=$changed
action=test
if [ "$name" = --check ]; then
  action=check
elif [ -n "$name" ]; then
  pattern="test\b[^\n]*\]\n(\s*(#\[|//)[^\n]*\n)*\s*(async )?fn \w*${name##*::}"
  files=$(grep -rlPz --include='*.rs' --exclude-dir=target "$pattern" crates) || {
    echo "no test found with $name in its name" >&2; exit 1
  }
fi
while IFS=/ read -r folder crate file; do
  if [ -z "$name" ]; then
    case $folder/$crate/$file in
      docs/adr/*) add_target wt-protocol --test=adr ;;
      crates/wt-app/linux/stremiowt-rs.desktop) add_target wt-install --test=home ;;
      crates/wt-invite/tests/stand_in/mod.rs) add_target wt-app --test=app ;;
      crates/wt-roulette/tests/golden/played/modes-nobody.tsv) add_target wt-bench --bins ;;
    esac
  fi
  [ "$folder" = crates ] && [ -f "crates/$crate/Cargo.toml" ] || continue
  if [ "$mode" = commit ]; then whole[$crate]=1; fi
  case $crate/$file in
    wt-invite/tests/stand_in/mod.rs | wt-roulette/tests/golden/*) add_target "$crate" --lib ;;
    *) select_target "$crate" "$file" ;;
  esac
done <<< "$files"

global=$(grep -m1 -E '^(Cargo\.(toml|lock)|\.cargo/|rust-toolchain)' <<< "$changed" || true)

memory=target/debug/.check-edit
turn=--beside
for crate in "${mine[@]}"; do
  stamp=$memory/$crate.$action
  if [ ! -d target/debug/deps ] || [ ! -f "$stamp" ]; then turn=--shared; fi
  for input in Cargo.{toml,lock} crates/*/Cargo.toml crates/"$crate"/Cargo.lock .cargo/config* rust-toolchain*; do
    if [ "$input" -nt "$stamp" ]; then turn=--shared; fi
  done
done
if [ "$mode" = commit ] || [ -n "$global" ]; then turn=--shared; fi

notes=target/check-$mode
start_notes
call=(--locked --manifest-path crates/wt-call/Cargo.toml --target-dir target)
if [ "$mode" = commit ]; then
  stage fmt cargo fmt --all --check
  if grep -Eq '^interop/(test-)?slot\.sh$' <<< "$changed"; then stage slot interop/test-slot.sh; fi
  if grep -Eq '^(check|interop/(test-)?release\.sh)$' <<< "$changed"; then stage release interop/test-release.sh; fi
  if [ -n "$voice" ]; then
    stage call-fmt cargo fmt --manifest-path crates/wt-call/Cargo.toml --check
    scheduled commit-call-clippy --shared cargo clippy "${call[@]}" --all-targets -- -D warnings
  fi
  if [ -n "$global" ] || [ ${#crates[@]} -gt 0 ]; then scheduled commit-clippy --shared cargo clippy --workspace --all-targets -- -D warnings; fi
  if [ -n "$global" ]; then
    scheduled commit-examples --shared interop/sandbox.sh cargo build --offline --workspace --example without-stremio --example fake-cloudflared
    scheduled commit-workspace interop/sandbox.sh interop/tests.sh
    scheduled commit-workspace-doc interop/sandbox.sh cargo test --offline --workspace --doc
  fi
elif [ -n "$global" ] && { [ -z "$name" ] || [ "$action" = check ]; }; then
  scheduled edit-workspace --shared cargo check --offline --workspace
elif [ ${#mine[@]} = 0 ]; then
  echo 'No crate to check.'
fi

selects_test() {
  [[ " ${selected[*]} " = *' --tests '* || " ${selected[*]} " = *" $1 "* ]]
}

total=0
later=()
for crate in "${mine[@]}"; do
  if [ "$mode" = commit ] && [ -n "$global" ] && [ "$crate" != wt-call ]; then continue; fi
  one=(-p "$crate")
  if [ "$crate" = wt-call ]; then one=("${call[@]}"); fi
  label=$mode-$crate
  read -ra selected <<< "${targets[$crate]}"
  test_turn=("$turn")
  if [[ $crate = wt-call && ( $mode = commit || ${selected[*]} != --bins ) ]]; then test_turn=(); fi
  if [ "$action" = test ]; then
    if [ "$crate" = wt-app ] && [ "$mode" = edit ] && selects_test --test=program; then
      scheduled "$label-example" "$turn" interop/sandbox.sh cargo build --offline "${one[@]}" --example without-stremio
    elif [ "$crate" = wt-invite ] && { [ "$mode" = commit ] || selects_test --lib; }; then
      scheduled "$label-example" "$turn" interop/sandbox.sh cargo build --offline "${one[@]}" --example fake-cloudflared
    fi
  fi
  if [ -n "${whole[$crate]-}" ]; then
    if [ -f "crates/$crate/src/lib.rs" ]; then
      if [ "$crate" = wt-session ] || [ "$crate" = wt-app ] || [ "$crate" = wt-stremio ]; then
        build=("${one[@]}")
        if [ "$crate" = wt-stremio ]; then build+=(--lib --bins --tests); fi
        scheduled "$label-build" --shared interop/sandbox.sh cargo test --offline "${build[@]}" --no-run
        test_turn=()
      fi
      scheduled "$label" "${test_turn[@]}" interop/sandbox.sh interop/tests.sh "${one[@]}"
      scheduled "$label-doc" --shared interop/sandbox.sh cargo test --offline "${one[@]}" --doc
    else
      scheduled "$label" "${test_turn[@]}" interop/sandbox.sh cargo test --offline "${one[@]}"
    fi
  elif [ "$action" = check ] || { [ "$crate" = wt-ports ] && [ "${selected[*]}" = --lib ] && [ -z "$name" ]; }; then
    scheduled "$label-check" "$turn" cargo check --offline "${one[@]}" "${selected[@]}"
    mkdir -p "$memory"
    touch "$memory/$crate.$action"
    continue
  else
    scheduled "$label" "${test_turn[@]}" interop/sandbox.sh cargo test --offline "${one[@]}" "${selected[@]}" ${name:+-- "$name"}
    for path in "crates/$crate"/tests/*.rs "crates/$crate"/tests/*/main.rs; do
      [ -f "$path" ] || continue
      program=${path#*/tests/}; program=${program%/main.rs}; program=${program%.rs}
      selects_test "--test=$program" || later+=("$crate/$program")
    done
  fi
  count=$(awk '/^test result: ok/ { n += $4 } END { print n+0 }' "$notes/$label.log")
  echo "      $count tests passed"
  total=$((total + count))
  mkdir -p "$memory"
  touch "$memory/$crate.test"
done
if [ "$mode" = edit ]; then
  if [ "$action" = check ]; then echo 'Compile only. No tests run.'
  elif [ -n "$name" ] && [ "$total" = 0 ]; then echo "no test ran for $name" >&2; exit 1
  elif [ -n "$name" ]; then echo "Only tests matching $name ran."
  elif [ "$total" = 0 ]; then echo 'No tests ran.'; fi
  if [ ${#later[@]} -gt 0 ]; then echo "Test programs not run: ${later[*]}"; fi
  echo 'Before a commit or review: ./check commit for formatting, clippy and all tests of the changed crates.'
  echo 'GitHub runs ./check pr on the ready pull request, including rooms and privacy tests.'
else
  ./check plan | sed -n '/only when somebody asks/p'
fi
