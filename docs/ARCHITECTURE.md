# Архитектура Habits Mobile

```
Slint UI (crates/presentation/ui)
        │  actions / AppState global
        ▼
AppController (crates/presentation/src/controller/*)
        │  use cases, view-model, undo stack
        ▼
habits-application (сценарии, отчёты, экспорт, напоминания)
        │  ports (traits)
        ▼
habits-domain (сущности, расписания, серии, настройки, ошибки)
        ▲
        │  реализации портов
habits-infrastructure (SQLite/rusqlite, миграции, шифрованные копии, файлы)
        ▲
habits-analytics (чистые расчёты: статистика, корреляции, достижения)
```

## Правила зависимостей

- `habits-domain` не знает о I/O, БД, UI и времени системы: время приходит через
  трейт `Clock`.
- `habits-analytics` — чистые функции без обращений к базе и сети.
- `habits-application` зависит только от доменных портов; тесты используют
  in-memory реализации из `test_support`.
- `habits-infrastructure` реализует порты (`HabitRepository`, `SleepRepository`,
  `JournalRepository`, `TimeEntryRepository`, `SettingsRepository`,
  `NotificationRepository`, `UnitOfWork`).
- `habits-presentation` — composition root: собирает SQLite и сервисы в
  `services.rs`, связывает Slint-действия с контроллером. Никакой бизнес-логики
  в разметке.

## Поток данных

1. Пользователь нажимает элемент Slint → `Actions.*` callback.
2. `AppController` (по экранам: `today`, `habits`, `journal`, `sleep`, ...)
   вызывает сценарий приложения.
3. Сценарий валидирует данные доменом и сохраняет через репозиторий.
4. Контроллер обновляет `AppState`/модели и при необходимости применяет тему.
5. Тяжёлая аналитика выполняется в фоновом воркере с generation-счётчиком.

## Данные

- SQLite (`rusqlite`, bundled), WAL, `synchronous=NORMAL`, пул 2 соединения,
  кэш 2 МБ, `mmap` выключен.
- Миграции строго вперёд, по одной транзакции на шаг; перед миграцией
  существующей базы создаётся проверенный снимок.
- Схема v8: добавлены поля планирования привычек (`start_date`, `end_date`,
  `direction`, `motivation`, `cue`, `if_then`, `reminders_json`, `updated_at`),
  расширенные отметки (`updated_at`, `difficulty`, `skip_reason`,
  `timezone_offset_minutes`, `events_json`), контекст сна (`latency_minutes`,
  `awakenings`, `awakening_minutes`, `factors_json`, `updated_at`), метаданные
  времени (`updated_at`, `started_at`, `ended_at`, `habit_id`,
  `interruption_reason`, `project`), контекст дневника (`entry_time`,
  `mood_tags_json`) и таблица версий расписаний `habit_schedules`.
- `user_version` проверяется при открытии: база новее приложения не открывается.

## Безопасность и приватность

- Нет разрешения `INTERNET`, сетевых крейтов, аккаунтов и телеметрии.
- `allowBackup=false`, правила извлечения данных исключают облачную копию ОС.
- Шифрованные копии `.hbk`: Argon2id + XChaCha20-Poly1305, пароль не хранится.
- Паника Rust пишет локальный `crash-report-*.txt` рядом с базой и никуда его не
  отправляет.
- Импорт ограничен по размеру и числу записей, проверяется до записи, пишется
  одной транзакцией; перед импортом создаётся снимок `pre-import`.
- Полное удаление данных (`wipe_all_data`) очищает все пользовательские таблицы
  одной транзакцией и удаляет локальные файлы копий после подтверждения словом.

## Тестирование

- `cargo test --workspace` — 355 тестов (domain, analytics, application,
  infrastructure + integration, presentation, edge cases).
- `cargo clippy --workspace --all-targets -- -D warnings` и
  `cargo fmt --all -- --check` — чистые.
- CI: `.github/workflows/ci.yml` (fmt, clippy, test).
