#!/usr/bin/env bash
set -euo pipefail
[ "${GITHUB_ACTIONS-}" = true ] || { echo 'Only on a GitHub runner' >&2; exit 2; }

packages=(bubblewrap strace)
case $PART in
  windows*) exec windows/cargo.sh --version ;;
  lint)
    packages=()
    if ./check plan | grep '^with  call:' >/dev/null; then packages=(pkg-config libasound2-dev); fi
    ;;
  call) packages+=(pkg-config libasound2-dev) ;;
  evening) packages=(bubblewrap) ;;
  ui) packages=(bubblewrap webkit2gtk-driver xvfb) ;;
  beside)
    packages=(bubblewrap ffmpeg desktop-file-utils)
    curl -fsSL -o "$RUNNER_TEMP/server.js" https://dl.strem.io/server/v4.20.12/desktop/server.js
    ;;
esac

if [ ${#packages[@]} -gt 0 ]; then
  sudo rm -f /var/lib/man-db/auto-update
  if [[ $PART =~ ^(lint|call|evening|ui|beside)$ ]] || ! sudo apt-get install -qq --no-install-recommends "${packages[@]}"; then
    sudo apt-get update -qq
    sudo apt-get install -qq --no-install-recommends "${packages[@]}"
  fi
fi
sudo sysctl kernel.apparmor_restrict_unprivileged_userns=0
