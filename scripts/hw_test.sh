#!/bin/sh
# Interactive hardware test for asusd/asusctl on a real ASUS laptop.
#
# Run on PureDarwin:
#   sh /usr/local/bin/hw_test.sh
#
# For every test you answer:
#   y = works
#   n = does not work
#   s = skip
# and you can add a short comment.
#
# The report is written live to /var/log/asusctl-hw-test.txt and to
# /asusctl-hw-test.txt (top level of the flash root partition), if writable.

ASUSCTL=/usr/local/bin/asusctl
LOG=""
FLASHLOG=""

if ( : > /var/log/asusctl-hw-test.txt ) 2>/dev/null; then
    LOG=/var/log/asusctl-hw-test.txt
elif ( : > /tmp/asusctl-hw-test.txt ) 2>/dev/null; then
    LOG=/tmp/asusctl-hw-test.txt
else
    LOG=/dev/null
fi
: > "$LOG" 2>/dev/null

if ( : > /asusctl-hw-test.txt ) 2>/dev/null; then
    FLASHLOG=/asusctl-hw-test.txt
    : > "$FLASHLOG" 2>/dev/null
fi

logline() {
    printf '%s\n' "$*" >> "$LOG"
    if [ -n "$FLASHLOG" ]; then
        printf '%s\n' "$*" >> "$FLASHLOG" 2>/dev/null
    fi
}

section() {
    printf '\n==================================================\n'
    printf '%s\n' "$1"
    logline ""
    logline "=== $1 ==="
}

run() {
    printf '\n>>> %s\n' "$*"
    logline ""
    logline ">>> $*"
    out=$("$@" 2>&1)
    printf '%s\n' "$out"
    logline "$out"
    return 0
}

question() {
    printf '\n>>> %s\n' "$1"
    logline ""
    logline "QUESTION: $1"
}

ask() {
    msg="$1"
    res=""
    ans=""
    while [ -z "$res" ]; do
        printf '%s [y/n/s]: ' "$msg"
        ans=""
        read ans || ans="n"
        case "$ans" in
            y|Y|yes|YES|Yes) res="YES" ;;
            n|N|no|NO|No) res="NO" ;;
            s|S|skip|SKIP|Skip) res="SKIP" ;;
            *) printf 'Please type y (works), n (does not work) or s (skip)\n' ;;
        esac
    done
    printf 'Comment (optional, press Enter to skip): '
    comment=""
    read comment || true
    logline "  ANSWER: $res | COMMENT: $comment"
    printf '  -> recorded: %s\n' "$res"
}

confirm() {
    ans=""
    while [ -z "$ans" ]; do
        printf '%s [y/n]: ' "$1"
        read ans || ans="n"
        case "$ans" in
            y|Y|yes|YES|Yes) return 0 ;;
            n|N|no|NO|No) return 1 ;;
            *) ans="" ;;
        esac
    done
}

printf 'ASUS PureDarwin hardware test\n'
printf 'Report: %s\n' "$LOG"
if [ -n "$FLASHLOG" ]; then
    printf 'Flash copy: %s\n' "$FLASHLOG"
else
    printf 'Flash copy: NOT writable (use %s from the flash partition)\n' "$LOG"
fi
printf 'Answer y = works, n = does not work, s = skip. Comments are optional.\n'

section "System information (automatic)"
info_out=$({
    echo "=== date ==="
    date 2>&1
    echo "=== uname ==="
    uname -a 2>&1
    echo "=== model ==="
    sysctl -n hw.model 2>&1
    echo "=== asusd process ==="
    ps aux 2>&1 | grep -i asusd | grep -v grep
    echo "=== launchd ==="
    launchctl list 2>&1 | grep -i asus
    echo "=== ioreg AsusWMI / HID / 0b05 ==="
    ioreg -l -w 0 -p IOService 2>&1 | grep -iE "AsusWMI|IOHIDDevice|IOHIDLibUserClient|0b05|VendorID|ProductID|PrimaryUsagePage|PrimaryUsage|idVendor|idProduct" | head -200
    echo "=== dmesg ==="
    dmesg 2>&1 | grep -iE "AsusWMI|usb|hid|0b05|aura" | tail -150
    echo "=== asusd log before tests ==="
    cat /var/log/asusd.log 2>&1
} 2>&1)
printf '%s\n' "$info_out"
logline "$info_out"
printf 'System information collected.\n'

