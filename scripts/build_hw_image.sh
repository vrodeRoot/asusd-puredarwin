#!/usr/bin/env bash
# Build a raw disk image for testing asusd/asusctl/AsusWMI.kext on a real
# ASUS x86_64 laptop.
#
# It starts from the PureDarwin disk image, embeds AsusWMI.kext into the boot
# kernel collection (and EFI kernel), and puts asusd/asusctl plus a launchd
# job and a report helper into the ext4 root. No test SSDT is used: real
# hardware provides the ACPI device.
#
# Output defaults to $REPO/asusctl-hw.img (git-ignored via *.img).
set -euo pipefail

REPO="$(cd "$(dirname "$0")/.." && pwd)"
BASE_IMAGE="${BASE_IMAGE:-/tmp/opencode/puredarwin-test.img}"
OUT_IMAGE="${OUT_IMAGE:-$REPO/asusctl-hw.img}"
BIN_DIR="${BIN_DIR:-$REPO/target/x86_64-apple-darwin/release}"
WORK="${WORK:-/tmp/opencode/hw-build}"
ROOT_OFFSET_SECTORS="${ROOT_OFFSET_SECTORS:-481280}"
ROOT_COUNT_SECTORS="${ROOT_COUNT_SECTORS:-1789952}"

if [ ! -f "$BASE_IMAGE" ]; then
    echo "[-] Missing base image: $BASE_IMAGE" >&2
    exit 2
fi
for bin in asusd asusctl; do
    if [ ! -x "$BIN_DIR/$bin" ]; then
        echo "[-] Missing $BIN_DIR/$bin; build with cargo first" >&2
        exit 2
    fi
done

echo "[*] embedding kext into $OUT_IMAGE"
scripts/embed_kext.sh "$BASE_IMAGE" "$OUT_IMAGE" >/dev/null

mkdir -p "$WORK"
ROOT="$WORK/root.ext4"
dd if="$OUT_IMAGE" of="$ROOT" bs=512 skip="$ROOT_OFFSET_SECTORS" \
   count="$ROOT_COUNT_SECTORS" status=none

dbg() {
    debugfs -w -R "$1" "$ROOT" >/dev/null 2>&1 || true
}

mkdir -p "$WORK/files"
cp -f "$BIN_DIR/asusd" "$BIN_DIR/asusctl" "$WORK/files/"
chmod 755 "$WORK/files/asusd" "$WORK/files/asusctl"
if [ -f "$REPO/scripts/hw_test.sh" ]; then
    cp -f "$REPO/scripts/hw_test.sh" "$WORK/files/hw_test.sh"
    chmod 755 "$WORK/files/hw_test.sh"
fi

cat > "$WORK/files/org.asuslinux.asusd.plist" <<'PLIST'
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

cat > "$WORK/files/asusctl-hw-report.sh" <<'REPORT'
#!/bin/sh
# Collect a real-hardware test report into /var/log/asusctl-hw-report.txt
out=/var/log/asusctl-hw-report.txt
{
    echo "=== date/uname ==="
    date
    uname -a
    sysctl -n kern.bootargs 2>/dev/null
    echo "=== asusd log ==="
    cat /var/log/asusd.log 2>/dev/null
    echo "=== AsusWMI service ==="
    ioreg -l -w 0 -p IOService 2>/dev/null | grep -i -A10 "AsusWMI" || echo "NO_ASUSWMI_SERVICE"
    echo "=== asusctl info ==="
    /usr/local/bin/asusctl info 2>&1
    echo "=== armoury list ==="
    /usr/local/bin/asusctl armoury list 2>&1
    echo "=== battery info ==="
    /usr/local/bin/asusctl battery info 2>&1
    echo "=== dmesg AsusWMI/ACPI ==="
    dmesg 2>&1 | grep -iE "AsusWMI|WMNB|ACPI" | tail -100
} > "$out" 2>&1
cat "$out"
REPORT
chmod 755 "$WORK/files/asusctl-hw-report.sh"

KEXT_DIR="$REPO/kext/AsusWMI.kext/Contents"
if [ ! -f "$KEXT_DIR/MacOS/AsusWMI" ]; then
    echo "[-] Missing $KEXT_DIR/MacOS/AsusWMI; run kext make first" >&2
    exit 2
fi

# Directory layout inside the ext4 root.
dbg "mkdir /usr/local/bin"
dbg "mkdir /usr/local/etc"
dbg "mkdir /usr/local/etc/asusd"
dbg "mkdir /usr/local/share"
dbg "mkdir /usr/local/share/asusctl"
dbg "mkdir /usr/local/share/asusctl/AsusWMI.kext"
dbg "mkdir /usr/local/share/asusctl/AsusWMI.kext/Contents"
dbg "mkdir /usr/local/share/asusctl/AsusWMI.kext/Contents/MacOS"
dbg "mkdir /Library/LaunchDaemons"

put() {
    local src="$1" dst="$2" mode="$3"
    dbg "rm $dst"
    dbg "write $src $dst"
    dbg "sif $dst mode $mode"
    dbg "sif $dst uid 0"
    dbg "sif $dst gid 0"
}

put "$WORK/files/asusd" /usr/local/bin/asusd 0100755
put "$WORK/files/asusctl" /usr/local/bin/asusctl 0100755
put "$WORK/files/asusctl-hw-report.sh" /usr/local/bin/asusctl-hw-report.sh 0100755
if [ -f "$WORK/files/hw_test.sh" ]; then
    put "$WORK/files/hw_test.sh" /usr/local/bin/hw_test.sh 0100755
fi
put "$WORK/files/org.asuslinux.asusd.plist" \
    /Library/LaunchDaemons/org.asuslinux.asusd.plist 0100644
put "$KEXT_DIR/MacOS/AsusWMI" \
    /usr/local/share/asusctl/AsusWMI.kext/Contents/MacOS/AsusWMI 0100755
put "$KEXT_DIR/Info.plist" \
    /usr/local/share/asusctl/AsusWMI.kext/Contents/Info.plist 0100644

dd if="$ROOT" of="$OUT_IMAGE" bs=512 seek="$ROOT_OFFSET_SECTORS" \
   conv=notrunc status=none

echo "[+] wrote $OUT_IMAGE"
ls -lh "$OUT_IMAGE"
sha256sum "$OUT_IMAGE"
