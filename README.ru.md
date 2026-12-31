# asusctl для PureDarwin (XNU x86_64)

[English](README.md) | [Русский](README.ru.md)

Порт [`OpenGamingCollective/asusctl`](https://github.com/OpenGamingCollective/asusctl) на PureDarwin.
Этот форк сохраняет реализацию для Linux и добавляет пользовательский стек
Darwin без GUI для `asusd` и `asusctl`.

> **Статус:** userspace-порт и драйвер `AsusWMI.kext` реализованы и
> проверены вместе в QEMU PureDarwin с тестовой ACPI SSDT. На реальном
> ASUS-ноутбуке (Ryzen 7 4800H, Aura HID `0b05:1866`) образ с kext в
> boot-KC загружается; подтверждены подсветка Aura, яркость подсветки
> клавиатуры, профили, статус батареи, лимит заряда, температура CPU,
> обороты вентиляторов и чтение режима GPU. Запись режима GPU нужно
> перепроверить после исправления таймаута IPC; см.
> [Проверка на реальном железе](#проверка-на-реальном-железе). Динамическая
> загрузка `pdkext load` в минимальном образе блокируется ядром (`0xdc008004`,
> нет entitlement), поэтому kext встроен в boot kernel collection; для штатной
> загрузки нужны подпись/entitlement.

> [!NOTE]
> Этот порт на PureDarwin и его документация написаны с помощью ИИ
> (AI-assisted development). Все изменения требуют ручной проверки и
> тестирования на реальном железе.

**Чек-лист прогресса:** [TODO_PORT.md](TODO_PORT.md) · **План kext:** [TODO_KEXT.md](TODO_KEXT.md) · **Заметки по порту:** [docs/PUREDARWIN.md](docs/PUREDARWIN.md) · **Руководство по kext:** [docs/PUREDARWIN_KEXT.md](docs/PUREDARWIN_KEXT.md)

## Содержание

- [Статус проекта](#статус-проекта)
- [Проверка на реальном железе](#проверка-на-реальном-железе)
- [Быстрый старт](#быстрый-старт)
- [Изменения относительно upstream](#изменения-относительно-upstream)
- [Поддерживаемые функции и CLI](#поддерживаемые-функции-и-cli)
- [Архитектура](#архитектура)
- [Конфигурация и IPC](#конфигурация-и-ipc)
- [Сборка](#сборка)
- [Запуск на PureDarwin](#запуск-на-puredarwin)
- [Тестирование](#тестирование)
- [Диагностика](#диагностика)
- [Upstream и лицензия](#upstream-и-лицензия)

## Статус проекта

| Компонент | Статус | Примечания |
| --- | --- | --- |
| Демон `asusd` Darwin | Готово | Unix-socket IPC, конфиг, сигналы, mock-fallback |
| CLI `asusctl` Darwin | Готово | Тот же набор команд `argh`, что и в Linux |
| `rog-ipc` | Готово | JSON-сообщения через Unix-сокет |
| `dmi-id` | Готово | `sysctlbyname` / `ioreg` вместо `/sys` |
| `config-traits` | Готово | Fallback путей конфигурации без паник |
| `DarwinBackend` | Готово | WMI-клиент профилей/заряда/датчиков + mock-fallback |
| IOKit HID (`hid_raw`) | Готово (реальное железо) | `IOHIDDevice` и fallback `IOServiceOpen` + `IOConnectCallMethod(1/13)`; Aura работает на ASUS `0b05:1866` |
| `AsusWMI.kext` | Готово (QEMU + железо) | ACPI/uACPI WMI `IOService` + `IOUserClient`; проверен с SSDT в QEMU и подключился на реальном ASUS-ноутбуке через boot-KC |
| Ветки Linux | Сохранены | Под `#[cfg(target_os = "linux")]` |
| GUI / симуляторы | Исключены | `rog-control-center`, `simulators`, Linux service helpers |

## Проверка на реальном железе

Проверено 2026-12-30 и 2026-12-31 на реальном ASUS-ноутбуке (Ryzen 7 4800H,
Aura HID `0b05:1866`), загрузка с образа для железа с `AsusWMI.kext` в boot
kernel collection.

| Функция | Результат | Примечания |
| --- | --- | --- |
| Загрузка + launchd-сервис | Проверено | `org.asuslinux.asusd` запускается, `/var/run/asusd.sock` работает, `asusctl info` отвечает |
| Подключение `AsusWMI.kext` | Проверено | В `ioreg` есть `AsusWMI` + `AsusWMIUserClient`; ACPI `INIT`/`DSTS` отвечают |
| Подсветка клавиатуры Aura | Проверено | Статический красный/зелёный и rainbow-cycle меняют цвет клавиатуры; HID `0b05:1866` записан через `IOHIDLibUserClient`. Двухцветный `breathe` на этом ноутбуке показывает только colour1 (пульсирует красным вместо красно-синего); CLI теперь сохраняет оба цвета и скорость для диагностики |
| Яркость подсветки (`asusctl leds`) | Проверено | `leds get` изменился с `2` на `3`; `leds set low` и `high` работают через HID-отчёт `5a ba c5 c4 <level>` |
| Профили (`asusctl profile`) | Проверено | `profile get/set` переключает Quiet, Balanced и Performance через WMI `0x00120075` |
| Статус батареи и AC | Проверено | `info` показывает `Battery status: Charged (100%)`; батарея найдена через класс `PDACPIBattery` |
| Лимит заряда | Проверено | `battery limit 80` и `battery limit 100` пишутся через WMI `0x00120057` |
| Температура CPU | Проверено | `info` показывает 47–62 °C; WMI `0x00120094` есть, запасной `0x00110011` |
| Обороты вентиляторов | Проверено | `info` показывает средний вентилятор от 0 до 200 и 2400 RPM через WMI `0x00110014`; `0x00110031` отсутствует |
| Температура GPU | На этом ноутбуке отсутствует | В DSTS для `0x00120097` нет presence-бита, значение не выводится |
| Чтение режима GPU (`info`, `armoury get`) | Проверено | `info` показывает `Optimus` / MUX `0`; `dgpu_disable = 0` читается из WMI `0x00090020`; DevID MUX отсутствуют, поэтому `gpu_mux_mode` берёт сохранённое значение |
| Запись режима GPU (`armoury set dgpu_disable`) | Проверено | `dgpu_disable 1` и обратно `0` проходят с таймаутом IPC 60 с; CLI выводит напоминание о ребуте; результат после ребута не проверялся |
| `egpu_connected` | Отсутствует | Read-only атрибут без XG Mobile; `armoury list` его скрывает |
| Hotkeys | Нужно проверить | Push-уведомления включены, нажатия клавиш не проверялись |

`scripts/hid_diag.sh` собирает диагностический отчёт на ноутбуке в
`/var/log/asusctl-hid-diag.txt` (HID/USB-устройства, лог `asusd`, проверки
`leds` и `aura`). `scripts/hw_test.sh` запускает интерактивный тест на железе и
пишет `/var/log/asusctl-hw-test.txt`.

## Быстрый старт

Сборка под Darwin с Linux-хоста (требования — в разделе [Сборка](#сборка)):

```sh
export PATH="$HOME/.cargo/bin:$PATH"
rustup target add x86_64-apple-darwin --toolchain stable
RUSTUP_TOOLCHAIN=stable-x86_64-unknown-linux-gnu \
  cargo build --release --target x86_64-apple-darwin -p asusd -p asusctl
```

Запуск в PureDarwin без установки:

```sh
export ASUSD_SOCKET=/tmp/asusd.sock
export ASUSD_CONFIG_DIR=/tmp/asusd-config
export RUST_LOG=info
./asusd &
./asusctl info
./asusctl profile set performance
./asusctl battery limit 80
```

Установка в PureDarwin из релиза на GitHub (бинарники, `AsusWMI.kext`,
задание launchd):

```sh
curl -fsSL https://raw.githubusercontent.com/vrodeRoot/asusd-puredarwin/puredarwin-port/scripts/install.sh | sudo sh
```

`VERSION=puredarwin-port-v0.2.0` задаёт релиз; `SKIP_KEXT=1` и
`SKIP_SERVICE=1` пропускают соответствующие шаги.

## Изменения относительно upstream

- **Без D-Bus на Darwin.** `rog-ipc` заменяет `zbus`/`rog-dbus` на
  JSON-сообщения, разделённые переводом строки, через Unix-сокет
  (`/var/run/asusd.sock`, переопределяется через `ASUSD_SOCKET`).
- **Без GUI и симуляторов.** `rog-control-center` (GTK/Slint), `simulators`
  (SDL2), `asusd-user` и `asus-shutdown` исключены из workspace;
  `default-members` содержит только `asusctl` и `asusd`.
- **Код Linux сохранён.** Linux-пути остаются под
  `#[cfg(target_os = "linux")]`; код Darwin использует
  `#[cfg(target_os = "macos")]`.
- **Платформенный backend Darwin.** В `rog-platform` есть `PlatformBackend`
  с `LinuxBackend`, `DarwinBackend` и файловым `MockBackend`.
  `DarwinBackend` обращается к IOKit-сервису `AsusWMI` и переходит на
  `/tmp/asusd-mock.json`, если сервис или ACPI-методы недоступны.
- **Драйвер ядра.** `kext/AsusWMI.kext` реализует whitelisted WMI-транспорт
  через ACPI (`WMNB`/`IANE`) и скалярные селекторы `IOUserClient` `0..=7`.
  В PureDarwin используется uACPI API из `PDACPIPlatform.kext`. См.
  [docs/PUREDARWIN_KEXT.md](docs/PUREDARWIN_KEXT.md).
- **IOKit HID.** `rog-platform::hid_raw` использует `IOHIDDevice` для ASUS
  VID `0x0b05` и PID `0x1866`, `0x19b6`, `0x1854`, `0x1869`, `0x1862`,
  с fallback через `IOServiceOpen` + `IOConnectCallMethod(13)` (сначала
  открывается user client селектором `1`, затем отправляется полный отчёт на
  64 байта вместе с report ID). При отсутствии железа пишется warning, паники
  нет.
- **DMI без sysfs.** `dmi-id` использует `sysctlbyname`/`ioreg` вместо
  `/sys/class/dmi/id/*`. Для детерминированных тестов задаётся
  `ROG_MOCK_BOARD`.
- **launchd-сервис.** `asusd/launchd/org.asuslinux.asusd.plist` — задача
  launchd (сокет `/var/run/asusd.sock`, конфиг `/usr/local/etc/asusd`,
  лог `/var/log/asusd.log`).

## Поддерживаемые функции и CLI

### Оборудование

Whitelisted-управление на Darwin:

- **Лимит зарядки батареи:** WMI DevID `0x00120057`, диапазон `40..=100`.
- **Профили платформы:** `Quiet`, `Balanced`, `Performance` через DevID
  `0x00120075` / `0x00110019`, когда их предоставляет kext; иначе mock.
- **Датчики:** read-only selector `5` возвращает температуру CPU (WMI
  `0x00120094`, запасной `0x00110011`), температуру GPU (`0x00120097`),
  обороты вентиляторов (`0x00110013`/`0x00110014`) и состояние GPU MUX/DGPU.
  Каждое чтение требует presence-бит DSTS, поэтому отсутствующие устройства не
  дают ложных значений. Записи управления вентиляторами нет.
- **Статус батареи и AC:** прямое чтение через IORegistry для
  `AppleSmartBattery`, `PDACPIBattery` и `IOPMPowerSource`, с fallback на
  `ioreg` для тех же классов и mock; фоновый монитор применяет сохранённый
  профиль AC/батарея при смене питания.
- **GPU mode / armoury:** `dgpu_disable` (`0x00090020`) и `gpu_mux_mode`
  (`0x00090016`/`0x00090026`) через selector `7` (`SetDev`),
  `egpu_connected` только для чтения; `asusctl armoury list/get/set`. Если
  DevID MUX отсутствуют, `gpu_mux_mode` берёт сохранённое значение.
  TDP/PPT и `charge_mode` не выводятся: нет переносимого DevID. Долгая запись
  в прошивку может занимать больше 10 секунд; IPC-клиент ждёт ответ до 60 секунд.
- **One-shot заряд:** ставит лимит 100% и сохраняет прежний лимит в конфиге.
- **Подсветка Aura:** состояние через IPC и запись через IOKit HID; в QEMU
  используется mock. На реальном ASUS-ноутбуке с HID `0b05:1866` проверены
  статический красный/зелёный, breathe и rainbow-cycle.
- **Яркость:** на Aura HID `0b05:1866` демон отправляет feature-отчёт
  `5a ba c5 c4 <level>` и сохраняет уровень; иначе используется WMI selector
  `6` (`0..=3`) и mock. `asusctl leds get/set/next/prev` работает через это.
- **Hotkeys:** kext использует `IOSharedDataQueue` и push-уведомление на
  mach-порт; Rust маппит очередь и при недоступности опрашивает selector `2`.

Явно не реализовано на Darwin: доступ к портам EC, управление вентиляторами
и кривые вентиляторов, AniMe Matrix, Slash LED bar, SCSI LEDs, XG Mobile
(явные заглушки с тестом), TDP/PPT-атрибуты. На реальном железе проверены
подсветка Aura, яркость подсветки клавиатуры, профили, статус батареи и
лимит заряда, температура CPU, обороты вентиляторов, чтение режима GPU и
`dgpu_disable` (чтение и запись). Результат `dgpu_disable` после ребута и
push-события hotkey ещё требуют проверки на железе; см. [Проверка на реальном железе](#проверка-на-реальном-железе)
и [TODO.md](TODO.md).

### Команды `asusctl` на Darwin

| Команда | Статус | Примечания |
| --- | --- | --- |
| `asusctl info` | Работает | Версия, плата, backend, профиль, батарея |
| `asusctl profile list/get/set/next` | Работает | WMI через `AsusWMI.kext`; mock-fallback при отсутствии |
| `asusctl profile ac/battery/tuning` | Работает | Пишется в конфиг; tuning — best-effort |
| `asusctl battery info/limit/oneshot` | Работает | Лимит `40..=100`; one-shot ставит 100% и сохраняет прежний лимит |
| `asusctl armoury list/get/set` | Работает | `dgpu_disable`, `gpu_mux_mode` (запись), `egpu_connected` (только чтение); для GPU нужен ребут |
| `asusctl aura effect/next/prev/power` | Работает | Реальное железо: `effect static` и `rainbow-cycle` работают; двухцветный `breathe` показывает только colour1; mock-fallback без HID |
| `asusctl brightness` | Работает | Feature-отчёт Aura HID, selector `6` (WMI) или mock; подсветка клавиатуры проверена через `leds` |
| `asusctl fan-curve`, `anime`, `slash`, `scsi`, `backlight`, `xgmled` | Не поддерживается | Выводит понятное сообщение и завершается без ошибки |

## Архитектура

```text
asusctl (Darwin CLI)
   |  JSON через /var/run/asusd.sock (rog-ipc)
   v
asusd (Darwin daemon)
   |-- config (RON, /usr/local/etc/asusd)
   |-- PlatformBackend
   |     |-- DarwinBackend ---> AsusWMI.kext / IOKit HID
   |     `-- MockBackend -----> /tmp/asusd-mock.json (fallback)
   `-- IORegistry AppleSmartBattery / PDACPIBattery (статус батареи/AC)
```

| Путь | Назначение |
| --- | --- |
| `asusd/src/darwin.rs` | IPC-демон Darwin, конфиг, сигналы, mock-состояние |
| `asusctl/src/darwin_main.rs` | CLI Darwin поверх `rog-ipc` |
| `rog-ipc/` | JSON-клиент/сервер через Unix-сокет (`ASUSD_SOCKET`) |
| `rog-platform/src/backend.rs` | `PlatformBackend`, `DarwinBackend`, `LinuxBackend`, mock |
| `rog-platform/src/hid_raw.rs` | Linux hidraw + Darwin IOKit `IOHIDDevice` |
| `dmi-id/` | Linux sysfs + Darwin sysctl/ioreg |
| `config-traits/` | Пути конфигурации с fallback без паник |
| `asusd/launchd/` | Задача launchd для `asusd` |
| `kext/` | Исходники `AsusWMI.kext`, `Info.plist`, сборка, тестовая SSDT |
| `docs/PUREDARWIN.md` | Заметки по порту и тестированию |
| `docs/PUREDARWIN_KEXT.md` | Сборка, установка и QEMU boot-KC проверка kext |
| `TODO_PORT.md` | Подробный чек-лист прогресса порта |
| `TODO_KEXT.md` | План из 60 пунктов для драйвера `AsusWMI.kext` |

## Конфигурация и IPC

| Переменная | По умолчанию | Назначение |
| --- | --- | --- |
| `ASUSD_SOCKET` | `/var/run/asusd.sock` | Unix-сокет для `asusd` и `asusctl` |
| `ASUSD_CONFIG_DIR` | `/usr/local/etc/asusd` | Переопределение каталога конфига |
| `ASUSD_HID_DRY_RUN` | не задана | Логировать HID-отчёты вместо отправки |
| `ROG_MOCK_BOARD` | не задана | Подменить DMI board/product для тестов |
| `RUST_LOG` | `info` | Фильтр логов демона |

Конфиг загружается из `/usr/local/etc/asusd`, затем из
`/Library/Application Support/asusd`, с временным fallback; `asusd`
сохраняет `asusd.ron` в выбранный каталог.

IPC-сообщения — по одному JSON-объекту на строку:

```json
{"id":1,"method":"ping","params":null}
{"id":1,"ok":true,"result":"6.5.0","error":null}
```

## Сборка

Требования: стабильный тулчейн Rust, Cargo, target `x86_64-apple-darwin`
и `rust-lld` (или совместимый Mach-O линкер). В `.cargo/config.toml` указана
схема кросс-сборки со stub-SDK в `/tmp/apple-sdk/System/Library/Frameworks`;
при необходимости поправь путь под свой SDK.

```sh
export PATH="$HOME/.cargo/bin:$PATH"
rustup target add x86_64-apple-darwin --toolchain stable
RUSTUP_TOOLCHAIN=stable-x86_64-unknown-linux-gnu \
  cargo build --release --target x86_64-apple-darwin -p asusd -p asusctl
```

Результат:

```text
target/x86_64-apple-darwin/release/asusd
target/x86_64-apple-darwin/release/asusctl
```

Полезные проверки:

```sh
cargo test -p rog_ipc
cargo check --target x86_64-apple-darwin \
  -p dmi_id -p rog_aura -p rog_anime -p rog_slash -p rog_profiles \
  -p rog_platform -p asusd -p asusctl
```

## Запуск на PureDarwin

Скопируй `asusd` и `asusctl` в гостевую систему и запусти демон:

```sh
export ASUSD_SOCKET=/tmp/asusd.sock
export ASUSD_CONFIG_DIR=/tmp/asusd-config
export RUST_LOG=info
./asusd &
./asusctl info
```

Основные smoke-команды:

```sh
./asusctl profile list
./asusctl profile get
./asusctl profile set performance
./asusctl battery info
./asusctl battery limit 80
./asusctl aura effect static -c ff0000
```

Для установки на реальную систему скопируй бинарники в `/usr/local/bin`
и загрузи launchd-задачу:

```sh
install -m 755 asusd asusctl /usr/local/bin/
install -m 644 asusd/launchd/org.asuslinux.asusd.plist /Library/LaunchDaemons/
chown root:wheel /Library/LaunchDaemons/org.asuslinux.asusd.plist
launchctl load -w /Library/LaunchDaemons/org.asuslinux.asusd.plist
```

Проверка логов и остановка сервиса:

```sh
tail -f /var/log/asusd.log
launchctl unload -w /Library/LaunchDaemons/org.asuslinux.asusd.plist
```

## Тестирование

- QEMU-харнесс: `./test_qemu.sh` вызывает `scripts/qemu_kext_test.sh`.
  По умолчанию он запускает образ с `AsusWMI.kext` в boot kernel collection
  и тестовой SSDT (`WITH_SSDT=1`); `WITH_SSDT=0 ./scripts/qemu_kext_test.sh`
  проверяет mock-fallback. Скрипт сам проверяет вывод и возвращает ненулевой
  код при ошибке. Заглушки SDK для кросс-сборки ставятся
  `scripts/setup_darwin_sdk.sh`; сборка образа — `scripts/embed_kext.sh`.
- На Darwin работают: профили, лимит заряда, яркость клавиатуры
  (`leds`, Aura HID `5a ba c5 c4 <level>` и WMI selector `6`), датчики
  (температура CPU/GPU при наличии, вентиляторы, MUX), Aura-отправка через
  IOKit HID (mock при отсутствии устройства), статус батареи/AC, armoury
  (`dgpu_disable`, `gpu_mux_mode`), one-shot заряд, CPU/RAM метрики,
  переключение профиля при смене питания и IPC `hotkey_pop`.
- Не реализовано: TDP/PPT, управление вентиляторами, AniMe/Slash/SCSI/XG
  Mobile и загрузка kext без boot-KC обхода. На реальном железе проверены
  Aura, яркость клавиатуры, профили, батарея, заряд, температура CPU,
  вентиляторы и чтение режима GPU; запись `dgpu_disable` и hotkey ещё нужно
  проверить. Подробности и оставшиеся пункты — в [TODO.md](TODO.md).
- Сборка и тесты kext: `cd kext && make bundle check test` проверяют
  `MH_KEXT_BUNDLE`, plist и whitelist/диапазоны DevID.
- QEMU-стенд встраивает `AsusWMI.kext` в boot kernel collection, загружается с
  `kext/acpi/asuswmi-test.aml` и проверяет `ioreg`, `IOLog`,
  `asusctl info/profile/battery` и негативные сценарии. См.
  [docs/PUREDARWIN_KEXT.md](docs/PUREDARWIN_KEXT.md).
- `cargo check --target x86_64-apple-darwin` на хосте проверяет Darwin-крейты;
  `cargo test -p rog_ipc` проверяет IPC-фрейминг.
- Для `cargo check` под Linux нужны dev-файлы `libudev` на хосте.

## Диагностика

- **Backend показывает `mock`:** это ожидаемо без ACPI/SSDT или `AsusWMI.kext`;
  при отсутствии сервиса пишется warning и используется mock-состояние.
- **`pdkext load` возвращает `0xdc008004`:** у `pdkext` в образе нет
  entitlement на kext collection; используйте подписанный/entitled загрузчик
  или встраивание в boot KC, как описано в
  [docs/PUREDARWIN_KEXT.md](docs/PUREDARWIN_KEXT.md).
- **`asusctl` не подключается:** проверь, что `asusd` запущен с тем же
  `ASUSD_SOCKET` и что сокет доступен для записи.
- **Конфиг не сохраняется:** проверь права на `ASUSD_CONFIG_DIR`; при
  недоступности основных путей демон переходит во временный каталог.
- **Aura не находит устройство:** в QEMU нет ASUS HID-оборудования; задай
  `ASUSD_HID_DRY_RUN=1`, чтобы смотреть отчёты без устройства. На ноутбуке
  запусти `scripts/hid_diag.sh` и проверь `/var/log/asusctl-hid-diag.txt`.
- **Яркость клавиатуры (`asusctl leds`) не меняется:** на Aura HID
  `0b05:1866` демон отправляет feature-отчёт `5a ba c5 c4 <level>`. Если
  уровень не меняется, запусти `scripts/hid_diag.sh` и проверь, что HID-
  устройство найдено.
- **Проверка на Linux падает на `libudev`:** установи dev-пакеты `libudev`
  или проверяй только Darwin-target.

## Ссылки

- [TODO.md](TODO.md) — что ещё нужно сделать и известные ограничения.

## Upstream и лицензия

Основано на [OpenGamingCollective/asusctl](https://github.com/OpenGamingCollective/asusctl).
Лицензия — [Mozilla Public License 2.0 (MPL-2.0)](LICENSE).

ASUS и ROG — зарегистрированные торговые марки ASUSTeK Computer Inc.
Упоминания используются только для идентификации оборудования.