section "asusctl info"
run "$ASUSCTL" info
ask "Does 'asusctl info' show all fields without errors?"

section "Aura: static red"
run "$ASUSCTL" aura effect static -c ff0000
ask "Did the keyboard light turn RED?"

section "Aura: static green"
run "$ASUSCTL" aura effect static -c 00ff00
ask "Did the keyboard light turn GREEN?"

section "Aura: breathe (red/blue)"
run "$ASUSCTL" aura effect breathe --colour ff0000 --colour2 0000ff --speed med
ask "Does the keyboard breathe between red and blue?"

section "Aura: rainbow-cycle"
run "$ASUSCTL" aura effect rainbow-cycle --speed med
ask "Does the keyboard cycle colours?"

section "Aura: back to static red"
run "$ASUSCTL" aura effect static -c ff0000

section "Keyboard backlight brightness (asusctl leds)"
run "$ASUSCTL" leds get
run "$ASUSCTL" leds set low
ask "Did the keyboard backlight become DIM (low)?"
run "$ASUSCTL" leds set high
ask "Did the keyboard backlight become BRIGHT (high)?"
run "$ASUSCTL" leds get
question "(Look at the 'leds get' number above: does it change, or is it always 0?)"

section "Platform profile"
run "$ASUSCTL" profile list
run "$ASUSCTL" profile get
run "$ASUSCTL" profile set performance
run "$ASUSCTL" info
ask "Did the profile switch to Performance (fans/behaviour or 'profile get')?"
run "$ASUSCTL" profile set balanced

section "Battery and charge limit"
run "$ASUSCTL" battery info
run "$ASUSCTL" info
ask "Is Battery status real (not 'Emulated') and is the battery level shown?"
run "$ASUSCTL" battery limit 80
run "$ASUSCTL" battery info
ask "Did 'battery limit 80' work (limit shows 80 and no error)?"
run "$ASUSCTL" battery limit 100

section "Sensors (CPU temp, fan RPM, GPU MUX)"
run "$ASUSCTL" info
ask "Are CPU temperature and fan RPM values real (not 0; change under load)?"

section "Armoury / firmware attributes (read)"
run "$ASUSCTL" armoury list
run "$ASUSCTL" armoury get dgpu_disable
run "$ASUSCTL" armoury get gpu_mux_mode
run "$ASUSCTL" armoury get egpu_connected
ask "Are armoury values listed and do they look real?"

section "GPU MUX write (optional, needs reboot)"
printf '\nWARNING: changing GPU mode needs a reboot and may change the display output.\n'
if confirm "Do you want to test GPU mode write?"; then
    run "$ASUSCTL" armoury get dgpu_disable
    run "$ASUSCTL" armoury set dgpu_disable 1
    ask "Did the GPU mode write finish without error? (Reboot later to apply)"
    run "$ASUSCTL" armoury set dgpu_disable 0
else
    logline "  ANSWER: SKIP | COMMENT: GPU MUX write skipped"
    printf 'Skipped GPU MUX write.\n'
fi

section "Hotkeys (optional)"
printf '\nPress a few Fn hotkeys (for example Fn+F4, Fn+F5).\n'
ask "What happened? Did any hotkey change something? (comment what happened)"

section "Unsupported commands (automatic)"
for cmd in anime slash scsi xgmled; do
    out=$("$ASUSCTL" "$cmd" 2>&1)
    printf '\n>>> asusctl %s\n%s\n' "$cmd" "$out"
    logline ""
    logline ">>> asusctl $cmd"
    logline "$out"
    case "$out" in
        *"not supported"*|*"Not supported"*)
            logline "  AUTO-CHECK: OK (clear unsupported message)" ;;
        *)
            logline "  AUTO-CHECK: CHECK (no clear unsupported message)" ;;
    esac
done

section "asusd log after tests"
tail_out=$(cat /var/log/asusd.log 2>&1 | tail -30)
printf '%s\n' "$tail_out"
logline "$tail_out"

section "summary of answers"
summary=$(grep -E "^(=== |QUESTION:|  ANSWER:|  AUTO-CHECK:)" "$LOG" 2>&1)
printf '%s\n' "$summary"

printf '\n==================================================\n'
printf 'DONE. Report saved to: %s\n' "$LOG"
if [ -n "$FLASHLOG" ]; then
    printf 'Flash copy saved to: %s\n' "$FLASHLOG"
else
    printf 'Flash copy was NOT created. Copy %s from the flash partition.\n' "$LOG"
fi
