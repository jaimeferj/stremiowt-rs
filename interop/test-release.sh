#!/usr/bin/env bash
# What `./check release` starts, skips and says, with a stand-in for every command that it would run. Takes about 20 seconds.
set -euo pipefail
cd "$(dirname "$0")/.."
TRY=$(mktemp -d)
export TRY
trap 'rm -rf "$TRY"' EXIT
home=$TRY/home repo=$TRY/repo
mkdir -p "$TRY/bin" "$home/.local/share/flatpak/app/com.stremio.Stremio" "$repo/interop/native/proof" "$repo/interop/upstream"
cp --parents check interop/release.sh interop/native/proof.sh "$repo"

# Says what it was asked, and fails if that is in `fail`.
stand_in() {
  mkdir -p "$(dirname "$1")"
  cat > "$1" <<'END'
#!/usr/bin/env bash
said="${0#"$TRY/repo/"} $*"
echo "$said" >> "$TRY/ran"
[ ! -s "$TRY/fail" ] || ! grep -qF -- "$(cat "$TRY/fail")" <<< "$said"
END
  chmod +x "$1"
}
for command in cargo docker dotnet ffmpeg node python3 strip; do stand_in "$TRY/bin/$command"; done
while read -r script; do
  [ -e "$repo/$script" ] || stand_in "$repo/$script"
done < <(git ls-files 'interop/*.sh' 'windows/*.sh')
# These two only pass on what they are given.
cat > "$repo/interop/slot.sh" <<'E2'
#!/usr/bin/env bash
[[ $1 != --* ]] || shift
STREMIOWT_SLOT=1 exec "$@"
E2
cat > "$TRY/bin/flock" <<'E2'
#!/usr/bin/env bash
[[ $1 == --nonblock ]] || shift
[[ $1 == --nonblock ]] || exec "$@"
exec /usr/bin/flock "$@"
E2
chmod +x "$TRY/bin/flock"

cd "$repo"
echo target > .gitignore
git init -q
git add .
git -c user.name=x -c user.email=x@x commit -qm x
git update-ref refs/remotes/origin/main HEAD
clips=$TRY/proof/clips-100k-24000-1001
mkdir -p "$clips" "$TRY/native"
for file in "$clips"/{a,b}.mp4 "$TRY"/native/{film.mp4,server.js}; do echo x > "$file"; done

# release EXIT WORD…, and then what it said is in `said` and what ran in `ran`.
release() {
  local expected=$1 code=0
  shift
  : > "$TRY/ran"
  env -i PATH="$TRY/bin:$PATH" HOME="$home" TRY="$TRY" DOTNET="$TRY/bin/dotnet" WT_PROOF_DIR="$TRY/proof" WT_NATIVE_DIR="$TRY/native" \
    CALL_010=x CALL_020=x ${codec:+STREMIOWT_CODEC=x} ./check $before release "$@" > "$TRY/said" 2>&1 || code=$?
  [ $code = "$expected" ] || wrong "it ended with $code and not with $expected"
}
wrong() { echo "WRONG $1"; cat "$TRY/said"; echo 'What ran:'; cat "$TRY/ran"; exit 1; }
says() { grep -qE -- "$1" "$TRY/said" || wrong "it does not say: $1"; }
ran() { grep -qE -- "$1" "$TRY/ran" || wrong "this did not run: $1"; }
not_run() { ! grep -E -- "$1" "$TRY/ran" || wrong "this ran"; }
before='' codec='' original='upstream|dotnet|--bin original|original\.sh|relay\.sh|side-by-side|room\.sh|rooms\.sh.*cs|proof.mjs.*(host|guest)'

release 0 list
says 'needs docker strip calls-image'
all=$(grep -c '^ ' "$TRY/said")
release 2 size nothing-has-this-name
not_run .
# It would only do what is in both.
before='part tests'
release 2 size
not_run .
before=''

# One fails and another has something missing: the rest runs all the same, and nobody hides either.
echo interop/native/film.sh > "$TRY/fail"
release 1
says '^FAILED +real-linux-film '
says '^skipped +calls +STREMIOWT_CODEC is not set'
[ "$(grep -c '^passed ' "$TRY/said")" = $((all - 2)) ] || wrong 'not everything else passed'
says '^not run +original +nobody asked: ./check original'
ran 'interop/native/check.sh'
ran 'proof.mjs both'
ran 'interop/windows/proof.sh linux-windows-pass'
not_run "$original"

# Only what is missing runs again.
rm "$TRY/fail"
release 2
says '^passed +real-linux-film +but it failed before'
says '^passed +real-linux-app +before'
ran 'interop/native/check.sh'
not_run 'native/app.sh|evening.sh'
# The calls themselves say that they got a wrong file.
codec=1
mv "$TRY/bin/python3" "$TRY/python3"
printf '#!/bin/sh\necho "SKIP run (blocked): wrong codec" >&2\nexit 2\n' > "$TRY/bin/python3"
chmod +x "$TRY/bin/python3"
release 2
says '^skipped +calls +SKIP run .blocked.: wrong codec'
! grep -q '^FAIL' "$TRY/said" || wrong 'it calls that a failure'
mv "$TRY/python3" "$TRY/bin/python3"
release 0
says '^passed +calls +$'
ran 'interop/calls/run.py'

# In a sandbox that is not tight nothing starts, and what needs no sandbox does.
rm -r target
echo interop/native/check.sh > "$TRY/fail"
release 1 'real-*'
says '^FAILED +sealed'
says '^skipped +real-linux-app '
ran 'interop/windows/stremio.sh'
not_run 'native/(app|film|subtitles|beside)|proof|--test page'

# An original has to be built only where somebody asks for one.
: > "$TRY/ran"
PATH=$TRY/bin:$PATH WT_PROOF_DIR=$TRY/proof DOTNET=$TRY/bin/dotnet interop/native/proof.sh guest both > "$TRY/said"
ran '--bin original'
echo 'The release command does what it says.'
