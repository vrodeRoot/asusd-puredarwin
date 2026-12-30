# TODO: что ещё нужно доделать в PureDarwin-порте

Обновлено 2026-12-30. Пользовательские `asusd`/`asusctl` и `AsusWMI.kext`
собраны и проверены в QEMU PureDarwin с тестовой SSDT и без неё (mock).
Отмеченные пункты реализованы и проверены сборкой/тестами; ограничения
описаны рядом.

## Сделано в этой итерации

- [x] **Aura: реальная отправка HID-отчётов.** `asusd/src/darwin.rs` собирает
      отчёты `0x5d 0xb3` (`AuraEffect`), `SET`/`APPLY` (`0x5d 0xb5`/`0xb4`)
      и power-пакет `0x5d 0xbd 0x01`; пишет через `HidRaw::write_bytes`
      (пакет 64 байта). При отсутствии устройства сохраняет состояние в
      mock и возвращает `sent=false`. Проверено в QEMU (ветка mock) и на
      реальном ASUS-ноутбуке (HID `0b05:1866`, Ryzen 7 4800H):
      `asusctl aura effect static -c ff0000` меняет цвет клавиатуры.
      В PureDarwin `IOHIDDeviceCreate` возвращает `NULL`, поэтому работает
      fallback: `IOServiceOpen` → селектор `1` (open) → селектор `13`
      (setReport) с полным 64-байтным отчётом вместе с report ID и без
      output-аргументов.
- [x] **Aura power / one-shot.** `aura_set_power` разбирает
      `LaptopAuraPower` и отправляет пакет; `aura power`/`power-tuf` в CLI
      формируют состояния. `battery oneshot` явно сообщает, что не
      поддерживается; IPC возвращает ошибку вместо фиктивного `mock:true`.
- [x] **Яркость клавиатуры.** Добавлен selector `6` `SetKbdBacklight`
      (`ASUS_WMI_DEVID_KBD_BACKLIGHT` `0x00050021`, `0..=3`) в kext и
      `WmiClient`; `brightness_get/set` читают sensor `8` и пишут через
      selector `6` с mock-fallback. `asusctl leds get/set/next/prev`
      работает в диапазоне `0..=3`. Проверено в QEMU.
- [x] **Датчики и GPU MUX (чтение).** `PlatformBackend` получил
      `cpu_temp/gpu_temp/brightness_get/brightness_set/ac_online/hotkey_pop`.
      `DarwinBackend` читает CPU temp (sensor `0`, QEMU: 27.0 C), fan RPM
      (sensors `2`/`3`), MUX (sensor `4`), KBD backlight (sensor `8`);
      `asusctl info` печатает температуру, яркость, MUX, AC, fan RPM.
      `gpu_mux_set` пока не реализован.
- [x] **Hotkeys (опрос).** Selector `2` `PopHotkeyEvent` доступен через
      `PlatformBackend::hotkey_pop` и IPC-метод `hotkey_pop`.
- [x] **CPU/RAM метрики.** `cpu_darwin.rs`: модель и частота через
      `sysctlbyname`, температура через WMI-бэкенд, RAM через `vm_stat`
      (парсер покрыт unit-тестом `vm_stat_parser`).
- [x] **Батарея и питание.** `ac_online()` читает `ExternalConnected` из
      `ioreg`; фоновый поток в `asusd` применяет сохранённый
      AC/battery-профиль при смене источника питания. На QEMU без батареи
      ветка не активна.
- [x] **Профили AC/battery и персистентность.** IPC-методы
      `platform_profile_ac_get`/`platform_profile_battery_get` добавлены;
      `asusctl profile get` показывает сохранённые AC/battery-профили.
      Aura-эффект и `tuning` сохраняются в `asusd.ron`.
- [x] **Информативные заглушки CLI.** `asusctl battery oneshot` и
      неподдерживаемые команды печатают понятный отказ; `fan_rpms`/датчики
      выводятся в `info`.
- [x] **Тестовый QEMU-харнесс.** `test_qemu.sh` теперь вызывает
      `scripts/qemu_kext_test.sh`; скрипты `scripts/embed_kext.sh`,
      `scripts/qemu_kext_test.sh` лежат в репозитории. Добавлены
      автоматические проверки вывода и ненулевой код возврата. Проверены
      оба режима: `WITH_SSDT=1` (WMI backend, 27.0 C, профили, лимит,
      яркость, негативные значения) и `WITH_SSDT=0` (mock fallback).
