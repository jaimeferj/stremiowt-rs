#!/usr/bin/env bash
# Does what a person does with the archive for this system: unpacks it, installs, looks, removes.
#   downloads/try.sh PACKED      .github/workflows/release.yml runs it, on Linux and on Windows. It installs for real.
set -euo pipefail
packed=$(realpath "$1")
cd "$(mktemp -d)"
if [ "$(uname)" = Linux ]; then
  exe='' place=$HOME/.local/bin
  tar xzf "$packed/stremiowt-rs-linux-x86_64.tar.gz"
else
  exe=.exe place=$(cygpath "$LOCALAPPDATA")/Programs/stremiowt-rs
  unzip -q "$packed/stremiowt-rs-windows-x86_64.zip"
fi
ls -l stremiowt-rs
programs=(stremiowt-rs)
# Windows may be without it, and then says so.
if [ -z "$exe" ] || ! grep "no voice calls" stremiowt-rs/README.txt; then programs+=(stremiowt-rs-call); fi

stremiowt-rs/stremiowt-rs$exe install
for program in "${programs[@]}"; do cmp "stremiowt-rs/$program$exe" "$place/$program$exe"; done
"$place/stremiowt-rs$exe" --version
if [ ${#programs[@]} = 2 ]; then
  # Only stremiowt-rs starts it. By itself it says that, which shows that it finds all it needs from the system.
  said=$("$place/stremiowt-rs-call$exe" 2>&1) || true
  grep "part of stremiowt-rs" <<< "$said"
fi
stremiowt-rs/stremiowt-rs$exe uninstall --yes
[ ! -e "$place/stremiowt-rs$exe" ]
[ ! -e "$place/stremiowt-rs-call$exe" ]
