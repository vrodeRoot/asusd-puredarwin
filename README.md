# asusctl for PureDarwin (XNU x86_64)

[English](README.md) | [Русский](README.ru.md)

PureDarwin port of [`OpenGamingCollective/asusctl`](https://github.com/OpenGamingCollective/asusctl).
This fork keeps the Linux implementation intact and adds a non-GUI Darwin
userspace stack for `asusd` and `asusctl`.

> **Status:** the userspace port and `AsusWMI.kext` IOKit driver are implemented
> and verified together in QEMU PureDarwin with a test ACPI SSDT. On a real
> ASUS laptop (Ryzen 7 4800H, Aura HID `0b05:1866`) the boot-KC image loads the
> kext, and Aura lighting, keyboard backlight brightness, platform profiles,
> battery status, charge limit, CPU temperature, fan RPM and GPU-mode reads are
> confirmed working. The GPU-mode write needs a recheck after the IPC timeout
> fix; see [Real hardware verification](#real-hardware-verification). Dynamic
> `pdkext load` is blocked in the minimal image (`0xdc008004` entitlement), so
> the kext is embedded in the boot kernel collection; normal loading still
> needs signing/entitlement.

> [!NOTE]
> This PureDarwin port and its documentation were written with the help of AI
> (AI-assisted development). All changes still require human review and testing
> on real hardware.

**Progress checklist:** [TODO_PORT.md](TODO_PORT.md) · **Kext plan:** [TODO_KEXT.md](TODO_KEXT.md) · **Remaining work:** [TODO.md](TODO.md) · **Port notes:** [docs/PUREDARWIN.md](docs/PUREDARWIN.md) · **Kext guide:** [docs/PUREDARWIN_KEXT.md](docs/PUREDARWIN_KEXT.md)

## Contents

- [Project status](#project-status)
- [Real hardware verification](#real-hardware-verification)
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
| IOKit HID (`hid_raw`) | Done (real hardware) | `IOHIDDevice`, plus `IOServiceOpen` + `IOConnectCallMethod(1/13)` fallback; Aura works on ASUS `0b05:1866` |
| `AsusWMI.kext` | Done (QEMU + hardware) | ACPI/uACPI WMI `IOService` + `IOUserClient`; verified with SSDT in QEMU and bound on a real ASUS laptop via boot-KC |
| Linux paths | Preserved | Gated with `#[cfg(target_os = "linux")]` |
| GUI / simulators | Excluded | `rog-control-center`, `simulators`, Linux service helpers |

## Real hardware verification

Checked on 2026-12-30 and 2026-12-31 on a real ASUS laptop (Ryzen 7 4800H,
Aura HID `0b05:1866`) booted from the hardware image with `AsusWMI.kext`
embedded in the boot kernel collection.

| Feature | Result | Notes |
| --- | --- | --- |
| Boot + launchd service | Verified | `org.asuslinux.asusd` starts, `/var/run/asusd.sock` works, `asusctl info` answers |
| `AsusWMI.kext` bind | Verified | `ioreg` shows `AsusWMI` + `AsusWMIUserClient`; ACPI `INIT`/`DSTS` respond |
| Aura keyboard lighting | Verified | Static red/green and rainbow-cycle change the keyboard; HID `0b05:1866` is written through `IOHIDLibUserClient`. Two-colour `breathe` only shows colour1 on this laptop (pulses red instead of red/blue); CLI now preserves both colours and speed for diagnosis |
| Keyboard backlight brightness (`asusctl leds`) | Verified | `leds get` changed `2` to `3`; `leds set low` and `high` work through HID report `5a ba c5 c4 <level>` |
| Platform profiles (`asusctl profile`) | Verified | `profile get/set` switches between Quiet, Balanced and Performance through WMI `0x00120075` |
| Battery status and AC state | Verified | `info` shows `Battery status: Charged (100%)`; battery is found through the `PDACPIBattery` class |
| Charge limit | Verified | `battery limit 80` and `battery limit 100` write through WMI `0x00120057` |
| CPU temperature | Verified | `info` shows 47–62 °C; WMI `0x00120094` is present, with `0x00110011` as fallback |
| Fan RPM | Verified | `info` shows the middle fan changing between 0, 200 and 2400 RPM through WMI `0x00110014`; `0x00110031` is absent |
| GPU temperature | Not present on this laptop | DSTS for `0x00120097` has no presence bit, so no value is shown |
| GPU mode read (`info`, `armoury get`) | Verified | `info` shows `Optimus` / MUX `0`; `dgpu_disable = 0` is read from WMI `0x00090020`; MUX DevIDs are absent, so `gpu_mux_mode` uses the saved value |
| GPU mode write (`armoury set dgpu_disable`) | Verified | `dgpu_disable 1` and back to `0` both succeed with the 60-second IPC timeout; the CLI prints the reboot note; the effect after a reboot is not checked |
| `egpu_connected` | Not present | Read-only attribute is absent without an XG Mobile; `armoury list` hides it |
| Hotkeys | Needs check | Push notifications are enabled; key events are not tested yet |

`scripts/hid_diag.sh` collects a diagnostic report on the laptop into
`/var/log/asusctl-hid-diag.txt` (HID/USB devices, `asusd` log, `leds` and
`aura` checks). `scripts/hw_test.sh` runs the interactive hardware test and
writes `/var/log/asusctl-hw-test.txt`.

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

Install on PureDarwin from the GitHub release (binaries, `AsusWMI.kext`,
launchd job):

```sh
curl -fsSL https://raw.githubusercontent.com/vrodeRoot/asusd-puredarwin/puredarwin-port/scripts/install.sh | sudo sh
```

Set `VERSION=puredarwin-port-v0.2.0` to pick a release, `SKIP_KEXT=1` or
`SKIP_SERVICE=1` to skip those steps.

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
  `0..=7`. On PureDarwin it uses the uACPI API exported by
  `PDACPIPlatform.kext`. See [docs/PUREDARWIN_KEXT.md](docs/PUREDARWIN_KEXT.md).
- **IOKit HID.** `rog-platform::hid_raw` uses `IOHIDDevice` for ASUS VID
  `0x0b05` and PIDs `0x1866`, `0x19b6`, `0x1854`, `0x1869`, `0x1862`, with an
  `IOServiceOpen` + `IOConnectCallMethod(13)` fallback (it opens the user
  client with selector `1` first and sends the full 64-byte report including
  the report ID). Missing hardware logs a warning and never panics.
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
- **Sensors:** read-only selector `5` returns CPU temperature (WMI
  `0x00120094`, fallback `0x00110011`), GPU temperature (`0x00120097`), fan
  RPM (`0x00110013`/`0x00110014`) and GPU MUX/DGPU state. Every read requires
  the DSTS presence bit, so absent devices do not return fake values. No
  fan-control writes. CPU temperature also feeds
  `rog_platform::cpu::get_cpu_temp()`, and CPU model/frequency/RAM usage use
  `sysctlbyname`/`vm_stat`.
- **Battery status and AC state:** direct IORegistry lookup for
  `AppleSmartBattery`, `PDACPIBattery` and `IOPMPowerSource`, with `ioreg`
  fallback for the same classes and mock fallback; a background monitor
  applies the saved AC/battery profile on power source changes.
- **Keyboard backlight:** on Aura HID `0b05:1866` the daemon sends feature
  report `5a ba c5 c4 <level>` and saves the level; WMI selector `6` (`0..=3`)
  and mock fallback are used otherwise. `asusctl leds get/set/next/prev` uses
  it.
- **GPU mode / armoury:** `dgpu_disable` (`0x00090020`) and `gpu_mux_mode`
  (`0x00090016`/`0x00090026`) via selector `7` (`SetDev`), with
  `egpu_connected` read-only; `asusctl armoury list/get/set` uses them. When
  the MUX DevIDs are absent, `gpu_mux_mode` falls back to the saved value.
  TDP/PPT and `charge_mode` have no portable Darwin DevID and are not listed. Long
  firmware writes can take more than 10 seconds; the IPC client waits up to 60
  seconds for a reply.
- **One-shot full charge:** sets the limit to 100% and saves the previous
  limit in config.
- **Aura lighting:** the daemon builds `0x5d 0xb3`/`0x5d 0xbd` reports and
  writes them via IOKit HID (`USE`/`APPLY` packets included), persists the last
  effect, and falls back to in-memory mock state when no HID device exists.
  Static colour was verified on a real ASUS laptop with HID `0b05:1866`.
- **Hotkeys:** the kext queues events in an `IOSharedDataQueue` and pushes a
  notification on a registered mach port; Rust maps the queue and falls back
  to `hotkey_pop` polling when no notification port is available.

Explicitly not implemented on Darwin: EC port access, fan control/fan curves,
AniMe Matrix, Slash LED bar, SCSI LEDs, XG Mobile LEDs (explicit unsupported
stubs with tests), TDP/PPT attributes, and real-hardware kext loading without
the boot-KC workaround. Real-hardware Aura lighting, keyboard backlight
brightness, profiles, battery status and charge limit, CPU temperature, fan
RPM, GPU-mode reads and `dgpu_disable` read/write are verified. The effect of
`dgpu_disable` after a reboot and hotkey push events still need checks on hardware; see
[Real hardware verification](#real-hardware-verification) and [TODO.md](TODO.md).

### `asusctl` commands on Darwin

| Command | Status | Notes |
| --- | --- | --- |
| `asusctl info` | Works | Version, board, backend, profile, battery state |
| `asusctl profile list/get/set/next` | Works | WMI through `AsusWMI.kext`; mock fallback when absent |
| `asusctl profile ac/battery/tuning` | Works | Stored in config; tuning is best-effort |
| `asusctl battery info/limit/oneshot` | Works | Limit validated `40..=100`; one-shot sets 100% and saves the base limit |
| `asusctl armoury list/get/set` | Works | `dgpu_disable`, `gpu_mux_mode` (write) and `egpu_connected` (read-only); reboot note for GPU changes |
| `asusctl aura effect/next/prev/power` | Works | Real hardware: `effect static` and `rainbow-cycle` work; two-colour `breathe` shows colour1 only; mock fallback without HID |
| `asusctl brightness` | Works | Aura HID feature report, selector `6` (WMI) or mock; keyboard backlight is verified via `leds` |
| `asusctl fan-curve`, `anime`, `slash`, `scsi`, `backlight`, `xgmled` | Unsupported | Prints a clear unsupported message and exits cleanly |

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
   `-- IORegistry AppleSmartBattery / PDACPIBattery (battery/AC status)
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
  `ASUSD_HID_DRY_RUN=1` to inspect reports without a device. On a laptop run
  `scripts/hid_diag.sh` and check `/var/log/asusctl-hid-diag.txt`.
- **Keyboard backlight (`asusctl leds`) does not change:** on Aura HID
  `0b05:1866` the daemon sends feature report `5a ba c5 c4 <level>`. If the
  level does not change, run `scripts/hid_diag.sh` and check that the HID
  device is found.
- **Linux host check fails on `libudev`:** install `libudev` development
  packages or cross-check only Darwin targets.

## Upstream and license

Based on [OpenGamingCollective/asusctl](https://github.com/OpenGamingCollective/asusctl).
Licensed under the [Mozilla Public License 2.0 (MPL-2.0)](LICENSE).

ASUS and ROG are registered trademarks of ASUSTeK Computer Inc. References are
used only for hardware identification.
