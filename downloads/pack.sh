#!/usr/bin/env bash
# Puts the programs in the archives that people download: .github/workflows/release.yml runs it.
#   downloads/pack.sh BUILT OUT      BUILT has linux, linux-call, windows and windows-call. OUT must not exist.
# Needs cargo-about and zip.
set -euo pipefail
built=$(realpath "$1") out=$(realpath -m "$2")
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -r "$work"' EXIT
mkdir "$out"

for package in wt-app wt-call; do
  cargo about generate --locked --fail --config downloads/licenses.toml --manifest-path crates/$package/Cargo.toml \
    --output-file "$work/$package.txt" downloads/licenses.hbs
done

for system in linux windows; do
  to=$work/$system/stremiowt-rs
  mkdir -p "$to"
  cp "$built/$system"/* "$built/$system-call"/* LICENSE NOTICE "$to"
  cp "downloads/$system.txt" "$to/README.txt"
  {
    printf 'The libraries inside stremiowt-rs and their licences.\n'
    cat "$work/wt-app.txt"
    printf '\n\nThe libraries inside stremiowt-rs-call and their licences.\n'
    cat "$work/wt-call.txt"
    printf '\n\n'
    cat downloads/fonts.txt
    # Not inside, but offered by the panel. Cisco wants its whole text wherever our licences are.
    if [ $system = linux ]; then
      printf '\n\nThe video codec that stremiowt-rs downloads from Cisco when you ask for cameras.\n\n'
      cat downloads/openh264.txt
    fi
  } > "$to/LIBRARIES.txt"
done

# On their way here the programs lost that they may be run.
chmod 755 "$work"/linux/stremiowt-rs/stremiowt-rs{,-call}
tar czf "$out/stremiowt-rs-linux-x86_64.tar.gz" --owner=0 --group=0 --numeric-owner -C "$work/linux" stremiowt-rs
(cd "$work/windows" && zip -qr "$out/stremiowt-rs-windows-x86_64.zip" stremiowt-rs)
(cd "$out" && sha256sum stremiowt-rs-* > SHA256SUMS && cat SHA256SUMS)
