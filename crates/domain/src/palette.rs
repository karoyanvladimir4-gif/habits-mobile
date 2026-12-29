//! Colour themes, custom palette derivation and WCAG contrast helpers.
//!
//! Every visual token of the interface is produced here. Built-in palettes are
//! described by a handful of seed colours and expanded by [`build_palette`],
//! which guarantees readable text contrast on every generated theme. The
//! default «Очаг» palette keeps the hand-tuned original values.

use serde::{Deserialize, Serialize};

use crate::settings::{AppSettings, CustomColors};

/// Colour roles consumed by `theme.slint`. All values are `0xRRGGBB`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    pub paper: u32,
    pub surface: u32,
    pub surface_alt: u32,
    pub surface_hover: u32,
    pub field: u32,
    pub line: u32,
    pub line_strong: u32,
    pub track: u32,
    pub ink: u32,
    pub muted: u32,
    pub faint: u32,
    pub accent: u32,
    pub accent_strong: u32,
    pub accent_soft: u32,
    pub on_accent: u32,
    pub danger: u32,
    pub danger_strong: u32,
    pub danger_soft: u32,
    pub danger_line: u32,
    pub warning: u32,
    pub warning_soft: u32,
    pub warning_line: u32,
    pub good: u32,
    pub good_soft: u32,
    pub green: u32,
    pub green_soft: u32,
    pub green_ink: u32,
    pub on_green: u32,
    pub indigo: u32,
    pub neutral_bar: u32,
    pub sidebar: u32,
    pub sidebar_muted: u32,
    pub sidebar_faint: u32,
    pub masthead: u32,
    pub masthead_ink: u32,
    pub masthead_muted: u32,
    pub masthead_line: u32,
    pub signal: u32,
    pub signal_bright: u32,
    pub signal_soft: u32,
    pub on_signal: u32,
}

/// Colour settings edited in Appearance → Свои цвета.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CustomSeeds {
    pub accent: u32,
    pub secondary: u32,
    pub background: u32,
    pub surface: u32,
    pub text: u32,
}

/// Built-in palette identifiers in display order.
pub const PALETTES: [&str; 8] = [
    "hearth", "minimal", "midnight", "ocean", "forest", "lavender", "sand", "mono",
];

/// Parses `#RRGGBB` into `0xRRGGBB`.
#[must_use]
pub fn parse_hex(value: &str) -> Option<u32> {
    let hex = value.strip_prefix('#').unwrap_or(value);
    if hex.len() != 6 || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(hex, 16).ok()
}

/// True when `value` is a `#RRGGBB` colour string.
#[must_use]
pub fn is_hex_color(value: &str) -> bool {
    value.starts_with('#') && parse_hex(value).is_some()
}

/// Formats `0xRRGGBB` as `#RRGGBB`.
#[must_use]
pub fn format_hex(value: u32) -> String {
    format!("#{:06X}", value & 0x00FF_FFFF)
}

/// Builds `0xRRGGBB` from 8-bit channels.
#[must_use]
pub const fn rgb(red: u8, green: u8, blue: u8) -> u32 {
    ((red as u32) << 16) | ((green as u32) << 8) | (blue as u32)
}

fn channels(color: u32) -> (f64, f64, f64) {
    (
        f64::from((color >> 16) & 0xFF),
        f64::from((color >> 8) & 0xFF),
        f64::from(color & 0xFF),
    )
}

fn from_channels(red: f64, green: f64, blue: f64) -> u32 {
    let clamp = |value: f64| value.round().clamp(0.0, 255.0) as u32;
    (clamp(red) << 16) | (clamp(green) << 8) | clamp(blue)
}

/// Linear interpolation between two colours (`t = 0` → `a`, `t = 1` → `b`).
#[must_use]
pub fn mix(a: u32, b: u32, t: f64) -> u32 {
    let t = t.clamp(0.0, 1.0);
    let (ar, ag, ab) = channels(a);
    let (br, bg, bb) = channels(b);
    from_channels(ar + (br - ar) * t, ag + (bg - ag) * t, ab + (bb - ab) * t)
}

