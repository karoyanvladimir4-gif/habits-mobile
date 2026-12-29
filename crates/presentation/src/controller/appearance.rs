//! Appearance pipeline: turns the personalization settings into `Theme`
//! tokens, layout arrays and palette previews. All colour math lives in
//! `habits_domain::palette`; this module only pushes the resolved values into
//! the Slint `Theme` global and derived layout properties into `AppState`.

use habits_domain::palette::{self, Palette};
use habits_domain::settings::{
    ANALYTICS_BLOCKS, AppSettings, HOME_CARDS, InteractionDensity, PALETTES, UiSize,
};
use slint::{Color, ComponentHandle as _, ModelRc, VecModel};

use super::home::{analytics_block_meta, home_card_meta};
use super::{AppState, AppWindow, Theme};
use crate::{AnalyticsBlockRow, HomeCardRow, PaletteRow};

/// Converts `0xRRGGBB` into a Slint colour.
pub(super) fn color(value: u32) -> Color {
    Color::from_rgb_u8(
        ((value >> 16) & 0xFF) as u8,
        ((value >> 8) & 0xFF) as u8,
        (value & 0xFF) as u8,
    )
}

/// Pushes every colour role of `palette` into the `Theme` global.
#[allow(clippy::too_many_lines)]
fn apply_palette(ui: &AppWindow, palette: &Palette) {
    let theme = ui.global::<Theme>();
    theme.set_paper(color(palette.paper));
    theme.set_surface(color(palette.surface));
    theme.set_surface_alt(color(palette.surface_alt));
    theme.set_surface_hover(color(palette.surface_hover));
    theme.set_field(color(palette.field));
    theme.set_line(color(palette.line));
    theme.set_line_strong(color(palette.line_strong));
    theme.set_track(color(palette.track));
    theme.set_ink(color(palette.ink));
    theme.set_muted(color(palette.muted));
    theme.set_faint(color(palette.faint));
    theme.set_accent(color(palette.accent));
    theme.set_accent_strong(color(palette.accent_strong));
    theme.set_accent_soft(color(palette.accent_soft));
    theme.set_on_accent(color(palette.on_accent));
    theme.set_danger(color(palette.danger));
    theme.set_danger_strong(color(palette.danger_strong));
    theme.set_danger_soft(color(palette.danger_soft));
    theme.set_danger_line(color(palette.danger_line));
    theme.set_warning(color(palette.warning));
    theme.set_warning_soft(color(palette.warning_soft));
    theme.set_warning_line(color(palette.warning_line));
    theme.set_good(color(palette.good));
    theme.set_good_soft(color(palette.good_soft));
    theme.set_green(color(palette.green));
    theme.set_green_soft(color(palette.green_soft));
    theme.set_green_ink(color(palette.green_ink));
    theme.set_on_green(color(palette.on_green));
    theme.set_indigo(color(palette.indigo));
    theme.set_neutral_bar(color(palette.neutral_bar));
    theme.set_sidebar(color(palette.sidebar));
    theme.set_sidebar_muted(color(palette.sidebar_muted));
    theme.set_sidebar_faint(color(palette.sidebar_faint));
    theme.set_masthead(color(palette.masthead));
    theme.set_masthead_ink(color(palette.masthead_ink));
    theme.set_masthead_muted(color(palette.masthead_muted));
    theme.set_masthead_line(color(palette.masthead_line));
    theme.set_signal(color(palette.signal));
    theme.set_signal_bright(color(palette.signal_bright));
    theme.set_signal_soft(color(palette.signal_soft));
    theme.set_on_signal(color(palette.on_signal));
}

/// Geometry tokens derived from radius / density / UI-size presets.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Geometry {
    pub radius: f32,
    pub radius_md: f32,
    pub radius_sm: f32,
    pub page_pad: f32,
    pub gap: f32,
    pub pad: f32,
    pub touch: f32,
    pub compact: f32,
    pub nav_height: f32,
}

