---
name: Habits — «Очаг» (Hearth)
description: A warm-stone almanac — limestone paper, charcoal ink, one ember accent for action, a deeper flame for streaks and quick capture, serif display type.
colors:
  limestone-paper: "#F1EDE5"
  sheet: "#FBF9F4"
  sheet-tint: "#E9E3D8"
  field: "#ECE6DB"
  hairline: "#DED7C9"
  rule-strong: "#918879"
  charcoal-ink: "#211E1A"
  slate-muted: "#5D564C"
  slate-faint: "#6D665B"
  ember: "#C0491F"
  ember-deep: "#9A3716"
  ember-wash: "#F8E2D5"
  flame: "#B8421A"
  flame-bright: "#FF9A63"
  flame-wash: "#FBE3D4"
  done-green: "#2F7A58"
  done-wash: "#DCEBE1"
  sleep-indigo: "#3D5A80"
  waste-amber: "#8A5A12"
  alert-red: "#B3261E"
  charcoal-band: "#1D1F21"
  charcoal-band-text: "#F6F1E7"
  charcoal-band-muted: "#B9B1A3"
  charcoal-band-rule: "#383C40"
  night-paper: "#131416"
  night-sheet: "#1C1E21"
  night-tint: "#25282C"
  night-rule: "#32363B"
  night-ink: "#F2EDE4"
  night-muted: "#B5AEA1"
  night-ember: "#FF9D6B"
  accent-ultramarine: "#2447E0"
  accent-ultramarine-night: "#9DB2FF"
  accent-moss: "#2F6F4F"
  accent-moss-night: "#86D4AC"
  accent-plum: "#7A3E8F"
  accent-plum-night: "#D5A6E8"
typography:
  day-numeral:
    fontFamily: "\"serif\" (Noto Serif on Android), 600"
    fontSize: "54px"
    letterSpacing: "-1.5px"
  page-title:
    fontFamily: "\"serif\" (Noto Serif on Android), 700"
    fontSize: "28px"
    letterSpacing: "-0.4px"
  section-title:
    fontFamily: "\"serif\" (Noto Serif on Android), 700"
    fontSize: "20px"
    letterSpacing: "-0.2px"
  habit-name:
    fontFamily: "Roboto, 600"
    fontSize: "15px"
  figure:
    fontFamily: "Roboto, 300"
    fontSize: "28px"
    letterSpacing: "-0.8px"
  body:
    fontFamily: "Roboto, 400"
    fontSize: "14px"
  label:
    fontFamily: "Roboto, 600"
    fontSize: "12px"
  button:
    fontFamily: "Roboto, 700"
    fontSize: "13–14px"
  caption:
    fontFamily: "Roboto, 500"
    fontSize: "11.5px"
rounded:
  micro: "2px"
  mark: "3px"
  dot: "4px"
  meter: "5px"
  tag: "7px"
  stamp: "9px"
  control: "10px"
  chip: "21px (pill)"
  tile: "13px"
  icon-button: "14px"
  control-lg: "14px"
  nav-pill: "16px"
  sheet: "18px"
  bottom-sheet: "22px"
spacing:
  gap: "8–14px"
  page: "16px"
  touch: "48px"
  compact: "44px"
  nav: "68px"
components:
  sheet:
    backgroundColor: "{colors.sheet}"
    textColor: "{colors.charcoal-ink}"
    rounded: "{rounded.sheet}"
    padding: "16px"
  button-primary:
    backgroundColor: "{colors.ember}"
    textColor: "#FFFFFF"
    rounded: "{rounded.control-lg}"
    height: "48px"
  chip-selected:
    backgroundColor: "{colors.charcoal-ink}"
    textColor: "{colors.limestone-paper}"
    rounded: "{rounded.chip}"
    height: "42px"
  quick-capture:
    backgroundColor: "{colors.flame-bright}"
    textColor: "#2A1309"
    rounded: "{rounded.chip}"
    height: "46px"
  band:
    backgroundColor: "{colors.charcoal-band}"
    textColor: "{colors.charcoal-band-text}"
    height: "152px (Today) / 76px (pages)"
  field:
    backgroundColor: "{colors.field}"
    textColor: "{colors.charcoal-ink}"
    rounded: "{rounded.control-lg}"
    height: "48px"
