# Формат экспорта Habits (JSON)

Экспорт создаётся кнопкой «Экспортировать все данные» (Настройки → Данные) или
функцией `export_json_selected`. Файл полностью читается без приложения.

## Верхний уровень

| Поле | Тип | Описание |
|---|---|---|
| `format` | строка | Всегда `"habits-export"`. |
| `version` | число | Версия формата (`1`). Новые необязательные поля добавляются без смены версии; несовместимые изменения увеличивают версию. |
| `exported_on` | `YYYY-MM-DD` | Локальная дата экспорта. |
| `settings` | объект | Настройки `AppSettings` (тема, цели, уведомления, доступность). Может отсутствовать при выборочном экспорте. |
| `habits` | массив | Привычки: `id`, `name`, `category`, `schedule` (`type`: `daily`, `weekdays`, `times_per_week`, `every_n_days`, `month_days`, `times_per_month`, `nth_weekday_of_month`), `target`, `unit`, `color`, `icon`, `direction` (`at_least`/`at_most`), `start_date`, `end_date`, `motivation`, `cue`, `if_then`, `reminders`, `subtasks`, `weekday_targets`, `next_habit_id`, `created_at`, `updated_at`. |
| `habit_entries` | массив | Отметки: `habit_id`, `entry_date`, `amount`, `target_snapshot`, `completed`, `skipped`, `note`, `logged_at`, `updated_at`, `difficulty`, `skip_reason`, `timezone_offset_minutes`, `events`. |
| `sleep_records` | массив | Сон: `sleep_date`, `kind` (`night`/`nap`), `bedtime`, `wake_time` (RFC 3339 с Offset), `quality` 1–5, `note`, `slot`, `latency_minutes`, `awakenings`, `awakening_minutes`, `factors`, `updated_at`. |
| `time_entries` | массив | Время: `entry_date`, `category` (`useful`/`neutral`/`wasted`), `activity`, `minutes`, `note`, `created_at`, `updated_at`, `started_at`, `ended_at`, `habit_id`, `interruption_reason`, `project`. |
| `journal_entries` | массив | Дневник: `entry_date`, `title`, `content`, `mood`, `energy`, `tags`, `mood_tags`, `entry_time`, `pinned`, `created_at`, `updated_at`. |

## Выборочный экспорт

`ExportSelection` позволяет выключить любые разделы; отсутствующий раздел при
импорте считается пустым. Экспорт всегда сохраняет `format`, `version`,
`exported_on`. Пример: `ExportSelection::journal_only()` выгружает только
дневник.

## Импорт

`import_json` сначала проверяет документ целиком (размер ≤ 32 МБ, ≤ 200 000
записей, формат дат, ссылки на привычки), затем пишет всё одной транзакцией.
Импорт идемпотентен: записи сопоставляются по стабильным UUID и обновляются.
Перед импортом из интерфейса автоматически создаётся обычная резервная копия
`pre-import`.

## Безопасность

Экспорт содержит личные данные в открытом виде. Для переноса на другое
устройство используйте зашифрованную копию `.hbk` (Argon2id +
XChaCha20-Poly1305). Приложение не отправляет файлы в сеть.
