# PureDarwin `AsusWMI.kext` — план разработки (60 пунктов)

Контракт на текущий момент: `rog-platform::backend::darwin::WmiClient` ищет
`IOServiceMatching("AsusWMI")`, открывает `IOServiceOpen(service, mach_task_self_, 0)`
и вызывает `IOConnectCallMethod` без struct-буферов:
- selector `0` (`GetStatus`): scalar input `[dev_id]`, scalar output `[status]`;
- selector `1` (`SetChargeLimit`): scalar input `[limit]`, без output;
- в текущем Rust-коде `platform_profile_get/set/choices` идут в mock, `fan_rpms`
  возвращает `(0,0,0)`; эталонный kext также содержит selector `2`
  (`PopHotkeyEvent`).

## Фаза 1: Аудит контракта `DarwinBackend` <-> `AsusWMI` и SDK окружения
- [ ] 1. Зафиксировать в `docs/kext_contract.md` вызовы `WmiClient::open` (`IOServiceMatching("AsusWMI")`, `IOServiceOpen(..., type=0)`), `call(selector=0, [dev_id] -> [status])`, `call(selector=1, [limit])` и отсутствие struct-аргументов в `rog-platform/src/backend.rs`.
- [ ] 2. Сверить коды `ASUS_WMI_DEVID_*` для `throttle_thermal_policy` (`0x00120075`), `platform_profile` (`0x00110019`) и лимита заряда (`0x00120057`) с `asus-wmi` и зафиксировать таблицу допустимых `dev_id`.
- [ ] 3. Составить таблицу DevID для датчиков температур (`ASUS_WMI_DEVID_THERMAL_CTRL`/CPU/GPU temp), вентиляторов (`ASUS_WMI_DEVID_CPU_FAN_CTRL`/`GPU_FAN_CTRL`), GPU MUX/dGPU (`ASUS_WMI_DEVID_GPU_MUX`/EGPU/DGPU), яркости и клавиш (`AURA_POWER`/KBD backlight) с точными hex-значениями из Linux `asus-wmi.h`/`asus-armoury`.
- [ ] 4. Проверить наличие XNU/IOKit-заголовков: `/tmp/xnu/iokit/IOKit/{IOService,IOUserClient,IOLocks}.h`, `/tmp/xnu/libkern/libkern/c++/OS{Object,Number,Data,Array,Dictionary}.h`, `/tmp/xnu/iokit/IOKit/IOKitKeys.h` и зафиксировать, что `IOACPIPlatformDevice.h` в них отсутствует.
- [ ] 5. Проверить тулчейн хоста: `clang++` (22.x), `ld64.lld`, `llvm-otool`, `llvm-nm`, `llvm-lipo`, `iasl`, `acpidump`; зафиксировать версии в `docs/kext_contract.md`.
- [ ] 6. Проверить состав `/tmp/apple-sdk` (только `System.tbd`, `IOKit.tbd`, `CoreFoundation.tbd`; нет `Kernel.framework`) и решить, какие заголовки и stub-библиотеки нужны для `MH_KEXT_BUNDLE`.
- [ ] 7. Настроить сборку `MH_KEXT_BUNDLE` без Apple code-signing: `clang++ -arch x86_64 -fno-exceptions -fno-rtti -nostdlib -DKERNEL -DKERNEL_PRIVATE -DAPPLE -DNeXT` и линковку `ld64.lld -arch x86_64 -bundle -nostdlib -Wl,-kext`; проверить на пустом `.o`.
- [ ] 8. Проверить, что PureDarwin-образ `/tmp/puredarwin-test.img` содержит `kextload`, `IOCatalogue`, `IOACPIPlatformDevice` и `AppleACPIPlatform`, и описать способ доставки `.kext` через `test_qemu.sh` (HTTP `10.0.2.2:8080` + ввод команд через QEMU monitor `sendkey`).