---

# Habits — «Очаг» (Hearth)

## Overview

**Direction contract.** *Thesis:* the app is a warm-stone almanac lit by a single
flame — dates and headings are engraved in serif on charcoal bands, content lives
on limestone paper, and ember marks only what matters now. *Own-world:* warm
limestone `#F1EDE5`, charcoal ink `#211E1A`, ember `#C0491F` for action, a deeper
flame `#B8421A` / bright `#FF9A63` for streaks, the "today" marker and quick
capture, serif display type for dates/titles, authored 2 px vector icons, and a
launcher icon that literally shows the world: a stone arch, stairs and a burning
brazier. *Story:* Today reads like the top of a day page (date numeral, week
pulse, habits, day balance, sleep, time, diary); other tabs are quieter pages
under the same charcoal band; Settings is a "control desk" (пульт) rather than a
wall of switches. *Signature interactions:* the seven-column week pulse in the
Today band, the stamp checkbox, the Habits quick-add card (type a name + Enter
or tap a suggested chip), and the Settings hub with live preview, pinned
sections, search and Essential/Advanced layers. *Refused defaults:* warm-cream
cards with drop-shadowed hero metrics; a blue/grey "wellness template"; a long
uncategorised settings scroll.

The mode is **Operate**: short, frequent, one-handed sessions, in daylight and in
bed at night. Familiar Android affordances stay (sticky bottom navigation, a
charcoal top band, cards/sheets, bottom sheet for secondary destinations);
character comes from the stone/flame palette, serif display type, composition and
authored details.

## Colors

Light theme ("тёплый камень") and dark theme ("ночная топка") are separate
compositions; tokens live in `theme.slint` and are applied by `apply_theme` in
`controller/mod.rs` (41 colour roles each).

| Role | Light | Dark | Used for |
|---|---|---|---|
| Paper | `#F1EDE5` | `#131416` | App background behind sheets |
| Sheet | `#FBF9F4` | `#1C1E21` | Cards, sheets, inputs on focus |
| Sheet tint | `#E9E3D8` | `#25282C` | Secondary buttons, pressed rows, chips idle on tint |
| Field | `#ECE6DB` | `#22252A` | Tinted inputs |
| Hairline / rule strong | `#DED7C9` / `#918879` | `#32363B` / `#6B6E70` | Dividers, outlines |
| Ink | `#211E1A` | `#F2EDE4` | Primary text, selected chips (inverted in dark) |
| Muted / faint | `#5D564C` / `#6D665B` | `#B5AEA1` / `#938C80` | Secondary text, hints, metadata |
| Accent (ember default) | `#C0491F` | `#FF9D6B` | Primary buttons, focus, slider, active nav |
| Accent deep / wash / on | `#9A3716` / `#F8E2D5` / `#FFFFFF` | `#FFC09C` / `#3A2418` / `#2A1408` | Pressed, soft fills, text on accent |
| Done green | `#2F7A58` | `#63C79A` | Completed stamps, switches, meters |
| Sleep indigo | `#3D5A80` | `#95B3D8` | Sleep data |
| Warning amber | `#8A5A12` | `#F0B25C` | Wasted time, partial days |
| Danger red | `#B3261E` | `#FF8A80` | Destructive actions, misses, errors |
| Band (masthead) | `#1D1F21` | `#0E0F11` | Mastheads, Today balance panel, toast, covers |
| Band text / muted / rule | `#F6F1E7` / `#B9B1A3` / `#383C40` | `#F6F1E7` / `#ADA698` / `#2C2F33` | Text on charcoal |
| Flame signal | `#B8421A` | `#FF9D73` | Streak text + flame icon, pinned star |
| Flame bright / wash | `#FF9A63` / `#FBE3D4` | `#FF9A63` / `#3A2218` | Quick capture, today pulse bar, pinned pill |

