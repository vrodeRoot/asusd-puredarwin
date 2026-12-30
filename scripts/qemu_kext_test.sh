#!/usr/bin/env bash
# QEMU/PureDarwin end-to-end test for asusd + asusctl + AsusWMI.kext.
#
# The default image has AsusWMI.kext embedded in the boot kernel collection
# (build it with scripts/embed_kext.sh). With WITH_SSDT=1 the test SSDT is
# attached and the WMI backend is exercised; WITH_SSDT=0 checks mock fallback.
set -euo pipefail

REPO="$(cd "$(dirname "$0")/.." && pwd)"
IMAGE="${IMAGE:-/tmp/opencode/puredarwin-kext.img}"
WORK="${WORK:-/tmp/opencode/qemu_srv}"
SERIAL="${SERIAL:-/tmp/opencode/qemu_kext_serial.log}"
MON="${MON:-/tmp/opencode/qemu_mon.sock}"
QEMU_LOG="${QEMU_LOG:-/tmp/opencode/qemu_kext.log}"
HTTP_PORT="${HTTP_PORT:-8080}"
TEST_TIMEOUT="${TEST_TIMEOUT:-120}"
BOOT_TIMEOUT="${BOOT_TIMEOUT:-120}"
BIN_DIR="${BIN_DIR:-$REPO/target/x86_64-apple-darwin/release}"
WITH_SSDT="${WITH_SSDT:-1}"

if [ ! -f "$IMAGE" ]; then
    echo "[-] Missing image: $IMAGE (run scripts/embed_kext.sh first)" >&2
    exit 2
fi

rm -rf "$WORK"
mkdir -p "$WORK"
rm -f "$SERIAL" "$MON" "$QEMU_LOG" "$MON"
cp -f "$BIN_DIR/asusd" "$BIN_DIR/asusctl" "$WORK/"
chmod +x "$WORK/asusd" "$WORK/asusctl"

cat > "$WORK/run_test.sh" <<'GUEST'
#!/bin/sh
cd /tmp || exit 1
echo "=== IDENTITY ==="
id
uname -a
curl -sS -o asusd http://10.0.2.2:8080/asusd || exit 2
curl -sS -o asusctl http://10.0.2.2:8080/asusctl || exit 2
chmod +x asusd asusctl
echo "=== IOREG ASUSWMI ==="
ioreg -l -w 0 -p IOService 2>/dev/null | grep -i -A4 "o AsusWMI " || echo "NO_ASUSWMI_SERVICE"
echo "=== ASUSD E2E ==="
export ASUSD_SOCKET=/tmp/asusd.sock
export ASUSD_CONFIG_DIR=/tmp/asusd-config
rm -f /tmp/asusd.sock /tmp/asusd.log /tmp/asusd-mock.json
sudo ASUSD_SOCKET=/tmp/asusd.sock ASUSD_CONFIG_DIR=/tmp/asusd-config ./asusd > /tmp/asusd.log 2>&1 &
PID=$!
sleep 2
echo "--- info"
./asusctl info
echo "--- profile list"
./asusctl profile list
echo "--- profile get"
./asusctl profile get
echo "--- profile set performance"
./asusctl profile set performance
echo "--- profile get after performance"
./asusctl profile get
echo "--- profile set quiet"
./asusctl profile set quiet
echo "--- profile get after quiet"
./asusctl profile get
echo "--- profile set low-power expect error"
./asusctl profile set low-power 2>&1 || true
echo "--- battery info"
./asusctl battery info
echo "--- battery limit 80"
./asusctl battery limit 80
echo "--- battery info after 80"
./asusctl battery info
echo "--- battery limit 20 expect error"
./asusctl battery limit 20 2>&1 || true
echo "--- battery oneshot"
./asusctl battery oneshot 2>&1 || true
echo "--- armoury list"
./asusctl armoury list
echo "--- armoury get dgpu_disable"
./asusctl armoury get dgpu_disable
echo "--- armoury set dgpu_disable 0"
./asusctl armoury set dgpu_disable 0
echo "--- armoury get dgpu_disable after set"
./asusctl armoury get dgpu_disable
echo "--- armoury get gpu_mux_mode"
./asusctl armoury get gpu_mux_mode
echo "--- armoury set gpu_mux_mode 1"
./asusctl armoury set gpu_mux_mode 1
echo "--- armoury get gpu_mux_mode after set"
./asusctl armoury get gpu_mux_mode
echo "--- armoury set gpu_mux_mode 2 expect error"
./asusctl armoury set gpu_mux_mode 2 2>&1 || true
echo "--- armoury set egpu_connected 1 expect read-only error"
./asusctl armoury set egpu_connected 1 2>&1 || true
echo "--- leds get"
./asusctl leds get
echo "--- leds set high"
./asusctl leds set high
echo "--- leds get after high"
./asusctl leds get
echo "--- leds next"
./asusctl leds next
echo "--- aura effect static"
./asusctl aura effect static -c ff0000
echo "--- aura effect next"
./asusctl aura effect --next-mode 2>&1 || true
echo "--- aura power keyboard awake"
./asusctl aura power keyboard --awake 2>&1 || true
echo "--- asusd log"
cat /tmp/asusd.log
kill $PID 2>/dev/null || true
echo "=== TEST COMPLETE ==="
GUEST
chmod +x "$WORK/run_test.sh"

