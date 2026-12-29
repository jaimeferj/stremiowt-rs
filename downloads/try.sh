#!/usr/bin/env bash
# Does what a person does with the archive for this system: unpacks it, installs, looks, removes.
#   downloads/try.sh PACKED      .github/workflows/release.yml runs it, on Linux and on Windows. It installs for real.
set -euo pipefail
export LC_ALL=C
packed=$(realpath "$1")
cd "$(mktemp -d)"
if [ "$(uname)" = Linux ]; then
  programs=(stremiowt-rs stremiowt-rs-call) place=$HOME/.local/bin
  tar xzf "$packed/stremiowt-rs-linux-x86_64.tar.gz"
else
  # There are no calls on Windows yet.
  programs=(stremiowt-rs.exe) place=$(cygpath "$LOCALAPPDATA")/Programs/stremiowt-rs
  unzip -q "$packed/stremiowt-rs-windows-x86_64.zip"
fi

# These files and no others, and a library that only this program has, for each program.
diff <(printf '%s\n' LIBRARIES.txt LICENSE NOTICE README.txt "${programs[@]}" | sort) <(ls stremiowt-rs)
for file in stremiowt-rs/*; do [ -s "$file" ]; done
grep "^  tokio-tungstenite " stremiowt-rs/LIBRARIES.txt
if [ ${#programs[@]} = 2 ]; then grep "^  cpal " stremiowt-rs/LIBRARIES.txt; fi

"stremiowt-rs/${programs[0]}" install
for program in "${programs[@]}"; do cmp "stremiowt-rs/$program" "$place/$program"; done
"$place/${programs[0]}" --version
if [ ${#programs[@]} = 2 ]; then
  # Only stremiowt-rs starts it. By itself it says that, which shows that it finds all it needs from the system.
  status=0
  said=$("$place/${programs[1]}" 2>&1) || status=$?
  echo "$said"
  [ $status = 2 ]
  grep -q "part of stremiowt-rs" <<< "$said"
fi
"stremiowt-rs/${programs[0]}" uninstall --yes
for program in "${programs[@]}"; do [ ! -e "$place/$program" ]; done
