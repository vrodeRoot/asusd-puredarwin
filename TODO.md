# TODO: оставшиеся задачи PureDarwin-порта

Обновлено 2026-12-31. Выполненные пункты удалены; история в git.

## Загрузка kext

- [ ] **Загрузка kext на обычной системе.** В минимальном образе PureDarwin
      `pdkext load` падает с `0xdc008004` (нет entitlement). Сейчас
      используется встраивание в boot kernel collection; нужно проверить
      штатную подпись/entitlement, установку в
      `/System/Library/Extensions` и `kextunload` на полной системе.