- [x] **Заглушки SDK в репозитории.** Добавлены `scripts/setup_darwin_sdk.sh`
      и `scripts/darwin_sdk/` (link-time `.tbd` для System/IOKit/
      CoreFoundation). Проверена сборка:
      `cargo build --release --target x86_64-apple-darwin -p asusd -p asusctl`.
- [x] **Тесты и документация.** Добавлены тесты диапазона яркости, mock
      roundtrip и парсера `ioreg` в `rog-platform`; обновлены
      `docs/kext_contract.md` (selector `6`), `docs/PUREDARWIN.md`,
      `README.md`, `README.ru.md`; `kext/asuswmi-test.asl` и `test_ids.cpp`
      покрывают `SetKbdBacklight`.

## Осталось сделать

### P0: зависимость от реального железа

- [x] **Aura на реальном HID (`0b05:1866`).** Проверено на ASUS-ноутбуке
      (Ryzen 7 4800H): подсветка меняет цвет после `asusctl aura effect
      static -c ff0000`. `IOHIDDeviceCreate` на PureDarwin возвращает `NULL`,
      работает fallback `IOHIDLibUserClient`: open (селектор `1`),
      setReport (селектор `13`, 3 scalar input, без output-аргументов),
      полный 64-байтный отчёт с report ID (как у Linux usbhid).
- [ ] **Проверка на реальном ASUS-ноутбуке (остальное).** Kext и ACPI
      `INIT`/`DSTS` подключились (см. раздел ниже), но на проверенной модели
      `profile_get` вернул `0xe00002c7` (unsupported, демон ушёл в mock),
      `leds get` после `leds set high` вернул `0`, датчики в отчёте были `0`,
      батарея — `Emulated`. Нужно проверить реальные ACPI-имена
      (`AMW0`/`ATKD`/`PNP0C14`/`ASUS010`), DevID профилей/датчиков/яркости/MUX,
      `IANE` и поведение `DEVS`/`DSTS`.
- [ ] **Яркость клавиатуры на реальном железе.** `asusctl leds set high`
      сообщает успех, но `leds get` возвращает `0`; проверить selector `6`
      (`0x00050021`) и sensor `8` на реальном WMI.
- [ ] **Профили на реальном железе.** `profile_get` (selector `3`) на
      проверенном ноутбуке вернул `0xe00002c7`; проверить DevID
      `0x00120075`/`0x00110019` и реализацию `DSTS`/`DEVS`.
- [ ] **CPU temp / вентиляторы / MUX на реальном железе.** Сейчас берутся
      только из WMI sensors `0`/`2`/`3`/`4`; проверить реальные значения и
      поведение при отсутствующем датчике.
- [ ] **Загрузка kext на обычной системе.** В минимальном образе PureDarwin
      `pdkext load` падает с `0xdc008004` (нет entitlement). Сейчас
      обходим встраиванием в boot kernel collection; нужно проверить
      штатную подпись/entitlement, установку в
      `/System/Library/Extensions` и `kextunload`.
- [ ] **Проверка P1 на железе.** Подтвердить запись `dgpu_disable`/`gpu_mux_mode`
      (и необходимость ребута), работу `one-shot charge`, push-уведомления
      hotkey через IOSharedDataQueue и прямое чтение батареи `IORegistry` на
      реальном ASUS; проверить `stop/free/clientClose` и повторное открытие
      user client под нагрузкой.

### P1: нереализованные функции

- [x] **GPU MUX запись / переключение режимов GPU.** В kext добавлены
      DevID `0x00090016`/`0x00090026`/`0x00090020` (запись `0..=1`) и
      selector `7 SetDev` (`[dev_id, value]`). `DarwinBackend::gpu_mux_set`
      переводит `0=Optimus`, `1=Integrated`, `4=Ultimate` в пару
      `dgpu_disable`+`gpu_mux_mode`, `gpu_mux_get` читает их обратно (имеется
      fallback на sensor `4` и mock). Проверено в QEMU с SSDT и mock;
      реальное переключение — в P0.
- [x] **Firmware attributes / `asusctl armoury`.** `asus_armoury_darwin.rs`
      предоставляет `dgpu_disable`, `gpu_mux_mode` (запись `0..=1`) и
      `egpu_connected` (только чтение); добавлены IPC `armoury_list/get/set`
      и CLI `asusctl armoury list/get/set`. TDP/PPT и `charge_mode` явно не
      выводятся: переносимого DevID для них нет. Проверено в QEMU.
- [x] **USB-устройства: AniMe, Slash, SCSI, XG Mobile.** Оставлены явными
      заглушками `USBRaw` с понятным отказом, unit-тестом на Darwin и
      сообщениями CLI; порт через IOKit USB не делался. Это выбранный
      вариант из TODO.
