# asusctl for PureDarwin (XNU x86_64)

[![License: MPL 2.0](https://img.shields.io/badge/license-MPL--2.0-blue.svg)](LICENSE)
[![Platform: PureDarwin x86_64](https://img.shields.io/badge/platform-PureDarwin%20x86__64-lightgrey.svg)](docs/PUREDARWIN.md)
[![Language: Rust](https://img.shields.io/badge/language-Rust-orange.svg)](https://www.rust-lang.org/)
[![Kext: AsusWMI](https://img.shields.io/badge/kext-AsusWMI-success.svg)](docs/PUREDARWIN_KEXT.md)

[English](README.md) | [Русский](README.ru.md)

PureDarwin port of [`OpenGamingCollective/asusctl`](https://github.com/OpenGamingCollective/asusctl).
Linux code is preserved; Darwin gets a non-GUI `asusd`/`asusctl` stack and the
`AsusWMI.kext` IOKit driver.

> **Status:** implemented and tested in QEMU with an ACPI SSDT and on a real
> ASUS laptop (Ryzen 7 4800H, Aura HID `0b05:1866`). Verified on hardware:
> Aura static/rainbow effects, keyboard brightness, profiles, battery and
> charge limit, CPU temperature, fan RPM, GPU-mode reads and `dgpu_disable`
> writes. Two-colour Aura `breathe` shows colour1 only on this laptop.
> Dynamic `pdkext load` fails in the minimal image (`0xdc008004` entitlement);
> the test image embeds the kext in the boot kernel collection.

> [!NOTE]
> This port and its documentation were written with AI assistance. Review and
> test changes on real hardware.

**Docs:** [TODO.md](TODO.md) · [Port notes](docs/PUREDARWIN.md) · [Kext guide](docs/PUREDARWIN_KEXT.md)

## Real hardware verification

ASUS Ryzen 7 4800H laptop (2026-12-31), boot-KC image with `AsusWMI.kext`:

| Feature | Result |
| --- | --- |
| Boot, launchd, IPC | `org.asuslinux.asusd` starts; `asusctl info` works |
| `AsusWMI.kext` | `ioreg` shows `AsusWMI` and `AsusWMIUserClient`; ACPI `INIT`/`DSTS` respond |
| Aura lighting | Static colour and rainbow-cycle work; two-colour `breathe` shows colour1 only |
| Keyboard brightness | `leds set low/high`, `leds get` changes `2` → `3` via HID report `5a ba c5 c4 <level>` |
| Profiles | Quiet / Balanced / Performance via WMI `0x00120075` |
| Battery and charge limit | Charged status via `PDACPIBattery`; limit 80/100 via WMI `0x00120057` |
| Sensors | CPU 47–62 °C (`0x00120094`); middle fan 0–3000 RPM (`0x00110014`) |
| GPU mode | `Optimus`/MUX `0`; `dgpu_disable` 0↔1 succeeds with the 60 s IPC timeout; reboot effect not checked |
| Not present | GPU temperature `0x00120097`, `egpu_connected` |
| Not checked | Hotkey events; `kextunload`/reload |

`scripts/hid_diag.sh` writes a hardware diagnostic report to
`/var/log/asusctl-hid-diag.txt`.

## Quick start

Install from a GitHub release on PureDarwin:

```sh
curl -fsSL https://raw.githubusercontent.com/vrodeRoot/asusd-puredarwin/puredarwin-port/scripts/install.sh | sudo sh
```

Set `VERSION=puredarwin-port-v0.4.0` to select a release, or `SKIP_KEXT=1` /
`SKIP_SERVICE=1` to skip steps.

Build from Linux:

```sh
export PATH="$HOME/.cargo/bin:$PATH"
rustup target add x86_64-apple-darwin --toolchain stable
RUSTUP_TOOLCHAIN=stable-x86_64-unknown-linux-gnu \
  cargo build --release --target x86_64-apple-darwin -p asusd -p asusctl
```

Outputs: `target/x86_64-apple-darwin/release/asusd` and `asusctl`.

Run without installing:

```sh
export ASUSD_SOCKET=/tmp/asusd.sock
export ASUSD_CONFIG_DIR=/tmp/asusd-config
export RUST_LOG=info
./asusd &
./asusctl info
./asusctl profile set performance
./asusctl battery limit 80
```

Install on PureDarwin manually:

```sh
install -m 755 asusd asusctl /usr/local/bin/
install -m 644 asusd/launchd/org.asuslinux.asusd.plist /Library/LaunchDaemons/
chown root:wheel /Library/LaunchDaemons/org.asuslinux.asusd.plist
launchctl load -w /Library/LaunchDaemons/org.asuslinux.asusd.plist
```

## Optional internal-display backlight module

Internal display backlight via ACPI (`_BCL`/`_BQC`/`_BCM`) is a separate
optional module in `extras/backlight/`. The default build and install do not
touch it, and `asusd`, `asusctl`, and `AsusWMI.kext` are unchanged.

- `PDBacklight.kext` — `IOService` driver and minimal `PDBacklightUserClient`;
  does not use `AppleBacklightDisplay`.
- `pd-brightness` — CLI with `get`, `set <0-100>`, `up`, `down` (step 10%).
- Matches `IOACPIPlatformDevice` (`LCD`, `LCD0`, `PNLF`, generic ACPI) and
  falls back to the uACPI namespace on PureDarwin (`PDACPIPlatformExpert`).
- `_BCL` AC/battery and supported levels are merged, sorted, and deduplicated;
  user space maps percentages `0..100` to the nearest supported raw level.
- Requires `_BCL`/`_BCM`/`_BQC`; missing methods make the driver refuse cleanly
  with no panic or service registration.
- `GetInfo` is allowed without privileges; `SetPercent` requires root.

```sh
make extra-backlight               # build kext and pd-brightness
make -C extras/backlight test      # host-side brightness level tests
sudo make install-extra-backlight  # install kext and /usr/bin/pd-brightness
```

Details, `kextload`/`pdkext load`, and `ioreg` verification:
[extras/backlight/README.md](extras/backlight/README.md).

## Supported controls

- **Charge limit:** WMI `0x00120057`, range `40..=100`.
- **Profiles:** Quiet, Balanced, Performance via WMI `0x00120075` / `0x00110019`.
- **Sensors:** read-only selector `5` for CPU/GPU temperature, fan RPM, MUX
  and brightness. Absent devices are filtered by the DSTS presence bit. No fan
  control writes.
- **Battery/AC:** IORegistry (`AppleSmartBattery`, `PDACPIBattery`,
  `IOPMPowerSource`), with `ioreg` and mock fallback.
- **Brightness:** Aura HID feature report `5a ba c5 c4 <level>`; otherwise WMI
  selector `6` or mock.
- **GPU/armoury:** `dgpu_disable`, `gpu_mux_mode` via WMI selector `7`;
  `egpu_connected` read-only. TDP/PPT and `charge_mode` are not exposed.
- **Aura:** `0x5d 0xb3`/`0x5d 0xbd` reports with `SET`/`APPLY`; persisted in
  config; mock fallback when no HID device exists.
- **Hotkeys:** kext `IOSharedDataQueue` push with `hotkey_pop` polling fallback.
- **One-shot charge:** sets 100% and saves the previous limit.

Not implemented: EC port access, fan control/curves, AniMe, Slash, SCSI/XG
Mobile LEDs, TDP/PPT, and normal kext loading without boot-KC embedding.

### `asusctl` commands

| Command | Status |
| --- | --- |
| `info` | Works |
| `profile list/get/set/next/ac/battery/tuning` | Works; WMI or config, mock fallback |
| `battery info/limit/oneshot` | Works; limit checked `40..=100` |
| `armoury list/get/set` | Works; GPU changes need reboot |
| `aura effect/next/prev/power` | Works; two-colour `breathe` shows colour1 only on `0b05:1866` |
| `brightness` | Works; HID, WMI or mock |
| `fan-curve`, `anime`, `slash`, `scsi`, `backlight`, `xgmled` | Clear unsupported message |

## Architecture

```text
asusctl --- JSON / Unix socket (rog-ipc) ---> asusd
                                              |-- config (RON)
                                              |-- DarwinBackend -> AsusWMI.kext / IOKit HID
                                              `-- MockBackend -> /tmp/asusd-mock.json
```

| Path | Purpose |
| --- | --- |
| `asusd/src/darwin.rs`, `asusctl/src/darwin_main.rs` | Darwin daemon and CLI |
| `rog-ipc/` | JSON Unix-socket transport (`/var/run/asusd.sock`) |
| `rog-platform/src/backend.rs` | `PlatformBackend`, `DarwinBackend`, mock fallback |
| `rog-platform/src/hid_raw.rs` | Linux hidraw and Darwin `IOHIDDevice` + user-client fallback |
| `dmi-id/` | Linux sysfs and Darwin `sysctl`/`ioreg` |
| `kext/` | `AsusWMI.kext` source, build files, test SSDT |
| `extras/backlight/` | Optional `PDBacklight.kext` and `pd-brightness` module |
| `docs/PUREDARWIN.md`, `docs/PUREDARWIN_KEXT.md` | Port notes and kext guide |

## Configuration and IPC

| Variable | Default | Purpose |
| --- | --- | --- |
| `ASUSD_SOCKET` | `/var/run/asusd.sock` | Daemon/client socket |
| `ASUSD_CONFIG_DIR` | `/usr/local/etc/asusd` | Config directory |
| `ASUSD_HID_DRY_RUN` | unset | Log HID reports instead of sending |
| `ROG_MOCK_BOARD` | unset | Override DMI board name for tests |
| `RUST_LOG` | `info` | Log filter |

IPC is one JSON object per line:

```json
{"id":1,"method":"ping","params":null}
{"id":1,"ok":true,"result":"6.5.0","error":null}
```

## Testing

```sh
cargo test -p rog_ipc
cargo check --target x86_64-apple-darwin \
  -p dmi_id -p rog_aura -p rog_anime -p rog_slash -p rog_profiles \
  -p rog_platform -p asusd -p asusctl
cd kext && make bundle check test
make extra-backlight && make -C extras/backlight test
```

Linux host checks need `libudev` development files. QEMU kext end-to-end
testing is described in [docs/PUREDARWIN_KEXT.md](docs/PUREDARWIN_KEXT.md).
See [docs/PUREDARWIN.md](docs/PUREDARWIN.md) for QEMU details. The repository
git hooks run `cargo fmt --check` and a workspace build; if `libudev.pc` is
missing or pre-existing files fail `rustfmt`, use `--no-verify` on local
`git commit`/`git push`.

## Troubleshooting

- **Backend is `mock`:** no `AsusWMI` service or ACPI device; expected in QEMU
  without SSDT. `asusd` logs a warning and never panics.
- **`pdkext load` fails with `0xdc008004`:** `pdkext` lacks the kext-collection
  entitlement; use a signed loader or boot-KC embedding.
- **`asusctl` cannot connect:** check that `asusd` uses the same `ASUSD_SOCKET`
  and the socket is writable.
- **Config is not saved:** check permissions on `ASUSD_CONFIG_DIR`; a temp
  directory is used as fallback.
- **Aura or brightness does not change:** run `scripts/hid_diag.sh` and check
  `/var/log/asusctl-hid-diag.txt`. Use `ASUSD_HID_DRY_RUN=1` to inspect reports.
- **`pd-brightness` cannot find `PDBacklight` or returns permission error:**
  check `ioreg` and `dmesg` as described in
  [extras/backlight/README.md](extras/backlight/README.md); `set`/`up`/`down`
  require root, and a QEMU machine without `_BCL`/`_BCM`/`_BQC` will not load
  the driver.

## Upstream and license

Based on [OpenGamingCollective/asusctl](https://github.com/OpenGamingCollective/asusctl).
Licensed under [MPL-2.0](LICENSE).

ASUS and ROG are trademarks of ASUSTeK Computer Inc.; names are used only for
hardware identification.
