# AsusWMI kext contract and build environment

This document records the contract between `rog-platform` and
`AsusWMI.kext`, and the host toolchain used to build the kext without Apple
code-signing. The kext is implemented under `kext/`; PureDarwin integration
details are in `docs/PUREDARWIN_KEXT.md`.

## 1. Current Rust <-> kext contract

Source: `rog-platform/src/backend.rs` (`pub mod darwin`).

### Service lookup and connection

- `IOServiceMatching("AsusWMI")`
- `IOServiceGetMatchingService(0, matching)` (consumes the matching dict)
- `IOServiceOpen(service, mach_task_self_, 0, &conn)` — user client type `0`
- `IOServiceClose(conn)` on `Drop`

If the service is missing or `IOServiceOpen` fails, `WmiClient::open()` returns
`None`; `DarwinBackend` logs `warn!` and uses `FileMockBackend`
(`/tmp/asusd-mock.json`).

### Selectors currently used by Rust

All calls go through `IOConnectCallMethod` with `inputStruct = NULL`,
`inputStructCnt = 0`, `outputStruct = NULL`, `outputStructCnt = NULL`. There
are no struct arguments today; only scalar `uint64_t` in/out arrays.

| Selector | Rust helper | Scalar input | Scalar output | Current caller |
| --- | --- | --- | --- | --- |
| `0` | `get_status(dev_id)` | `[dev_id]` | `[status]` | charge limit, `dev_id = 0x00120057` |
| `1` | `set_charge_limit(limit)` | `[limit]` | none (`out_count = 0`) | charge limit set, `40..=100` |
| `2` | `pop_hotkey_event()` | none | `[code]` | hotkey queue |
| `3` | `profile_get()` | none | `[profile]` | profile get |
| `4` | `profile_set(profile)` | `[profile]` | none | profile set, `0..=2` |
| `5` | `sensor_read(sensor_id)` | `[sensor_id]` | `[value]` | thermal/fan/MUX/backlight read-only sensors |
| `6` | `set_kbd_backlight(level)` | `[level]` | none | keyboard backlight `0..=3` |
| `7` | `set_dev(dev_id, value)` | `[dev_id, value]` | none | whitelisted writable DevIDs only |

`DarwinBackend` uses the WMI selectors when the service exists and falls back to
`MockBackend` on any open or call failure. `platform_profile_choices()` is
static (`Quiet`, `Balanced`, `Performance`) because the ACPI interface does not
enumerate choices. `fan_rpms()` reads sensor IDs `2` and `3` (CPU/GPU fan) and
returns zeros when unavailable. `cpu_temp()` reads sensor ID `0`
(millidegrees C). `brightness_get()` reads sensor ID `8` (keyboard
backlight) and `brightness_set()` uses selector `6` with mock fallback.
`hotkey_pop()` calls selector `2` when no notification queue is mapped.
Firmware attributes `dgpu_disable` (`0x00090020`) and `gpu_mux_mode`
(`0x00090016`/`0x00090026`) use selector `0`/`7`; `egpu_connected`
(`0x00090018`) is read-only. `battery_status()`/`ac_online()` use the
IORegistry API (`AppleSmartBattery`) with `ioreg -r -c AppleSmartBattery -d 1`
fallback and mock fallback.

### Reference kext selectors

The reference kext in the earlier clean-room bundle (`~/asusd-pure...` outside
this repo) used:

| Selector | Name | Input | Output |
| --- | --- | --- | --- |
| `0` | `GetStatus` | scalar `[dev_id]` | scalar `[status]` |
| `1` | `SetChargeLimit` | scalar `[limit]` | none |
| `2` | `PopHotkeyEvent` | none | scalar `[hotkey_code]` |

### Implemented selector contract

Rust and C++ use this scalar-only contract:

| Selector | Name | Scalar input | Scalar output | Notes |
| --- | --- | --- | --- | --- |
| `0` | `GetStatus` | `[dev_id]` | `[status]` | Whitelist-checked DevID |
| `1` | `SetChargeLimit` | `[limit]` | none | Only DevID `0x00120057`, `40..=100` |
| `2` | `PopHotkeyEvent` | none | `[code]` | `kIOReturnTimeout` when queue empty |
| `3` | `ProfileGet` | none | `[profile]` | `0=Balanced`, `1=Performance`, `2=Quiet` |
| `4` | `ProfileSet` | `[profile]` | none | Reject values outside `0..=2` |
| `5` | `SensorsRead` | `[sensor_id]` | `[value]` | Read-only, `kIOReturnUnsupported` if absent |
| `6` | `SetKbdBacklight` | `[level]` | none | Only DevID `0x00050021`, `0..=3` |
| `7` | `SetDev` | `[dev_id, value]` | none | Whitelisted writable DevIDs; value range checked per DevID |

### Hotkey push queue

The user client owns an `IOSharedDataQueue` (64 x `uint32_t`). Memory type `0`
returns its `IOMemoryDescriptor` via `clientMemoryForType`; `registerNotificationPort`
with type `0` arms the queue's mach notification port. `pushHotkeyEvent` writes
the event to both the legacy ring buffer (selector `2`) and the data queue.
Rust maps memory type `0` with `IOConnectMapMemory64` and waits on the port
with `mach_msg(MACH_RCV_MSG | MACH_RCV_TIMEOUT)`; if mapping fails it polls
selector `2`.

## 2. ASUS WMI method and DevID table

Reference: Linux `include/linux/platform_data/x86/asus-wmi.h` on
`torvalds/linux` (fetched 2026-12-30).

### ACPI/WMI methods (`WMNB` method IDs)

| Name | Hex | Purpose |
| --- | --- | --- |
| `INIT` | `0x54494E49` | Initialize WMI |
| `DSTS` | `0x53545344` | Device status (get) |
| `DEVS` | `0x53564544` | Device set |
| `DCTS` | `0x53544344` | Device status (alternate) |
| `DEVP` | `0x50564544` | Device policy |

`WMNB` package used by the reference kext:
- arg0: `OSNumber(0, 32)` (instance)
- arg1: `OSNumber(method_id, 32)`
- arg2: `OSData` of 20 bytes, little-endian `u32 dev_id` at offset 0 and
  `u32 param` at offset 4, rest zero.

`DSTS` bits from `asus-wmi.h`:

| Macro | Value |
| --- | --- |
| `ASUS_WMI_DSTS_STATUS_BIT` | `0x00000001` |
| `ASUS_WMI_DSTS_UNKNOWN_BIT` | `0x00000002` |
| `ASUS_WMI_DSTS_PRESENCE_BIT` | `0x00010000` |
| `ASUS_WMI_DSTS_USER_BIT` | `0x00020000` |
| `ASUS_WMI_DSTS_BIOS_BIT` | `0x00040000` |
| `ASUS_WMI_DSTS_BRIGHTNESS_MASK` | `0x000000FF` |
| `ASUS_WMI_DSTS_MAX_BRIGTH_MASK` | `0x0000FF00` |
| `ASUS_WMI_DSTS_LIGHTBAR_MASK` | `0x0000000F` |

`DSTS`/`DEVS` return `0xFFFFFFFE` (`ASUS_WMI_UNSUPPORTED_METHOD`) when the
device is not present; the kext must translate this to `kIOReturnUnsupported`
(or `kIOReturnNotFound`) and never pass it to userspace as a valid value.

### Target controls and whitelist

