# План интеграции перевода озвучки (VOT) в Stream Tube

## Цель

Добавить в Stream-Tube-Desktop перевод озвучки на русский (и другие языки) через
self-hosted vot-cli, развернутый в docker-compose на соседнем хосте.

## Архитектура (принята)

vot-cli не имеет серверного режима, поэтому между ним и клиентом стоит тонкий
HTTP-мост **vot-bridge** (Bun, один контейнер):

```
Stream Tube (хост A)                vot-bridge (хост B, docker-compose)
┌──────────────────────┐   HTTP     ┌─────────────────────────────────┐
│ Player.toggle_vot()  │ ─────────► │ POST /v1/translate              │
│ api/vot.rs (poll)    │ ◄───────── │   dedup: sha1(videoId|reslang)  │
│ vot_audio: Option    │            │   кеш на диске + LRU            │
└──────┬───────────────┘            │ GET /audio/:file  (Range!)      │
       │ EDL-источник               └──────────────┬──────────────────┘
       ▼                                           ▼
  mpv: edl://видео(googlevideo/прокси);аудио(мост)   vot-cli (--json --no-title)
```

- Режим v1 — **замена** аудиодорожки переведённой (не микс «оригинал тихо +
  перевод поверх»). ~~Реализовано два бэкенда:~~ см. ниже — mix и replace
  готовы, плюс два бэкенда: bridge и local.
- Два бэкенда перевода (vot_backend в settings.json): `"bridge"` — HTTP-мост
  vot-bridge на соседнем хосте (по умолчанию) и `"local"` — vot-cli.exe
  запускается на машине пользователя (`vot_cli_path`, как ytdlp_path), кеш в
  `<data_dir>/vot/`.
- Стабильные URL кеша моста, а не прямые ссылки Яндекса (те истекают) →
  seek/перезапуск потока в mpv работает.
- Только VOD; для live — осознанный запрет с тостом.

## Статус: реализовано, НЕ скомпилировано

### Хост B — `vot-bridge/` (новое)

| Файл | Содержимое |
|---|---|
| `vot-bridge/server.ts` | Bun-сервер: POST /v1/translate (dedup, cache hit после рестарта), GET /v1/translate/:id, GET /audio/:file с поддержкой Range, GET /health; семофор 2×vot-cli, hard-kill 240 c, LRU-лимит кеша, опциональный Bearer |
| `vot-bridge/Dockerfile` | oven/bun + vot-cli (`bun add -g`, `BUN_INSTALL=/usr/local`) + python3 + yt-dlp standalone (нужен vot-cli для свежих роликов) |
| `vot-bridge/docker-compose.yml` | volume `./cache:/data/cache`, healthcheck, env: BRIDGE_TOKEN, MAX_CONCURRENCY, CACHE_MAX_GB, JOB_TIMEOUT_S |

### Хост A — Stream Tube (патчи)

| Файл | Изменение |
|---|---|
| `src/api/vot.rs` | **новый** — клиент моста: POST + опрос статуса (1 Гц, таймаут 300 c), ureq 3 / anyhow, блокирующий вызов под `blocking`-пул |
| `src/api/mod.rs` | `pub mod vot;` |
| `src/player/controller.rs` | поля `vot_audio`, `vot_loading` (сброс в `play()`); `toggle_vot()` с паттерном `load_serial`; в `load_current()` ветка `Adaptive` подменяет аудио-плечо EDL (переживает смену качества и seek) |
| `src/player/view.rs` | пункт «Voice-over translation: off/on/loading…» в меню *Audio track* |
| `src/store.rs` | настройки: `vot_bridge_url`, `vot_token`, `vot_reslang` (по умолчанию `"ru"`), `#[serde(default)]` на уровне структуры |

### Git-состояние форка

- Форк `sardigital/Stream-Tube-Desktop` == апстрим == локальный HEAD
  (`4cea6ee`) — расхождений нет.
- Все правки лежат **незакоммиченными** в рабочем дереве (`git status`: 4
  изменённых файла + `src/api/vot.rs` + `vot-bridge/`).
- Remotes: `origin` → форк sardigital, `upstream` → Avaneesh-Inamdar.

## Деплой

