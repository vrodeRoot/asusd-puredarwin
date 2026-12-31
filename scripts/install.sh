#!/bin/sh
# Install asusctl, asusd and AsusWMI.kext on PureDarwin from a GitHub release.
#
# Usage:
#   curl -fsSL https://raw.githubusercontent.com/vrodeRoot/asusd-puredarwin/puredarwin-port/scripts/install.sh | sudo sh
#
# Environment:
#   VERSION=latest            release tag, or "latest" (default)
#   PREFIX=/usr/local/bin     asusd/asusctl install directory
#   EXT_DIR=/System/Library/Extensions
#   PLIST_DIR=/Library/LaunchDaemons
#   SKIP_KEXT=1               do not install AsusWMI.kext
#   SKIP_SERVICE=1            do not install/load the launchd job
set -eu

REPO="vrodeRoot/asusd-puredarwin"
VERSION="${VERSION:-latest}"
PREFIX="${PREFIX:-/usr/local/bin}"
EXT_DIR="${EXT_DIR:-/System/Library/Extensions}"
PLIST_DIR="${PLIST_DIR:-/Library/LaunchDaemons}"
PLIST_NAME="org.asuslinux.asusd.plist"
KEXT_NAME="org.asuslinux.AsusWMI"
SKIP_KEXT="${SKIP_KEXT:-0}"
SKIP_SERVICE="${SKIP_SERVICE:-0}"

if [ "$(uname -s)" != "Darwin" ]; then
    echo "install.sh: this installer is for PureDarwin (Darwin)" >&2
    exit 1
fi

if [ "$(id -u)" -ne 0 ]; then
    echo "install.sh: run as root (for example: sudo sh install.sh)" >&2
    exit 1
fi

if [ "$VERSION" = "latest" ]; then
    BASE_URL="https://github.com/$REPO/releases/latest/download"
else
    BASE_URL="https://github.com/$REPO/releases/download/$VERSION"
fi

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

fetch() {
    echo "[*] downloading $2"
    curl -fsSL --retry 3 -o "$TMP/$2" "$BASE_URL/$2"
}

check_kext() {
    [ -f "$TMP/AsusWMI.kext/Contents/MacOS/AsusWMI" ] || {
        echo "install.sh: AsusWMI.kext archive is incomplete" >&2
        exit 1
    }
}

fetch asusd asusd
fetch asusctl asusctl
if [ "$SKIP_KEXT" != "1" ]; then
    fetch "AsusWMI.kext.tar.gz" "AsusWMI.kext.tar.gz"
fi

mkdir -p "$PREFIX"
install -m 755 "$TMP/asusd" "$PREFIX/asusd"
install -m 755 "$TMP/asusctl" "$PREFIX/asusctl"
chown root:wheel "$PREFIX/asusd" "$PREFIX/asusctl"
echo "[+] installed $PREFIX/asusd and $PREFIX/asusctl"

if [ "$SKIP_KEXT" != "1" ]; then
    tar -xzf "$TMP/AsusWMI.kext.tar.gz" -C "$TMP"
    check_kext
    mkdir -p "$EXT_DIR"
    rm -rf "$EXT_DIR/AsusWMI.kext"
    cp -R "$TMP/AsusWMI.kext" "$EXT_DIR/AsusWMI.kext"
    chown -R root:wheel "$EXT_DIR/AsusWMI.kext"
    chmod -R 755 "$EXT_DIR/AsusWMI.kext"
    echo "[+] installed $EXT_DIR/AsusWMI.kext"
    if [ -x /usr/sbin/pdkext ]; then
        /usr/sbin/pdkext unload "$KEXT_NAME" >/dev/null 2>&1 || true
        if /usr/sbin/pdkext load "$KEXT_NAME"; then
            echo "[+] loaded $KEXT_NAME"
        else
            echo "[!] pdkext load failed. The minimal image rejects dynamic load (0xdc008004);" >&2
            echo "    embed the kext in the boot kernel collection, or reboot if already embedded." >&2
        fi
    else
        echo "[!] /usr/sbin/pdkext not found; kext copied but not loaded" >&2
    fi
fi

if [ "$SKIP_SERVICE" != "1" ]; then
    mkdir -p "$PLIST_DIR" /var/log /var/run /usr/local/etc/asusd
    cat > "$PLIST_DIR/$PLIST_NAME" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key>
    <string>org.asuslinux.asusd</string>
    <key>ProgramArguments</key>
    <array>
        <string>/usr/local/bin/asusd</string>
    </array>
    <key>EnvironmentVariables</key>
    <dict>
        <key>ASUSD_SOCKET</key>
        <string>/var/run/asusd.sock</string>
        <key>ASUSD_CONFIG_DIR</key>
        <string>/usr/local/etc/asusd</string>
        <key>RUST_LOG</key>
        <string>info</string>
    </dict>
    <key>RunAtLoad</key>
    <true/>
    <key>KeepAlive</key>
    <true/>
    <key>StandardOutPath</key>
    <string>/var/log/asusd.log</string>
    <key>StandardErrorPath</key>
    <string>/var/log/asusd.log</string>
</dict>
</plist>
PLIST
    chown root:wheel "$PLIST_DIR/$PLIST_NAME"
    chmod 644 "$PLIST_DIR/$PLIST_NAME"
    echo "[+] installed $PLIST_DIR/$PLIST_NAME"
    launchctl unload -w "$PLIST_DIR/$PLIST_NAME" >/dev/null 2>&1 || true
    launchctl load -w "$PLIST_DIR/$PLIST_NAME"
    echo "[+] loaded $PLIST_NAME"
fi

echo "[+] done. Check the daemon with: $PREFIX/asusctl info"