/// WCAG 2.1 relative luminance of an sRGB colour.
#[must_use]
pub fn luminance(color: u32) -> f64 {
    fn linear(channel: f64) -> f64 {
        let value = channel / 255.0;
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    }
    let (r, g, b) = channels(color);
    0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b)
}

/// WCAG contrast ratio between two colours (1.0 … 21.0).
#[must_use]
pub fn contrast(a: u32, b: u32) -> f64 {
    let la = luminance(a);
    let lb = luminance(b);
    let (light, dark) = if la >= lb { (la, lb) } else { (lb, la) };
    (light + 0.05) / (dark + 0.05)
}

/// True when the colour reads as dark (its luminance is low).
#[must_use]
pub fn is_dark(color: u32) -> bool {
    luminance(color) < 0.22
}

/// The text colour (light or dark) with the best contrast on `background`.
#[must_use]
pub fn readable_on(background: u32) -> u32 {
    let dark = rgb(0x16, 0x14, 0x11);
    let light = rgb(0xFF, 0xFF, 0xFF);
    if contrast(background, dark) >= contrast(background, light) {
        dark
    } else {
        light
    }
}

/// Nudges `foreground` toward black or white until it reaches `minimum`
/// contrast against `background`. Returns the smallest change that works.
#[must_use]
pub fn ensure_contrast(foreground: u32, background: u32, minimum: f64) -> u32 {
    if contrast(foreground, background) >= minimum {
        return foreground;
    }
    let mut best = foreground;
    let mut best_ratio = contrast(foreground, background);
    for target in [0x0000_0000_u32, 0x00FF_FFFF_u32] {
        for step in 1..=40 {
            let candidate = mix(foreground, target, f64::from(step) / 40.0);
            let ratio = contrast(candidate, background);
            if ratio > best_ratio {
                best_ratio = ratio;
                best = candidate;
            }
            if ratio >= minimum {
                return candidate;
            }
        }
    }
    best
}

fn ensure_on(fg: u32, backgrounds: &[u32], minimum: f64) -> u32 {
    backgrounds
        .iter()
        .fold(fg, |color, bg| ensure_contrast(color, *bg, minimum))
}

struct Seed {
    paper: u32,
    surface: u32,
    ink: u32,
    accent: u32,
    secondary: u32,
    masthead: u32,
}