/// Pure derivation of geometry tokens (kept testable).
pub(super) fn geometry(settings: &AppSettings) -> Geometry {
    let radius = f32::from(u8::try_from(settings.radius_px.min(24)).unwrap_or(18));
    let (page_pad, gap, pad) = match settings.density {
        InteractionDensity::Compact => (12.0, 8.0, 12.0),
        InteractionDensity::Comfortable => (16.0, 12.0, 16.0),
        InteractionDensity::Spacious => (20.0, 16.0, 20.0),
    };
    let (touch, compact, nav_height) = match settings.ui_size {
        UiSize::Small => (44.0, 40.0, 60.0),
        UiSize::Normal => (48.0, 44.0, 68.0),
        UiSize::Large => (54.0, 48.0, 76.0),
    };
    Geometry {
        radius,
        radius_md: (radius * 0.78).round(),
        radius_sm: (radius * 0.55).round(),
        page_pad,
        gap,
        pad,
        touch,
        compact,
        nav_height,
    }
}

/// Applies palette, geometry, typography, motion and feature-independent
/// appearance to the window. `system_dark` is the device dark-mode flag.
pub(crate) fn apply_appearance(ui: &AppWindow, settings: &AppSettings, system_dark: bool) {
    let dark = palette::resolve_dark(settings, system_dark);
    let mut resolved = palette::resolve_palette(settings, dark);
    // True-black AMOLED mode only applies to dark themes: surfaces become
    // almost pure black while the text/accent contrast already checked by the
    // palette math stays intact.
    if settings.amoled && dark {
        resolved.paper = 0x0000_0000;
        resolved.surface = 0x000A_0A0B;
        resolved.surface_alt = 0x0012_1214;
        resolved.surface_hover = 0x001B_1B1E;
        resolved.field = 0x0011_1113;
        resolved.sidebar = 0x0005_0506;
        resolved.masthead = 0x0005_0506;
        resolved.line = 0x0026_2629;
        resolved.line_strong = 0x003A_3A3F;
        resolved.track = 0x001F_1F22;
    }
    // High-contrast mode pushes text and separators to maximum contrast.
    if settings.high_contrast {
        if dark {
            resolved.ink = 0x00FF_FFFF;
            resolved.muted = 0x00E8_E8E8;
            resolved.faint = 0x00CF_CFCF;
            resolved.line = 0x009A_9AA0;
            resolved.line_strong = 0x00E0_E0E5;
        } else {
            resolved.ink = 0x0000_0000;
            resolved.muted = 0x001A_1A1A;
            resolved.faint = 0x0033_3333;
            resolved.line = 0x0055_5555;
            resolved.line_strong = 0x0000_0000;
        }
    }
    apply_palette(ui, &resolved);

    let theme = ui.global::<Theme>();
    let g = geometry(settings);
    theme.set_radius(g.radius);
    theme.set_radius_md(g.radius_md);
    theme.set_radius_sm(g.radius_sm);
    theme.set_page_pad(g.page_pad);
    theme.set_gap(g.gap);
    theme.set_pad(g.pad);
    theme.set_touch(g.touch);
    theme.set_compact(g.compact);
    theme.set_nav_height(g.nav_height);
    theme.set_icon_style(match settings.icon_style {
        habits_domain::settings::IconStyle::Line => 0,
        habits_domain::settings::IconStyle::Bold => 1,
        habits_domain::settings::IconStyle::Filled => 2,
    });
    let energy = settings.energy_saving;
    theme.set_energy_saving(energy);
    // Energy saving and reduced-motion both switch every transition off and
    // drop card shadows, which are the two most expensive visual effects.
    theme.set_animations(settings.animations && !energy);
    theme.set_shadow(if energy {
        Color::from_argb_u8(0, 0, 0, 0)
    } else {
        Color::from_argb_u8(41, 31, 24, 16)
    });
    #[allow(clippy::cast_precision_loss)]
    let scale = settings.font_scale.clamp(85, 115) as f32 / 100.0;
    theme.set_font_scale(scale);

    crate::android_native::set_secure_screen(settings.privacy_protect_recents);
    let state = ui.global::<AppState>();
    state.set_full_screen(settings.full_screen);
    state.set_compact_cards(settings.compact_cards);
    state.set_settings_compact_cards(settings.compact_cards);
    publish_palette_previews(ui, settings);
    // Layout arrays depend on feature switches, so they are refreshed together
    // with the appearance on every personalization change.
    apply_home_layout(ui, settings);
    apply_analytics_layout(ui, settings);
    apply_sleep_params(ui, settings);
}

