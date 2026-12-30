#!/usr/bin/env bash
# Embed AsusWMI.kext into a PureDarwin boot kernel collection.
#
# PureDarwin's minimal image rejects dynamic pdkext load with 0xdc008004
# (missing entitlement), so tests boot an image whose kernel collection
# already contains the kext.
#
# Requires an extracted PureDarwin source/SDK tree and a built kc-builder;
# override the helper paths with QEMU_WORK / KC_BUILDER / KEXT_LIST below.
set -euo pipefail

REPO="$(cd "$(dirname "$0")/.." && pwd)"
BASE="${1:-/tmp/opencode/puredarwin-test.img}"
OUT="${2:-/tmp/opencode/puredarwin-kext.img}"
QEMU_WORK="${QEMU_WORK:-/tmp/opencode}"
KC_BUILDER="${KC_BUILDER:-$QEMU_WORK/kc-tools-src/build/kc-builder}"
KEXT_LIST="${KEXT_LIST:-$QEMU_WORK/puredarwin-src/nix/lib/kc-kexts.nix}"
EXTRACTED="${EXTRACTED:-$QEMU_WORK/extracted}"
EXT="$EXTRACTED/Extensions"
ROOT_IMG="$QEMU_WORK/root-work.ext4"

if [ ! -f "$BASE" ]; then
    echo "[-] Missing base image: $BASE" >&2
    exit 2
fi
if [ ! -x "$KC_BUILDER" ] || [ ! -f "$KEXT_LIST" ]; then
    echo "[-] Need kc-builder and PureDarwin source (set KC_BUILDER/KEXT_LIST)" >&2
    exit 2
fi

if [ ! -f "$EXTRACTED/kernel" ]; then
    echo "[*] extracting base kernel and kexts"
    dd if="$BASE" of="$ROOT_IMG" bs=512 skip=481280 count=1789952 status=none
    rm -rf "$EXTRACTED"
    mkdir -p "$EXTRACTED"
    debugfs -R 'rdump /nix/store/f1p3a632p9f47zbr2a4vfhjdqynkvy6p-puredarwin-system-tree-0.1/System/Library/Extensions /tmp/opencode/extracted' "$ROOT_IMG" >/dev/null 2>&1
    debugfs -R 'dump /nix/store/f1p3a632p9f47zbr2a4vfhjdqynkvy6p-puredarwin-system-tree-0.1/System/Library/Kernels/kernel /tmp/opencode/extracted/kernel' "$ROOT_IMG"
fi

cp -f "$BASE" "$OUT"
dd if="$OUT" of="$ROOT_IMG" bs=512 skip=481280 count=1789952 status=none

(cd "$REPO/kext" && make bundle)

args=(-kernel "$EXTRACTED/kernel")
while read -r name; do
    [ -d "$EXT/$name" ] || { echo "skip missing kext $name" >&2; continue; }
    args+=(-kext "$EXT/$name")
done < <(python3 - "$KEXT_LIST" <<'PY'
import re, sys
text = open(sys.argv[1]).read()
for n in re.findall(r'^\s*"([^"]+\.kext)"', text, re.M):
    print(n)
PY
)
args+=(-kext "$REPO/kext/AsusWMI.kext")
rm -rf "$QEMU_WORK/codeless-kexts"
mkdir -p "$QEMU_WORK/codeless-kexts"
find "$QEMU_WORK/puredarwin-src/src/Kernel/xnu/config/System.kext/PlugIns" -name Info.plist | while read -r pl; do
    rel=${pl#"$QEMU_WORK/puredarwin-src/src/Kernel/xnu/config/System.kext/PlugIns/"}
    bdir=$QEMU_WORK/codeless-kexts/${rel%%/*}
    mkdir -p "$bdir"
    sed -e 's/###KERNEL_VERSION_LONG###/25.5.0/g' -e 's/###KERNEL_VERSION_SHORT###/25.5/g' "$pl" > "$bdir/Info.plist"
done
for p in "$QEMU_WORK"/codeless-kexts/*.kext; do
    [ -d "$p" ] || continue
    args+=(-codeless "$p")
done
args+=(-o "$QEMU_WORK/new-kernel")

"$KC_BUILDER" "${args[@]}"
ls -lh "$QEMU_WORK/new-kernel"

debugfs -w -R 'rm /nix/store/y1jqzdwbkz6zg6lkh50bh9hz2k1ykihz-puredarwin-boot-kernel/kernel' "$ROOT_IMG" >/dev/null 2>&1 || true
debugfs -w -R "write $QEMU_WORK/new-kernel /nix/store/y1jqzdwbkz6zg6lkh50bh9hz2k1ykihz-puredarwin-boot-kernel/kernel" "$ROOT_IMG" >/dev/null 2>&1
dd if="$ROOT_IMG" of="$OUT" bs=512 seek=481280 conv=notrunc status=none

MCOPY="$QEMU_WORK/rpms/usr/bin/mcopy"
if [ -x "$MCOPY" ]; then
    "$MCOPY" -o -i "$OUT@@1048576" "$QEMU_WORK/new-kernel" ::/EFI/BOOT/kernel
fi
echo "wrote $OUT"
