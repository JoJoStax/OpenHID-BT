//! Shared OS / Desktop Environment visual style detection and overlay palette.
//!
//! Both `openlogi-desktop` (theme registry) and `openlogi-overlay` (floating
//! popups, notices, backlight & lock-key HUDs) link `openlogi-ui`, so live
//! environment detection (KDE Plasma, GNOME, Hyprland, Windows 11) and palette
//! resolution live here as a single source of truth without pulling
//! `gpui-component` into the overlay.

use std::fs;
use std::path::PathBuf;

#[cfg(feature = "gpui")]
use gpui::{Hsla, Pixels, WindowAppearance, px, rgb};

/// Detected OS / desktop environment visual style family.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DesktopEnvironment {
    Kde,
    Gnome,
    Hyprland,
    Windows,
    Other,
}

impl DesktopEnvironment {
    /// Detect the current OS / desktop environment.
    #[must_use]
    pub fn detect() -> Self {
        if cfg!(target_os = "windows") {
            return Self::Windows;
        }
        if std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some() {
            return Self::Hyprland;
        }
        let desktop = std::env::var("XDG_CURRENT_DESKTOP")
            .or_else(|_| std::env::var("XDG_SESSION_DESKTOP"))
            .or_else(|_| std::env::var("DESKTOP_SESSION"))
            .unwrap_or_default()
            .to_ascii_lowercase();

        if desktop.contains("hyprland") {
            Self::Hyprland
        } else if desktop.contains("kde") || desktop.contains("plasma") {
            Self::Kde
        } else if desktop.contains("gnome")
            || desktop.contains("ubuntu")
            || desktop.contains("cosmic")
        {
            Self::Gnome
        } else {
            Self::Other
        }
    }
}

/// Extracted color palette from the user's live desktop environment config.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemDeColors {
    pub window_bg: String,
    pub window_fg: String,
    pub view_bg: String,
    pub button_bg: String,
    pub accent: String,
    pub border: String,
    pub muted_fg: String,
    pub is_dark: bool,
}

fn config_dir() -> Option<PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|home| {
                let mut p = PathBuf::from(home);
                p.push(".config");
                p
            })
        })
}

/// Parse an `"R,G,B"` string from `kdeglobals` into `(u8, u8, u8)`.
fn parse_rgb_triplet(raw: &str) -> Option<(u8, u8, u8)> {
    let mut parts = raw.trim().split(',');
    let r = parts.next()?.trim().parse::<u8>().ok()?;
    let g = parts.next()?.trim().parse::<u8>().ok()?;
    let b = parts.next()?.trim().parse::<u8>().ok()?;
    Some((r, g, b))
}