/// Publishes the palette picker cards using the current light/dark mode.
pub(crate) fn publish_palette_previews(ui: &AppWindow, settings: &AppSettings) {
    let dark = palette::resolve_dark(settings, ui.get_system_dark());
    let selected = PALETTES
        .iter()
        .position(|id| *id == settings.palette)
        .unwrap_or(0);
    let rows: Vec<PaletteRow> = PALETTES
        .iter()
        .enumerate()
        .map(|(index, id)| {
            let p = palette::palette_rgb(id, dark);
            PaletteRow {
                id: i32::try_from(index).unwrap_or(0),
                name: palette_name(id).into(),
                paper: color(p.paper),
                surface: color(p.surface),
                ink: color(p.ink),
                accent: color(p.accent),
                selected: index == selected,
            }
        })
        .collect();
    ui.global::<AppState>()
        .set_palette_rows(ModelRc::new(VecModel::from(rows)));
}

/// Human name of a built-in palette.
pub(super) const fn palette_name(id: &str) -> &'static str {
    match id.as_bytes() {
        b"minimal" => "Минимал",
        b"midnight" => "Полночь",
        b"ocean" => "Океан",
        b"forest" => "Лес",
        b"lavender" => "Лаванда",
        b"sand" => "Тёплый песок",
        b"mono" => "Монохром",
        _ => "Очаг",
    }
}

/// Layout arrays for the home screen: order, per-card flags and editor rows.
pub(crate) fn apply_home_layout(ui: &AppWindow, settings: &AppSettings) {
    let state = ui.global::<AppState>();
    let mut order: Vec<i32> = Vec::with_capacity(HOME_CARDS.len());
    let mut visible: Vec<i32> = Vec::with_capacity(HOME_CARDS.len());
    let mut enabled: Vec<bool> = vec![false; HOME_CARDS.len()];
    let mut compact: Vec<bool> = vec![false; HOME_CARDS.len()];
    let mut large: Vec<bool> = vec![false; HOME_CARDS.len()];
    let mut rows: Vec<HomeCardRow> = Vec::with_capacity(HOME_CARDS.len());
    let mut visible_count = 0_i32;
    for card in &settings.home_cards {
        let Some(catalog_index) = HOME_CARDS.iter().position(|id| *id == card.id) else {
            continue;
        };
        let available = habits_domain::settings::home_card_available(&card.id, &settings.features);
        let shown = available && card.visible;
        let meta = home_card_meta(&card.id);
        let catalog_id = i32::try_from(catalog_index).unwrap_or(0);
        order.push(catalog_id);
        enabled[catalog_index] = shown;
        compact[catalog_index] = card.compact;
        large[catalog_index] = card.large;
        if shown {
            visible.push(catalog_id);
            visible_count += 1;
        }
        rows.push(HomeCardRow {
            id: i32::try_from(catalog_index).unwrap_or(0),
            label: meta.label.into(),
            hint: meta.hint.into(),
            visible: card.visible,
            compact: card.compact,
            large: card.large,
            available,
            icon: meta.icon,
        });
    }
    state.set_home_order(ModelRc::new(VecModel::from(order)));
    state.set_home_visible(ModelRc::new(VecModel::from(visible)));
    state.set_home_enabled(ModelRc::new(VecModel::from(enabled)));
    state.set_home_compact(ModelRc::new(VecModel::from(compact)));
    state.set_home_large(ModelRc::new(VecModel::from(large)));
    state.set_home_empty(visible_count == 0);
    state.set_home_card_rows(ModelRc::new(VecModel::from(rows)));
    state.set_settings_home_preview_count(visible_count);
}