**Accent palettes** (`apply_accent`, chosen in Settings → Оформление → Акцент;
each has light/night values for accent, deep, wash, on-colour):

| Palette | Light accent / deep / wash / on | Dark accent / deep / wash / on |
|---|---|---|
| Эмблема (ember, default) | `#C0491F` / `#9A3716` / `#F8E2D5` / `#FFF` | `#FF9D6B` / `#FFC09C` / `#3A2418` / `#2A1408` |
| Ультрамарин | `#2447E0` / `#1A34B0` / `#E2E8FF` / `#FFF` | `#9DB2FF` / `#C7D2FF` / `#1C2B55` / `#0A1420` |
| Мох | `#2F6F4F` / `#1F5239` / `#DDEBE2` / `#FFF` | `#86D4AC` / `#B6E8CE` / `#183026` / `#06231A` |
| Слива | `#7A3E8F` / `#5F2D71` / `#F0E2F5` / `#FFF` | `#D5A6E8` / `#E8C9F3` / `#2E1D36` / `#1E0F24` |

Strategy: **restrained product palette with two committed charcoal regions**
(band and Today balance panel) and a single accent family. Ember accent text on
sheet is 4.9:1 (light) / high in dark; band text on band is 15:1; ember ink on
flame bright is 7.6:1; state is always doubled by shape, icon or text.

## Typography

- **Display (serif)** — `Theme.display-font: "serif"` (Noto Serif on Android):
  day numeral 54 px/600, page title 28 px/700 on the charcoal band, month 23 px/600,
  section titles 20 px/700 on sheets, empty-state titles 18 px, the "Избранное"
  heading 17 px. Serif carries dates, page names and section headers; it is never
  used for body or controls.
- **Roboto** — everything else: habit names 15 px/600, body 14 px, labels and
  field captions 12 px/600, buttons 13–14 px/700, captions 11.5 px, big numeric
  figures 28–38 px/300 in analytics and balance.
- **Scale** — Settings → Оформление → «Размер шрифта» slider, 85–115 % in 5 % steps
  (`Theme.font-scale`), applied live; a hard limit of 115 % keeps every tested
  layout free of horizontal overflow.
- Everything is sentence case; no all-caps eyebrows, no decorative italics, no
  second sans family, no emoji.

## Layout

Shell: `Window → safe-area box (clipped) → charcoal band (Today 152 px / pages
76 px) → page (scroll) → bottom navigation 68 px`. Overlays (More sheet, onboarding,
quick capture, habit card, habit editor, toast) live in the same safe-area box.

```
┌───────────────────────────────────────────────┐
│ 27  декабря                        [ + Быстро ] │  charcoal band, serif date
│     воскресенье, 2026                    2 / 5 │
│ Пн  Вт  Ср  Чт  Пт  Сб  Вс (ember)             │  week pulse
├───────────────────────────────────────────────┤
│  Привычки на сегодня                 2 из 5   │  limestone paper, sheets r=18
│  [stamp] Вода  Каждый день   [+1] 5/8  🔥1 дн. │  (flame = authored icon)
│  …                                            │
│  ┌ charcoal balance panel ───────────────────┐ │
│  └───────────────────────────────────────────┘ │
│  Sleep sheet · Time sheet · Journal sheet      │
├───────────────────────────────────────────────┤
│   ☀ Сегодня   ☑ Привычки   ▦ Календарь  …      │  pill active indicator
└───────────────────────────────────────────────┘
```

Sheets stack with 12 px gaps and 16 px side padding; inner rhythm 8–12 px with
hairlines. Today keeps habits above the fold at 360–430 dp. Settings switches to
single-column field stacks so categories and controls reflow cleanly at every
supported font scale; the vertical scrollbar stays visible for discoverability.

