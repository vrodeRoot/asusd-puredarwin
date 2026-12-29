# asusctl for PureDarwin (XNU x86_64)

[English](README.md) | [Русский](README.ru.md)

PureDarwin port of [`OpenGamingCollective/asusctl`](https://github.com/OpenGamingCollective/asusctl).
This fork keeps the existing Linux implementation and adds a non-GUI Darwin
userspace stack for `asusd` and `asusctl`.

> **Status:** userspace port is implemented and verified in QEMU PureDarwin
> with mock fallback. The `AsusWMI.kext` IOKit driver is planned but not yet
> included; real ACPI/WMI hardware control on a physical ASUS laptop requires
> that kext.

> [!NOTE]
> This PureDarwin port and its documentation were written with the help of AI
> (AI-assisted development). All changes still require human review and testing
> on real hardware.

Port progress checklist: [TODO_PORT.md](TODO_PORT.md).

## What changed from upstream

- **No D-Bus on Darwin.** `rog-ipc` replaces `zbus`/`rog-dbus` with
  newline-delimited JSON over a Unix socket (`/var/run/asusd.sock`, override
  with `ASUSD_SOCKET`).
- **No GUI or simulators.** `rog-control-center` (GTK/Slint), `simulators`
  (SDL2), `asusd-user` and `asus-shutdown` are excluded from the workspace.
- **Linux code preserved.** Linux-only paths remain behind
  `#[cfg(target_os = "linux")]`; macOS/Darwin code uses
  `#[cfg(target_os = "macos")]`.
- **Darwin platform backend.** `rog-platform` provides `PlatformBackend` with
  `LinuxBackend`, `DarwinBackend` and file-backed `MockBackend`.
  `DarwinBackend` talks to the optional `AsusWMI` IOKit service and falls back
  to `/tmp/asusd-mock.json` when the service or ACPI methods are unavailable.
- **IOKit HID.** `rog-platform::hid_raw` uses `IOHIDDevice` for ASUS
  VID `0x0b05` and PIDs `0x1866`, `0x19b6`, `0x1854`, `0x1869`, `0x1862`,
  with an `IOServiceOpen` + `IOConnectCallMethod(13)` fallback. Missing
  hardware logs a warning and never panics.
- **DMI without sysfs.** `dmi-id` uses `sysctlbyname`/`ioreg` instead of
  `/sys/class/dmi/id/*`. Set `ROG_MOCK_BOARD` for deterministic tests.
- **launchd service.** `asusd/launchd/org.asuslinux.asusd.plist` is the
  launchd job (socket `/var/run/asusd.sock`, config `/usr/local/etc/asusd`,
  log `/var/log/asusd.log`).

## Supported controls (Darwin)

Whitelisted hardware surface only:

- **Battery charge limit:** WMI DevID `0x00120057`, range `40..=100`.
- **Platform profiles:** `Quiet`, `Balanced`, `Performance` via DevIDs
  `0x00120075` / `0x00110019` when the kext supplies them; otherwise mock.
- **Battery status:** `ioreg` `AppleSmartBattery` with mock fallback.
- **Aura lighting:** IPC state and IOKit HID write attempts; mock in QEMU.
- **Brightness:** daemon-side mock state (`0..=100`).

Explicitly not implemented on Darwin: EC port access, fan control/fan curves,
AniMe Matrix, Slash LED bar, SCSI LEDs, firmware/armoury attributes, GPU MUX
toggling. Those CLI commands print a clear unsupported message.

## Architecture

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
| `docs/PUREDARWIN.md` | Port notes and test details |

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

Config is loaded from `/usr/local/etc/asusd`, then
`/Library/Application Support/asusd`, with a temp fallback. Override with
`ASUSD_CONFIG_DIR`.

## Testing

- Local QEMU PureDarwin harness (`test_qemu.sh`, git-ignored) boots
  `/tmp/puredarwin-test.img`, serves binaries over HTTP at `10.0.2.2:8080`,
  runs `asusd` in mock mode and drives `asusctl`; report is written to
  `/tmp/opencode/qemu_report.txt`.
- Host-side `cargo check --target x86_64-apple-darwin` covers the Darwin
  crates; `cargo test -p rog_ipc` covers IPC framing.
- Linux `cargo check` needs `libudev` development files on the host.

## Upstream and license

Based on [OpenGamingCollective/asusctl](https://github.com/OpenGamingCollective/asusctl).
Architecture notes for this port are in [docs/PUREDARWIN.md](docs/PUREDARWIN.md).
Licensed under the [Mozilla Public License 2.0 (MPL-2.0)](LICENSE).

ASUS and ROG are registered trademarks of ASUSTeK Computer Inc. References are
used only for hardware identification.
