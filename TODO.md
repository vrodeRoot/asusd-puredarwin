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
      mock и возвращает `sent=false`. Проверено в QEMU (ветка mock);
      на реальном ASUS HID не проверялось.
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

- [ ] **Проверка на реальном ASUS-ноутбуке.** QEMU-тест использует
      синтетическую SSDT (`kext/acpi/asuswmi-test.asl`). Нужно проверить
      реальные ACPI-имена (`AMW0`/`ATKD`/`PNP0C14`/`ASUS010`), DevID
      датчиков, яркости, MUX, `IANE` и поведение `DEVS`/`DSTS`.
- [ ] **Загрузка kext на обычной системе.** В минимальном образе PureDarwin
      `pdkext load` падает с `0xdc008004` (нет entitlement). Сейчас
      обходим встраиванием в boot kernel collection; нужно проверить
      штатную подпись/entitlement, установку в
      `/System/Library/Extensions` и `kextunload`.
- [ ] **Aura на реальном HID.** Код отправки и fallback готовы, но ветка
      `IOHIDDeviceSetReport` и запасной `IOConnectCallMethod(13)` не
      проверены на устройстве (в QEMU HID-устройства нет).
- [ ] **CPU temp на реальном железе.** Сейчас берётся только из WMI sensor
      `0`; проверить значения и поведение при отсутствующем датчике.

### P1: нереализованные функции

- [ ] **GPU MUX запись / переключение режимов GPU.** `gpu_mux_get` читает
      состояние, но `gpu_mux_set` возвращает `NotSupported`. Переключение
      Integrated/Ultimate/Hybrid (`dgpu_disable` + `gpu_mux_mode`,
      см. `GPU_MODE_SWITCHING_SUMMARY.md`) не реализовано.
- [ ] **Firmware attributes / `asusctl armoury`.** `asus_armoury_darwin.rs`
      — заглушка, `asusctl armoury` пишет «not supported». Нужно решить,
      какие атрибуты (TDP/PPT, `charge_mode`, `dgpu_disable`,
      `gpu_mux_mode`) доступны через WMI, и подтвердить DevID на железе.
- [ ] **USB-устройства: AniMe, Slash, SCSI, XG Mobile.** `usb_raw.rs` на
      Darwin — заглушка (`NotSupported`), подкоманды CLI не реализованы.
      Нужно портировать через IOKit USB или оставить явными заглушками с
      тестами/документацией.
- [ ] **Push-уведомления о hotkey из kext.** Очередь и IPC-опрос есть, но
      `registerNotificationPort` по-прежнему только сохраняет порт и не
      уведомляет userspace (нужен IODataQueue или аналог).
- [ ] **Прямое чтение батареи через IORegistry API.** Сейчас используется
      внешний `ioreg` и текстовый парсинг; лучше перейти на
      `IOServiceGetMatchingService`/`IORegistryEntrySearchCFProperty`.
- [ ] **`one-shot full charge`.** Явно отклоняется; нужен WMI-DevID или
      подтверждение, что функция недоступна на целевом железе.
- [ ] **Проверка безопасности `AsusWMIUserClient`.** Селектор `6` уже
      валидирует вход, но нужно проверить жизненный цикл
      `stop/free/clientClose`, гонки `IOLock`, повторное открытие и
      одновременные вызовы на реальной системе.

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

- `cd kext && make bundle check test` — `MH_KEXT_BUNDLE x86_64`,
  `AsusWMIIds tests passed`; `iasl` собирает обновлённый
  `acpi/asuswmi-test.aml`.
- Сборка: `cargo build --release --target x86_64-apple-darwin -p asusd -p asusctl`.
- QEMU с kext + SSDT (`WITH_SSDT=1`): `QEMU kext E2E assertions passed` —
  backend `darwin-asuswmi+mock`, профили, лимит 80, отказы, яркость 0..3,
  CPU temp 27.0 C, fan RPM, Aura mock-fallback.
- QEMU без SSDT (`WITH_SSDT=0`): `QEMU kext E2E assertions passed` —
  backend `mock`, без падений.
- Host `cargo test` для Linux не запущен: нет `libudev.pc`.