| Function | Linux macro | DevID | Access | Kext policy |
| --- | --- | --- | --- | --- |
| Battery charge limit | `ASUS_WMI_DEVID_RSOC` | `0x00120057` | `DSTS`/`DEVS` | Allowed, `40..=100` |
| Platform profile | `ASUS_WMI_DEVID_THROTTLE_THERMAL_POLICY` | `0x00120075` | `DSTS`/`DEVS` | Allowed, `0..=2` |
| Platform profile (Vivo fallback) | `ASUS_WMI_DEVID_THROTTLE_THERMAL_POLICY_VIVO` | `0x00110019` | `DSTS`/`DEVS` | Allowed, `0..=2` |
| CPU fan RPM/status (read-only) | `ASUS_WMI_DEVID_CPU_FAN_CTRL` | `0x00110013` | `DSTS` | Read-only |
| GPU fan RPM/status (read-only) | `ASUS_WMI_DEVID_GPU_FAN_CTRL` | `0x00110014` | `DSTS` | Read-only |
| Thermal control/read-only | `ASUS_WMI_DEVID_THERMAL_CTRL` | `0x00110011` | `DSTS` | Read-only |
| GPU MUX state | `ASUS_WMI_DEVID_GPU_MUX` | `0x00090016` | `DSTS`/`DEVS` | Writable, `0=dGPU`, `1=Optimus` |
| GPU MUX state (Vivo) | `ASUS_WMI_DEVID_GPU_MUX_VIVO` | `0x00090026` | `DSTS`/`DEVS` | Writable fallback, `0..=1` |
| dGPU disable | `ASUS_WMI_DEVID_DGPU` | `0x00090020` | `DSTS`/`DEVS` | Writable, `0=dGPU enabled`, `1=disabled` |
| dGPU mode alternative (read-only) | `ASUS_WMI_DEVID_GPU_MODE` | `0x00090120` | `DSTS` | Read-only |
| dGPU power state (read-only) | `ASUS_WMI_DEVID_DGPU_POWER_STATE` | `0x00120097` | `DSTS` | Read-only |
| eGPU connected (read-only) | `ASUS_WMI_DEVID_EGPU_CONNECTED` | `0x00090018` | `DSTS` | Read-only |
| eGPU power (read-only) | `ASUS_WMI_DEVID_EGPU` | `0x00090019` | `DSTS` | Read-only |
| Display backlight | `ASUS_WMI_DEVID_BACKLIGHT` | `0x00050011` | `DSTS`/`DEVS` | Allowed only if brightness control selected |
| Display brightness | `ASUS_WMI_DEVID_BRIGHTNESS` | `0x00050012` | `DSTS`/`DEVS` | Allowed only if brightness control selected |
| Keyboard backlight | `ASUS_WMI_DEVID_KBD_BACKLIGHT` | `0x00050021` | `DSTS`/`DEVS` | Allowed, `0..=3`; HID Aura still separate |
| Lightbar | `ASUS_WMI_DEVID_LIGHTBAR` | `0x00050025` | `DSTS`/`DEVS` | Not planned initially |
| Boot sound | `ASUS_WMI_DEVID_BOOT_SOUND` | `0x00130022` | `DSTS`/`DEVS` | Not planned on Darwin |

Not in `asus-wmi.h`: `AURA_POWER`; Aura lighting uses USB HID reports
(`rog-platform::hid_raw`) rather than WMI. Fan curve DevIDs
(`0x00110024`/`0x00110025`/`0x00110032`) and all fan control writes are
explicitly out of scope on Darwin.

Note: Linux `platform_profile` is implemented by `asus-wmi` on top of the
throttle thermal policy DevIDs; `0x00110019` is the Vivo/older variant, not a
separate platform-profile register.

## 3. Host SDK and toolchain inventory

Checked on 2026-12-30:

| Tool / header | Path / version | Notes |
| --- | --- | --- |
| `clang++` | Fedora clang 22.1.8 | Supports `-target x86_64-apple-darwin` |
| `ld64.lld` | LLD 22.1.8 | `-kext` is ignored; see workaround below |
| `llvm-otool` | LLVM 22.1.8 | Mach-O header/load command inspection |
| `llvm-nm` | LLVM 22.1.8 | Undefined symbol check |
| `llvm-lipo` | LLVM 22.1.8 | Thin/fat checks |
| `iasl` | ACPI Component Architecture 20261217 | SSDT compilation for Phase 8 |
| `acpidump` | installed | ACPI table dumps |
| QEMU | 10.2.2 | KVM available at `/dev/kvm` |

### XNU/IOKit headers present

- `/tmp/xnu/iokit/IOKit/IOService.h`
- `/tmp/xnu/iokit/IOKit/IOUserClient.h`
- `/tmp/xnu/iokit/IOKit/IOLocks.h`
- `/tmp/xnu/iokit/IOKit/IOKitKeys.h`
- `/tmp/xnu/libkern/libkern/c++/OSObject.h`, `OSNumber.h`, `OSData.h`,
  `OSArray.h`, `OSDictionary.h`, `OSString.h`
