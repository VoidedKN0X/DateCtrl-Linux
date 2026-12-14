#!/bin/sh
# Build DateCtrl for the phone here, then install it into the phone user's ~/.local
# (no root needed): binary, app-grid entry and icon.
#   PHONE=user@172.16.42.1 scripts/install-phone.sh
set -eu
cd "$(dirname "$0")/.."
PHONE="${PHONE:-user@172.16.42.1}"
SSH_OPTS="${SSH_OPTS:-}"
PROFILE="${PROFILE:-release}"
sh scripts/build-phone.sh --profile "$PROFILE"
tar -cf - -C target/aarch64-unknown-linux-musl/"$PROFILE" datectrl -C "$PWD/data" com.vknxworks.DateCtrl.desktop -C "$PWD/data/icons" com.vknxworks.DateCtrl.png |
ssh $SSH_OPTS "$PHONE" 'set -e
  d=$(mktemp -d); tar -xf - -C "$d"
  mkdir -p ~/.local/bin ~/.local/share/applications ~/.local/share/icons/hicolor/256x256/apps
  install -m 755 "$d/datectrl" ~/.local/bin/datectrl
  sed "s#^Exec=datectrl#Exec=$HOME/.local/bin/datectrl#" "$d/com.vknxworks.DateCtrl.desktop" > ~/.local/share/applications/com.vknxworks.DateCtrl.desktop
  install -m 644 "$d/com.vknxworks.DateCtrl.png" ~/.local/share/icons/hicolor/256x256/apps/
  # A running background instance keeps the old binary: restart it.
  pkill -x datectrl 2>/dev/null || true
  rm -rf "$d"
  gtk4-update-icon-cache -q -t -f ~/.local/share/icons/hicolor 2>/dev/null || true
  update-desktop-database -q ~/.local/share/applications 2>/dev/null || true
  echo "installed: ~/.local/bin/datectrl"'