fn to_hex((r, g, b): (u8, u8, u8)) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped to 0.0..=255.0 before casting to u8"
)]
fn blend_rgb(a: (u8, u8, u8), b: (u8, u8, u8), t: f32) -> (u8, u8, u8) {
    let mix = |x: u8, y: u8| -> u8 {
        (f32::from(x) * (1.0 - t) + f32::from(y) * t)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    (mix(a.0, b.0), mix(a.1, b.1), mix(a.2, b.2))
}

/// Read live colors from `~/.config/kdeglobals` when available.
#[must_use]
pub fn read_kdeglobals_colors() -> Option<SystemDeColors> {
    let mut path = config_dir()?;
    path.push("kdeglobals");
    let content = fs::read_to_string(path).ok()?;
    parse_kdeglobals(&content)
}

/// Parse KDE Plasma's `kdeglobals` INI color groups into [`SystemDeColors`].
#[must_use]
pub fn parse_kdeglobals(content: &str) -> Option<SystemDeColors> {
    let mut section = String::new();
    let mut window_bg = None;
    let mut window_fg = None;
    let mut view_bg = None;
    let mut button_bg = None;
    let mut muted_fg = None;
    let mut accent = None;

    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            section = line[1..line.len() - 1].trim().to_string();
            continue;
        }
        let Some((key, val)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let val = val.trim();

        match (section.as_str(), key) {
            ("Colors:Window", "BackgroundNormal") => window_bg = parse_rgb_triplet(val),
            ("Colors:Window", "ForegroundNormal") => window_fg = parse_rgb_triplet(val),
            ("Colors:Window", "ForegroundInactive") => muted_fg = parse_rgb_triplet(val),
            ("Colors:Window", "DecorationFocus") | ("Colors:Selection", "BackgroundNormal")
                if accent.is_none() =>
            {
                accent = parse_rgb_triplet(val);
            }
            ("Colors:View", "BackgroundNormal") => view_bg = parse_rgb_triplet(val),
            ("Colors:Button", "BackgroundNormal") => button_bg = parse_rgb_triplet(val),
            ("General", "AccentColor") => {
                if let Some(rgb_val) = parse_rgb_triplet(val) {
                    accent = Some(rgb_val);
                }
            }
            _ => {}
        }
    }

    let bg = window_bg?;
    let luma = 0.2126 * f32::from(bg.0) + 0.7152 * f32::from(bg.1) + 0.0722 * f32::from(bg.2);
    let is_dark = luma < 128.0;

    let fg = window_fg.unwrap_or(if is_dark {
        (239, 240, 241)
    } else {
        (35, 38, 41)
    });
    let panel = view_bg.unwrap_or_else(|| {
        if is_dark {
            blend_rgb(bg, (255, 255, 255), 0.06)
        } else {
            (255, 255, 255)
        }
    });
    let btn = button_bg.unwrap_or_else(|| {
        if is_dark {
            blend_rgb(bg, (255, 255, 255), 0.11)
        } else {
            blend_rgb(bg, (0, 0, 0), 0.04)
        }
    });
    let muted = muted_fg.unwrap_or_else(|| blend_rgb(fg, bg, 0.35));
    let border = if is_dark {
        blend_rgb(bg, (255, 255, 255), 0.14)
    } else {
        blend_rgb(bg, (0, 0, 0), 0.12)
    };
    let acc = accent.unwrap_or((61, 174, 233));

    Some(SystemDeColors {
        window_bg: to_hex(bg),
        window_fg: to_hex(fg),
        view_bg: to_hex(panel),
        button_bg: to_hex(btn),
        accent: to_hex(acc),
        border: to_hex(border),
        muted_fg: to_hex(muted),
        is_dark,
    })
}

/// Read live accent color from `~/.config/hypr/hyprland.conf` if present.
#[must_use]
pub fn read_hyprland_accent() -> Option<String> {
    let mut path = config_dir()?;
    path.push("hypr/hyprland.conf");
    let content = fs::read_to_string(path).ok()?;
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("col.active_border")
            && let Some(idx) = trimmed.find("rgba(")
        {
            let rest = &trimmed[idx + 5..];
            let hex: String = rest.chars().take_while(|c| c.is_ascii_hexdigit()).collect();
            if hex.len() >= 6 {
                return Some(format!("#{}", &hex[..6]));
            }
        }
    }
    None
}

/// Floating popup palette adapted to the active OS / desktop environment and
/// light/dark appearance.
#[cfg(feature = "gpui")]
#[derive(Clone, Copy, Debug)]
pub struct OverlayPalette {
    pub surface: Hsla,
    pub border: Hsla,
    pub title: Hsla,
    pub detail: Hsla,
    pub accent: Hsla,
    pub track: Hsla,
    pub badge_bg: Hsla,
    pub badge_border: Hsla,
    pub radius: Pixels,
}

#[cfg(feature = "gpui")]
fn parse_hex_color(hex: &str, alpha: f32) -> Option<Hsla> {
    let trimmed = hex.trim().trim_start_matches('#');
    if trimmed.len() != 6 {
        return None;
    }
    let val = u32::from_str_radix(trimmed, 16).ok()?;
    let mut color: Hsla = rgb(val).into();
    color.a = alpha;
    Some(color)
}

#[cfg(feature = "gpui")]
fn rgb_alpha(hex: u32, alpha: f32) -> Hsla {
    let mut color: Hsla = rgb(hex).into();
    color.a = alpha;
    color
}

#[cfg(feature = "gpui")]
impl OverlayPalette {
    /// Resolve the floating popup palette for the current OS / desktop
    /// environment and GPUI window appearance.
    #[must_use]
    pub fn for_appearance(appearance: WindowAppearance) -> Self {
        let is_dark = matches!(
            appearance,
            WindowAppearance::Dark | WindowAppearance::VibrantDark
        );
        Self::for_env(DesktopEnvironment::detect(), is_dark)
    }

