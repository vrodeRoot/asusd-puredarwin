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

Copy the bundle into the system extensions directory and fix ownership:

```sh
sudo cp -R AsusWMI.kext /System/Library/Extensions/
sudo chown -R root:wheel /System/Library/Extensions/AsusWMI.kext
sudo chmod -R 755 /System/Library/Extensions/AsusWMI.kext
```

PureDarwin's kernel only loads kexts from a **kernel collection**; it does not
load a `.kext` directory directly by path. `/System/Library/Extensions` is the
input tree for building the boot or auxiliary kernel collection.

### Full PureDarwin image (signed `pdkext`, Aux KC)

Recent full images ship a signed `/usr/sbin/pdkext` with
`com.apple.private.security.kext-collection-management`. The standard load path
is an auxiliary kernel collection linked against the image's boot KC:

1. Add `AsusWMI.kext` to the image's Aux KC when building it (in PureDarwin
   terms, set `auxKexts = [ "AsusWMI.kext" ]` for the image's KC derivation).
   The underlying `kc-builder` command is:

   ```sh
   kc-builder -kernel <base-kernel> <boot -kext ...> <boot -codeless ...> \
       -aux-kext /System/Library/Extensions/AsusWMI.kext \
       -aux-o aux.kc -boot-kc <boot-kc> -o kernel
   ```

   The boot inputs must reproduce the running boot KC byte-for-byte; the
   codeless KPI plists come from XNU's `System.kext/PlugIns` and are not all
   present in the installed root filesystem.

2. Install the resulting collection as
   `/Library/KernelCollections/AuxiliaryKernelExtensions.kc` (keep a backup of
   the previous collection).

3. Add the bundle ID to `/etc/pdkext.load`:

   ```text
   org.asuslinux.AsusWMI
   ```

4. Reboot. The launch daemon `org.puredarwin.pdkext` runs `/usr/sbin/pdkext
   boot`, which calls `load-aux` on the Aux KC and then `LoadFromKC` for every
   line in `/etc/pdkext.load`.

You can also load an Aux KC manually before one is loaded at boot:

```sh
sudo /usr/sbin/pdkext load-aux /Library/KernelCollections/AuxiliaryKernelExtensions.kc
sudo /usr/sbin/pdkext load org.asuslinux.AsusWMI
```

The kernel allows only one Aux KC per boot. Check which collection is loaded
with `sysctl kern.auxiliaryfilesetuuid`. `pdkext load <bundle-id>` only starts a
kext that is already inside the loaded boot or Aux KC; it does not read a
bundle from `/System/Library/Extensions`.

When replacing an existing Aux KC, include every out-of-tree kext from the
previous collection (for example the full image's prebuilt DRM/FBSD drivers).
Some of those bundles are not present under `/System/Library/Extensions` on the
image, so rebuilding from installed extensions alone can drop them. Build the
Aux KC from the image definition or keep the old collection as backup.

### Minimal PureDarwin image

The minimal image's `/usr/sbin/pdkext` is unsigned and lacks the kext-collection
entitlement, so it returns `0xdc008004` even as root. Use the boot-KC workaround
in section 4 on that image.

### Verify the loaded kext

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

### Unload

The full PureDarwin image has no `kextunload` binary, and `pdkext` has no
`unload` subcommand. The kernel still supports the `Kext Request Predicate`
`Unload` for bundle IDs; it requires root and the same
`com.apple.private.security.kext-collection-management` entitlement.

`scripts/pdkext_unload.c` sends that request with
`Terminate IOServices=true`. The full image includes `clang` and `python3`, so
it can be built and signed on the system itself:

```sh
clang -O2 -fno-stack-protector -Wl,-adhoc_codesign \
  -o pdkext_unload scripts/pdkext_unload.c
python3 scripts/sign_pdkext_helper.py pdkext_unload \
  scripts/pdkext_unload.entitlements pdkext_unload_signed
sudo install -m 755 pdkext_unload_signed /usr/local/sbin/pdkext_unload
sudo /usr/local/sbin/pdkext_unload org.asuslinux.AsusWMI
```

After unloading, the kext can be started again from the still-loaded Aux KC:

```sh
sudo /usr/sbin/pdkext load org.asuslinux.AsusWMI
```

Verified on the full image in QEMU: `pdkext_unload` removed the `AsusWMI`
service from `ioreg`, and `pdkext load org.asuslinux.AsusWMI` started it again.
Unknown bundle IDs return `0xdc008006`.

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

- **`pdkext: the kernel refused ...: 0xdc008004`**: the loader lacks the
  kext-collection-management entitlement (minimal image) or the helper lacks
  its signed entitlements. Use a signed/entitled `pdkext`/helper, or the
  boot-KC embedding path above.
- **`pdkext: the kernel refused ...: 0xdc008006`**: the bundle ID is not in the
  loaded boot or Aux KC. Rebuild/install the Aux KC with `AsusWMI.kext` (or
  embed it in the boot KC) and reboot.
- **`load-aux` is refused after boot**: an Aux KC is already loaded. The
  kernel accepts only one per boot; install the updated collection and reboot.
- **No `AsusWMI` in `ioreg` and no `INIT` log**: check that the boot or Aux KC
  contains the kext, that `/etc/pdkext.load` lists `org.asuslinux.AsusWMI` on
  the Aux KC path, and that `sysctl kern.auxiliaryfilesetuuid` shows a loaded
  collection. Also check `PDACPIPlatform` namespace init logs.
- **`deferred start timed out waiting for ACPI`**: the platform expert never
  initialized the uACPI namespace, or the SSDT lacks a matching
  `PNP0C14`/`ASUS010` node with `_UID` `ATK`/`ASUSWMI`.
- **`AsusWMI` exists but userspace uses mock**: check `ASUSD_SOCKET` and
  `RUST_LOG=info`; `WmiClient::open()` requires the `AsusWMI` service and an
  `IOUserClient` open as administrator/root.