## Фаза 2: Каркас IOKit-драйвера `AsusWMI.kext` и `Info.plist`
- [ ] 9. Создать `kext/AsusWMI.h` с классом `AsusWMI : public IOService`, `OSDeclareDefaultStructors(AsusWMI)`, полями `_provider` (`IOACPIPlatformDevice *`), `_userClient` и объявлениями `probe/start/stop/free/message`.
- [ ] 10. Создать `kext/Info.plist` с `CFBundleIdentifier=org.asuslinux.AsusWMI`, `IOKitPersonalities.AsusWMI.IOClass=AsusWMI`, `IOProviderClass=IOACPIPlatformDevice`, `IOUserClientClass=AsusWMIUserClient` и `OSBundleLibraries` для `com.apple.kpi.iokit`/`com.apple.kpi.libkern`.
- [ ] 11. Добавить personalities и матчинг для ACPI-узлов `PNP0C14`, `ASUS010` и `ATK`/`AMW0`/`ATKD` через `IONameMatch`, не ломая загрузку на системах без ASUS ACPI.
- [ ] 12. Реализовать `probe(IOService *provider, SInt32 *score)` с `OSDynamicCast(IOACPIPlatformDevice, provider)`, проверкой `_UID == "ATK"` (или `_HID`) и возвратом `nullptr` для чужих ACPI-устройств.
- [ ] 13. Реализовать `init/free` с обнулением указателей и корректным освобождением ресурсов без утечек `OSObject`.
- [ ] 14. Реализовать `start(IOService *provider)` с `IOService::start`, `retain()` провайдера, начальным `callWMNB("INIT")` best-effort и `registerService()`.
- [ ] 15. Реализовать `stop(IOService *provider)` с отвязкой `_userClient`, `release()` провайдера, `_provider=nullptr` и вызовом `IOService::stop`.
- [ ] 16. Собрать каркас `AsusWMI.kext` с заглушками методов и проверить `plutil`/Python `plistlib` для `Info.plist`, а также `llvm-otool -hv` на тип `MH_KEXT_BUNDLE`.

## Фаза 3: Взаимодействие с ACPI (`IOACPIPlatformDevice`) и WMI-методами
- [ ] 17. Добавить `kext/compat/IOACPIPlatformDevice.h` с условным `__has_include` и объявлениями `evaluateObject(const char*, OSObject**, OSObject**, unsigned int, IOOptionBits)` и `evaluateInteger` для сборки без Apple SDK.
- [ ] 18. Реализовать поиск/проверку ACPI-узла `AMW0`/`ATKD` у провайдера (`getParentEntry`/`IOACPIPlatformDevice`) с логом `IOLog` и безопасным отказом при отсутствии узла.
- [ ] 19. Реализовать `callWMNB(method_id, dev_id, param, out_result)`: `OSNumber` arg0=`0`, arg1=`method_id`, `OSData` 20 байт (`dev_id` offset 0, `param` offset 4), вызов `evaluateObject("WMNB", &result, params, 3)`.
- [ ] 20. Реализовать константы методов `WMNB`: `INIT=0x54494E49`, `DSTS=0x53545344`, `DEVS=0x53564544` и разбор результата `OSNumber`/`OSData` с проверкой длины и `OSSafeReleaseNULL`.
- [ ] 21. Обработать отсутствие `WMNB`/`DSTS`/`DEVS`/`IANE` в QEMU: возвращать `kIOReturnNotFound`/`kIOReturnUnsupported`, писать `IOLog` `warn`, не разыменовывать null и не паниковать.
- [ ] 22. Реализовать безопасный `evaluateInteger("IANE", &event_code)` для `kIOACPIMessageDeviceNotification` (`0xFF`) и вызов `_userClient->pushHotkeyEvent(code)` при наличии клиента.
- [ ] 23. Реализовать helper чтения статуса `DSTS` для `dev_id` с жёсткой проверкой whitelist и диапазона результата до возврата в userspace.
- [ ] 24. Реализовать helper записи `DEVS` с проверкой `dev_id` по whitelist и допустимого значения параметра до вызова ACPI.
- [ ] 25. Добавить защиту от гонок/повторного входа в ACPI-вызовах: `IOLock` вокруг `callWMNB` или сериализация через workloop, без блокировок в `probe`.

