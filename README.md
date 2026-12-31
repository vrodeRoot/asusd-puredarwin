# asusctl for PureDarwin (XNU x86_64)

[![License: MPL 2.0](https://img.shields.io/badge/license-MPL--2.0-blue.svg)](LICENSE)
[![Platform: PureDarwin x86_64](https://img.shields.io/badge/platform-PureDarwin%20x86__64-lightgrey.svg)](docs/PUREDARWIN.md)
[![Language: Rust](https://img.shields.io/badge/language-Rust-orange.svg)](https://www.rust-lang.org/)
[![Kext: AsusWMI](https://img.shields.io/badge/kext-AsusWMI-success.svg)](docs/PUREDARWIN_KEXT.md)

[English](README.md) | [Русский](README.ru.md)

## About the project

PureDarwin port of
[`OpenGamingCollective/asusctl`](https://github.com/OpenGamingCollective/asusctl).
Linux code is preserved; Darwin gets a non-GUI `asusd`/`asusctl` stack, the
`AsusWMI.kext` IOKit driver, and an optional `PDBacklight.kext` module for the
internal display backlight. `asusd` logs a warning and falls back to mock mode
when no hardware or kext is available.

> **Status:** implemented and tested in QEMU with an ACPI SSDT and on a real
> ASUS laptop (Ryzen 7 4800H, Aura HID `0b05:1866`). Verified on hardware:
> Aura static/rainbow effects, keyboard brightness, profiles, battery and
> charge limit, CPU temperature, fan RPM, GPU-mode reads and `dgpu_disable`
> writes. Two-colour Aura `breathe` shows colour1 only on this laptop.
> Full PureDarwin images load `AsusWMI.kext` from an auxiliary kernel
> collection through the signed `/usr/sbin/pdkext`; minimal images reject
> dynamic loads (`0xdc008004`) and embed the kext in the boot collection.

> [!WARNING]
> This port, its kexts, and its documentation were written with AI assistance.
> Review the source, install only trusted release assets, and test on real
> hardware before relying on them. Kexts run with kernel privileges, and
> `_BCM`/WMI writes can change hardware state.

**Docs:** [TODO.md](TODO.md) · [Port notes](docs/PUREDARWIN.md) · [Kext guide](docs/PUREDARWIN_KEXT.md)

## Table of Contents

- [About the project](#about-the-project)
- [Real hardware verification](#real-hardware-verification)
- [Quick start](#quick-start)
- [Optional internal-display backlight module](#optional-internal-display-backlight-module)
- [Supported controls](#supported-controls)
- [Architecture](#architecture)
- [Configuration and IPC](#configuration-and-ipc)
- [Testing](#testing)
- [Troubleshooting](#troubleshooting)
- [Uninstall](#uninstall)
- [Upstream and license](#upstream-and-license)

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
| Kext reload | `pdkext_unload` + `pdkext load` verified in QEMU on the full image; not checked on hardware |
| Not checked | Hotkey events |

`scripts/hid_diag.sh` writes a hardware diagnostic report to
`/var/log/asusctl-hid-diag.txt`.

## Quick start

> [!CAUTION]
> `install.sh` modifies `/usr/local/bin`, `/System/Library/Extensions`, and
> `/Library/LaunchDaemons`, and loads `AsusWMI.kext` and a root launchd job.
> Do not pipe an unverified script directly into `sudo sh`. Download and
> inspect `install.sh` first, prefer a pinned release, and keep a backup of
> `/usr/local/etc/asusd` and your current kext collection.

### Install from a GitHub release

`install.sh` targets PureDarwin (Darwin), requires root, and defaults to the
latest release. It installs `asusd`/`asusctl`, optionally installs
`AsusWMI.kext`, and optionally creates and loads
`/Library/LaunchDaemons/org.asuslinux.asusd.plist`.

```sh
curl -fsSL -o install.sh \
  https://raw.githubusercontent.com/vrodeRoot/asusd-puredarwin/puredarwin-port/scripts/install.sh
less install.sh
sudo VERSION=puredarwin-port-v0.4.0 sh install.sh
```

Supported environment variables (matching `scripts/install.sh`):

| Variable | Default | Purpose |
| --- | --- | --- |
| `VERSION` | `latest` | Release tag, or `latest` for the latest release |
| `PREFIX` | `/usr/local/bin` | Install directory for `asusd` and `asusctl` |
| `EXT_DIR` | `/System/Library/Extensions` | Directory for `AsusWMI.kext` |
| `PLIST_DIR` | `/Library/LaunchDaemons` | Directory for `org.asuslinux.asusd.plist` |
| `SKIP_KEXT=1` | unset | Do not download or install `AsusWMI.kext` |
| `SKIP_SERVICE=1` | unset | Do not install or load the launchd job |

`PREFIX` controls where the binaries are installed; the launchd plist
generated by `install.sh` still points to `/usr/local/bin/asusd`.

After installation, check the daemon:

```sh
/usr/local/bin/asusctl info
```

On the minimal PureDarwin image, `pdkext load` fails with `0xdc008004`
because the loader lacks the kext-collection entitlement; the installer warns
and leaves the kext installed. Embed `AsusWMI.kext` in the boot kernel
collection there. On full images the signed `pdkext` loads the kext from an
auxiliary kernel collection (`0xdc008006` means it is not in the loaded
collection); rebuild the Aux KC and reboot. See
[docs/PUREDARWIN_KEXT.md](docs/PUREDARWIN_KEXT.md).

### Build from Linux

```sh
export PATH="$HOME/.cargo/bin:$PATH"
rustup target add x86_64-apple-darwin --toolchain stable
RUSTUP_TOOLCHAIN=stable-x86_64-unknown-linux-gnu \
  cargo build --release --target x86_64-apple-darwin -p asusd -p asusctl
```

Outputs: `target/x86_64-apple-darwin/release/asusd` and `asusctl`.

### Run without installing

```sh
export ASUSD_SOCKET=/tmp/asusd.sock
export ASUSD_CONFIG_DIR=/tmp/asusd-config
export RUST_LOG=info
./asusd &
./asusctl info
./asusctl profile set performance
./asusctl battery limit 80
```

### Manual install on PureDarwin

```sh
sudo install -m 755 asusd asusctl /usr/local/bin/
sudo install -m 644 asusd/launchd/org.asuslinux.asusd.plist /Library/LaunchDaemons/
sudo chown root:wheel /Library/LaunchDaemons/org.asuslinux.asusd.plist
sudo launchctl load -w /Library/LaunchDaemons/org.asuslinux.asusd.plist
# Optional, if you built AsusWMI.kext:
sudo cp -R kext/AsusWMI.kext /System/Library/Extensions/
sudo chown -R root:wheel /System/Library/Extensions/AsusWMI.kext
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

> [!WARNING]
> `PDBacklight.kext` writes ACPI `_BCM` under root. Load it only on hardware
> with `_BCL`/`_BCM`/`_BQC`, test from a local console, and keep a way to
> reboot or recover if firmware behaves unexpectedly.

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
Mobile LEDs, TDP/PPT, and direct `.kext` bundle loading on PureDarwin (kexts
load only through boot or auxiliary kernel collections).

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
See [docs/PUREDARWIN.md](docs/PUREDARWIN.md) for QEMU details.

## Troubleshooting

- **Backend is `mock`:** no `AsusWMI` service or ACPI device; expected in QEMU
  without SSDT. `asusd` logs a warning and never panics.
- **`pdkext load` fails with `0xdc008004`:** `pdkext` or the helper lacks the
  kext-collection entitlement (minimal image); use a signed loader/helper or
  boot-KC embedding.
- **`pdkext load` fails with `0xdc008006`:** the bundle ID is not in the loaded
  boot or Aux KC; add `AsusWMI.kext` to
  `/Library/KernelCollections/AuxiliaryKernelExtensions.kc` and reboot.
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

## Uninstall

> [!WARNING]
> Uninstalling removes system binaries, the launchd job, and the kext. Back up
> `/usr/local/etc/asusd` and any custom configuration first. If you used
> custom `PREFIX`, `EXT_DIR`, or `PLIST_DIR` values with `install.sh`, adjust
> the paths below. A kext in the boot or auxiliary kernel collection stays in
> the loaded collection until unloaded or rebuilt/rebooted; deleting the
> `.kext` directory alone does not unload it.

Stop and remove the daemon and binaries:

```sh
sudo launchctl unload -w /Library/LaunchDaemons/org.asuslinux.asusd.plist 2>/dev/null || true
sudo rm -f /Library/LaunchDaemons/org.asuslinux.asusd.plist
sudo rm -f /usr/local/bin/asusd /usr/local/bin/asusctl
```

Unload and remove `AsusWMI.kext` (PureDarwin has no `kextunload` or
`pdkext unload`; `pdkext_unload` is the entitled helper from
[docs/PUREDARWIN_KEXT.md](docs/PUREDARWIN_KEXT.md), optional and installed
only if present in the release archive):

```sh
sudo /usr/local/sbin/pdkext_unload org.asuslinux.AsusWMI 2>/dev/null || true
sudo rm -rf /System/Library/Extensions/AsusWMI.kext
```

Also remove `org.asuslinux.AsusWMI` from `/etc/pdkext.load`, rebuild the
auxiliary kernel collection if applicable, and reboot.

Optional `PDBacklight.kext` module and its CLI:

```sh
sudo /usr/local/sbin/pdkext_unload org.asuslinux.PDBacklight 2>/dev/null || true
sudo rm -rf /System/Library/Extensions/PDBacklight.kext
sudo rm -f /usr/bin/pd-brightness
```

Remove `org.asuslinux.PDBacklight` from `/etc/pdkext.load` and rebuild the
kernel collection if it was embedded there.

Optional configuration and logs (delete only if no longer needed):

```sh
sudo rm -rf /usr/local/etc/asusd /var/log/asusd.log
```

## Upstream and license

Based on [OpenGamingCollective/asusctl](https://github.com/OpenGamingCollective/asusctl).
Licensed under [MPL-2.0](LICENSE).

ASUS and ROG are trademarks of ASUSTeK Computer Inc.; names are used only for
hardware identification.