/// Expands a handful of seed colours into a full, contrast-checked palette.
#[allow(clippy::too_many_lines)]
fn build_palette(seed: &Seed, dark: bool) -> Palette {
    let paper = seed.paper;
    let surface = seed.surface;
    // Primary text keeps at least 4.5:1 on paper and cards.
    let ink = ensure_on(seed.ink, &[paper, surface], 4.5);

    let mut surface_alt = if dark {
        mix(surface, 0xFF_FFFF, 0.07)
    } else {
        mix(surface, ink, 0.07)
    };
    // Surface-alt hosts chips and secondary rows, so text must stay readable.
    for _ in 0..6 {
        if contrast(ink, surface_alt) >= 4.5 {
            break;
        }
        surface_alt = mix(surface_alt, surface, 0.4);
    }
    let surface_hover = if dark {
        mix(surface, 0xFF_FFFF, 0.12)
    } else {
        mix(surface, ink, 0.12)
    };
    let field = if dark {
        mix(surface, 0xFF_FFFF, 0.04)
    } else {
        mix(surface, paper, 0.72)
    };
    let line = if dark {
        mix(surface, 0xFF_FFFF, 0.11)
    } else {
        mix(surface, ink, 0.13)
    };
    let line_strong = if dark {
        mix(surface, 0xFF_FFFF, 0.40)
    } else {
        mix(surface, ink, 0.42)
    };
    let track = if dark {
        mix(surface, 0xFF_FFFF, 0.10)
    } else {
        mix(surface, ink, 0.10)
    };

    let muted = ensure_on(mix(ink, paper, 0.34), &[paper, surface, surface_alt], 4.5);
    let faint = ensure_on(mix(ink, paper, 0.46), &[paper, surface, surface_alt], 4.5);

    // Accent: visible as a control/text colour on both surfaces, with a
    // readable label on top of it.
    let accent = ensure_on(seed.accent, &[surface, paper, surface_alt], 3.0);
    let accent_strong = ensure_on(accent, &[surface, paper, surface_alt], 4.5);
    let mut accent_soft = if dark {
        mix(seed.accent, paper, 0.78)
    } else {
        mix(seed.accent, surface, 0.86)
    };
    for _ in 0..8 {
        if contrast(ink, accent_soft) >= 4.5 {
            break;
        }
        accent_soft = mix(accent_soft, surface, 0.3);
    }
    let accent_strong = ensure_contrast(accent_strong, accent_soft, 4.5);
    let on_accent = readable_on(accent);
    let on_accent = if contrast(on_accent, accent) >= 4.5 {
        on_accent
    } else if contrast(0x00_0000, accent) >= contrast(0xFF_FFFF, accent) {
        0x00_0000
    } else {
        0xFF_FFFF
    };

    // Flame signal (streaks, today marker, quick capture).
    let signal = ensure_on(accent, &[surface, paper, surface_alt], 4.5);
    let signal_bright = if dark {
        mix(seed.accent, 0xFF_FFFF, 0.20)
    } else {
        mix(seed.accent, 0xFF_FFFF, 0.38)
    };
    let on_signal = readable_on(signal_bright);
    // Keep the bright signal readable under its own label (quick capture).
    let signal_bright = ensure_contrast(signal_bright, on_signal, 4.5);
    let mut signal_soft = if dark {
        mix(signal_bright, paper, 0.80)
    } else {
        mix(signal_bright, surface, 0.82)
    };
    for _ in 0..8 {
        if contrast(ink, signal_soft) >= 4.5 {
            break;
        }
        signal_soft = mix(signal_soft, surface, 0.3);
    }
    let signal = ensure_contrast(signal, signal_soft, 4.5);

    // Semantic colours. Slightly brighter variants in dark themes.
    let (base_danger, base_warning, base_good, base_green) = if dark {
        (
            0xFF_8A_80_u32,
            0xF0_B2_5C_u32,
            0x7A_D3_A8_u32,
            0x4F_BE_8E_u32,
        )
    } else {
        (
            0xB3_26_1E_u32,
            0x8A_5A_12_u32,
            0x1F_6A_4C_u32,
            0x2F_7A_58_u32,
        )
    };
    let danger = ensure_on(base_danger, &[surface, paper, surface_alt], 4.5);
    let danger_soft = tint(base_danger, surface, paper, dark);
    let danger_strong = ensure_contrast(mix(danger, ink, 0.25), surface, 4.5);
    let danger_line = mix(danger, surface, 0.55);
    let warning = ensure_on(base_warning, &[surface, paper, surface_alt], 4.5);
    let warning_soft = tint(base_warning, surface, paper, dark);
    let warning_line = mix(warning, surface, 0.50);
    let good = ensure_on(base_good, &[surface, paper, surface_alt], 4.5);
    let good_soft = tint(base_good, surface, paper, dark);
    let good = ensure_contrast(good, good_soft, 4.5);
    let green = ensure_on(base_green, &[surface, paper], 3.0);
    let green_soft = tint(base_green, surface, paper, dark);
    let green_ink = ensure_contrast(green, green_soft, 4.5);
    let green_ink = ensure_contrast(green_ink, surface, 4.5);
    let on_green = readable_on(green);

    let indigo = ensure_on(seed.secondary, &[surface, paper], 3.0);
    let neutral_bar = mix(ink, paper, 0.45);

    let masthead = seed.masthead;
    let masthead_ink = if contrast(0xF6_F2_EA, masthead) >= 7.0 {
        0xF6_F2_EA
    } else {
        readable_on(masthead)
    };
    let masthead_muted = ensure_contrast(mix(masthead_ink, masthead, 0.32), masthead, 4.5);
    let masthead_line = mix(masthead, masthead_ink, 0.16);

    Palette {
        paper,
        surface,
        surface_alt,
        surface_hover,
        field,
        line,
        line_strong,
        track,
        ink,
        muted,
        faint,
        accent,
        accent_strong,
        accent_soft,
        on_accent,
        danger,
        danger_strong,
        danger_soft,
        danger_line,
        warning,
        warning_soft,
        warning_line,
        good,
        good_soft,
        green,
        green_soft,
        green_ink,
        on_green,
        indigo,
        neutral_bar,
        sidebar: surface_alt,
        sidebar_muted: muted,
        sidebar_faint: faint,
        masthead,
        masthead_ink,
        masthead_muted,
        masthead_line,
        signal,
        signal_bright,
        signal_soft,
        on_signal,
    }
}