```bash
# хост B:
cd vot-bridge && BRIDGE_TOKEN=<секрет> docker compose up -d --build

# проверка моста:
curl -s -X POST http://hostB:8810/v1/translate \
  -H 'Content-Type: application/json' \
  -H "Authorization: Bearer <секрет>" \
  -d '{"url":"https://www.youtube.com/watch?v=X98VPQCE_WI","reslang":"ru"}'
# затем GET /v1/translate/<id> → {"status":"done","audio_url":"/audio/<id>.ru.mp3"}

# хост A — settings.json Stream Tube:
#   "vot_bridge_url": "http://hostB:8810",
#   "vot_token": "<секрет>",
#   "vot_reslang": "ru"
```

Формы в UI настроек нет — значения правятся файлом (добавить форму — отдельный шаг).

## Верификация и риски

- [x] **`cargo check --locked`** — выполнен в Docker (WSL Ubuntu, docker.io
  29.1.3, cargo 1.100.1): компиляция без ошибок. Единственный warning
  (`embed-resource` unused) существовал до наших правок.
- [x] **`cargo test --locked`** — 156 passed / 0 failed / 31 ignored
  (ignored — сетевые тесты репо), включая тест клиента
  `api/vot.rs::fails_without_configured_bridge`.
- [x] Ручной прогон моста: перевод скачивается, seek работает, mix/replace
  переключаются, «следующее видео после перевода» грузится без рестарта
  (фикс сброса lavfi-complex).
- [x] Ручной прогон локального бэкенда: vot-cli из `vot_cli_path`, кеш в
  `<data_dir>/vot/`, mpv принимает локальные пути в EDL.

### Найденные и исправленные ошибки компиляции (первый прогон)

1. `PlaybackStream::Adaptive(Option<&StreamFormat>, Option<&StreamFormat>)` —
   вариант держит Option, а не ссылку; ветка перевода теперь покрывает и
   audio-only (переведённая дорожка становится единственным источником).
2. view.rs: E0502 — `pl` (иммутабельный займ из `player.read(cx)`) читался
   после `header(..., cx)`; флаги вынесены в локальные переменные до вызова.
3. Dockerfile.dev: `apt-get --no-install-recommends` не ставил
   `ca-certificates` (Recommend у curl) — rustup молча падал, а `curl | sh`
   возвращал exit 0 (пустой stdin у sh). Исправлено: явный пакет + скачивание
   скрипта в файл.

### Docker-сборка (Dockerfile.dev / docker-compose.dev.yml)

- Сборка образа: `docker compose -f docker-compose.dev.yml build`
- Проверка: `docker compose -f docker-compose.dev.yml run --rm check`
- Тесты: `docker compose -f docker-compose.dev.yml run --rm test`
- Кеш (`target/`, cargo registry) в named-томах `stb-target`/`stb-registry`/
  `stb-cargo-git` — повторные прогоны инкрементальные.
- Важно: исходники для сборки держать в ext4 WSL (`~/stb`), а не на `/mnt/d` —
  9p-маунт замедляет IO сборки в разы. Синхронизация правок: повторный
  `cp -a` из репо (или `rsync` без `target/`).

## Границы v1 (осознанные)

1. ~~Замена дорожки, а не наложение~~ — реализованы оба режима: `vot_mode`
   = `"mix"` (по умолчанию; оригинал приглушён до `vot_original_volume`,
   по умолчанию 0.15, перевод поверх через `lavfi-complex` + `amix
   normalize=0`) и `"replace"` (только перевод). Режим и громкость — в
   settings.json.
2. HLS/muxed-фоллбеки и audio-only играют оригинал.
3. Cookies для возрастных видео не пробрасываются (у vot-cli есть `--cookies`).
4. `/audio` без авторизации — сознательно (mpv не передаёт заголовки в EDL);
   для недоверенной сети — reverse-proxy + Basic в URL mpv.
5. Дорожка заменяется только когда стрим идёт по ветке `Adaptive` (обычный
   случай для YouTube 360p+).

## Возможные следующие шаги

- Коммит в ветку `feature/vot-translation` и пуш в форк.
- `cargo check` / сборка (нужен тулчейн: rustup + MSVC + libmpv-2.dll в `third_party/`).
- Форма настроек моста в UI (по аналогии с полем `ytdlp_path`/`proxy`).
- i18n-строки для новых пунктов меню (каталоги `src/i18n.rs`).
- Микс-режим оригинала и перевода (`lavfi-complex`).