## Фаза 4: Реализация целевых ASUS WMI DevID
- [ ] 26. Вынести все `ASUS_WMI_DEVID_*` и коды методов в `kext/AsusWMIIds.h` с комментариями и единым списком разрешённых DevID.
- [ ] 27. Реализовать лимит заряда `0x00120057`: `get` через `DSTS`, `set` через `DEVS` с kernel-валидацией `40..=100` и отклонением остальных значений `kIOReturnBadArgument`.
- [ ] 28. Реализовать чтение профиля платформы через `DSTS` для `0x00120075` (`throttle_thermal_policy`) с fallback на `0x00110019` (`platform_profile`) при `kIOReturnNotFound`/`kIOReturnUnsupported`.
- [ ] 29. Реализовать установку профиля через `DEVS` с маппингом `Balanced=0`, `Performance=1`, `Quiet=2` и отклонением значений вне `0..=2`.
- [ ] 30. Реализовать определение доступного профильного DevID при `start()` и кэширование выбранного `dev_id`/флага поддержки в `AsusWMI`.
- [ ] 31. Реализовать read-only чтение температур CPU/GPU через разрешённые `ASUS_WMI_DEVID_*` с возвратом миллиградусов/°C и ошибкой `kIOReturnUnsupported` при отсутствии метода.
- [ ] 32. Реализовать read-only чтение оборотов вентиляторов (или явный `kIOReturnUnsupported` для G15, если WMI-метод отсутствует); запись/управление вентиляторами запретить.
- [ ] 33. Реализовать read-only чтение состояния GPU MUX/dGPU через соответствующий DevID (без записи), с маскированием неподдерживаемых битов.
- [ ] 34. Реализовать чтение/запись яркости/подсветки клавиатуры только для whitelisted DevID; при отсутствии — `kIOReturnUnsupported`.
- [ ] 35. Реализовать единую функцию `asus_wmi_dev_allowed(dev_id)` и применять её во всех `externalMethod` и `callWMNB`-путях, возвращая `kIOReturnBadArgument` для остальных DevID.
- [ ] 36. Добавить host-тестируемую проверку whitelist/диапазонов (отдельный `kext/tests/test_ids.cpp` или `static_assert`-проверки), убедиться, что `limit<40`, `limit>100`, профиль `3/4` и чужие `dev_id` отклоняются.

## Фаза 5: Реализация `AsusWMIUserClient` (`IOUserClient`)
- [ ] 37. Создать `kext/AsusWMIUserClient.h` с классом `AsusWMIUserClient : public IOUserClient` и enum селекторов `0 GetStatus`, `1 SetChargeLimit`, `2 PopHotkeyEvent`, `3 ProfileGet`, `4 ProfileSet`, `5 SensorsRead`.
- [ ] 38. Описать таблицу `IOExternalMethodDispatch sMethods[]` с точными scalar/struct in/out counts для каждого селектора и проверить соответствие Rust-контракту.
- [ ] 39. Реализовать `AsusWMI::newUserClient(task_t, void*, UInt32, OSDictionary*, IOUserClient**)` с созданием `AsusWMIUserClient`, привязкой к провайдеру и возвратом `kIOReturnSuccess`.
- [ ] 40. Реализовать `initWithTask`, `start`, `stop`, `clientClose`, `free` с привязкой `_driver = OSDynamicCast(AsusWMI, provider)`, освобождением `IOLock` и отвязкой `setUserClient(nullptr)`.
- [ ] 41. Добавить проверку прав в `initWithTask`/`externalMethod`: `taskHasPrivilege(owningTask, kIOClientPrivilegeAdministrator)` (или актуальный XNU API), возвращать `kIOReturnNotPrivileged` для непривилегированных вызовов.
- [ ] 42. Реализовать `externalMethod` с проверкой `selector < kAsusWMIMethodCount`, вызовом `IOUserClient::externalMethod(selector, arguments, &sMethods[selector], this, reference)` и возвратом `kIOReturnBadArgument` для неизвестных селекторов.
- [ ] 43. Валидировать `scalarInputCount`/`scalarOutputCount` и `structureInputSize`/`structureOutputSize` в каждом методе; отклонять переполнения и неверные размеры до чтения буферов.
- [ ] 44. Защитить общее состояние (`_queue`, `_head`, `_tail`, `_driver`) через `IOLockLock/Unlock`; проверить отсутствие мёртвых блокировок и гонок при одновременных вызовах.
- [ ] 45. Реализовать методы `methodGetStatus`, `methodSetChargeLimit`, `methodPopHotkeyEvent`, `methodProfileGet`, `methodProfileSet`, `methodSensorsRead` с возвратом `kIOReturnNotReady` при отсутствии `_driver` и корректными `kIOReturn*` кодами.