fn tint(color: u32, surface: u32, paper: u32, dark: bool) -> u32 {
    let base = if dark { paper } else { surface };
    mix(color, base, if dark { 0.80 } else { 0.86 })
}

fn seed_for(palette: &str, dark: bool) -> Option<Seed> {
    let s = |paper, surface, ink, accent, secondary, masthead| Seed {
        paper,
        surface,
        ink,
        accent,
        secondary,
        masthead,
    };
    Some(match (palette, dark) {
        ("minimal", false) => s(0xF6F6F4, 0xFF_FFFF, 0x17181A, 0x1F2A37, 0x3B6EA8, 0x1B1D21),
        ("minimal", true) => s(0x0F1115, 0x171A1F, 0xECEDEF, 0xE3E6EA, 0x8FB2F0, 0x08090B),
        ("midnight", false) => s(0xEEF1F8, 0xFAFBFF, 0x10162A, 0x2B4FD8, 0x9A5B1E, 0x101731),
        ("midnight", true) => s(0x0A0F1E, 0x121A30, 0xE8ECF8, 0x7AA2FF, 0xF2B45C, 0x060A15),
        ("ocean", false) => s(0xEDF5F6, 0xFBFEFE, 0x0E2A33, 0x0E7490, 0x2563EB, 0x0B2B33),
        ("ocean", true) => s(0x071A20, 0x0D262E, 0xE3F4F6, 0x5CCBDF, 0x7FB0FF, 0x04141A),
        ("forest", false) => s(0xF1F5EE, 0xFBFDF9, 0x17251A, 0x2F6F3E, 0x7A5A2E, 0x12241A),
        ("forest", true) => s(0x0C1710, 0x132218, 0xE7F1E6, 0x79CE93, 0xD9B37A, 0x07110B),
        ("lavender", false) => s(0xF4F1FA, 0xFDFBFF, 0x231A33, 0x6D4AB8, 0xA64C86, 0x2A1F42),
        ("lavender", true) => s(0x151020, 0x1E1730, 0xEFE9F8, 0xB79BF5, 0xF0A0C8, 0x0C0816),
        ("sand", false) => s(0xF4EDE2, 0xFF_FBF4, 0x2A2118, 0xA84E28, 0x4E6E8E, 0x2A2118),
        ("sand", true) => s(0x1B1611, 0x26201A, 0xF4EBDD, 0xF0A36B, 0x9DB9D8, 0x120E0A),
        ("mono", false) => s(0xF5F5F5, 0xFF_FFFF, 0x111111, 0x111111, 0x5C5C5C, 0x111111),
        ("mono", true) => s(0x0D0D0D, 0x1A1A1A, 0xF2F2F2, 0xF2F2F2, 0xA8A8A8, 0x050505),
        _ => return None,
    })
}

