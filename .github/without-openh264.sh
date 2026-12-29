#!/usr/bin/env bash
# Takes OpenH264, and our program for calls that has it inside, out of what a workflow built and is about to keep for the next one.
set -euo pipefail
cd "$(dirname "$0")/../crates/wt-call"
cargo clean --locked -p wt-call -p openh264 -p openh264-sys2
# Its functions have this in their names.
if grep -rl WelsEnc target; then
  echo "these still have OpenH264 inside" >&2
  exit 1
fi
