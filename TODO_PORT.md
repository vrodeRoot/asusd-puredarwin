# PureDarwin port of asusctl/asusd — granular checklist

Legend: `[x]` done and verified, `[ ]` pending.

## Фаза 1: Аудит зависимостей и очистка воркспейса
- [x] 1. Проверить `gh auth status` и форкнуть `OpenGamingCollective/asusctl` в `vrodeRoot/asusctl`.
- [x] 2. Склонировать форк, создать ветку `puredarwin-port`.
- [x] 3. Добавить `test_qemu.sh`, `*.img` и артефакты в `.gitignore`, закоммитить; `TODO_PORT.md` хранится в репозитории.
- [x] 4. Удалить `rog-control-center` (GTK/Slint) и `simulators` (SDL2) из `workspace.members`.
- [x] 5. Убрать Linux-only сервисы (`asusd-user`, `asus-shutdown`) из default-members; оставить `asusctl`/`asusd`.
- [x] 6. Изолировать `udev` в `dmi-id`, `rog-profiles`, `rog-platform` под `cfg(target_os = "linux")`.
- [x] 7. Изолировать `zbus`/`zvariant` в `rog-aura`, `rog-anime`, `rog-slash`, `rog-profiles` под `cfg(target_os = "linux")`.
- [x] 8. Изолировать `inotify`, `mio`, `logind-zbus`, `nvml-wrapper`, `rusb`, `udev` в `asusd`/`rog-platform` под Linux.
- [x] 9. Проверить, что Linux-код не удалён и остаётся за `#[cfg(target_os = "linux")]`.

## Фаза 2: Портирование `dmi-id` и `config-traits`
- [x] 10. Реализовать `DMIID::new()` для macOS через `libc::sysctlbyname("hw.model")` + `ioreg`.
- [x] 11. Добавить fallback `ROG_MOCK_BOARD` и значения `Unknown` без паники.
- [x] 12. Добавить парсинг `board-id`, `IOPlatformProductName`, `IOPlatformManufacturer` из `ioreg`.
- [x] 13. Портировать `config-traits` пути на `/usr/local/etc/asusd` (с fallback на `/Library/Application Support/asusd`).
- [x] 14. Научить `asusd::config` загружать/сохранять `asusd.ron` на Darwin без `/etc`.
- [x] 15. Покрыть `dmi-id` юнит-тестом для mock-режима.
- [x] 16. Убедиться, что `cargo check --target x86_64-apple-darwin -p dmi_id` проходит.

## Фаза 3: Портирование `rog-aura`, `rog-anime`, `rog-slash` (USB HID)
- [x] 17. Добавить Darwin IOKit FFI (`IOHIDDevice`/`IOHIDDeviceSetReport`) в `rog-platform::hid_raw` (используется `rog-aura`/`asusd`).
- [x] 18. Реализовать поиск ASUS VID `0x0b05` и PID `0x1866`, `0x19b6`, `0x1854`, `0x1869`, `0x1862`.
- [x] 19. Реализовать fallback через `IOServiceOpen` + `IOConnectCallMethod` для PureDarwin без `IOHIDLib.plugin`.
- [x] 20. Заменить `rog-platform::hid_raw` на IOKit-реализацию под `cfg(target_os = "macos")`.
- [x] 21. Заменить `rog-platform::usb_raw` на IOKit-реализацию/заглушку без `rusb` на Darwin.
- [x] 22. Добавить dry-run/эмуляцию при отсутствии HID-устройства (лог `warn!`, не panic).
- [x] 23. Проверить сборку `rog_aura`, `rog_anime`, `rog_slash` под Darwin.
- [x] 24. Добавить тест формирования Aura-пакетов `0x5d 0xb3 / 0xb4 / 0xb5`.

## Фаза 4: Архитектура `PlatformBackend` в `rog-platform`
- [x] 25. Создать трейт `PlatformBackend` (board info, профили, лимит заряда, датчики, яркость, GPU MUX).
- [x] 26. Описать ошибки/результаты и сериализуемые типы состояний бэкенда.
- [x] 27. Реализовать `LinuxBackend` (обёртка над существующими sysfs/udev функциями).
- [x] 28. Оставить `RogPlatform::new()`/`AsusPower::new()` API совместимыми с `asusd`.
- [x] 29. Подключить выбор бэкенда через `cfg(target_os = "linux")` / `cfg(target_os = "macos")`.
- [x] 30. Задокументировать расширение бэкенда в `docs/` (PureDarwin backend).

## Фаза 5: Реализация Darwin/XNU и Mock-бэкендов
- [x] 31. Реализовать `DarwinBackend` с обращением к IOKit-сервису `AsusWMI` (IOConnectCallMethod).
- [x] 32. Реализовать чтение батареи/питания через `IORegistry`/`AppleSmartBattery` с fallback.
- [x] 33. Реализовать `MockBackend` с сохранением состояния в `/tmp/asusd-mock.json` (или `/var/lib/asusd`).
- [x] 34. Автоматически переключаться на `MockBackend` при отсутствии kext в QEMU.
- [x] 35. Запретить в mock/Darwin небезопасные операции (EC-порты, вентиляторы) по whitelist.
- [x] 36. Валидация лимита заряда `40..=100` и профилей `0/1/2` на всех бэкендах.
- [x] 37. Логировать `warn!` при отсутствии железа; проверить отсутствие `panic!`/`unwrap()` в рантайме.
- [x] 38. Покрыть `MockBackend` юнит-тестами get/set.