const HEARTH_LIGHT: [u32; 41] = [
    0xF1EDE5,  // paper
    0xFBF9F4,  // surface
    0xE9E3D8,  // surface-alt
    0xDFD8CB,  // surface-hover
    0xECE6DB,  // field
    0xDED7C9,  // line
    0x918879,  // line-strong
    0xE2DBCF,  // track
    0x211E1A,  // ink
    0x5D564C,  // muted
    0x6D665B,  // faint
    0xC0491F,  // accent
    0x9A3716,  // accent-strong
    0xF8E2D5,  // accent-soft
    0xFF_FFFF, // on-accent
    0xB3261E,  // danger
    0x8C1D18,  // danger-strong
    0xF7E3E0,  // danger-soft
    0xEFC6C1,  // danger-line
    0x8A5A12,  // warning
    0xF6EAD3,  // warning-soft
    0xE7D0A6,  // warning-line
    0x1F6A4C,  // good
    0xDDEBE2,  // good-soft
    0x2F7A58,  // green
    0xDCEBE1,  // green-soft
    0x1B5340,  // green-ink
    0xFF_FFFF, // on-green
    0x3D5A80,  // indigo
    0xA79D8D,  // neutral-bar
    0xE9E3D8,  // sidebar
    0x5D564C,  // sidebar-muted
    0x6D665B,  // sidebar-faint
    0x1D1F21,  // masthead
    0xF6F1E7,  // masthead-ink
    0xB9B1A3,  // masthead-muted
    0x383C40,  // masthead-line
    0xB8421A,  // signal
    0xFF9A63,  // signal-bright
    0xFBE3D4,  // signal-soft
    0x2A1309,  // on-signal
];

const HEARTH_DARK: [u32; 41] = [
    0x131416, // paper
    0x1C1E21, // surface
    0x25282C, // surface-alt
    0x2D3136, // surface-hover
    0x22252A, // field
    0x32363B, // line
    0x6B6E70, // line-strong
    0x2A2E33, // track
    0xF2EDE4, // ink
    0xB5AEA1, // muted
    0x938C80, // faint
    0xFF9D6B, // accent
    0xFFC09C, // accent-strong
    0x3A2418, // accent-soft
    0x2A1408, // on-accent
    0xFF8A80, // danger
    0xFFB4AC, // danger-strong
    0x3B1E1B, // danger-soft
    0x5E2E29, // danger-line
    0xF0B25C, // warning
    0x352814, // warning-soft
    0x57401F, // warning-line
    0x7AD3A8, // good
    0x143024, // good-soft
    0x63C79A, // green
    0x173328, // green-soft
    0x9BE7C3, // green-ink
    0x0B2418, // on-green
    0x95B3D8, // indigo
    0x6E7073, // neutral-bar
    0x25282C, // sidebar
    0xB5AEA1, // sidebar-muted
    0x938C80, // sidebar-faint
    0x0E0F11, // masthead
    0xF6F1E7, // masthead-ink
    0xADA698, // masthead-muted
    0x2C2F33, // masthead-line
    0xFF9D73, // signal
    0xFF9A63, // signal-bright
    0x3A2218, // signal-soft
    0x22100A, // on-signal
];

