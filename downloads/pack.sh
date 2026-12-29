#!/usr/bin/env bash
# Puts the programs in the archives that people download: .github/workflows/release.yml runs it.
#   downloads/pack.sh BUILT OUT      BUILT has a folder for what each job built: linux, linux-call, windows, windows-call
# Needs cargo-about and zip.
set -euo pipefail
built=$(realpath "$1") out=$(realpath -m "$2")
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -r "$work"' EXIT
mkdir -p "$out" "$work"/{linux,windows}/stremiowt-rs

for package in wt-app wt-call; do
  cargo about generate --locked --fail --config downloads/licenses.toml --manifest-path crates/$package/Cargo.toml \
    --output-file "$work/$package.txt" downloads/licenses.hbs
done

for system in linux windows; do
  to=$work/$system/stremiowt-rs
  cp "$built/$system"/* LICENSE NOTICE "$to"
  cp "downloads/$system.txt" "$to/README.txt"
  {
    echo "The libraries inside stremiowt-rs and their licences."
    cat "$work/wt-app.txt"
    if [ -d "$built/$system-call" ]; then
      printf '\n\nThe libraries inside stremiowt-rs-call and their licences.\n'
      cat "$work/wt-call.txt"
    fi
  } > "$to/LIBRARIES.txt"
done
cp "$built/linux-call"/* "$work/linux/stremiowt-rs"
if [ -d "$built/windows-call" ]; then
  cp "$built/windows-call"/* "$work/windows/stremiowt-rs"
else
  printf '\nThis version has no voice calls on Windows yet.\n' >> "$work/windows/stremiowt-rs/README.txt"
fi

# On their way here the programs lost that they may be run.
chmod 755 "$work"/linux/stremiowt-rs/stremiowt-rs{,-call}
tar czf "$out/stremiowt-rs-linux-x86_64.tar.gz" --owner=0 --group=0 --numeric-owner -C "$work/linux" stremiowt-rs
(cd "$work/windows" && zip -qr "$out/stremiowt-rs-windows-x86_64.zip" stremiowt-rs)
(cd "$out" && sha256sum stremiowt-rs-* > SHA256SUMS && cat SHA256SUMS)
