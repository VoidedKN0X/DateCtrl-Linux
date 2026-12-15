#!/bin/sh
# Builds the phone release tarball: DateCtrl-Linux-<version>-aarch64-alpine.tar.gz
# (datectrl, icon, desktop entry, install.sh).
set -eu
cd "$(dirname "$0")/.."
V=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
sh scripts/build-phone.sh --release
R=target/release-pkg/DateCtrl-Linux-$V-aarch64-alpine
rm -rf "$R"; mkdir -p "$R"
cp target/aarch64-unknown-linux-musl/release/datectrl "$R/"
cp data/com.vknxworks.DateCtrl.desktop data/com.vknxworks.DateCtrl.metainfo.xml data/icons/com.vknxworks.DateCtrl.png LICENSE "$R/"
cat > "$R/install.sh" <<'INST'
#!/bin/sh
# Installs DateCtrl for the current user (no root). Run on the phone:  sh install.sh
# Needs: gtk4.0 libadwaita gnome-keyring evolution-data-server
#   sudo apk add gtk4.0 libadwaita gnome-keyring evolution-data-server
set -eu
cd "$(dirname "$0")"
mkdir -p ~/.local/bin ~/.local/share/applications ~/.local/share/icons/hicolor/256x256/apps
install -m 755 datectrl ~/.local/bin/datectrl.new && mv -f ~/.local/bin/datectrl.new ~/.local/bin/datectrl
sed "s#^Exec=datectrl#Exec=$HOME/.local/bin/datectrl#" com.vknxworks.DateCtrl.desktop > ~/.local/share/applications/com.vknxworks.DateCtrl.desktop
install -m 644 com.vknxworks.DateCtrl.png ~/.local/share/icons/hicolor/256x256/apps/
pkill -x datectrl 2>/dev/null || true
update-desktop-database -q ~/.local/share/applications 2>/dev/null || true
gtk4-update-icon-cache -q -t -f ~/.local/share/icons/hicolor 2>/dev/null || true
echo "DateCtrl installed. Open it from the app grid."
INST
chmod +x "$R/install.sh"
tar -czf "$R.tar.gz" -C target/release-pkg "$(basename "$R")"
sha256sum "$R.tar.gz" | sed 's# .*/#  #' > "$R.tar.gz.sha256"
echo "$R.tar.gz"