    /// Resolve the floating popup palette for an explicit environment and
    /// light/dark mode.
    #[must_use]
    pub fn for_env(env: DesktopEnvironment, is_dark: bool) -> Self {
        match env {
            DesktopEnvironment::Kde => {
                if let Some(live) = read_kdeglobals_colors()
                    && live.is_dark == is_dark
                    && let (Some(surface), Some(border), Some(title), Some(detail), Some(accent)) = (
                        parse_hex_color(&live.view_bg, 0.96),
                        parse_hex_color(&live.border, 0.90),
                        parse_hex_color(&live.window_fg, 1.0),
                        parse_hex_color(&live.muted_fg, 1.0),
                        parse_hex_color(&live.accent, 1.0),
                    )
                {
                    let badge_bg = parse_hex_color(&live.button_bg, 0.92).unwrap_or(surface);
                    return Self {
                        surface,
                        border,
                        title,
                        detail,
                        accent,
                        track: badge_bg,
                        badge_bg,
                        badge_border: border,
                        radius: px(8.0),
                    };
                }
                if is_dark {
                    Self {
                        surface: rgb_alpha(0x0029_2d32, 0.96),
                        border: rgb_alpha(0x003b_4045, 0.95),
                        title: rgb_alpha(0x00ef_f0f1, 1.0),
                        detail: rgb_alpha(0x0093_9a9f, 1.0),
                        accent: rgb_alpha(0x003d_aee9, 1.0),
                        track: rgb_alpha(0x0031_363b, 1.0),
                        badge_bg: rgb_alpha(0x0031_363b, 1.0),
                        badge_border: rgb_alpha(0x0045_4c52, 1.0),
                        radius: px(8.0),
                    }
                } else {
                    Self {
                        surface: rgb_alpha(0x00fc_fcfc, 0.97),
                        border: rgb_alpha(0x00d5_d8dc, 1.0),
                        title: rgb_alpha(0x0023_2629, 1.0),
                        detail: rgb_alpha(0x005e_656b, 1.0),
                        accent: rgb_alpha(0x003d_aee9, 1.0),
                        track: rgb_alpha(0x00e3_e5e7, 1.0),
                        badge_bg: rgb_alpha(0x00ef_f0f1, 1.0),
                        badge_border: rgb_alpha(0x00d5_d8dc, 1.0),
                        radius: px(8.0),
                    }
                }
            }
            DesktopEnvironment::Gnome => {
                if is_dark {
                    Self {
                        surface: rgb_alpha(0x0030_3030, 0.96),
                        border: rgb_alpha(0x0045_4545, 0.95),
                        title: rgb_alpha(0x00ff_ffff, 1.0),
                        detail: rgb_alpha(0x009a_9996, 1.0),
                        accent: rgb_alpha(0x0035_84e4, 1.0),
                        track: rgb_alpha(0x0038_3838, 1.0),
                        badge_bg: rgb_alpha(0x003c_3c3c, 1.0),
                        badge_border: rgb_alpha(0x0050_5050, 1.0),
                        radius: px(12.0),
                    }
                } else {
                    Self {
                        surface: rgb_alpha(0x00fa_fafa, 0.97),
                        border: rgb_alpha(0x00dc_dcdc, 1.0),
                        title: rgb_alpha(0x001e_1e1e, 1.0),
                        detail: rgb_alpha(0x005e_5c64, 1.0),
                        accent: rgb_alpha(0x0035_84e4, 1.0),
                        track: rgb_alpha(0x00e5_e5e5, 1.0),
                        badge_bg: rgb_alpha(0x00eb_ebeb, 1.0),
                        badge_border: rgb_alpha(0x00d5_d5d5, 1.0),
                        radius: px(12.0),
                    }
                }
            }
            DesktopEnvironment::Hyprland => {
                let accent = read_hyprland_accent()
                    .and_then(|hex| parse_hex_color(&hex, 1.0))
                    .unwrap_or_else(|| {
                        if is_dark {
                            rgb_alpha(0x0000_d2ff, 1.0)
                        } else {
                            rgb_alpha(0x0000_b4d8, 1.0)
                        }
                    });
                if is_dark {
                    Self {
                        surface: rgb_alpha(0x0018_1825, 0.95),
                        border: rgb_alpha(0x0031_3244, 0.95),
                        title: rgb_alpha(0x00cd_d6f4, 1.0),
                        detail: rgb_alpha(0x0093_99b2, 1.0),
                        accent,
                        track: rgb_alpha(0x001e_1e2e, 1.0),
                        badge_bg: rgb_alpha(0x001e_1e2e, 1.0),
                        badge_border: rgb_alpha(0x0045_475a, 1.0),
                        radius: px(10.0),
                    }
                } else {
                    Self {
                        surface: rgb_alpha(0x00ef_f1f5, 0.96),
                        border: rgb_alpha(0x00cc_d0da, 1.0),
                        title: rgb_alpha(0x001e_1e2e, 1.0),
                        detail: rgb_alpha(0x005c_5f77, 1.0),
                        accent,
                        track: rgb_alpha(0x00dc_e0e8, 1.0),
                        badge_bg: rgb_alpha(0x00e6_e9ef, 1.0),
                        badge_border: rgb_alpha(0x00cc_d0da, 1.0),
                        radius: px(10.0),
                    }
                }
            }
            DesktopEnvironment::Windows => {
                if is_dark {
                    Self {
                        surface: rgb_alpha(0x002c_2c2c, 0.96),
                        border: rgb_alpha(0x003d_3d3d, 0.95),
                        title: rgb_alpha(0x00ff_ffff, 1.0),
                        detail: rgb_alpha(0x00c5_c5c5, 1.0),
                        accent: rgb_alpha(0x004c_c2ff, 1.0),
                        track: rgb_alpha(0x0038_3838, 1.0),
                        badge_bg: rgb_alpha(0x0038_3838, 1.0),
                        badge_border: rgb_alpha(0x004d_4d4d, 1.0),
                        radius: px(8.0),
                    }
                } else {
                    Self {
                        surface: rgb_alpha(0x00f9_f9f9, 0.97),
                        border: rgb_alpha(0x00e5_e5e5, 1.0),
                        title: rgb_alpha(0x001a_1a1a, 1.0),
                        detail: rgb_alpha(0x005c_5c5c, 1.0),
                        accent: rgb_alpha(0x0000_67c0, 1.0),
                        track: rgb_alpha(0x00e5_e5e5, 1.0),
                        badge_bg: rgb_alpha(0x00f3_f3f3, 1.0),
                        badge_border: rgb_alpha(0x00db_dbdb, 1.0),
                        radius: px(8.0),
                    }
                }
            }
            DesktopEnvironment::Other => {
                if is_dark {
                    Self {
                        surface: rgb_alpha(0x001c_1c20, 0.95),
                        border: rgb_alpha(0x0033_333b, 0.92),
                        title: rgb_alpha(0x00f5_f5f7, 1.0),
                        detail: rgb_alpha(0x00a1_a1aa, 1.0),
                        accent: crate::color::accent(),
                        track: rgb_alpha(0x002b_2b33, 1.0),
                        badge_bg: rgb_alpha(0x0027_272e, 1.0),
                        badge_border: rgb_alpha(0x003b_3b45, 1.0),
                        radius: px(14.0),
                    }
                } else {
                    Self {
                        surface: rgb_alpha(0x00ff_ffff, 0.97),
                        border: rgb_alpha(0x00d9_d9e0, 1.0),
                        title: rgb_alpha(0x001a_1a1d, 1.0),
                        detail: rgb_alpha(0x006b_6b73, 1.0),
                        accent: crate::color::accent(),
                        track: rgb_alpha(0x00e4_e4ea, 1.0),
                        badge_bg: rgb_alpha(0x00f4_f4f6, 1.0),
                        badge_border: rgb_alpha(0x00d9_d9e0, 1.0),
                        radius: px(14.0),
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_kdeglobals_palette() {
        let sample = r"
[Colors:Button]
BackgroundNormal=76,86,106

[Colors:View]
BackgroundNormal=46,52,64

[Colors:Window]
BackgroundNormal=46,52,64
ForegroundNormal=236,239,244
ForegroundInactive=216,222,233
DecorationFocus=146,110,228

[General]
AccentColor=146,110,228
";
        let parsed = parse_kdeglobals(sample).expect("should parse sample kdeglobals");
        assert!(parsed.is_dark);
        assert_eq!(parsed.window_bg, "#2e3440");
        assert_eq!(parsed.button_bg, "#4c566a");
        assert_eq!(parsed.accent, "#926ee4");
    }

    #[cfg(feature = "gpui")]
    #[test]
    fn overlay_palette_adapts_radius_per_environment() {
        let gnome = OverlayPalette::for_env(DesktopEnvironment::Gnome, true);
        let windows = OverlayPalette::for_env(DesktopEnvironment::Windows, false);
        assert_eq!(gnome.radius, px(12.0));
        assert_eq!(windows.radius, px(8.0));
        assert!(
            windows.surface.l > 0.8,
            "light Windows popup has light surface"
        );
        assert!(gnome.surface.l < 0.3, "dark GNOME popup has dark surface");
    }
}
