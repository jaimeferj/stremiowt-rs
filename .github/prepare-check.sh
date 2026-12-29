#!/usr/bin/env bash
set -euo pipefail
[ "${GITHUB_ACTIONS-}" = true ] || { echo 'Only on a GitHub runner' >&2; exit 2; }

plan=$(./check plan)
packages=(bubblewrap strace)
fetch=''
case $PART in
  windows | windows-changed) exec windows/cargo.sh --version ;;
  lint)
    packages=()
    if grep -q '^with  call:' <<< "$plan"; then packages=(pkg-config libasound2-dev); fi
    ;;
  call) packages+=(pkg-config libasound2-dev) ;;
  rooms | original)
    if grep -q '^with  original:' <<< "$plan"; then fetch=yes; fi
    ;;
  evening)
    packages=()
    if grep -q '^with  beside:' <<< "$plan"; then
      fetch=yes
      packages=(bubblewrap ffmpeg desktop-file-utils)
      curl -fsSL -o "$RUNNER_TEMP/server.js" https://dl.strem.io/server/v4.20.12/desktop/server.js
    fi
    ;;
esac

prepare_original() {
  interop/fetch-upstream.sh
  case $PART in
    rooms) peer=session ;;
    original) peer=relay ;;
    *) return 0 ;;
  esac
  cd interop
  DOTNET_CLI_TELEMETRY_OPTOUT=1 dotnet build "dotnet/$peer" -c Release --nologo -v q -o "out/$peer"
}
if [ -n "$fetch" ]; then prepare_original & upstream=$!; fi
if [ ${#packages[@]} -gt 0 ]; then
  sudo rm -f /var/lib/man-db/auto-update
  if [[ $PART =~ ^(lint|call|evening)$ ]] || ! sudo apt-get install -qq --no-install-recommends "${packages[@]}"; then
    sudo apt-get update -qq
    sudo apt-get install -qq --no-install-recommends "${packages[@]}"
  fi
fi
sudo sysctl kernel.apparmor_restrict_unprivileged_userns=0
if [ -n "$fetch" ]; then wait "$upstream"; fi