fn from_array(values: [u32; 41]) -> Palette {
    Palette {
        paper: values[0],
        surface: values[1],
        surface_alt: values[2],
        surface_hover: values[3],
        field: values[4],
        line: values[5],
        line_strong: values[6],
        track: values[7],
        ink: values[8],
        muted: values[9],
        faint: values[10],
        accent: values[11],
        accent_strong: values[12],
        accent_soft: values[13],
        on_accent: values[14],
        danger: values[15],
        danger_strong: values[16],
        danger_soft: values[17],
        danger_line: values[18],
        warning: values[19],
        warning_soft: values[20],
        warning_line: values[21],
        good: values[22],
        good_soft: values[23],
        green: values[24],
        green_soft: values[25],
        green_ink: values[26],
        on_green: values[27],
        indigo: values[28],
        neutral_bar: values[29],
        sidebar: values[30],
        sidebar_muted: values[31],
        sidebar_faint: values[32],
        masthead: values[33],
        masthead_ink: values[34],
        masthead_muted: values[35],
        masthead_line: values[36],
        signal: values[37],
        signal_bright: values[38],
        signal_soft: values[39],
        on_signal: values[40],
    }
}

/// Optional accent override on top of a palette (`ember` = palette's own).
fn accent_override(accent: &str, dark: bool) -> Option<(u32, u32, u32, u32)> {
    Some(match (accent, dark) {
        ("ultramarine", false) => (0x2447E0, 0x1A34B0, 0xE2E8FF, 0xFF_FFFF),
        ("ultramarine", true) => (0x9DB2FF, 0xC7D2FF, 0x1C2B55, 0x0A1420),
        ("moss", false) => (0x2F6F4F, 0x1F5239, 0xDDEBE2, 0xFF_FFFF),
        ("moss", true) => (0x86D4AC, 0xB6E8CE, 0x183026, 0x06231A),
        ("plum", false) => (0x7A3E8F, 0x5F2D71, 0xF0E2F5, 0xFF_FFFF),
        ("plum", true) => (0xD5A6E8, 0xE8C9F3, 0x2E1D36, 0x1E0F24),
        _ => return None,
    })
}

fn with_accent(mut palette: Palette, accent: &str, dark: bool) -> Palette {
    if let Some((accent, strong, soft, on)) = accent_override(accent, dark) {
        palette.accent = accent;
        palette.accent_strong = strong;
        palette.accent_soft = soft;
        palette.on_accent = on;
    }
    palette
}

/// Resolves a built-in palette (without custom colours or accent override).
#[must_use]
pub fn palette_rgb(id: &str, dark: bool) -> Palette {
    if id == "hearth" || id.is_empty() {
        return from_array(if dark { HEARTH_DARK } else { HEARTH_LIGHT });
    }
    let seed = seed_for(id, dark).unwrap_or_else(|| seed_for("minimal", dark).expect("seed"));
    build_palette(&seed, dark)
}

/// Expands user-defined colours into a complete, contrast-safe palette.
#[must_use]
pub fn custom_palette(seeds: &CustomSeeds, dark: bool) -> Palette {
    // The masthead band always stays a deep shade so light band text reads.
    let masthead = if dark && luminance(seeds.background) < 0.22 {
        mix(seeds.background, 0x00_0000, 0.50)
    } else {
        mix(seeds.text, 0x00_0000, 0.86)
    };
    let seed = Seed {
        paper: seeds.background,
        surface: seeds.surface,
        ink: seeds.text,
        accent: seeds.accent,
        secondary: seeds.secondary,
        masthead,
    };
    build_palette(&seed, dark)
}

fn custom_seeds(colors: &CustomColors) -> CustomSeeds {
    let fallback = CustomColors::default();
    let get = |value: &str, default: &str| {
        parse_hex(value)
            .or_else(|| parse_hex(default))
            .unwrap_or_else(|| parse_hex(&fallback.accent).unwrap_or(0))
    };
    CustomSeeds {
        accent: get(&colors.accent, "#C0491F"),
        secondary: get(&colors.secondary, "#3D5A80"),
        background: get(&colors.background, "#F1EDE5"),
        surface: get(&colors.surface, "#FBF9F4"),
        text: get(&colors.text, "#211E1A"),
    }
}

/// Whether a theme mode resolves to a dark colour scheme.
///
/// `system_dark` is the device's dark-mode flag, reported by the UI layer.
#[must_use]
pub fn resolve_dark(settings: &AppSettings, system_dark: bool) -> bool {
    match settings.theme.as_str() {
        "dark" => true,
        "system" => system_dark,
        _ => false,
    }
}

