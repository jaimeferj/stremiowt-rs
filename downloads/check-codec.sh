#!/usr/bin/env bash
# Run on the build machine with the call program's target and feature flags, not against all of Cargo.lock.
set -euo pipefail
cargo tree --locked --manifest-path crates/wt-call/Cargo.toml -e normal,build --prefix none --format '{p} {f}' "$@" |
  awk '/^openh264-sys2 / && !/\/vendor\/openh264-sys2\)/ {
    print "Not uploading a self-built OpenH264 codec: only vendor/openh264-sys2 has none. See docs/adr/downloads-from-github.md" > "/dev/stderr"
    exit 1
  }'
