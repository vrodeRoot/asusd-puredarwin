# asusctl для PureDarwin (XNU x86_64)

[![License: MPL 2.0](https://img.shields.io/badge/license-MPL--2.0-blue.svg)](LICENSE)
[![Platform: PureDarwin x86_64](https://img.shields.io/badge/platform-PureDarwin%20x86__64-lightgrey.svg)](docs/PUREDARWIN.md)
[![Language: Rust](https://img.shields.io/badge/language-Rust-orange.svg)](https://www.rust-lang.org/)
[![Kext: AsusWMI](https://img.shields.io/badge/kext-AsusWMI-success.svg)](docs/PUREDARWIN_KEXT.md)

[English](README.md) | [Русский](README.ru.md)

Порт [`OpenGamingCollective/asusctl`](https://github.com/OpenGamingCollective/asusctl)
на PureDarwin. Код Linux сохранён; для Darwin добавлены `asusd`/`asusctl` без
GUI и драйвер `AsusWMI.kext`.

> **Статус:** реализовано и проверено в QEMU с тестовой ACPI SSDT и на реальном
> ASUS-ноутбуке (Ryzen 7 4800H, Aura HID `0b05:1866`). На железе работают:
> Aura static/rainbow, яркость клавиатуры, профили, батарея и лимит заряда,
> температура CPU, вентиляторы, чтение режима GPU и запись `dgpu_disable`.
> Двухцветный `breathe` на этом ноутбуке показывает только colour1.
> Динамическая загрузка `pdkext load` в минимальном образе отклоняется
> (`0xdc008004`, нет entitlement); в тестовом образе kext встроен в boot-KC.

> [!NOTE]
> Порт и документация написаны с помощью AI. Изменения требуют проверки
> человеком на реальном железе.

**Документация:** [TODO.md](TODO.md) · [Заметки порта](docs/PUREDARWIN.md) · [Руководство по kext](docs/PUREDARWIN_KEXT.md)

## Проверка на реальном железе

ASUS Ryzen 7 4800H (2026-12-31), boot-KC образ с `AsusWMI.kext`:

| Функция | Результат |
| --- | --- |
| Загрузка, launchd, IPC | `org.asuslinux.asusd` запускается; `asusctl info` работает |
| `AsusWMI.kext` | `ioreg` показывает `AsusWMI` и `AsusWMIUserClient`; ACPI `INIT`/`DSTS` отвечают |
| Подсветка Aura | Static и rainbow-cycle работают; двухцветный `breathe` показывает только colour1 |
| Яркость клавиатуры | `leds set low/high`, `leds get` меняется `2` → `3` через HID-отчёт `5a ba c5 c4 <level>` |
| Профили | Quiet / Balanced / Performance через WMI `0x00120075` |
| Батарея и лимит заряда | Статус через `PDACPIBattery`; лимит 80/100 через WMI `0x00120057` |
| Датчики | CPU 47–62 °C (`0x00120094`); средний вентилятор 0–3000 RPM (`0x00110014`) |
| Режим GPU | `Optimus`/MUX `0`; `dgpu_disable` 0↔1 проходит с таймаутом IPC 60 с; эффект после ребута не проверен |
| Отсутствует | Температура GPU `0x00120097`, `egpu_connected` |
| Не проверено | Hotkey-события; `kextunload`/повторная загрузка |

`scripts/hid_diag.sh` сохраняет диагностический отчёт в
`/var/log/asusctl-hid-diag.txt`.

## Быстрый старт

Установка релиза с GitHub на PureDarwin:

```sh
curl -fsSL https://raw.githubusercontent.com/vrodeRoot/asusd-puredarwin/puredarwin-port/scripts/install.sh | sudo sh
```

`VERSION=puredarwin-port-v0.4.0` выбирает релиз; `SKIP_KEXT=1` и
`SKIP_SERVICE=1` пропускают шаги.

Сборка с Linux:

```sh
export PATH="$HOME/.cargo/bin:$PATH"
rustup target add x86_64-apple-darwin --toolchain stable
RUSTUP_TOOLCHAIN=stable-x86_64-unknown-linux-gnu \
  cargo build --release --target x86_64-apple-darwin -p asusd -p asusctl
```

Результат: `target/x86_64-apple-darwin/release/asusd` и `asusctl`.

Запуск без установки:

```sh
export ASUSD_SOCKET=/tmp/asusd.sock
export ASUSD_CONFIG_DIR=/tmp/asusd-config
export RUST_LOG=info
./asusd &
./asusctl info
./asusctl profile set performance
./asusctl battery limit 80
```

Ручная установка на PureDarwin:

```sh
install -m 755 asusd asusctl /usr/local/bin/
install -m 644 asusd/launchd/org.asuslinux.asusd.plist /Library/LaunchDaemons/
chown root:wheel /Library/LaunchDaemons/org.asuslinux.asusd.plist
launchctl load -w /Library/LaunchDaemons/org.asuslinux.asusd.plist
```

## Опциональный модуль подсветки встроенного дисплея

Подсветка встроенного дисплея через ACPI (`_BCL`/`_BQC`/`_BCM`) вынесена в
отдельный опциональный модуль `extras/backlight/`. Сборка и установка по
умолчанию его не затрагивают; `asusd`, `asusctl` и `AsusWMI.kext` не меняются.

- `PDBacklight.kext` — драйвер `IOService` и минимальный
  `PDBacklightUserClient`; не использует `AppleBacklightDisplay`.
- `pd-brightness` — CLI: `get`, `set <0-100>`, `up`, `down` (шаг 10%).
- Привязка к `IOACPIPlatformDevice` (`LCD`, `LCD0`, `PNLF`, generic ACPI) и
  fallback на uACPI namespace в PureDarwin (`PDACPIPlatformExpert`).
- Уровни AC/battery и supported из `_BCL` объединяются, сортируются и
  дедуплицируются; проценты `0..100` маппятся на ближайший поддерживаемый raw
  level.
- Требуются `_BCL`/`_BCM`/`_BQC`; без них драйвер чисто отказывается
  загружаться без паники и без регистрации сервиса.
- `GetInfo` доступен без привилегий; `SetPercent` требует root.

```sh
make extra-backlight               # собрать kext и pd-brightness
make -C extras/backlight test      # тесты логики уровней на хосте
sudo make install-extra-backlight  # установить kext и /usr/bin/pd-brightness
```

Детали, `kextload`/`pdkext load` и проверка через `ioreg`:
[extras/backlight/README.md](extras/backlight/README.md).

## Поддерживаемые функции

- **Лимит заряда:** WMI `0x00120057`, диапазон `40..=100`.
- **Профили:** Quiet, Balanced, Performance через WMI `0x00120075` / `0x00110019`.
- **Датчики:** read-only selector `5` для температур CPU/GPU, вентиляторов,
  MUX и яркости. Отсутствующие устройства отсекаются по presence-биту DSTS.
  Записи в вентиляторы нет.
- **Батарея/AC:** IORegistry (`AppleSmartBattery`, `PDACPIBattery`,
  `IOPMPowerSource`) с fallback на `ioreg` и mock.
- **Яркость:** Aura HID feature-отчёт `5a ba c5 c4 <level>`; иначе WMI
  selector `6` или mock.
- **GPU/armoury:** `dgpu_disable`, `gpu_mux_mode` через WMI selector `7`;
  `egpu_connected` только чтение. TDP/PPT и `charge_mode` не выводятся.
- **Aura:** отчёты `0x5d 0xb3`/`0x5d 0xbd` с `SET`/`APPLY`; эффект
  сохраняется в конфиг; mock fallback без HID.
- **Hotkeys:** push через `IOSharedDataQueue` в kext с fallback на опрос
  `hotkey_pop`.
- **One-shot заряд:** ставит 100% и сохраняет прежний лимит.

Не реализовано: доступ к EC, управление вентиляторами и кривые, AniMe, Slash,
SCSI/XG Mobile, TDP/PPT и штатная загрузка kext без boot-KC.

### Команды `asusctl`

| Команда | Статус |
| --- | --- |
| `info` | Работает |
| `profile list/get/set/next/ac/battery/tuning` | Работает; WMI или конфиг, mock fallback |
| `battery info/limit/oneshot` | Работает; лимит проверяется `40..=100` |
| `armoury list/get/set` | Работает; смена режима GPU требует ребута |
| `aura effect/next/prev/power` | Работает; двухцветный `breathe` на `0b05:1866` показывает только colour1 |
| `brightness` | Работает; HID, WMI или mock |
| `fan-curve`, `anime`, `slash`, `scsi`, `backlight`, `xgmled` | Понятное сообщение о неподдержке |

## Архитектура

```text
asusctl --- JSON / Unix socket (rog-ipc) ---> asusd
                                              |-- config (RON)
                                              |-- DarwinBackend -> AsusWMI.kext / IOKit HID
                                              `-- MockBackend -> /tmp/asusd-mock.json
```

| Путь | Назначение |
| --- | --- |
| `asusd/src/darwin.rs`, `asusctl/src/darwin_main.rs` | Демон и CLI для Darwin |
| `rog-ipc/` | JSON-транспорт через Unix socket (`/var/run/asusd.sock`) |
| `rog-platform/src/backend.rs` | `PlatformBackend`, `DarwinBackend`, mock fallback |
| `rog-platform/src/hid_raw.rs` | Linux hidraw и Darwin `IOHIDDevice` + user-client fallback |
| `dmi-id/` | Linux sysfs и Darwin `sysctl`/`ioreg` |
| `kext/` | Исходники `AsusWMI.kext`, сборка, тестовая SSDT |
| `extras/backlight/` | Опциональные `PDBacklight.kext` и `pd-brightness` |
| `docs/PUREDARWIN.md`, `docs/PUREDARWIN_KEXT.md` | Заметки порта и руководство по kext |

## Конфигурация и IPC

| Переменная | По умолчанию | Назначение |
| --- | --- | --- |
| `ASUSD_SOCKET` | `/var/run/asusd.sock` | Сокет демона и CLI |
| `ASUSD_CONFIG_DIR` | `/usr/local/etc/asusd` | Каталог конфигурации |
| `ASUSD_HID_DRY_RUN` | не задана | Логировать HID-отчёты вместо отправки |
| `ROG_MOCK_BOARD` | не задана | Подмена имени платы DMI для тестов |
| `RUST_LOG` | `info` | Фильтр логов |

IPC — по одному JSON-объекту на строку:

```json
{"id":1,"method":"ping","params":null}
{"id":1,"ok":true,"result":"6.5.0","error":null}
```

## Тестирование

```sh
cargo test -p rog_ipc
cargo check --target x86_64-apple-darwin \
  -p dmi_id -p rog_aura -p rog_anime -p rog_slash -p rog_profiles \
  -p rog_platform -p asusd -p asusctl
cd kext && make bundle check test
make extra-backlight && make -C extras/backlight test
```

Для проверок на Linux нужны dev-файлы `libudev`. Сквозной QEMU-тест kext
описан в [docs/PUREDARWIN_KEXT.md](docs/PUREDARWIN_KEXT.md). Детали QEMU —
в [docs/PUREDARWIN.md](docs/PUREDARWIN.md). Git-хуки репозитория запускают
`cargo fmt --check` и сборку workspace; если нет `libudev.pc` или старые файлы
не проходят `rustfmt`, используйте `--no-verify` для локальных `git commit` и
`git push`.

## Решение проблем

- **Backend `mock`:** нет сервиса `AsusWMI` или ACPI-устройства; это штатно
  для QEMU без SSDT. `asusd` пишет warning и не падает.
- **`pdkext load` возвращает `0xdc008004`:** у `pdkext` нет entitlement на
  kext collection; нужен подписанный loader или boot-KC embedding.
- **`asusctl` не подключается:** проверьте одинаковый `ASUSD_SOCKET` у
  `asusd` и доступ на запись к сокету.
- **Конфиг не сохраняется:** проверьте права на `ASUSD_CONFIG_DIR`; иначе
  используется временный каталог.
- **Aura или яркость не меняются:** запустите `scripts/hid_diag.sh` и
  проверьте `/var/log/asusctl-hid-diag.txt`. Для просмотра отчётов без
  устройства задайте `ASUSD_HID_DRY_RUN=1`.
- **`pd-brightness` не находит `PDBacklight` или возвращает ошибку прав:**
  проверьте `ioreg` и `dmesg` по
  [extras/backlight/README.md](extras/backlight/README.md). Для
  `set`/`up`/`down` нужен root; в QEMU без `_BCL`/`_BCM`/`_BQC` драйвер не
  загрузится.

## Upstream и лицензия

Основано на [OpenGamingCollective/asusctl](https://github.com/OpenGamingCollective/asusctl).
Лицензия: [MPL-2.0](LICENSE).

ASUS и ROG — товарные знаки ASUSTeK Computer Inc.; названия используются
только для определения оборудования.