/// Resolves the final palette for the current settings and colour scheme.
///
/// Custom colours win when enabled; otherwise the selected palette is used
/// with the optional accent override (`ember` keeps the palette's accent).
#[must_use]
pub fn resolve_palette(settings: &AppSettings, dark: bool) -> Palette {
    if settings.custom_colors.enabled {
        let seeds = custom_seeds(&settings.custom_colors);
        let effective_dark = if dark {
            true
        } else {
            is_dark(seeds.background)
        };
        return custom_palette(&seeds, effective_dark);
    }
    let palette = palette_rgb(&settings.palette, dark);
    with_accent(palette, &settings.accent, dark)
}

/// Serializable summary of a palette preset shown in the Appearance picker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PalettePreview {
    pub id: String,
    pub paper: u32,
    pub surface: u32,
    pub ink: u32,
    pub accent: u32,
}

/// Light preview colours of every built-in palette.
#[must_use]
pub fn palette_preview(id: &str) -> PalettePreview {
    let light = palette_rgb(id, false);
    PalettePreview {
        id: id.to_owned(),
        paper: light.paper,
        surface: light.surface,
        ink: light.ink,
        accent: light.accent,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::AppSettings;

    fn assert_readable(palette: &Palette, label: &str) {
        let pairs: [(&str, u32, u32, f64); 18] = [
            ("ink on paper", palette.ink, palette.paper, 4.5),
            ("ink on surface", palette.ink, palette.surface, 4.5),
            ("ink on surface-alt", palette.ink, palette.surface_alt, 4.5),
            ("muted on paper", palette.muted, palette.paper, 4.5),
            ("muted on surface", palette.muted, palette.surface, 4.5),
            ("faint on surface", palette.faint, palette.surface, 4.5),
            ("accent on surface", palette.accent, palette.surface, 3.0),
            (
                "accent-strong on surface",
                palette.accent_strong,
                palette.surface,
                4.5,
            ),
            (
                "accent-strong on accent-soft",
                palette.accent_strong,
                palette.accent_soft,
                4.5,
            ),
            ("ink on accent-soft", palette.ink, palette.accent_soft, 4.5),
            (
                "on-accent on accent",
                palette.on_accent,
                palette.accent,
                4.5,
            ),
            ("danger on surface", palette.danger, palette.surface, 4.5),
            ("warning on surface", palette.warning, palette.surface, 4.5),
            ("good on surface", palette.good, palette.surface, 4.5),
            (
                "green-ink on green-soft",
                palette.green_ink,
                palette.green_soft,
                4.5,
            ),
            (
                "masthead-ink on masthead",
                palette.masthead_ink,
                palette.masthead,
                7.0,
            ),
            (
                "masthead-muted on masthead",
                palette.masthead_muted,
                palette.masthead,
                4.5,
            ),
            ("signal on surface", palette.signal, palette.surface, 4.5),
        ];
        for (name, fg, bg, minimum) in pairs {
            let ratio = contrast(fg, bg);
            assert!(
                ratio >= minimum,
                "{label}: {name} contrast {ratio:.2} < {minimum} (#{fg:06X} on #{bg:06X})"
            );
        }
        assert!(
            contrast(palette.on_signal, palette.signal_bright) >= 4.5,
            "{label}: on-signal contrast too low"
        );
        assert!(
            contrast(palette.on_green, palette.green) >= 3.0,
            "{label}: on-green contrast too low"
        );
    }

    #[test]
    fn every_builtin_palette_is_readable_in_both_modes() {
        for id in PALETTES {
            for dark in [false, true] {
                let palette = palette_rgb(id, dark);
                assert_readable(
                    &palette,
                    &format!("{id}/{}", if dark { "dark" } else { "light" }),
                );
            }
        }
    }

    #[test]
    fn every_accent_override_is_readable() {
        for palette_id in PALETTES {
            for accent in crate::settings::ACCENTS {
                for dark in [false, true] {
                    let palette = with_accent(palette_rgb(palette_id, dark), accent, dark);
                    assert_readable(
                        &palette,
                        &format!(
                            "{palette_id}+{accent}/{}",
                            if dark { "dark" } else { "light" }
                        ),
                    );
                }
            }
        }
    }

    #[test]
    fn hearth_palette_keeps_the_original_tokens() {
        let light = palette_rgb("hearth", false);
        assert_eq!(light.paper, 0xF1EDE5);
        assert_eq!(light.accent, 0xC0491F);
        let dark = palette_rgb("hearth", true);
        assert_eq!(dark.paper, 0x131416);
        assert_eq!(dark.accent, 0xFF9D6B);
    }

    #[test]
    fn custom_colours_are_adjusted_for_contrast() {
        // A pale yellow accent and light grey text on white would be unreadable
        // without adjustment.
        let bad = CustomSeeds {
            accent: 0xFFF3A0,
            secondary: 0xE0E0E0,
            background: 0xFFFFFF,
            surface: 0xFFFFFF,
            text: 0xBBBBBB,
        };
        for dark in [false, true] {
            let palette = custom_palette(&bad, dark);
            assert_readable(
                &palette,
                &format!("custom/{}", if dark { "dark" } else { "light" }),
            );
        }
    }

    #[test]
    #[allow(clippy::field_reassign_with_default)]
    fn custom_colours_apply_to_resolved_theme() {
        let mut settings = AppSettings::default();
        settings.custom_colors = CustomColors {
            enabled: true,
            accent: "#2F6F4F".into(),
            secondary: "#7A3E8F".into(),
            background: "#F4F6F1".into(),
            surface: "#FFFFFC".into(),
            text: "#18201A".into(),
        };
        let palette = resolve_palette(&settings, false);
        assert_eq!(palette.paper, 0xF4F6F1);
        assert_eq!(palette.surface, 0xFFFFFC);
        // Disabled custom colours fall back to the selected palette.
        settings.custom_colors.enabled = false;
        settings.palette = "ocean".into();
        assert_eq!(resolve_palette(&settings, false).paper, 0xEDF5F6);
    }

    #[test]
    fn theme_mode_resolution() {
        let mut settings = AppSettings::default();
        assert!(!resolve_dark(&settings, true));
        settings.theme = "dark".into();
        assert!(resolve_dark(&settings, false));
        settings.theme = "system".into();
        assert!(resolve_dark(&settings, true));
        assert!(!resolve_dark(&settings, false));
    }

    #[test]
    fn hex_helpers() {
        assert!(is_hex_color("#C0491F"));
        assert!(is_hex_color("#c0491f"));
        assert!(!is_hex_color("C0491F"));
        assert!(!is_hex_color("#C0491"));
        assert!(!is_hex_color("#GGGGGG"));
        assert_eq!(parse_hex("#0A1B2C"), Some(0x0A1B2C));
        assert_eq!(format_hex(0x0A1B2C), "#0A1B2C");
    }

    #[test]
    fn contrast_helpers_match_wcag_reference() {
        // Black on white is 21:1.
        let ratio = contrast(0x00_0000, 0xFF_FFFF);
        assert!((ratio - 21.0).abs() < 0.01);
        // #C0491F on #FBF9F4 is above 4.5:1.
        assert!(contrast(0xC0491F, 0xFBF9F4) >= 4.5);
        assert_eq!(ensure_contrast(0x00_0000, 0xFF_FFFF, 4.5), 0x00_0000);
        let fixed = ensure_contrast(0xDDDDDD, 0xFF_FFFF, 4.5);
        assert!(contrast(fixed, 0xFF_FFFF) >= 4.5);
    }
}
