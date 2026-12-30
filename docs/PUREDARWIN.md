# PureDarwin port notes

This branch ports the non-GUI `asusd`/`asusctl` workspace crates to
PureDarwin (XNU, `x86_64-apple-darwin`) while preserving all Linux code paths
behind `#[cfg(target_os = "linux")]`.

## Architecture

- **`rog-platform::backend::PlatformBackend`** — cross-platform hardware
  interface. `LinuxBackend` wraps unchanged sysfs/udev code; `DarwinBackend`
  talks to the optional `AsusWMI` IOKit service and otherwise uses the
  file-backed `MockBackend` (`/tmp/asusd-mock.json`).
- **Whitelisted controls** — battery charge limit `0x00120057` (`40..=100`)
  and platform profiles (`0x00120075`/`0x00110019`, `Quiet`/`Balanced`/
  `Performance`). No EC port access and no fan control on Darwin.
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
- Aura builds real HID reports and writes them through IOKit when an ASUS
  device is present; in QEMU it falls back to mock state.
- CPU model/frequency use `sysctlbyname`, RAM uses `vm_stat`; hotkeys are
  exposed through the `hotkey_pop` IPC method; a background thread switches
  profiles on AC/battery changes using `ioreg` AC state.
- Still unsupported: armoury/TDP attributes, GPU MUX writes, one-shot
  charge, AniMe/Slash/SCSI/XG Mobile, kext notification port push, and real
  hardware validation. See `TODO.md`.

## QEMU smoke test

`./test_qemu.sh` runs `scripts/qemu_kext_test.sh`. It boots the image with
KVM, hosts the binaries over HTTP on `10.0.2.2:8080`, downloads them into
the guest, starts `asusd` with a test socket/config dir, exercises `asusctl`,
and asserts the output (backend, profile changes, charge limit, negative
values, brightness, one-shot rejection, Aura fallback, CPU temp/fan RPM with
SSDT). Set `WITH_SSDT=0` to test the mock fallback. Build the test image with
`scripts/embed_kext.sh`; install cross-compile stubs with
`scripts/setup_darwin_sdk.sh`.


## Kext integration

The ACPI/WMI implementation lives in `kext/AsusWMI.kext`. On PureDarwin it
binds `PDACPIPlatformExpert` and uses the uACPI API exported by
`PDACPIPlatform.kext`, since `IOACPIPlatformDevice` nodes are not published.
The QEMU harness embeds the kext in the boot kernel collection because the
minimal image's `pdkext` lacks the kext-management entitlement. Build,
install and verification details are in `docs/PUREDARWIN_KEXT.md`.
