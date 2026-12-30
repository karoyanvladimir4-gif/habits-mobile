# Product

<!-- impeccable:product-schema 1 -->

## Platform

android

## Users

People who want to keep small daily routines — habits, sleep, focused time, a short
diary — and see honest progress over weeks without an account, cloud or
subscription. Primary scene: a phone in one hand, often a budget or older Android
device (Android 8.0+, arm64), in short check-ins in the morning, during the day and
before bed. Interface languages: Russian, Armenian, English.
*(Inferred from the existing project README, feature set and the explicit brief;
no user interview was held.)*

## Product Purpose

A private, fully offline tracker for habits, sleep, naps, time, journal and weekly
review. Success means: checking a habit takes one tap from the home screen; the
day's state is understood in seconds; a week or a month later the user can see
patterns (streaks, correlations, recommendations) built only from their own data
stored on the device.

## Positioning

The whole self-tracking suite — flexible habit schedules, sleep, time tracking
with a timer, diary, weekly review, 52 configurable progress charts and 12
achievements — in one small Rust-native app that requests zero Android
permissions and never touches the network.

## Operating Context

- One-handed phone use, short frequent sessions, occasional long sessions for
  diary or analysis.
- Works offline; no Google Play Services, no WebView, no background services.
- Data stays on the device: SQLite database and backups in private app storage,
  exports (JSON/CSV/ICS/Markdown/HTML) in the app's external files folder.
- Reminders are shown inside the app while it is open.

## Capabilities and Constraints

- Existing capabilities are preserved: onboarding, quick capture, habits (daily,
  weekdays, N per week, every N days; archive, pin, templates, goals, challenge,
  pauses, excused skips, notes, 12-week history; quick add by typing a name or
  pressing Enter, one-tap add from localised suggested habits, full-screen habit
  editor), Today (overall productivity across the whole history 0–100,
  today's focus 0–100, sleep, naps, time tracking, Pomodoro, journal note),
  calendar (month/week), journal (mood, energy, tags, prompts, search, memories,
  export), weekly review, insights (periods 7/30/90/365, charts, categories,
  recommendations, achievements, export MD/JSON/CSV/HTML), global search, undo
  toasts, settings (language, font scale 85–115%, start page, 12 feature
  switches, goals, Pomodoro, backups, reset, replay onboarding, help).
- Personalization (v0.4, additive — existing capabilities untouched):
  personalized home screen (22 cards with visibility, drag order, compact and
  large variants, live preview), sleep schedule with weekends, multiple sleep
  periods per day, selectable visible sleep parameters and a manual sleep
  journal (add / edit / delete), configurable analytics (25 blocks with order
  and compact variants, module-aware filtering), seven notification categories
  with time / weekdays / frequency, appearance (light / dark / system, 8
  palettes, custom colours with automatic WCAG contrast correction, corner
  radius, density, UI size, icon style, energy saving), additional formats
  (12/24h clock, date format, time zone, week start, statistics auto-refresh),
  habit icons (21 authored glyphs) and tracking type presets. Schema v7 adds
  `habits.icon` and sleep period slots additively; settings model v2 migrates
  and repairs older blobs field by field.
- Constraints: Rust 2024 + Slint 1.19 (Android backend, Skia), SQLite (bundled,
  WAL). Android 8.0+ (API 26), arm64-v8a only. APK must stay small (weak
  devices), zero permissions, no network. Touch targets must be comfortable on
  small screens; layout must survive 320–430 dp widths, font scaling up to 115%
  and long Russian/Armenian/English strings.
- Design must not change stored data, database schema, controllers' behaviour or
  feature set.

## Brand Commitments

- Product name: «Привычки» (Android launcher label), "Habits" in English,
  «Սովորություններ» in Armenian; desktop/preview title "Habits".
- Brand mark (Dec 30 2026): a cream stone archway with stairs leading up to a
  burning brazier — a warm ember flame on pale stone against a dark charcoal
  studio backdrop, inside a rounded-square tile with transparent corners. Source
  asset `assets/habits-icon-256.png`, preview `docs/icon.png`; used as the
  Android adaptive launcher icon (with `#2A2A2E` background), the legacy launcher
  PNGs and the onboarding emblem. Keep the supplied artwork; do not replace it
  with a monogram.
- Tone: calm, respectful, honest, no gamified hype, no guilt, no ads.
- Offline and privacy are part of the promise and must stay visible in copy.

## Evidence on Hand

- Repository: `C:\Users\Admin\OneDrive\Desktop\проекти\habits_mobile` — README,
  Rust crates (`domain`, `analytics`, `application`, `infrastructure`,
  `presentation`), Slint UI (`crates/presentation/ui`), 213 passing tests.
- Real interface screenshots in `docs/screenshot-*.png` (390×620 logical phone
  viewport, light and dark, Russian and English).
- Demo data generator used during development for realistic habit/sleep/time/
  diary content (not shipped with the app).

## Product Principles

1. One tap for the daily act; depth on demand.
2. Honest, legible numbers — never decorative statistics.
3. Everything stays on the device; the interface never asks for trust it cannot
   show (no accounts, no network states).
4. Calm under pressure: the UI works for someone tired, in a hurry, on a cheap
   phone, in bright daylight or in bed at night.
5. Consistency over novelty: one visual vocabulary across all eight screens,
   overlays and both themes.

## Accessibility & Inclusion

- WCAG AA contrast for text (4.5:1 body, 3:1 large) and 3:1 for controls/icons
  in both light and dark themes; state is never conveyed by colour alone.
- Touch targets: 48×48 dp where possible, never below 44×44 dp for primary
  actions, with visible pressed/focus/disabled states.
- Respects the in-app font-scale setting (90–130%); all layouts are vertical and
  text wraps/elides instead of clipping. Reduced motion: motion is limited to
  short state changes (≤200 ms) and does not block content.
- Three interface languages (ru, hy, en); dynamic strings remain Russian as in
  the desktop original — static labels, buttons, hints and page titles translate.