## Elevation & Depth

- **Sheets**: 1 px hairline + one soft directional shadow (y 6 px, blur 22 px,
  `Theme.shadow` rgba(31,24,16,0.16)). No zero-offset halos, no nested shadows.
- **Charcoal panels** (band, Today balance, toast, onboarding cover) rely on
  contrast and `masthead-line` hairlines; the balance panel and toast add the
  sheet shadow.
- **Scrim** `rgba(18,14,10,0.56)` behind the More sheet; bottom sheet radius 22 px
  with a 4 px grabber, closes on scrim, close button, Back/Esc.
- **Motion** is short and purposeful: colour/selection 120–160 ms, stamps and
  toggles 160 ms ease-out, progress/slider 90–260 ms, all gated by
  `Theme.animations` (Settings → «Плавные анимации»); no page-load choreography
  and no decorative loops. With animations off every transition duration is 0 ms.

## Shapes

- Radius scale: 2–5 px meters/dots/marks, 7 px tags, 9–13 px stamps and icon
  tiles, 10 px compact controls, 14 px buttons/fields/icon buttons, 18 px sheets,
  22 px bottom sheet, and 21 px — only for `Chip`, `QuickButton` and the nav
  indicator pill.
- **Checkbox stamps**: 30 px rounded squares, 2 px slate outline; done = solid
  green with an authored 2.6 px check on green; skipped = accent wash + accent dash.
- **Icons**: 21 icons on a 24-unit grid, 2 px round-cap stroke (`Icon`, kinds
  0–20). No emoji, no icon font, no unicode glyph substitutes (ASCII `+` only in
  text labels like "+ Новая привычка" / "+ Вода · 8 стаканов").
- **App mark**: cream stone archway, stairs and a burning brazier on a dark
  charcoal backdrop, in a rounded-square tile (radius ≈ 20 % of side, transparent
  corners); used as the Android adaptive icon (charcoal `#2A2A2E` background +
  `ic_launcher_foreground` 72 dp tile on the 108 dp canvas, matching the 72 dp
  visible viewport), the legacy launcher PNGs, the 76 px onboarding emblem
  (`Image` of `assets/habits-icon-256.png`) and `docs/icon.png`.

## Components

