# TODO: оставшиеся задачи PureDarwin-порта

Обновлено 2026-12-31. Выполненные пункты удалены; история в git.

## Загрузка kext

- [ ] **Загрузка kext на обычной системе.** В минимальном образе PureDarwin
      `pdkext load` падает с `0xdc008004` (нет entitlement). Сейчас
      используется встраивание в boot kernel collection; нужно проверить
      штатную подпись/entitlement, установку в
      `/System/Library/Extensions` и `kextunload`.

## Тесты, CI и документация

- [ ] **Тест `DarwinBackend` с mock-транспортом.** Нужен тест подмены
      `WmiClient`/ошибок для `cpu_temp`, `brightness`, `gpu_mux`,
      `hotkey_pop`.
- [ ] **`cargo test` на Linux-хосте.** Не проходит из-за отсутствующего
      `libudev` в окружении; нужен CI-образ с dev-пакетами или ограничение
      host-тестов только Darwin-таргетом.
- [ ] **Воспроизводимость сборки kext.** `kext/Makefile` ищет
      `MacKernelSDK` в `/tmp/opencode/MacKernelSDK`; нужно задокументировать
      получение SDK и/или добавить путь через переменную/скрипт в CI.
- [ ] **Проверка `kextunload`/повторной загрузки.** В QEMU используется
      встроенный boot-KC, поэтому выгрузка kext не проверена.