## Фаза 6: Интеграция и синхронизация с `rog-platform` (`DarwinBackend`)
- [ ] 46. Обновить `WmiClient` в `rog-platform/src/backend.rs`: добавить вызовы селекторов `3`/`4`/`5` и `2` (hotkey), сохранив обратную совместимость `get_status`/`set_charge_limit`.
- [ ] 47. Переключить `DarwinBackend::platform_profile_get/set/choices` с mock на `WmiClient` с fallback на `MockBackend` при отсутствии kext или ошибке ACPI.
- [ ] 48. Оставить `charge_limit_get/set` через selector `0`/`1` с `dev_id=0x00120057`, проверкой `40..=100` в Rust и синхронизацией mock только в fallback-режиме.
- [ ] 49. Подключить `fan_rpms`/температуры/GPU MUX к селекторам `5`/`6` с возвратом нулей/предупреждений при `kIOReturnUnsupported` и обновлением `supports()`/`supported_properties`.
- [ ] 50. Проверить fallback-путь: при отсутствии сервиса `AsusWMI`, ошибке `IOServiceOpen` или отсутствии ACPI-методов `asusd` работает в mock-режиме, пишет `warn!` и не паникует.
- [ ] 51. Добавить тест/проверку контракта `WmiClient` (mock-транспорт или trait) и прогнать `cargo check --target x86_64-apple-darwin -p rog_platform -p asusd -p asusctl`.

## Фаза 7: Сборка, подпись/линкинг и загрузка в QEMU (PureDarwin)
- [ ] 52. Написать `kext/Makefile` (или `kext/build.sh`) для сборки `AsusWMI.kext/Contents/MacOS/AsusWMI` из `AsusWMI.cpp` и `AsusWMIUserClient.cpp` с `Info.plist` и воспроизводимым host-тулчейном.
- [ ] 53. Проверить бинарник: `file`/`llvm-otool -hv` показывает `MH_KEXT_BUNDLE` `x86_64`, `llvm-nm -u` не содержит неразрешённых userspace-символов, `llvm-otool -L` корректен.
- [ ] 54. Расширить `test_qemu.sh` доставкой `AsusWMI.kext` (tar/HTTP) в `/tmp/AsusWMI.kext`, выполнением `chown -R root:wheel`, `chmod -R 755` и загрузки через `kextload -v /tmp/AsusWMI.kext`.
- [ ] 55. Настроить загрузочные параметры QEMU/PureDarwin для kext-отладки (`-v`, `debug=0x144`, `kext-dev-mode=1` при необходимости) и сохранить полный serial-лог в `/tmp/opencode/qemu_kext_serial.log`.
- [ ] 56. Проверить в гостe: `kextload` возвращает успех, `ioreg -l -p IOService | grep -i AsusWMI` показывает сервис, `dmesg | grep -i AsusWMI` содержит `INIT`/`battery status`, kernel panic отсутствует; проверить `kextunload` при возможности.

## Фаза 8: Сквозное тестирование `asusd` + `asusctl` + `AsusWMI.kext` и документация
- [ ] 57. Подготовить тестовую ACPI SSDT (`kext/acpi/asuswmi-test.asl` + компиляция `iasl`) с `PNP0C14`/`ASUS010`, `AMW0`/`ATKD`, методами `WMNB` (обработка `INIT`/`DSTS`/`DEVS`) и `IANE`; передать в QEMU через `-acpitable file=...aml`.
- [ ] 58. Прогнать связку в QEMU с загруженным kext и SSDT: `asusd` (backend `darwin-asuswmi+mock`), `asusctl info`, `asusctl profile list/get/set`, `asusctl battery limit 80/info`, `asusctl aura ...`; зафиксировать выдачу и логи.
- [ ] 59. Проверить негативные сценарии: `asusctl battery limit 20` отклоняется CLI и kext (`kIOReturnBadArgument`), профиль `low-power`/`custom` отклоняется, при отсутствии ACPI/kext `asusd` не падает и уходит в mock.
- [ ] 60. Написать `docs/PUREDARWIN_KEXT.md` (сборка, установка `AsusWMI.kext` в `/System/Library/Extensions` или `/Library/Extensions` с `root:wheel`/`755`, `kextload`, `org.asuslinux.asusd.plist`, проверка `ioreg`/`dmesg`, удаление `kextunload`, троубшутинг) и актуализировать чекбоксы `TODO_KEXT.md`.