## Фаза 6: Замена D-Bus (`rog-dbus` -> `rog-ipc`)
- [x] 39. Создать крейт `rog-ipc` с Unix-сокетом `/var/run/asusd.sock` и JSON-протоколом.
- [x] 40. Реализовать `Request`/`Response`, `Client::call`, `Server::run`.
- [x] 41. Поддержать `ASUSD_SOCKET` override для тестов вне root.
- [x] 42. Реализовать серверные методы: `GetVersion`, `GetInfo`, `ListInterfaces`, `SupportedProperties`.
- [x] 43. Реализовать методы Aura (`SetAuraMode`, `AuraPower`, `GetBrightness`, `SetBrightness`).
- [x] 44. Реализовать методы профилей (`ProfileList/Get/Set/Next`) и батареи (`BatteryGet/SetLimit`).
- [x] 45. Сделать `rog-dbus` на Darwin тонкой обёрткой/заглушкой без `zbus`.
- [x] 46. Добавить интеграционный тест клиент-сервер на Unix-сокете.

## Фаза 7: Адаптация демона `asusd` и CLI `asusctl`
- [x] 47. Отключить `systemd`/`logind` проверки в `asusd` на Darwin, сохранить Linux-ветку.
- [x] 48. Написать Darwin `daemon` запуск IPC-сервера, применяющий конфиг и не падающий без железа.
- [x] 49. Добавить `launchd/org.asuslinux.asusd.plist` (`/Library/LaunchDaemons`).
- [x] 50. Переписать Darwin-ветку `asusctl` на `rog-ipc` (aura, profile, battery, info).
- [x] 51. Сохранить `asusctl --help` и все подкоманды argh.
- [x] 52. Проверить `asusctl aura static/off`, `asusctl profile`, `asusctl battery`, `asusctl info`.
- [x] 53. Убрать зависимость Darwin-сборки `asusctl`/`asusd` от `rog-anime`/`rog-slash`/`rog-scsi`/`rog-dbus`.

## Фаза 8: Кросс-компиляция под `x86_64-apple-darwin`
- [x] 54. Проверить доступные тулчейны (`rustup`, `clang`, `lld`, `/tmp/apple-sdk` tbd, PureDarwin SDK).
- [x] 55. Настроить `.cargo/config.toml` для `x86_64-apple-darwin` (линкер, `-F` / `-L`).
- [x] 56. Добиться `cargo check --target x86_64-apple-darwin` для `rog-aura`, `rog-profiles`, `dmi-id`.
- [x] 57. Добиться `cargo check --target x86_64-apple-darwin` для `rog-platform`, `asusd`, `asusctl`.
- [x] 58. Собрать release-бинарники `asusd` и `asusctl` (Mach-O x86_64), устранить ошибки линковки с `libSystem.B.dylib`, `IOKit`, `CoreFoundation`.

## Фаза 9: Развертывание и тестирование в QEMU
- [x] 59. Распаковать `puredarwin-minimal-2026.12.1.20261227.1632.fcc9cd1-x86_64.img.zst` в `/tmp/puredarwin-test.img` (`zstd -d -k`).
- [x] 60. Написать `test_qemu.sh` (KVM, образ, сеть user/hostfwd, серийная консоль, доставка бинарников).
- [x] 61. Загрузить PureDarwin в QEMU, снять лог загрузки XNU / `dmesg`.
- [x] 62. Доставить `asusd`/`asusctl`, запустить `asusctl --help`, `asusctl info`, `asusctl aura ...`.
- [x] 63. Проверить `launchd` plist и запуск демона, собрать итоговый отчёт.

## Фаза 10: Драйвер `AsusWMI.kext` и сквозная проверка в QEMU
- [x] 64. Добавить исходники `kext/` (`AsusWMI`, `AsusWMIUserClient`, `Info.plist`, `Makefile`, `kmod_info.c`, `compat/uacpi.h`), собрать `MH_KEXT_BUNDLE x86_64` без подписи и проверить `make bundle check test`.
- [x] 65. Поддержать PureDarwin без `IOACPIPlatformDevice`: привязка к `PDACPIPlatformExpert`, вызовы `WMNB`/`IANE` через uACPI API `PDACPIPlatform.kext`, отложенный старт после инициализации namespace.
- [x] 66. Подготовить `kext/acpi/asuswmi-test.asl`/`.aml` и встроить kext в boot kernel collection для QEMU (обход отказа `pdkext load` `0xdc008004`).
- [x] 67. Проверить в QEMU `ioreg`-сервис `AsusWMI`, `IOLog` `INIT`/`DSTS`, backend `darwin-asuswmi+mock`, смену профиля и лимита заряда, негативные сценарии и mock-fallback без SSDT/kext.
- [x] 68. Задокументировать сборку, установку и QEMU-проверку в `docs/PUREDARWIN_KEXT.md`, обновить `README.md`, `README.ru.md`, `TODO_KEXT.md` и `docs/kext_contract.md`.