- [x] **Push-уведомления о hotkey из kext.** `AsusWMIUserClient` держит
      `IOSharedDataQueue` (память тип `0`, 64 события) и в
      `registerNotificationPort(type=0)` привязывает mach-порт;
      `pushHotkeyEvent` пишет в очередь и старую ring-очередь. Rust маппит
      память `IOConnectMapMemory64`, ждёт через `mach_msg` и читает очередь;
      при ошибке маппинга остаётся опрос selector `2`. В QEMU подтверждено
      `Hotkey push notifications enabled (queue 304 bytes)`.
- [x] **Прямое чтение батареи через IORegistry API.**
      `smart_battery_props()` читает `AppleSmartBattery` через
      `IOServiceGetMatchingService` + `IORegistryEntrySearchCFProperty`
      (`BatteryInstalled`, `CurrentCapacity`, `MaxCapacity`, `IsCharging`,
      `ExternalConnected`); `ioreg` и mock остались fallback. В QEMU без
      батареи возвращается `None`/mock.
- [x] **`one-shot full charge`.** Реализован как на Linux: запоминает
      текущий лимит в `base_charge_control_end_threshold`, ставит `100` через
      `charge_limit_set`, сохраняет конфиг. Проверено в QEMU (`previous limit
      80% saved`).
- [x] **Проверка безопасности `AsusWMIUserClient`.** Закрыты гонки
      `_notifyPort`/`_dataQueue` под `IOLock`, `stop/free` освобождают порт и
      очередь и обнуляют `_privileged`, `clientClose` снимает драйвер. Все
      селекторы `0..=7` проверяют privilege, число аргументов, whitelist
      DevID и диапазон значений. Стресс на реальной системе — в P0.

### P2: тесты, CI и документация

- [ ] **Тест `DarwinBackend` с mock-транспортом.** Сейчас проверяются mock
      backend и парсеры; нужен тест подмены `WmiClient`/ошибок для
      `cpu_temp`, `brightness`, `gpu_mux`, `hotkey_pop`.
- [ ] **`cargo test` на Linux-хосте.** Не проходит из-за отсутствующего
      `libudev` в окружении; нужен CI-образ с dev-пакетами или ограничение
      host-тестов только Darwin-таргетом.
- [ ] **Воспроизводимость сборки kext.** `kext/Makefile` всё ещё ищет
      `MacKernelSDK` в `/tmp/opencode/MacKernelSDK`; нужно задокументировать
      получение SDK и/или добавить путь через переменную/скрипт в CI.
- [ ] **Проверка `kextunload`/повторной загрузки.** В QEMU используется
      встроенный boot-KC, поэтому выгрузка kext не проверена.

## Статус проверки (2026-12-30)

- Реальное железо (ASUS, Ryzen 7 4800H, Aura HID `0b05:1866`): boot-KC образ
  загружается, `org.asuslinux.asusd` работает, `ioreg` показывает `AsusWMI`
  и `AsusWMIUserClient`, ACPI `INIT`/`DSTS` отвечают, подсветка Aura
  меняет цвет (`effect static -c ff0000`). Не подтверждено и требует
  проверки: `leds` (get вернул `0`), профили (`profile_get`
  `0xe00002c7`), датчики (`0`), батарея (`Emulated`), hotkey-события,
  запись GPU MUX и one-shot заряд.
- `cd kext && make bundle check test` — `MH_KEXT_BUNDLE x86_64`,
  `AsusWMIIds tests passed`; `iasl` собирает обновлённый
  `acpi/asuswmi-test.aml`.
- Сборка: `cargo build --release --target x86_64-apple-darwin -p asusd -p asusctl`.
- QEMU с kext + SSDT (`WITH_SSDT=1`): `QEMU kext E2E assertions passed` —
  backend `darwin-asuswmi+mock`, профили, лимит 80, one-shot 100% с
  сохранением базы 80, armoury list/get/set и range/read-only отказы,
  яркость 0..3, CPU temp 27.0 C, fan RPM, Aura mock-fallback, hotkey
  push-уведомления включены.
- QEMU без SSDT (`WITH_SSDT=0`): `QEMU kext E2E assertions passed` —
  backend `mock`, armoury через mock, без падений.
- `cd kext && make bundle check test` — `MH_KEXT_BUNDLE x86_64`,
  `AsusWMIIds tests passed`; `iasl` собирает SSDT без ошибок.
- Host `cargo test` для Linux не запущен: нет `libudev.pc`.
