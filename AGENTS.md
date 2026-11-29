# AniMex development instructions

## Временные файлы и рабочие копии

- Перед завершением задачи удаляйте созданные для неё временные файлы и папки,
  когда они больше не нужны. Это касается черновых тестов, результатов прогонов,
  временных каталогов сборки и рабочих копий Git (`worktree`).
- Перед удалением рабочей копии проверьте, что нужные изменения и артефакты
  сохранены в другом месте, затем используйте `git worktree remove`. Сохраняйте
  пользовательские файлы, нужные результаты и рабочие копии, которые ещё используются.

## Local builds and releases

- Собирать расширения должен разработчик или агент, который меняет их код.
  После изменений публикуемых модулей запускайте из корня
  `pwsh -NoProfile -File scripts/release.ps1`: тесты SDK и модулей, WASM,
  подписанные пакеты и каталоги GitHub/VPS. Для проверки без ключа используйте
  `pwsh -NoProfile -File scripts/build.ps1 -Test -Unsigned` и сообщите, что
  подписанный выпуск ещё не подготовлен.
- Если меняются байты опубликованного расширения, повысьте `version` в его
  `module.json`; прежнюю версию нельзя переиздавать с другим содержимым.
- Каждую новую версию расширения публикуйте в GitHub Releases как часть задачи.
  После коммита и push в `main` запускайте
  `pwsh -NoProfile -File scripts/release.ps1 -Publish`. Если изменилась версия
  одного расширения, укажите `-ModuleId <id>`, чтобы переиспользовать пакеты
  остальных. Пользователь обновляет расширения из GitHub, поэтому проверьте,
  что `releases/latest/download/index.json` содержит новую версию и её пакет
  доступен по ссылке из индекса. Не меняйте опубликованные assets.
- Используйте существующий `ANMX_SIGNING_KEY` или внешний файл
  `~/.animex/signing-key.private`. Не выводите seed, не сохраняйте его в Git
  и не создавайте новый ключ для обхода ошибки: приложения доверяют старому.
- GitHub Actions не нужен для локального выпуска. Не запускайте сборку на VPS:
  сервер только проверяет подписи и зеркалирует готовые assets.
  См. [локальный выпуск](docs/releasing.md).

## Extension dependencies and app compatibility

module.json может объявлять зависимости и диапазон совместимости с приложением:

```json
"dependencies": [{ "id": "org.example.helper", "requirement": ">=1.2.0 <2.0.0" }],
"app_compatibility": { "min_app_version": ">=0.1.0", "max_app_version": "<2.0.0" }
```

`requirement` — npm-подобный semver-диапазон (`=`, `>=`, `>`, `<`, `<=`, точная
версия, `*`, `^`, `~`, частичные `1.2`/`1` и `1.x`/`1.2.*`; `||` не поддерживается).
Поля валидируются `anmx pack`. Хост показывает зависимости в диалоге установки,
проверяет диапазон при установке/активации версии и перечисляет обратные
зависимости при удалении. Несколько версий одного расширения хранятся одновременно:
активная — ровно одна, переключение через карточку «Версии расширения».

## Module data caching

- Source and tracker metadata must use the application's shared output cache by
  default. New modules automatically use this host-owned functionality; do not
  add independent frontend caches with hard-coded lifetimes.
- Route frontend metadata reads through the `module_data` API wrappers and the
  backend's cached metadata dispatcher. When adding a new metadata method,
  register its cache policy and include its full normalized arguments in the key.
  Include module identity/version, module binary fingerprint and cache schema in
  the namespace so updates and different providers cannot share stale results.
- Lifetimes are settings, not per-component constants: sources default to 1 day,
  tracker title/search/episode/statistics data to 3 days, and tracker
  character/staff/video/image/related/similar data to 7 days. Preserve user choices
  and apply lifetime changes to existing records on the next cache read.
- Show compact, muted provenance (`Данные от …`) where cached data is displayed.
  Provide a small outline refresh icon for that exact section/provider, including
  successful empty results. Use cache metadata from the backend for freshness;
  do not infer that data is cached merely because a request finished.
- Explicit refresh must bypass successful data caches at every applicable layer,
  including in-memory UI caches and a module's own data cache. Preserve request
  pacing, retry limits, negative-response protection and circuit breakers. Use
  the scoped `cache.force_refresh` host configuration for first-party module
  caches; new modules with their own data cache must honor it.
- Cache successful output values, including empty lists and unsupported/null
  capability results. Do not cache exceptions or overwrite the last successful
  value after a failed refresh. Retain visible successful data while reporting
  refresh errors. Protect against late responses after navigation or cache clear.
- Keep cache storage bounded. Ordinary metadata persists between app launches;
  results recursively containing a non-null `sourceRef` (opaque playback payload)
  are memory-only and must never be written to disk. This applies to the complete
  result, including nested episode/catalog items. Do not strip or alter the
  playback reference to make a result persistable. Global cache clearing must
  invalidate disk records, host memory and frontend provenance.
- Do not cache playback credentials, resolved stream URLs, player handles,
  side-effecting commands or authentication data through this metadata cache.
- Verify key isolation, expiry, persistence, forced refresh, failed refresh,
  concurrent identical reads and global clearing when changing this layer.

See [the module cache contract](docs/contracts/module-cache.md) for IPC fields,
policy groups and frontend behavior.