- **Charcoal band (masthead)** — full-width `Theme.masthead`, no radius. Today
  variant: serif day numeral right-aligned in a 72 px box, serif month, weekday +
  year in band-muted, `done / total` in the corner, ember `QuickButton`
  ("+ Быстро" pill, 46 px), week pulse columns (label 11 px, 5 px track, fill =
  done/due, today's label ember, complete day = flame-bright bar). Page variant:
  76 px, serif 28 px title, back button for secondary destinations, quick capture.
- **ActionButton / WideButton** — 48 px (44 px compact), radius 14 px
  (`Theme.radius-md`): primary = accent + on-accent; secondary = sheet + rule
  outline; destructive = danger. WideButton is the layout-rooted twin with
  `horizontal-stretch: 1` for full-width actions and paired rows. Labels 13–14 px/700.
- **IconButton** — 48/44 px square with 14 px radius; on paper, on ink, destructive;
  active star = flame-bright fill on flame wash; active test/dot = accent wash.
- **Chip / ChoiceWrap** — pill chips 42 px high (text + 36 px horizontal padding),
  idle = sheet with hairline, selected = solid ink with paper text (inverted in
  dark), 140 ms; ChoiceWrap is a wrapping FlexboxLayout used for themes, accents,
  languages, accent pickers, categories, start page, filters, templates.
- **TextField / DraftField / TextArea** — 48 px, radius 14 px, field fill → sheet
  with accent focus ring; placeholder faint; `input-kind` maps to the Android
  keyboard (text, integer, decimal, search); long single-line values scroll with
  the caret. DraftField (quick-add name) uses a multi-line-capable no-wrap input
  so IME Enter arrives as `\n` and Rust (`quick-add-name-edited`) treats it as
  submit; TextArea scrolls vertically with the caret.
- **StepSlider** — custom stone slider: 44 px touch lane, 6 px track, accent fill,
  28 px sheet thumb ringed in accent; snaps to the step, emits live while dragging
  and on tap; used for font size (85–115 %, step 5).
- **Toggle** — 50×48 px target, 30 px track; green when on, faint track when off,
  160 ms knob glide.
- **Settings hub (пульт настроек)** — top search field + "Показать расширенные"
  toggle with explanation + wrapping category chips (Все, Оформление, Интерфейс,
  Напоминания, Цели; in the advanced layer also Функции, Данные, Система) +
  "Избранное" block + sections. Every section is a `SectionCard`: serif title,
  one-line hint, pin star (`IconButton`, icon 10, active = flame), content, and a
  bottom "Сбросить раздел" outlined compact button. Pinned sections move to the
  top; search hides the favourites block and shows every matching section;
  the Essential layer hides advanced-only sections. Empty search shows an
  `EmptyState` ("Настройки не найдены"). Appearance includes a live preview card
  (paper sheet with serif sample headline, hint, primary button and selected chip).
- **Quick-add card (Habits)** — DraftField + primary "Добавить" (48 px) and an
  outlined compact WideButton "Настроить подробнее…"; then "Предложенные"
  wrapping chips built in Rust from templates minus active habits; a fresh habit
  resets search/category filters and lands in "Мои привычки" with a toast.
- **Habit editor overlay** — full-screen `HabitForm`: 68 px charcoal title bar
  ("Новая привычка" / "Изменить привычку" + outlined "Отмена"), scrollable sheets
  (name, colour stamps, target + unit, category, description, reminder, schedule;
  "Дополнительно": pause date, total goal, challenge days) and a pinned white
  action bar with the primary WideButton "Создать"/"Сохранить".
- **ToastBar** — charcoal pill (radius 14 px, 50 px) with status dot (green /
  flame for errors), message, optional undo action and 40 px close target, above
  the nav bar; `Theme.animations` gates its slide/fade.
- **Onboarding** — charcoal cover: 76 px stone-arch icon tile with soft shadow,
  serif 29 px headline, muted subtitle, three-bar step meter (active bar flame),
  sheet per step, stacked full-width actions on the template step.

## Do's and Don'ts

**Do**
- Open every screen with the charcoal band; Today always shows the real date with
  the seven-day pulse.
- Use serif only for display (dates, page/section/empty-state titles, preview
  headline); use Roboto for body, controls and all numbers that are not display.
- Spend ember only on primary actions, selection, focus, streaks, today's marker
  and quick capture. Use the accent palette consistently through tokens; never
  hard-code a colour in a page.
- Pair every colour state with an icon, shape or text. Keep touch targets
  ≥ 44 px (48 px for primary controls) with ≥ 8 px spacing.
- Put every new setting into the Settings hub with a title, a short description,
  a category, a keyword entry and — when it is a section — a reset rule; keep the
  Essential layer calm and move extra power to the advanced layer.
- Gate new animation with `duration: Theme.animations ? Nms : 0ms`.
- Verify with `habits-mobile-preview` at 390×620 in light, dark, Russian and
  English, and at 85 %, 100 % and 115 % font scale; keep `cargo test` and clippy green.

**Don't**
- Don't reintroduce cool blue-grey "Blue Hour" backgrounds or the old ember "H"
  monogram; the brand mark is the stone arch.
- Don't use emoji or unicode characters as icons; add an authored `Icon` path.
- Don't put fixed-width buttons in a stretching row (use WideButton) and don't
  rely on `horizontal-stretch` inside a component with a fixed `width`.
- Don't place long labels side by side in a row that cannot wrap at 115 %;
  stack fields vertically when their captions exceed ~12 characters.
- Don't add a colour role or setting without a real job, a token in `theme.slint`
  / `apply_theme` and documentation here.

## Verification

- Rendered captures (same UI as the APK via `habits-mobile-preview`, 390×620
  logical, 125 % scale): `docs/screenshot-*.png` — Today, Today balance, Today
  dark, Habits, Calendar, Journal, Insights, Review, More, Quick capture, Habit
  card, Habit form, Onboarding (new brand mark), Settings hub, Appearance &
  preview, advanced layer, dark Settings; plus `docs/icon.png`.
- 218 workspace tests pass, including settings validation (accent, motion,
  pinned sections, legacy JSON defaults) and settings-hub visibility logic
  (layers, categories, bilingual keyword search, unknown pins).
  `cargo clippy --workspace --all-targets -- -D warnings` is clean.
- Interaction checks with real keyboard input on the preview: quick add by Enter
  and duplicate guard, suggested chips, editor hand-off, debounced searches,
  accent/theme/font switches, advanced layer, category chips, search filtering,
  section reset, animations toggle.
- Manual security audit (Android security tips + OWASP MASVS checklist): zero
  permissions, `allowBackup=false`, data-extraction rules exclude everything from
  cloud backup and device transfer, activity only exported for the launcher,
  0 network clients, parameterised SQL only.
- Impeccable manual detector (`detect --json`): 0 slop antipatterns. The only
  remaining note is the `design-system-font` alias `Theme.font` (resolves to
  Roboto) — the same class of alias as `Theme.display-font` → serif.

## Personalization layer (0.4.0)

The Hearth tokens above remain the default palette («Очаг»). Every colour role in
`theme.slint` is now driven at runtime by the Rust appearance pipeline
(`controller/appearance.rs` + `habits_domain::palette`):

- **Modes**: light, dark and system (`Palette.color-scheme`). Each palette has its own
  light and dark composition; dark is never a mechanical inversion.
- **Built-in palettes** (`PALETTES`): `hearth` («Очаг» — original hand-tuned values),
  `minimal` (gallery white / graphite), `midnight` (deep navy / periwinkle),
  `ocean` (teal), `forest` (green), `lavender` (violet), `sand` (warm sand / terracotta),
  `mono` (neutral monochrome). Accent overrides (ultramarine / moss / plum) replace the
  accent family with tested light and dark pairs.
- **Custom colours**: accent, secondary, background, surface and text are expanded by a
  contrast-enforcing builder. `ensure_contrast` nudges a colour toward black/white until
  WCAG thresholds are reached: body text ≥ 4.5:1 on paper/cards, label on accent ≥ 4.5:1,
  accent/secondary fills ≥ 3:1, masthead text ≥ 4.5–7:1. Every palette (8 × 2 modes ×
  4 accents) and a deliberately bad custom palette are locked by unit tests.
- **Geometry tokens** (all `in-out` in `Theme`): `radius`, `radius-md`, `radius-sm`
  from one 0–24 px slider; `page-pad` / `gap` / `pad` from density
  (12/8/12 · 16/12/16 · 20/16/20); `touch` / `compact` / `nav-height` from UI size
  (44/40/60 · 48/44/68 · 54/48/76). Cards, fields, buttons, navigation, settings and
  overlays read these tokens, so one choice changes the whole app consistently.
- **Icon styles**: `line` (2 px authored strokes, default), `bold` (×1.45), `filled`
  (×1.15 + filled closed glyphs). No emoji or icon fonts were introduced.
- **Energy saving**: sets `Theme.energy-saving`, drops card shadows to transparent,
  disables animations and reduces card padding — one switch for low-end devices.
- **Motion**: `animations` (plus energy saving) gates every `animate` duration.
- **Respect for hierarchy**: new home cards (stat tiles, meters, calendar, sleep chart,
  upcoming habits) follow the ledger typography — quiet muted label, large light figure
  (Roboto 300), muted hint; titles use the serif display face. Compact variants hide
  hints/secondary lines, large variants enlarge the figure. Settings sections use the
  hub → single-section pattern with progressive disclosure (advanced layer hides
  functions/data/help).
