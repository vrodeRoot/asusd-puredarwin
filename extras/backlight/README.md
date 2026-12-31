# Optional internal display backlight module

`extras/backlight/` is an optional add-on for ACPI backlight control. It is
not built or installed by the main `asusctl` build and does not change
`asusd`, `asusctl`, or `AsusWMI.kext`.

It contains:

- `kext/` — `PDBacklight.kext`, an `IOService` driver and minimal
  `PDBacklightUserClient`. It does not use `AppleBacklightDisplay`.
- `cli/` — `pd-brightness`, a small IOKit client.
- `Makefile` — builds both pieces; `make test` runs the host-side level tests.

## How it works

The driver matches an `IOACPIPlatformDevice` that exposes `_BCL`, `_BCM`, and
`_BQC` (personalities for `LCD`, `LCD0`, `PNLF`, plus a method-checked generic
ACPI personality). On PureDarwin, where `PDACPIPlatformExpert` does not publish
`IOACPIPlatformDevice` nodes, it also scans the uACPI namespace for a device
with those three methods, preferring `LCD`/`LCD0`/`PNLF`.

- `_BCL` supplies the AC/battery levels and supported raw brightness levels.
  The driver merges all of them, removes duplicates, sorts them, and uses the
  smallest and largest entries as the minimum and maximum.
- `_BQC` reads the current raw level.
- `_BCM` writes the raw level selected from `_BCL`.
- User space and `pd-brightness` use percentages `0..100`; the driver maps a
  percentage to the nearest supported `_BCL` level.

If no device with `_BCL`/`_BCM`/`_BQC` exists (for example, a QEMU machine
without a backlight SSDT), `probe()`/`start()` refuses the device cleanly, logs
the reason, and does not register a service or panic. A deferred uACPI scan is
bounded and stops retrying after a timeout.

## User-space interface

`PDBacklightUserClient` exposes two scalar selectors:

| Selector | Direction | Meaning |
| --- | --- | --- |
| `0` GetInfo | 0 inputs, 4 outputs | `[percent, raw, min, max]` |
| `1` SetPercent | 1 input, 1 output | input `percent` `0..100`; output actual percent |

`GetInfo` is allowed without privileges. `SetPercent` requires administrator
(root) privileges.

### CLI commands

```sh
pd-brightness get          # prints current percent, e.g. 70
sudo pd-brightness set 50  # sets nearest supported level, prints resulting percent
sudo pd-brightness up      # +10 percentage points (capped at 100)
sudo pd-brightness down    # -10 percentage points (capped at 0)
```

## Build

Requirements: `clang`, `clang++`, `ld64.lld`, `llvm-otool`, `llvm-nm`,
`python3`, and Apple kernel headers (`MacKernelSDK`). The CLI also needs the
checked-in PureDarwin SDK stubs.

```sh
scripts/setup_darwin_sdk.sh
git clone --depth 1 https://github.com/acidanthera/MacKernelSDK \
  /tmp/opencode/MacKernelSDK

make extra-backlight
make -C extras/backlight test
```

`extras/backlight/Makefile` finds `/tmp/opencode/MacKernelSDK/Headers`
automatically. For another location pass
`KERNEL_INCLUDE=/path/to/MacKernelSDK/Headers`. For another stub SDK location
pass `DARWIN_SDK=/path/to/apple-sdk`.

Artifacts:

```text
extras/backlight/kext/PDBacklight.kext/
extras/backlight/cli/pd-brightness
```

The kext can also be built and checked directly:

```sh
make -C extras/backlight/kext bundle check
```

## Install and load manually

Install with `DESTDIR` support, or copy by hand:

```sh
sudo make install-extra-backlight
# binary: /usr/bin/pd-brightness
# kext:   /System/Library/Extensions/PDBacklight.kext
```

Or copy the already built bundle:

```sh
sudo cp -R extras/backlight/kext/PDBacklight.kext /System/Library/Extensions/
sudo chown -R root:wheel /System/Library/Extensions/PDBacklight.kext
sudo chmod -R 755 /System/Library/Extensions/PDBacklight.kext
```

> [!WARNING]
> `PDBacklight.kext` writes ACPI `_BCM` under root. Load it only on hardware
> with `_BCL`/`_BCM`/`_BQC`, test from a local console, and keep a way to
> reboot or recover if firmware behaves unexpectedly.

Load it:

```sh
sudo kextload -v /System/Library/Extensions/PDBacklight.kext
# PureDarwin's loader accepts a bundle identifier instead:
sudo /usr/sbin/pdkext load org.asuslinux.PDBacklight
```

On PureDarwin images where dynamic `pdkext load` is rejected with
`0xdc008004`, embed `PDBacklight.kext` in the boot kernel collection with
`kc-builder` alongside the other kexts (the same workaround used for
`AsusWMI.kext`; see `docs/PUREDARWIN_KEXT.md`).

## Verify with `ioreg`

```sh
ioreg -l -w 0 -p IOService | grep -i -B3 -A15 PDBacklight
ioreg -l -w 0 -p IOService | grep -i PDBacklightUserClient
dmesg | grep -i PDBacklight
```

A loaded driver shows a `PDBacklight` service (`IOClass`/class `PDBacklight`)
and a `PDBacklightUserClient` while `pd-brightness` is running. Expected log
lines look like:

```text
PDBacklight: ACPI backlight ready min=0 max=100 levels=... 
PDBacklight: uACPI backlight ready min=0 max=100 levels=...
```

Then test the CLI:

```sh
pd-brightness get
sudo pd-brightness set 70
pd-brightness get
```

## Unload / remove

```sh
sudo /usr/sbin/pdkext unload org.asuslinux.PDBacklight
# or: sudo kextunload /System/Library/Extensions/PDBacklight.kext
```

Remove `/System/Library/Extensions/PDBacklight.kext` and
`/usr/bin/pd-brightness` to uninstall.
