# PureDarwin `AsusWMI.kext`: build and test guide

`AsusWMI.kext` is the kernel driver behind `DarwinBackend`'s WMI path. It
exposes one `IOService` (`AsusWMI`) and one `IOUserClient`
(`AsusWMIUserClient`) with the scalar selector contract documented in
`docs/kext_contract.md`.

## 1. What the driver does

- Matches ASUS ACPI/WMI devices on classic IOKit (`IOACPIPlatformDevice`, HIDs
  `PNP0C14`/`ASUS010`, `_UID` `ATK`/`ASUSWMI`).
- On PureDarwin, `PDACPIPlatformExpert` keeps the ACPI namespace inside uACPI
  and does not publish `IOACPIPlatformDevice` nodes. The driver binds the
  platform expert and resolves `WMNB`/`IANE` through the uACPI symbols exported
  by `PDACPIPlatform.kext`.
- `PDACPIPlatformExpert` registers itself before loading ACPI tables. The
  driver therefore retries from an `IOTimerEventSource` on its work loop until
  the namespace is ready, then runs
  `INIT`, detects `DSTS`/`DCTS`, detects profile support, and publishes the
  service. It never panics when the device is absent; it logs a timeout and
  stays unpublished, so userspace falls back to mock.
- Only whitelisted operations are reachable from userspace: charge limit
  `0x00120057` (`40..=100`), profiles `0x00120075`/`0x00110019` (`0..=2`), and
  read-only sensors (temperature `0x00110011`, CPU/GPU fan
  `0x00110013`/`0x00110014`, MUX/dGPU/backlight/KBD backlight).
- `0xFFFFFFFE` (`ASUS_WMI_UNSUPPORTED_METHOD`) becomes
  `kIOReturnUnsupported`. Invalid DevIDs or values return
  `kIOReturnBadArgument`. There is no EC port access and no fan-control write.

## 2. Building the kext on Linux

Requirements:

- `clang`/`clang++`, `ld64.lld` (LLVM), `llvm-otool`, `llvm-nm`, `python3`;
- Apple kernel headers from a `MacKernelSDK` checkout. Clone it once:

```sh
git clone --depth 1 https://github.com/acidanthera/MacKernelSDK \
  /tmp/opencode/MacKernelSDK
```

`kext/Makefile` finds `/tmp/opencode/MacKernelSDK/Headers` automatically;
for another location pass `KERNEL_INCLUDE=/path/to/MacKernelSDK/Headers`.

```sh
cd kext
make KERNEL_INCLUDE=/tmp/opencode/MacKernelSDK/Headers bundle check test
```

Artifacts:

```text
kext/AsusWMI.kext/Contents/Info.plist
kext/AsusWMI.kext/Contents/MacOS/AsusWMI
```

`patch_macho.py` changes the linked Mach-O file type from `MH_BUNDLE` to
`MH_KEXT_BUNDLE` (`0xb`) and verifies the `x86_64` architecture.
`kmod_info.c` supplies the `kmod_info` metadata and `OSKextGetCurrent*`
entry points needed by `kc-builder`. Generated files (`*.o`, `test_ids`,
`AsusWMI.kext/`, `acpi/*.aml`) are git-ignored.

Host-side validation of identifiers and ranges does not need the SDK:

```sh
cd kext && make test
```

## 3. Installing on a real PureDarwin system

Copy the bundle to the system extensions directory and fix ownership:

```sh
sudo cp -R AsusWMI.kext /System/Library/Extensions/
sudo chown -R root:wheel /System/Library/Extensions/AsusWMI.kext
sudo chmod -R 755 /System/Library/Extensions/AsusWMI.kext
```

Load it with the PureDarwin loader:

```sh
sudo /usr/sbin/pdkext load org.asuslinux.AsusWMI
```

Verify the service and startup log:

```sh
ioreg -l -w 0 -p IOService | grep -i -B3 -A12 AsusWMI
dmesg | grep -i AsusWMI
```

