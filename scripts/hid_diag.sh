#!/bin/sh
# Collect HID/Aura/brightness diagnostics on a real ASUS laptop.
# Usage: sudo sh hid_diag.sh
# Output: /var/log/asusctl-hid-diag.txt

OUT=/var/log/asusctl-hid-diag.txt
ASUSCTL=/usr/local/bin/asusctl

if [ "$(id -u)" != "0" ] && command -v sudo >/dev/null 2>&1; then
    exec sudo sh "$0" "$@"
fi

{
    echo "=== date / uname ==="
    date 2>&1
    uname -a 2>&1
    echo
    echo "=== board / model ==="
    sysctl -n hw.model 2>&1
    ioreg -l -w 0 -p IOService 2>&1 | grep -iE "board-id|product-name|product-name|model" | head -20
    echo
    echo "=== asusctl info ==="
    "$ASUSCTL" info 2>&1
    echo
    echo "=== asusd log ==="
    cat /var/log/asusd.log 2>&1
    echo
    echo "=== asusd running / launchd ==="
    launchctl list 2>&1 | grep -i asus
    ps aux 2>&1 | grep -i asusd | grep -v grep
    echo
    echo "=== AsusWMI service ==="
    ioreg -l -w 0 -p IOService 2>&1 | grep -i -A15 "AsusWMI" || echo "NO_ASUSWMI_SERVICE"
    echo
    echo "=== IOHIDDevice services (all) ==="
    ioreg -r -c IOHIDDevice -l -w 0 2>&1 | head -400
    echo
    echo "=== IOHIDDevice / ASUS / VID PID in full ioreg ==="
    ioreg -l -w 0 -p IOService 2>&1 > /tmp/ioreg-full.txt
    grep -iE "IOHIDDevice|0b05|VendorID|ProductID|PrimaryUsagePage|PrimaryUsage|IOClass|USB Product Name|USB Vendor Name|idVendor|idProduct" /tmp/ioreg-full.txt 2>&1 | head -300
    echo
    echo "=== USB devices ==="
    grep -i -A10 -E "IOUSBHostDevice|IOUSBDevice|IOUSBHostInterface" /tmp/ioreg-full.txt 2>&1 | grep -iE "IOUSBHostDevice|IOUSBDevice|IOUSBHostInterface|USB Product Name|USB Vendor Name|idVendor|idProduct|Product|Vendor|bInterfaceNumber|IOClass" | head -200
    echo
    echo "=== ACPI ASUS devices ==="
    grep -iE "AMW0|ATKD|PNP0C14|ASUS010|ASUS" /tmp/ioreg-full.txt 2>&1 | head -60
    echo
    echo "=== dmesg usb/hid/asus ==="
    dmesg 2>&1 | grep -iE "usb|hid|0b05|asus|Aura" | tail -200
    echo
    echo "=== leds get / set high / get ==="
    "$ASUSCTL" leds get 2>&1
    "$ASUSCTL" leds set high 2>&1
    "$ASUSCTL" leds get 2>&1
    echo
    echo "=== aura static red ==="
    "$ASUSCTL" aura effect static -c ff0000 2>&1
    echo
    echo "=== asusd log after commands ==="
    cat /var/log/asusd.log 2>&1
    echo
    echo "=== done ==="
} > "$OUT" 2>&1

echo "Report saved to $OUT"
wc -l "$OUT" 2>&1
