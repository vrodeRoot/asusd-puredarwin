# asusctl for PureDarwin (XNU x86_64)

[English](README.md) | [Русский](README.ru.md)

PureDarwin port of [`OpenGamingCollective/asusctl`](https://github.com/OpenGamingCollective/asusctl).
This fork keeps the Linux implementation intact and adds a non-GUI Darwin
userspace stack for `asusd` and `asusctl`.

> **Status:** the userspace port and `AsusWMI.kext` IOKit driver are implemented
> and verified together in QEMU PureDarwin with a test ACPI SSDT. Dynamic
> `pdkext load` is blocked in the minimal image (`0xdc008004` entitlement), so
> the QEMU check embeds the kext in the boot kernel collection; real hardware
> still requires review and signing/entitlement for normal loading.

> [!NOTE]
> This PureDarwin port and its documentation were written with the help of AI
> (AI-assisted development). All changes still require human review and testing
> on real hardware.

**Progress checklist:** [TODO_PORT.md](TODO_PORT.md) · **Kext plan:** [TODO_KEXT.md](TODO_KEXT.md) · **Remaining work:** [TODO.md](TODO.md) · **Port notes:** [docs/PUREDARWIN.md](docs/PUREDARWIN.md) · **Kext guide:** [docs/PUREDARWIN_KEXT.md](docs/PUREDARWIN_KEXT.md)

## Contents

- [Project status](#project-status)
- [Quick start](#quick-start)
- [Changes from upstream](#changes-from-upstream)
- [Supported controls and CLI](#supported-controls-and-cli)
- [Architecture](#architecture)
- [Configuration and IPC](#configuration-and-ipc)
- [Building](#building)
- [Running on PureDarwin](#running-on-puredarwin)
- [Testing](#testing)
- [Troubleshooting](#troubleshooting)
- [Upstream and license](#upstream-and-license)

## Project status

| Component | Status | Notes |
| --- | --- | --- |
| `asusd` Darwin daemon | Done | Unix-socket IPC, config, signals, mock fallback |
| `asusctl` Darwin CLI | Done | Same `argh` command surface as Linux |
| `rog-ipc` | Done | Newline-delimited JSON over Unix socket |
| `dmi-id` | Done | `sysctlbyname` / `ioreg` instead of `/sys` |
| `config-traits` | Done | Non-panicking config path fallbacks |
| `DarwinBackend` | Done | WMI selector client for profiles/charge/sensors + mock fallback |
| IOKit HID (`hid_raw`) | Done | `IOHIDDevice`, plus `IOConnectCallMethod(13)` fallback |
| `AsusWMI.kext` | Done (QEMU) | ACPI/uACPI WMI `IOService` + `IOUserClient`; verified with SSDT in QEMU |
| Linux paths | Preserved | Gated with `#[cfg(target_os = "linux")]` |
| GUI / simulators | Excluded | `rog-control-center`, `simulators`, Linux service helpers |

## Quick start

Build for Darwin from a Linux host (see [Building](#building) for prerequisites):

```sh
export PATH="$HOME/.cargo/bin:$PATH"
rustup target add x86_64-apple-darwin --toolchain stable
RUSTUP_TOOLCHAIN=stable-x86_64-unknown-linux-gnu \
  cargo build --release --target x86_64-apple-darwin -p asusd -p asusctl
```

Run in PureDarwin without installing anything:

```sh
export ASUSD_SOCKET=/tmp/asusd.sock
export ASUSD_CONFIG_DIR=/tmp/asusd-config
export RUST_LOG=info
./asusd &
./asusctl info
./asusctl profile set performance
./asusctl battery limit 80
```

## Changes from upstream

- **No D-Bus on Darwin.** `rog-ipc` replaces `zbus`/`rog-dbus` with
  newline-delimited JSON over a Unix socket (`/var/run/asusd.sock`, override
  with `ASUSD_SOCKET`).
- **No GUI or simulators.** `rog-control-center` (GTK/Slint), `simulators`
  (SDL2), `asusd-user` and `asus-shutdown` are excluded from the workspace;
  `default-members` contains only `asusctl` and `asusd`.
- **Linux code preserved.** Linux-only code stays behind
  `#[cfg(target_os = "linux")]`; Darwin code uses `#[cfg(target_os = "macos")]`.
- **Darwin platform backend.** `rog-platform` provides `PlatformBackend` with
  `LinuxBackend`, `DarwinBackend` and file-backed `MockBackend`.
  `DarwinBackend` talks to the `AsusWMI` IOKit service and falls back to
  `/tmp/asusd-mock.json` when the service or ACPI methods are unavailable.
- **Kernel driver.** `kext/AsusWMI.kext` implements the whitelisted WMI
  transport over ACPI (`WMNB`/`IANE`) and the scalar `IOUserClient` selectors
  `0..=6`. On PureDarwin it uses the uACPI API exported by
  `PDACPIPlatform.kext`. See [docs/PUREDARWIN_KEXT.md](docs/PUREDARWIN_KEXT.md).
- **IOKit HID.** `rog-platform::hid_raw` uses `IOHIDDevice` for ASUS VID
  `0x0b05` and PIDs `0x1866`, `0x19b6`, `0x1854`, `0x1869`, `0x1862`, with an
  `IOServiceOpen` + `IOConnectCallMethod(13)` fallback. Missing hardware logs a
  warning and never panics.
- **DMI without sysfs.** `dmi-id` uses `sysctlbyname`/`ioreg` instead of
  `/sys/class/dmi/id/*`. Set `ROG_MOCK_BOARD` for deterministic tests.
- **launchd service.** `asusd/launchd/org.asuslinux.asusd.plist` is the
  launchd job (socket `/var/run/asusd.sock`, config `/usr/local/etc/asusd`,
  log `/var/log/asusd.log`).

## Supported controls and CLI

### Hardware surface

Whitelisted controls on Darwin:

- **Battery charge limit:** WMI DevID `0x00120057`, range `40..=100`.
- **Platform profiles:** `Quiet`, `Balanced`, `Performance` via DevIDs
  `0x00120075` / `0x00110019` when the kext provides them; otherwise mock.
- **Sensors:** CPU temperature, fan RPM, MUX state and backlight values via
  read-only selector `5`; no fan-control writes. CPU temperature also feeds
  `rog_platform::cpu::get_cpu_temp()`, and CPU model/frequency/RAM usage use
  `sysctlbyname`/`vm_stat`.
- **Battery status and AC state:** `ioreg` `AppleSmartBattery` with mock
  fallback; a background monitor applies the saved AC/battery profile on power
  source changes.
- **Keyboard backlight:** WMI selector `6` (`0..=3`) with mock fallback;
  `asusctl leds get/set/next/prev` uses it.
- **Aura lighting:** the daemon builds `0x5d 0xb3`/`0x5d 0xbd` reports and
  writes them via IOKit HID (`USE`/`APPLY` packets included), persists the last
  effect, and falls back to in-memory mock state when no HID device exists.
- **Hotkeys:** kext queue is exposed through the `hotkey_pop` IPC method.

Explicitly not implemented on Darwin: EC port access, fan control/fan curves,
AniMe Matrix, Slash LED bar, SCSI LEDs, XG Mobile LEDs, firmware/armoury
attributes, GPU MUX toggling/set, one-shot full charge, and real-hardware
kext loading without the boot-KC workaround. Real HID/Aura and kext behaviour
on actual ASUS hardware is not yet verified; see [TODO.md](TODO.md).

### `asusctl` commands on Darwin

| Command | Status | Notes |
| --- | --- | --- |
| `asusctl info` | Works | Version, board, backend, profile, battery state |
| `asusctl profile list/get/set/next` | Works | WMI through `AsusWMI.kext`; mock fallback when absent |
| `asusctl profile ac/battery/tuning` | Works | Stored in config; tuning is best-effort |
| `asusctl battery info/limit/oneshot` | Works | Limit validated `40..=100`; mock or WMI |
| `asusctl aura effect/next/prev/power` | Works | IPC/mock state; HID attempted when present |
| `asusctl brightness` | Works | Daemon-side mock brightness |
| `asusctl fan-curve`, `anime`, `slash`, `scsi`, `armoury`, `backlight`, `xgmled` | Unsupported | Prints a clear unsupported message and exits cleanly |

## Architecture

```text
asusctl (Darwin CLI)
   |  JSON over /var/run/asusd.sock (rog-ipc)
   v
asusd (Darwin daemon)
   |-- config (RON, /usr/local/etc/asusd)
   |-- PlatformBackend
   |     |-- DarwinBackend ---> AsusWMI.kext / IOKit HID
   |     `-- MockBackend -----> /tmp/asusd-mock.json (fallback)
   `-- ioreg AppleSmartBattery (battery status)
```

| Path | Purpose |
| --- | --- |
| `asusd/src/darwin.rs` | Darwin IPC daemon, config, signals, mock state |
| `asusctl/src/darwin_main.rs` | Darwin CLI mapped onto `rog-ipc` |
| `rog-ipc/` | JSON Unix-socket client/server (`ASUSD_SOCKET`) |
| `rog-platform/src/backend.rs` | `PlatformBackend`, `DarwinBackend`, `LinuxBackend`, mock |
| `rog-platform/src/hid_raw.rs` | Linux hidraw + Darwin IOKit `IOHIDDevice` |
| `dmi-id/` | Linux sysfs + Darwin sysctl/ioreg |
| `config-traits/` | Config paths with non-panicking fallbacks |
| `asusd/launchd/` | launchd job for `asusd` |
| `kext/` | `AsusWMI.kext` source, `Info.plist`, build, SSDT test fixture |
| `docs/PUREDARWIN.md` | Port notes and test details |
| `docs/PUREDARWIN_KEXT.md` | Kext build, install and QEMU boot-KC test guide |
| `TODO_PORT.md` | Granular port progress checklist |
| `TODO_KEXT.md` | 60-point plan for the `AsusWMI.kext` driver |

## Configuration and IPC

| Variable | Default | Purpose |
| --- | --- | --- |
| `ASUSD_SOCKET` | `/var/run/asusd.sock` | Unix socket used by `asusd` and `asusctl` |
| `ASUSD_CONFIG_DIR` | `/usr/local/etc/asusd` | Config directory override |
| `ASUSD_HID_DRY_RUN` | unset | Log HID reports instead of sending them |
| `ROG_MOCK_BOARD` | unset | Override DMI board/product name for tests |
| `RUST_LOG` | `info` | Daemon log filter |

Config is loaded from `/usr/local/etc/asusd`, then
`/Library/Application Support/asusd`, with a temp fallback; `asusd` saves
`asusd.ron` back to the selected directory.

IPC messages are one JSON object per line:

```json
{"id":1,"method":"ping","params":null}
{"id":1,"ok":true,"result":"6.5.0","error":null}
```

## Building

Requirements: Rust stable toolchain, Cargo, the `x86_64-apple-darwin` target,
and `rust-lld` (or a compatible Mach-O linker). The checked-in
`.cargo/config.toml` uses the cross-compile layout with SDK stubs under
`/tmp/apple-sdk/System/Library/Frameworks`; adjust it for your SDK path.

```sh
export PATH="$HOME/.cargo/bin:$PATH"
rustup target add x86_64-apple-darwin --toolchain stable
RUSTUP_TOOLCHAIN=stable-x86_64-unknown-linux-gnu \
  cargo build --release --target x86_64-apple-darwin -p asusd -p asusctl
```

Outputs:

```text
target/x86_64-apple-darwin/release/asusd
target/x86_64-apple-darwin/release/asusctl
```

Useful checks:

```sh
cargo test -p rog_ipc
cargo check --target x86_64-apple-darwin \
  -p dmi_id -p rog_aura -p rog_anime -p rog_slash -p rog_profiles \
  -p rog_platform -p asusd -p asusctl
```

## Running on PureDarwin

Copy `asusd` and `asusctl` to the guest and start the daemon:

```sh
export ASUSD_SOCKET=/tmp/asusd.sock
export ASUSD_CONFIG_DIR=/tmp/asusd-config
export RUST_LOG=info
./asusd &
./asusctl info
```

Common smoke commands:

```sh
./asusctl profile list
./asusctl profile get
./asusctl profile set performance
./asusctl battery info
./asusctl battery limit 80
./asusctl aura effect static -c ff0000
```

On a real system install to `/usr/local/bin` and load the launchd job:

```sh
install -m 755 asusd asusctl /usr/local/bin/
install -m 644 asusd/launchd/org.asuslinux.asusd.plist /Library/LaunchDaemons/
chown root:wheel /Library/LaunchDaemons/org.asuslinux.asusd.plist
launchctl load -w /Library/LaunchDaemons/org.asuslinux.asusd.plist
```

Check logs and stop the service:

```sh
tail -f /var/log/asusd.log
launchctl unload -w /Library/LaunchDaemons/org.asuslinux.asusd.plist
```

## Testing

- Local QEMU PureDarwin harness (`test_qemu.sh`, git-ignored) boots
  `/tmp/puredarwin-test.img`, serves binaries over HTTP at `10.0.2.2:8080`,
  runs `asusd` in mock mode and drives `asusctl`; report is written to
  `/tmp/opencode/qemu_report.txt`.
- Host-side `cargo check --target x86_64-apple-darwin` covers the Darwin
  crates; `cargo test -p rog_ipc` covers IPC framing.
- Kext build/tests: `cd kext && make bundle check test` validates the
  `MH_KEXT_BUNDLE` output, plist and DevID/range checks.
- QEMU kext end-to-end harness embeds `AsusWMI.kext` in the boot kernel
  collection, boots with `kext/acpi/asuswmi-test.aml`, and checks
  `ioreg`, `IOLog`, `asusctl info/profile/battery`, and negative cases. See
  [docs/PUREDARWIN_KEXT.md](docs/PUREDARWIN_KEXT.md).
- Linux `cargo check` needs `libudev` development files on the host.

## Troubleshooting

- **Backend shows `mock`:** expected without AC/SSDT or `AsusWMI.kext`; missing
  service logs a warning and mock state is used.
- **`pdkext load` returns `0xdc008004`:** the image's `pdkext` lacks the
  kext-collection entitlement; use a signed/entitled loader or boot-KC
  embedding as described in [docs/PUREDARWIN_KEXT.md](docs/PUREDARWIN_KEXT.md).
- **`asusctl` cannot connect:** ensure `asusd` is running with the same
  `ASUSD_SOCKET` value and the socket is writable.
- **Config not saved:** check permissions on `ASUSD_CONFIG_DIR`; daemon falls
  back to a temporary directory if the preferred paths are unavailable.
- **Aura reports no device:** QEMU has no ASUS HID hardware; use
  `ASUSD_HID_DRY_RUN=1` to inspect reports without a device.
- **Linux host check fails on `libudev`:** install `libudev` development
  packages or cross-check only Darwin targets.

## Upstream and license

Based on [OpenGamingCollective/asusctl](https://github.com/OpenGamingCollective/asusctl).
Licensed under the [Mozilla Public License 2.0 (MPL-2.0)](LICENSE).

ASUS and ROG are registered trademarks of ASUSTeK Computer Inc. References are
used only for hardware identification.