( cd "$WORK" && exec python3 -m http.server "$HTTP_PORT" --bind 0.0.0.0 ) >/dev/null 2>&1 &
HTTP_PID=$!
trap 'kill ${QEMU_PID:-} ${HTTP_PID:-} 2>/dev/null || true' EXIT

ACCEL="-enable-kvm"
[ -w /dev/kvm ] || ACCEL="-accel tcg"
SSDT_ARGS=()
if [ "$WITH_SSDT" = 1 ]; then
    SSDT_ARGS=(-acpitable "file=$REPO/kext/acpi/asuswmi-test.aml")
fi

echo "[*] booting $IMAGE with_ssdt=$WITH_SSDT"
qemu-system-x86_64 $ACCEL -m 2048 -smp 1 \
    -drive "file=$IMAGE,format=raw,if=virtio" \
    -netdev "user,id=net0,hostfwd=tcp::2222-:22" \
    -device virtio-net-pci,netdev=net0 \
    "${SSDT_ARGS[@]}" \
    -nographic -serial "file:$SERIAL" \
    -monitor "unix:$MON,server,nowait" -display none \
    </dev/null >"$QEMU_LOG" 2>&1 &
QEMU_PID=$!

echo "[*] waiting for shell"
booted=0
for _ in $(seq 1 "$BOOT_TIMEOUT"); do
    if [ -f "$SERIAL" ] && grep -aq "puredarwin" "$SERIAL" && grep -aqE '[#$%] ' "$SERIAL"; then
        booted=1
        break
    fi
    if ! kill -0 "$QEMU_PID" 2>/dev/null; then
        echo "QEMU exited"
        tail -60 "$QEMU_LOG"
        exit 1
    fi
    sleep 1
done
if [ "$booted" != 1 ]; then
    echo "boot timeout"
    tail -80 "$SERIAL"
    exit 1
fi
sleep 3
for _ in $(seq 1 60); do
    grep -aq "10.0.2.15" "$SERIAL" && break
    sleep 1
done
sleep 4

python3 - "$MON" <<'PY'
import socket, sys, time
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.settimeout(10)
s.connect(sys.argv[1])
time.sleep(0.5)
try:
    s.recv(4096)
except Exception:
    pass
cmd = "cd /tmp;curl -s 10.0.2.2:8080/run_test.sh|sh\n"
keymap = {
    ' ': 'spc', '\n': 'ret', '/': 'slash', '.': 'dot', ':': 'shift-semicolon',
    ';': 'semicolon', '|': 'shift-backslash', '-': 'minus', '_': 'shift-minus',
}
for ch in cmd:
    s.send(("sendkey %s\n" % keymap.get(ch, ch)).encode())
    time.sleep(0.06)
s.close()
PY

echo "[*] waiting for test"
done_ok=0
for _ in $(seq 1 "$TEST_TIMEOUT"); do
    if grep -aq "=== TEST COMPLETE ===" "$SERIAL"; then
        done_ok=1
        break
    fi
    sleep 1
done
sleep 1
if [ "$done_ok" != 1 ]; then
    echo "test timeout"
    tail -100 "$SERIAL"
    exit 1
fi

python3 - "$SERIAL" "$WITH_SSDT" <<'PY'
import sys
text = open(sys.argv[1], 'rb').read().decode('utf-8', 'replace').replace('\r', '')
with_ssdt = sys.argv[2] == '1'
i = text.find('=== ASUSD E2E ===')
j = text.find('=== TEST COMPLETE ===', i)
out = text[i:j] if i >= 0 else text
print(out)
errors = []
if 'Backend: darwin-asuswmi+mock' not in out and with_ssdt:
    errors.append('WMI backend was not active with SSDT')
if not with_ssdt and 'Backend: mock' not in out:
    errors.append('mock fallback backend was not active without SSDT')
for needle in [
    'Active profile: Performance',
    'Active profile: Quiet',
    'Current battery charge limit: 80%',
    'outside allowed range 40..=100',
    'not supported by AsusWMI',
    'One-shot full charge enabled: 100% (previous limit 80% saved)',
    'Available firmware attributes:',
    'dgpu_disable = 0',
    'gpu_mux_mode = 1',
    'GPU mode change requires a reboot',
    'outside allowed range 0..=1',
    'firmware attribute egpu_connected is read-only',
    'Keyboard led brightness set to 3',
    'Current keyboard led brightness: 3',
    'Aura effect set to Static',
]:
    if needle not in out:
        errors.append(f'missing expected output: {needle!r}')
if with_ssdt:
    # Test SSDT reports 3001 tenths-Kelvin -> 27.0 C.
    if 'CPU temperature: 27.0 C' not in out:
        errors.append('CPU temperature from WMI sensor missing')
    if 'Fan RPMs:' not in out:
        errors.append('Fan RPMs missing')
if errors:
    print('FAIL:')
    for e in errors:
        print(' -', e)
    sys.exit(1)
print('QEMU kext E2E assertions passed (with_ssdt=%s)' % sys.argv[2])
PY
