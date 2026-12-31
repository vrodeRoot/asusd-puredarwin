# asusctl для PureDarwin (XNU x86_64)

[![License: MPL 2.0](https://img.shields.io/badge/license-MPL--2.0-blue.svg)](LICENSE)
[![Platform: PureDarwin x86_64](https://img.shields.io/badge/platform-PureDarwin%20x86__64-lightgrey.svg)](docs/PUREDARWIN.md)
[![Language: Rust](https://img.shields.io/badge/language-Rust-orange.svg)](https://www.rust-lang.org/)
[![Kext: AsusWMI](https://img.shields.io/badge/kext-AsusWMI-success.svg)](docs/PUREDARWIN_KEXT.md)

[English](README.md) | [Русский](README.ru.md)

## О проекте

Порт [`OpenGamingCollective/asusctl`](https://github.com/OpenGamingCollective/asusctl)
на PureDarwin. Код Linux сохранён; для Darwin добавлены `asusd`/`asusctl` без
GUI, драйвер `AsusWMI.kext` и опциональный модуль `PDBacklight.kext` для
подсветки встроенного дисплея. Если железа или kext нет, `asusd` пишет
предупреждение и переходит в mock-режим.

> **Статус:** реализовано и проверено в QEMU с тестовой ACPI SSDT и на реальном
> ASUS-ноутбуке (Ryzen 7 4800H, Aura HID `0b05:1866`). На железе работают:
> Aura static/rainbow, яркость клавиатуры, профили, батарея и лимит заряда,
> температура CPU, вентиляторы, чтение режима GPU и запись `dgpu_disable`.
> Двухцветный `breathe` на этом ноутбуке показывает только colour1.
> Полные образы PureDarwin загружают `AsusWMI.kext` из auxiliary kernel
> collection подписанным `/usr/sbin/pdkext`; минимальные образы отклоняют
> динамическую загрузку (`0xdc008004`) и встраивают kext в boot collection.

> [!WARNING]
> Порт, его kext-драйверы и документация написаны с помощью AI. Проверяйте
> исходники, устанавливайте только доверенные релизные файлы и тестируйте на
> реальном железе. Kexts работают с правами ядра, а запись через `_BCM`/WMI
> может менять состояние оборудования.

**Документация:** [TODO.md](TODO.md) · [Заметки порта](docs/PUREDARWIN.md) · [Руководство по kext](docs/PUREDARWIN_KEXT.md)

## Оглавление

- [О проекте](#о-проекте)
- [Проверка на реальном железе](#проверка-на-реальном-железе)
- [Быстрый старт](#быстрый-старт)
- [Опциональный модуль подсветки встроенного дисплея](#опциональный-модуль-подсветки-встроенного-дисплея)
- [Поддерживаемые функции](#поддерживаемые-функции)
- [Архитектура](#архитектура)
- [Конфигурация и IPC](#конфигурация-и-ipc)
- [Тестирование](#тестирование)
- [Решение проблем](#решение-проблем)
- [Удаление](#удаление)
- [Upstream и лицензия](#upstream-и-лицензия)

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
| Перезагрузка kext | `pdkext_unload` + `pdkext load` проверены в QEMU на полном образе; на железе не проверены |
| Не проверено | Hotkey-события |

`scripts/hid_diag.sh` сохраняет диагностический отчёт в
`/var/log/asusctl-hid-diag.txt`.

## Быстрый старт

> [!CAUTION]
> `install.sh` изменяет `/usr/local/bin`, `/System/Library/Extensions` и
> `/Library/LaunchDaemons`, загружает `AsusWMI.kext` и root-задачу launchd.
> Не запускайте непроверенный скрипт через `curl | sudo sh`. Сначала
> скачайте и просмотрите `install.sh`, предпочитайте закреплённый релиз и
> сохраните резервную копию `/usr/local/etc/asusd` и текущей kext collection.

### Установка из GitHub-релиза

`install.sh` работает только в PureDarwin (Darwin), требует root и по
умолчанию ставит последний релиз. Он устанавливает `asusd`/`asusctl`, при
необходимости `AsusWMI.kext` и создаёт/загружает
`/Library/LaunchDaemons/org.asuslinux.asusd.plist`.

```sh
curl -fsSL -o install.sh \
  https://raw.githubusercontent.com/vrodeRoot/asusd-puredarwin/puredarwin-port/scripts/install.sh
less install.sh
sudo VERSION=puredarwin-port-v0.4.0 sh install.sh
```

Переменные окружения (как в `scripts/install.sh`):

| Переменная | По умолчанию | Назначение |
| --- | --- | --- |
| `VERSION` | `latest` | Тег релиза или `latest` для последнего релиза |
| `PREFIX` | `/usr/local/bin` | Каталог установки `asusd` и `asusctl` |
| `EXT_DIR` | `/System/Library/Extensions` | Каталог для `AsusWMI.kext` |
| `PLIST_DIR` | `/Library/LaunchDaemons` | Каталог для `org.asuslinux.asusd.plist` |
| `SKIP_KEXT=1` | не задана | Не скачивать и не устанавливать `AsusWMI.kext` |
| `SKIP_SERVICE=1` | не задана | Не устанавливать и не загружать launchd job |

`PREFIX` задаёт каталог бинарников; launchd plist, создаваемый `install.sh`,
всё равно указывает на `/usr/local/bin/asusd`.

После установки проверьте демон:

```sh
/usr/local/bin/asusctl info
```

В минимальном образе PureDarwin `pdkext load` завершается ошибкой
`0xdc008004`, потому что у загрузчика нет entitlement на kext collection;
установщик предупредит и оставит kext установленным. Там встройте
`AsusWMI.kext` в boot kernel collection. В полных образах подписанный
`pdkext` загружает kext из auxiliary kernel collection (`0xdc008006` значит,
что kext нет в загруженной collection); пересоберите Aux KC и перезагрузитесь.
См. [docs/PUREDARWIN_KEXT.md](docs/PUREDARWIN_KEXT.md).

### Сборка с Linux

```sh
export PATH="$HOME/.cargo/bin:$PATH"
rustup target add x86_64-apple-darwin --toolchain stable
RUSTUP_TOOLCHAIN=stable-x86_64-unknown-linux-gnu \
  cargo build --release --target x86_64-apple-darwin -p asusd -p asusctl
```

Результат: `target/x86_64-apple-darwin/release/asusd` и `asusctl`.

### Запуск без установки

```sh
export ASUSD_SOCKET=/tmp/asusd.sock
export ASUSD_CONFIG_DIR=/tmp/asusd-config
export RUST_LOG=info
./asusd &
./asusctl info
./asusctl profile set performance
./asusctl battery limit 80
```

### Ручная установка на PureDarwin

```sh
sudo install -m 755 asusd asusctl /usr/local/bin/
sudo install -m 644 asusd/launchd/org.asuslinux.asusd.plist /Library/LaunchDaemons/
sudo chown root:wheel /Library/LaunchDaemons/org.asuslinux.asusd.plist
sudo launchctl load -w /Library/LaunchDaemons/org.asuslinux.asusd.plist
# Опционально, если собран AsusWMI.kext:
sudo cp -R kext/AsusWMI.kext /System/Library/Extensions/
sudo chown -R root:wheel /System/Library/Extensions/AsusWMI.kext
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

> [!WARNING]
> `PDBacklight.kext` пишет ACPI `_BCM` с правами root. Загружайте его только
> на оборудовании с `_BCL`/`_BCM`/`_BQC`, проверяйте с локальной консоли и
> сохраняйте возможность перезагрузки или восстановления при неожиданном
> поведении прошивки.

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
SCSI/XG Mobile, TDP/PPT и прямая загрузка `.kext` по пути на PureDarwin (kext
загружаются только через boot или auxiliary kernel collection).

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
в [docs/PUREDARWIN.md](docs/PUREDARWIN.md).

## Решение проблем

- **Backend `mock`:** нет сервиса `AsusWMI` или ACPI-устройства; это штатно
  для QEMU без SSDT. `asusd` пишет warning и не падает.
- **`pdkext load` возвращает `0xdc008004`:** у `pdkext` или helper нет
  entitlement на kext collection (минимальный образ); нужен подписанный
  loader/helper или boot-KC embedding.
- **`pdkext load` возвращает `0xdc008006`:** bundle ID нет в загруженной boot
  или Aux KC; добавьте `AsusWMI.kext` в
  `/Library/KernelCollections/AuxiliaryKernelExtensions.kc` и перезагрузитесь.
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

## Удаление

> [!WARNING]
> Удаление стирает системные бинарники, launchd job и kext. Сначала сохраните
> резервную копию `/usr/local/etc/asusd` и своей конфигурации. Если при
> запуске `install.sh` задавались свои `PREFIX`, `EXT_DIR` или `PLIST_DIR`,
> поправьте пути ниже. Kext в boot или auxiliary kernel collection остаётся
> в загруженной collection, пока его не выгрузят или не пересоберут систему с
> перезагрузкой: удаления каталога `.kext` недостаточно.

Остановите и удалите демон и бинарники:

```sh
sudo launchctl unload -w /Library/LaunchDaemons/org.asuslinux.asusd.plist 2>/dev/null || true
sudo rm -f /Library/LaunchDaemons/org.asuslinux.asusd.plist
sudo rm -f /usr/local/bin/asusd /usr/local/bin/asusctl
```

Выгрузите и удалите `AsusWMI.kext` (в PureDarwin нет `kextunload` и
`pdkext unload`; `pdkext_unload` — entitled helper из
[docs/PUREDARWIN_KEXT.md](docs/PUREDARWIN_KEXT.md), опционален и ставится,
только если есть в релизном архиве):

```sh
sudo /usr/local/sbin/pdkext_unload org.asuslinux.AsusWMI 2>/dev/null || true
sudo rm -rf /System/Library/Extensions/AsusWMI.kext
```

Также удалите `org.asuslinux.AsusWMI` из `/etc/pdkext.load`, пересоберите
auxiliary kernel collection, если он используется, и перезагрузитесь.

Опциональный модуль `PDBacklight.kext` и его CLI:

```sh
sudo /usr/local/sbin/pdkext_unload org.asuslinux.PDBacklight 2>/dev/null || true
sudo rm -rf /System/Library/Extensions/PDBacklight.kext
sudo rm -f /usr/bin/pd-brightness
```

Удалите `org.asuslinux.PDBacklight` из `/etc/pdkext.load` и пересоберите
kernel collection, если модуль был встроен туда.

Опциональная конфигурация и логи (удаляйте, только если больше не нужны):

```sh
sudo rm -rf /usr/local/etc/asusd /var/log/asusd.log
```

## Upstream и лицензия

Основано на [OpenGamingCollective/asusctl](https://github.com/OpenGamingCollective/asusctl).
Лицензия: [MPL-2.0](LICENSE).

ASUS и ROG — товарные знаки ASUSTeK Computer Inc.; названия используются
только для определения оборудования.