Expected `IOLog` lines include:

```text
AsusWMI: INIT ret=0x0 result=0x0
AsusWMI: DSTS method=0x53545344 ret=0x0
AsusWMI: profile support=1 dev_id=0x120075
```

Unload when needed:

```sh
sudo /usr/sbin/pdkext unload org.asuslinux.AsusWMI
```

`asusd` and `asusctl` are installed separately as described in `README.md`
and use `/var/run/asusd.sock` by default, overridable with `ASUSD_SOCKET`.

## 4. QEMU/PureDarwin boot-KC workaround

The current PureDarwin minimal image ships a `/usr/sbin/pdkext` without the
`com.apple.private.security.kext-collection-management` or
`com.apple.private.security.only-bootkc-management` entitlement. The kernel
rejects dynamic loading with `0xdc008004` even as root.

For QEMU testing, embed `AsusWMI.kext` into the boot kernel collection instead:

1. Rebuild the boot KC with `kc-builder`, starting from the image's
   `/nix/store/...-puredarwin-boot-kernel/kernel` and the kext list from
   PureDarwin's `nix/lib/kc-kexts.nix`, then add `-kext /path/to/AsusWMI.kext`.
2. Patch `kmod_info` and link the symbol set as done by `kc-builder`.
3. Replace the ESP `/EFI/BOOT/kernel` and the root store copy
   `/nix/store/...-puredarwin-boot-kernel/kernel` in the test image.
4. Boot QEMU with the test SSDT attached:

```sh
qemu-system-x86_64 -accel kvm -m 2048 -smp 1 \
  -drive file=puredarwin-kext.img,format=raw,if=virtio \
  -netdev user,id=net0 -device virtio-net-pci,netdev=net0 \
  -acpitable file=kext/acpi/asuswmi-test.aml \
  -nographic -serial file:/tmp/opencode/qemu_kext_serial.log \
  -display none
```

The test SSDT (`kext/acpi/asuswmi-test.asl`, compile with `iasl`) creates
`\_SB.ATKD` with `_HID = "PNP0C14"`, `_UID = "ATK"` and deterministic
`WMNB`/`IANE` methods. The QEMU harness serves `asusd`, `asusctl` and the kext
over HTTP and runs the end-to-end checks in the guest.

## 5. End-to-end verification

A successful QEMU run shows:

- `PDACPIPlatform[info]: SSDT ... (  ASUS  WMITEST)` and
  `namespace initialization done ...: 55 devices`;
- `ioreg -l -w 0 -p IOService` contains an active
  `AsusWMI <class AsusWMI>` service under `PDACPIPlatformExpert`;
- `asusd` logs `backend=darwin-asuswmi+mock` with no WMI fallback warnings;
- `asusctl profile list/get/set` changes profile through the WMI selector;
- `asusctl battery info/limit 80` changes charge limit through WMI;
- `asusctl battery limit 20` and `profile set low-power` are rejected.

Without the SSDT/kext, `asusd` logs the missing service warning and uses
`/tmp/asusd-mock.json`; it does not panic.

## 6. Troubleshooting

- **`pdkext: the kernel refused org.asuslinux.AsusWMI: 0xdc008004`**: expected
  on the current minimal image; use the boot-KC embedding path above or a
  signed/entitled `pdkext`.
- **No `AsusWMI` in `ioreg` and no `INIT` log**: check that the boot KC was
  rebuilt with the kext and that both ESP and root store kernel copies were
  replaced; also check `PDACPIPlatform` namespace init logs.
- **`deferred start timed out waiting for ACPI`**: the platform expert never
  initialized the uACPI namespace, or the SSDT lacks a matching
  `PNP0C14`/`ASUS010` node with `_UID` `ATK`/`ASUSWMI`.
- **`AsusWMI` exists but userspace uses mock**: check `ASUSD_SOCKET` and
  `RUST_LOG=info`; `WmiClient::open()` requires the `AsusWMI` service and an
  `IOUserClient` open as administrator/root.