- `/tmp/xnu/libkern/libkern/OSKextLib.h`
- Also mirrored under `~/xnu-headers/`.

### Missing headers

- `IOACPIPlatformDevice.h` is not present anywhere in the host tree; kext needs
  `kext/compat/IOACPIPlatformDevice.h` with `__has_include` and a fallback
  declaration of `evaluateObject`/`evaluateInteger`.
- `/tmp/apple-sdk/System/Library/Frameworks` contains only `System.tbd`,
  `IOKit.tbd`, `CoreFoundation.tbd`; no `Kernel.framework`, no libc headers.
- Compiling against `/tmp/xnu` headers on the Linux host additionally needs
  compat libc headers (`string.h`, `TargetConditionals.h`, etc.) and generated
  MIG headers (`mach/clock.h`, etc.) that are not generated in `/tmp/xnu`.
  The working path for kext compilation is either:
  1. compile inside a PureDarwin environment with `Kernel.framework/Headers`,
     or
  2. add a small `kext/compat/` sysroot for the subset of headers used by the
     kext, validated by the Phase 2 build.

## 4. Building `MH_KEXT_BUNDLE` without Apple code-signing

Tested with a minimal `extern "C"` object:

```sh
clang++ -arch x86_64 -target x86_64-apple-darwin \
  -fno-exceptions -fno-rtti -O2 -Wall \
  -nostdinc -nostdinc++ \
  -DKERNEL -DKERNEL_PRIVATE -DAPPLE -DNeXT \
  -c probe.cpp -o probe.o

ld64.lld -arch x86_64 -platform_version macos 10.13 10.13 \
  -bundle -o AsusWMI.kext/Contents/MacOS/AsusWMI probe.o
```

Observed limitations of `ld64.lld` 22.1.8:

- Direct `ld64.lld` rejects `-nostdlib` (it is a clang driver option, not an
  ld64 option).
- `-kext` prints `warning: Option '-kext' is undocumented. Should lld
  implement it?` and still emits `MH_BUNDLE` (filetype `8`), not
  `MH_KEXT_BUNDLE` (filetype `0xb`, 11).

Workaround verified on the probe object: patch the 32-bit `filetype` field at
Mach-O header offset `12` from `8` to `0xb` after linking. Then
`llvm-otool -hv` reports `KEXTBUNDLE`:

```text
MH_MAGIC_64  X86_64  ALL 0x00  KEXTBUNDLE  9  608  NOUNDEFS DYLDLINK TWOLEVEL
```

The final build script in Phase 2/7 must perform this patch deterministically
and verify:
- `filetype == 0xb` (`MH_KEXT_BUNDLE`),
- `cputype == 0x01000007` (`x86_64`),
- no unresolved userspace symbols (`llvm-nm -u`),
- no code-signature requirement for PureDarwin `kextload` (verified in QEMU
  in Phase 7; `codesign` is not installed on the host).

## 5. PureDarwin image and QEMU delivery

- Image: `/tmp/puredarwin-test.img` (unpacked from the `.img.zst` download).
- Offline string checks found `kextload`, `IOCatalogue`, `IOACPIPlatformDevice`,
  and `AppleACPIPlatform` inside the image.
- `test_qemu.sh` (git-ignored) boots with KVM, user networking, serial log
  `/tmp/opencode/qemu_serial.log`, QEMU monitor socket
  `/tmp/opencode/qemu_mon.sock`, and a host HTTP server on port `8080`
  (`10.0.2.2:8080` from the guest).
- Guest commands are typed through the QEMU monitor with `sendkey`; the
  existing smoke test downloads binaries with `curl` and starts `asusd` with
  `ASUSD_SOCKET=/tmp/asusd.sock ASUSD_CONFIG_DIR=/tmp/asusd-config`.
- Kext delivery for Phase 7: tar `AsusWMI.kext` in the HTTP work directory,
  `curl` it into `/tmp`, unpack, `chown -R root:wheel`, `chmod -R 755`, then
  `kextload -v /tmp/AsusWMI.kext`; collect `ioreg -l -p IOService`,
  `dmesg`, and serial log. Boot args (`-v`, `debug=0x144`,
  `kext-dev-mode=1`) to be tested in Phase 7.