/// Layout arrays for the analytics screen.
pub(crate) fn apply_analytics_layout(ui: &AppWindow, settings: &AppSettings) {
    let state = ui.global::<AppState>();
    let mut order: Vec<i32> = Vec::with_capacity(ANALYTICS_BLOCKS.len());
    let mut visible_ids: Vec<i32> = Vec::with_capacity(ANALYTICS_BLOCKS.len());
    let mut enabled: Vec<bool> = vec![false; ANALYTICS_BLOCKS.len()];
    let mut compact: Vec<bool> = vec![false; ANALYTICS_BLOCKS.len()];
    let mut rows: Vec<AnalyticsBlockRow> = Vec::with_capacity(ANALYTICS_BLOCKS.len());
    let mut visible_count = 0_usize;
    for block in &settings.analytics_blocks {
        let Some(catalog_index) = ANALYTICS_BLOCKS.iter().position(|id| *id == block.id) else {
            continue;
        };
        // Availability: the module must be enabled and the referenced sleep
        // parameter (bedtime / wake time) must be visible in the interface.
        let mut available =
            habits_domain::settings::analytics_block_available(&block.id, &settings.features);
        if block.id == "wake_regularity" && !settings.sleep.show_wake {
            available = false;
        }
        if block.id == "bedtime_regularity" && !settings.sleep.show_bedtime {
            available = false;
        }
        let shown = available && block.visible;
        let meta = analytics_block_meta(&block.id);
        let catalog_id = i32::try_from(catalog_index).unwrap_or(0);
        order.push(catalog_id);
        enabled[catalog_index] = shown;
        compact[catalog_index] = block.compact;
        if shown {
            visible_ids.push(catalog_id);
            visible_count += 1;
        }
        rows.push(AnalyticsBlockRow {
            id: i32::try_from(catalog_index).unwrap_or(0),
            label: meta.label.into(),
            hint: meta.hint.into(),
            visible: block.visible,
            compact: block.compact,
            available,
        });
    }
    state.set_analytics_order(ModelRc::new(VecModel::from(order)));
    state.set_analytics_visible(ModelRc::new(VecModel::from(visible_ids)));
    state.set_analytics_enabled(ModelRc::new(VecModel::from(enabled)));
    state.set_analytics_compact(ModelRc::new(VecModel::from(compact)));
    state.set_analytics_empty(visible_count == 0);
    state.set_analytics_block_rows(ModelRc::new(VecModel::from(rows)));
}

/// Publishes sleep display parameters and schedule settings to the UI.
pub(crate) fn apply_sleep_params(ui: &AppWindow, settings: &AppSettings) {
    let state = ui.global::<AppState>();
    let sleep = &settings.sleep;
    state.set_sleep_show_quality(sleep.show_quality);
    state.set_sleep_show_bedtime(sleep.show_bedtime);
    state.set_sleep_show_wake(sleep.show_wake);
    state.set_sleep_show_consistency(sleep.show_consistency);
    state.set_sleep_show_debt(sleep.show_debt);
    state.set_sleep_show_goal(sleep.show_goal);
    state.set_sleep_multiple_periods(sleep.multiple_periods);
    state.set_sleep_separate_weekend(sleep.separate_weekend);
    let weekend_days: Vec<bool> = (0..7_u8).map(|day| sleep.is_weekend(day)).collect();
    state.set_sleep_weekend_days(ModelRc::new(VecModel::from(weekend_days)));
}

/// Sets the global type scale (`Theme.font-scale`) from a percentage.
pub(crate) fn apply_font_scale(ui: &AppWindow, percent: u32) {
    #[allow(clippy::cast_precision_loss)]
    let scale = percent.clamp(85, 115) as f32 / 100.0;
    ui.global::<Theme>().set_font_scale(scale);
}

#[cfg(test)]
mod tests {
    use super::*;
    use habits_domain::settings::{InteractionDensity, UiSize};

    #[test]
    fn geometry_tracks_radius_density_and_ui_size() {
        let defaults = AppSettings::default();
        let g = geometry(&defaults);
        assert_eq!(g.radius, 18.0);
        assert_eq!(g.radius_md, 14.0);
        assert_eq!(g.page_pad, 16.0);
        assert_eq!(g.touch, 48.0);

        let compact = AppSettings {
            radius_px: 0,
            density: InteractionDensity::Compact,
            ui_size: UiSize::Small,
            ..AppSettings::default()
        };
        let g = geometry(&compact);
        assert_eq!(g.radius, 0.0);
        assert_eq!(g.radius_md, 0.0);
        assert_eq!(g.page_pad, 12.0);
        assert_eq!(g.gap, 8.0);
        assert_eq!(g.touch, 44.0);
        assert_eq!(g.nav_height, 60.0);

        let spacious = AppSettings {
            radius_px: 24,
            density: InteractionDensity::Spacious,
            ui_size: UiSize::Large,
            ..AppSettings::default()
        };
        let g = geometry(&spacious);
        assert_eq!(g.radius, 24.0);
        assert_eq!(g.radius_md, 19.0);
        assert_eq!(g.page_pad, 20.0);
        assert_eq!(g.touch, 54.0);
        assert_eq!(g.nav_height, 76.0);
    }

    #[test]
    fn palette_names_cover_every_palette() {
        for id in PALETTES {
            assert_ne!(palette_name(id), "");
        }
        assert_eq!(palette_name("hearth"), "Очаг");
        assert_eq!(palette_name("mono"), "Монохром");
    }
}
