# PureDarwin port notes

This branch ports the non-GUI `asusd`/`asusctl` workspace crates to
PureDarwin (XNU, `x86_64-apple-darwin`) while preserving all Linux code paths
behind `#[cfg(target_os = "linux")]`.

## Architecture

- **`rog-platform::backend::PlatformBackend`** — cross-platform hardware
  interface. `LinuxBackend` wraps unchanged sysfs/udev code; `DarwinBackend`
  talks to the optional `AsusWMI` IOKit service and otherwise uses the
  file-backed `MockBackend` (`/tmp/asusd-mock.json`).
- **Whitelisted controls** — battery charge limit `0x00120057` (`40..=100`),
  platform profiles (`0x00120075`/`0x00110019`, `Quiet`/`Balanced`/
  `Performance`), keyboard backlight (`0x00050021`, `0..=3`), and GPU
  MUX/dGPU (`0x00090016`/`0x00090026`/`0x00090020`, `0..=1`). Selector `7`
  (`SetDev`) writes only whitelisted DevIDs. No EC port access and no fan
  control on Darwin.
- **USB HID** — `rog-platform::hid_raw` uses IOKit `IOHIDDevice` for ASUS
  VID `0x0b05` and PIDs `0x1866`, `0x19b6`, `0x1854`, `0x1869`, `0x1862`,
  with an `IOServiceOpen` + `IOConnectCallMethod(13)` fallback for PureDarwin.
  Missing hardware logs `warn!` and falls back to mock state.
- **IPC** — `rog-ipc` replaces D-Bus on Darwin with newline-delimited JSON over
  a Unix domain socket (`/var/run/asusd.sock`, override via `ASUSD_SOCKET`).
- **Daemon** — `asusd/src/darwin.rs` loads config from `/usr/local/etc/asusd`
  (override `ASUSD_CONFIG_DIR`), applies the saved charge limit best-effort,
  and handles signals for shutdown. `asusd/launchd/org.asuslinux.asusd.plist`
  is the launchd job.
- **CLI** — `asusctl/src/darwin_main.rs` keeps the existing `argh` command
  surface (`--help`, `aura`, `profile`, `battery`, `info`, etc.) and maps
  supported commands onto `rog-ipc`. Linux-only commands print a clear
  unsupported message on Darwin.

## Cross-compilation

The `.cargo/config.toml` target section selects `rust-lld` and points it at
the stub SDK under `/tmp/apple-sdk/System/Library/Frameworks` (containing
`System.tbd`, `IOKit.tbd`, and `CoreFoundation.tbd`). Build with:

```sh
RUSTUP_TOOLCHAIN=stable-x86_64-unknown-linux-gnu \
  cargo build --release --target x86_64-apple-darwin -p asusd -p asusctl
```

## What works and what is mock

- Profiles and charge limit use `AsusWMI.kext` selectors `0`/`1`/`3`/`4`
  with mock fallback; verified in QEMU with the test SSDT.
- Keyboard backlight uses selector `6` (`0..=3`) and sensor `8`; verified in
  QEMU. CPU temperature and fan RPM use selector `5`; verified in QEMU.
- GPU mode switching and `asusctl armoury` use `dgpu_disable`
  (`0x00090020`) and `gpu_mux_mode` (`0x00090016`/`0x00090026`) through
  selector `7`; `egpu_connected` is read-only. Verified in QEMU; TDP/PPT and
  `charge_mode` are not exposed because no portable Darwin DevID is known.
- One-shot full charge sets the limit to 100% and saves the previous limit
  (`base_charge_control_end_threshold`), matching the Linux behaviour.
- Hotkey events are pushed by the kext through an `IOSharedDataQueue`
  (memory type `0`, notification port `0`); Rust maps the queue and waits on
  the notification port, with selector `2` polling as fallback. Verified in
  QEMU. Battery/AC state is read through the IORegistry API
  (`AppleSmartBattery`) with `ioreg` parsing as fallback.
- Aura builds real HID reports and writes them through IOKit when an ASUS
  device is present; in QEMU it falls back to mock state.
- CPU model/frequency use `sysctlbyname`, RAM uses `vm_stat`; a background
  thread switches profiles on AC/battery changes.
- USB RAW devices (AniMe Matrix, Slash LED bar, SCSI LEDs, XG Mobile) remain
  explicit unsupported stubs on Darwin with a unit test and clear CLI
  message.
- Still needs real-hardware validation: Aura HID, GPU MUX writes, one-shot
  charge, push notifications and battery IORegistry properties. See
  `TODO.md`.

## QEMU smoke test

`./test_qemu.sh` runs `scripts/qemu_kext_test.sh`. It boots the image with
KVM, hosts the binaries over HTTP on `10.0.2.2:8080`, downloads them into
the guest, starts `asusd` with a test socket/config dir, exercises `asusctl`,
and asserts the output (backend, profile changes, charge limit, one-shot
charge, armoury/GPU attributes, negative values, brightness, Aura fallback,
CPU temp/fan RPM with SSDT). Set `WITH_SSDT=0` to test the mock fallback. Build the test image with
`scripts/embed_kext.sh`; install cross-compile stubs with
`scripts/setup_darwin_sdk.sh`.


## Kext integration

The ACPI/WMI implementation lives in `kext/AsusWMI.kext`. On PureDarwin it
binds `PDACPIPlatformExpert` and uses the uACPI API exported by
`PDACPIPlatform.kext`, since `IOACPIPlatformDevice` nodes are not published.
Full PureDarwin images ship a signed `/usr/sbin/pdkext` and load out-of-tree
kexts from an auxiliary kernel collection (`/Library/KernelCollections/
AuxiliaryKernelExtensions.kc` plus `/etc/pdkext.load`). The minimal image's
`pdkext` lacks the kext-management entitlement (`0xdc008004`), so the QEMU
harness embeds the kext in the boot kernel collection instead. Build, install,
unload and verification details are in `docs/PUREDARWIN_KEXT.md`.
