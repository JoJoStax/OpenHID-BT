//! Desktop Environment & OS (KDE Plasma, GNOME, Hyprland, Windows 11) theme integration.
//!
//! Keeps OpenHID/BT's signature layout and component polish while allowing the
//! color palette, accent, surface hierarchy, and corner radii to adapt to — or
//! take inspiration from — the user's desktop environment or OS.
//!
//! Provides:
//! - Shared OS / DE detection via [`openlogi_ui::de_style::DesktopEnvironment`].
//! - Dynamic "Desktop Environment (Light)" and "Desktop Environment (Dark)"
//!   themes synthesized from the user's live KDE/Hyprland color scheme.
//! - Built-in curated theme pairs for **KDE Breeze**, **GNOME Adwaita**,
//!   **Hyprland**, and **Windows 11 Fluent**.

pub use openlogi_ui::de_style::{
    DesktopEnvironment, SystemDeColors, read_hyprland_accent, read_kdeglobals_colors,
};

pub const DE_AUTO_LIGHT: &str = "Desktop Environment Light";
pub const DE_AUTO_DARK: &str = "Desktop Environment Dark";
pub const KDE_BREEZE_LIGHT: &str = "KDE Breeze Light";
pub const KDE_BREEZE_DARK: &str = "KDE Breeze Dark";
pub const GNOME_ADWAITA_LIGHT: &str = "GNOME Adwaita Light";
pub const GNOME_ADWAITA_DARK: &str = "GNOME Adwaita Dark";
pub const HYPRLAND_LIGHT: &str = "Hyprland Light";
pub const HYPRLAND_DARK: &str = "Hyprland Dark";
pub const WINDOWS_FLUENT_LIGHT: &str = "Windows 11 Light";
pub const WINDOWS_FLUENT_DARK: &str = "Windows 11 Dark";

/// Default Light and Dark theme names matching the detected OS / desktop environment.
#[must_use]
pub const fn default_theme_pair(env: DesktopEnvironment) -> (&'static str, &'static str) {
    match env {
        DesktopEnvironment::Kde => (DE_AUTO_LIGHT, DE_AUTO_DARK),
        DesktopEnvironment::Gnome => (GNOME_ADWAITA_LIGHT, GNOME_ADWAITA_DARK),
        DesktopEnvironment::Hyprland => (DE_AUTO_LIGHT, HYPRLAND_DARK),
        DesktopEnvironment::Windows => (WINDOWS_FLUENT_LIGHT, WINDOWS_FLUENT_DARK),
        DesktopEnvironment::Other => (super::theme::OPENLOGI_LIGHT, super::theme::OPENLOGI_DARK),
    }
}

struct ThemeSpec<'a> {
    name: &'a str,
    mode: &'a str,
    bg: &'a str,
    panel: &'a str,
    control: &'a str,
    fg: &'a str,
    muted_fg: &'a str,
    border: &'a str,
    accent: &'a str,
}

fn live_dark_palette(kde_live: Option<&SystemDeColors>, hypr_accent: Option<&str>) -> [String; 7] {
    if let Some(c) = kde_live {
        if c.is_dark {
            let panel = if c.view_bg == c.window_bg {
                c.button_bg.clone()
            } else {
                c.view_bg.clone()
            };
            return [
                c.window_bg.clone(),
                panel,
                c.button_bg.clone(),
                c.window_fg.clone(),
                c.muted_fg.clone(),
                c.border.clone(),
                c.accent.clone(),
            ];
        }
        return [
            "#202326".to_string(),
            "#292d32".to_string(),
            "#31363b".to_string(),
            "#eff0f1".to_string(),
            "#939a9f".to_string(),
            "#3b4045".to_string(),
            c.accent.clone(),
        ];
    }
    let accent = hypr_accent.unwrap_or("#3daee9").to_string();
    [
        "#202326".to_string(),
        "#292d32".to_string(),
        "#31363b".to_string(),
        "#eff0f1".to_string(),
        "#939a9f".to_string(),
        "#3b4045".to_string(),
        accent,
    ]
}

fn live_light_palette(kde_live: Option<&SystemDeColors>, hypr_accent: Option<&str>) -> [String; 7] {
    if let Some(c) = kde_live {
        if !c.is_dark {
            return [
                c.window_bg.clone(),
                c.view_bg.clone(),
                c.button_bg.clone(),
                c.window_fg.clone(),
                c.muted_fg.clone(),
                c.border.clone(),
                c.accent.clone(),
            ];
        }
        return [
            "#eff0f1".to_string(),
            "#ffffff".to_string(),
            "#fcfcfc".to_string(),
            "#232629".to_string(),
            "#5e656b".to_string(),
            "#d5d8dc".to_string(),
            c.accent.clone(),
        ];
    }
    let accent = hypr_accent.unwrap_or("#3daee9").to_string();
    [
        "#eff0f1".to_string(),
        "#ffffff".to_string(),
        "#fcfcfc".to_string(),
        "#232629".to_string(),
        "#5e656b".to_string(),
        "#d5d8dc".to_string(),
        accent,
    ]
}

/// Build the gpui-component theme JSON string containing:
/// - "Desktop Environment Light" / "Desktop Environment Dark" (dynamically
///   populated from the user's live KDE `kdeglobals` / Hyprland config when
///   available, falling back to KDE Breeze defaults).
/// - "KDE Breeze Light" / "KDE Breeze Dark"
/// - "GNOME Adwaita Light" / "GNOME Adwaita Dark"
/// - "Hyprland Light" / "Hyprland Dark"
/// - "Windows 11 Light" / "Windows 11 Dark"
#[must_use]
pub fn build_de_themes_json() -> String {
    let kde_live = read_kdeglobals_colors();
    let hypr_accent = read_hyprland_accent();

    let dark = live_dark_palette(kde_live.as_ref(), hypr_accent.as_deref());
    let light = live_light_palette(kde_live.as_ref(), hypr_accent.as_deref());

    let specs = [
        ThemeSpec {
            name: DE_AUTO_LIGHT,
            mode: "light",
            bg: &light[0],
            panel: &light[1],
            control: &light[2],
            fg: &light[3],
            muted_fg: &light[4],
            border: &light[5],
            accent: &light[6],
        },
        ThemeSpec {
            name: DE_AUTO_DARK,
            mode: "dark",
            bg: &dark[0],
            panel: &dark[1],
            control: &dark[2],
            fg: &dark[3],
            muted_fg: &dark[4],
            border: &dark[5],
            accent: &dark[6],
        },
        ThemeSpec {
            name: KDE_BREEZE_LIGHT,
            mode: "light",
            bg: "#eff0f1",
            panel: "#ffffff",
            control: "#fcfcfc",
            fg: "#232629",
            muted_fg: "#5e656b",
            border: "#d5d8dc",
            accent: "#3daee9",
        },
        ThemeSpec {
            name: KDE_BREEZE_DARK,
            mode: "dark",
            bg: "#202326",
            panel: "#292d32",
            control: "#31363b",
            fg: "#eff0f1",
            muted_fg: "#939a9f",
            border: "#3b4045",
            accent: "#3daee9",
        },
        ThemeSpec {
            name: GNOME_ADWAITA_LIGHT,
            mode: "light",
            bg: "#fafafa",
            panel: "#ffffff",
            control: "#ebebeb",
            fg: "#1e1e1e",
            muted_fg: "#5e5c64",
            border: "#dcdcdc",
            accent: "#3584e4",
        },
        ThemeSpec {
            name: GNOME_ADWAITA_DARK,
            mode: "dark",
            bg: "#242424",
            panel: "#303030",
            control: "#383838",
            fg: "#ffffff",
            muted_fg: "#9a9996",
            border: "#454545",
            accent: "#3584e4",
        },
        ThemeSpec {
            name: HYPRLAND_LIGHT,
            mode: "light",
            bg: "#eff1f5",
            panel: "#ffffff",
            control: "#e6e9ef",
            fg: "#1e1e2e",
            muted_fg: "#5c5f77",
            border: "#ccd0da",
            accent: "#00b4d8",
        },
        ThemeSpec {
            name: HYPRLAND_DARK,
            mode: "dark",
            bg: "#11111b",
            panel: "#181825",
            control: "#1e1e2e",
            fg: "#cdd6f4",
            muted_fg: "#9399b2",
            border: "#313244",
            accent: "#00d2ff",
        },
        ThemeSpec {
            name: WINDOWS_FLUENT_LIGHT,
            mode: "light",
            bg: "#f3f3f3",
            panel: "#ffffff",
            control: "#fbfbfb",
            fg: "#1a1a1a",
            muted_fg: "#5c5c5c",
            border: "#e5e5e5",
            accent: "#0067c0",
        },
        ThemeSpec {
            name: WINDOWS_FLUENT_DARK,
            mode: "dark",
            bg: "#202020",
            panel: "#2b2b2b",
            control: "#323232",
            fg: "#ffffff",
            muted_fg: "#c5c5c5",
            border: "#3d3d3d",
            accent: "#4cc2ff",
        },
    ];

    let themes = serde_json::json!({
        "name": "Desktop Environments",
        "author": "OpenHID/BT",
        "themes": specs.iter().map(make_theme).collect::<Vec<_>>(),
    });

    themes.to_string()
}

fn make_theme(spec: &ThemeSpec<'_>) -> serde_json::Value {
    let is_dark = spec.mode == "dark";
    let slider_thumb = if is_dark { spec.fg } else { "#ffffff" };
    let overlay = if is_dark { "#0000004d" } else { "#00000014" };
    let scrollbar_thumb = if is_dark { "#ffffff33" } else { "#00000033" };
    let scrollbar_hover = if is_dark { "#ffffff55" } else { "#00000055" };
    let pairs: &[(&str, &str)] = &[
        ("accent.background", spec.control),
        ("accent.foreground", spec.fg),
        ("accordion.background", spec.panel),
        ("background", spec.bg),
        ("border", spec.border),
        ("group_box.background", spec.panel),
        ("group_box.foreground", spec.fg),
        ("caret", spec.accent),
        ("danger.background", "#ef4444"),
        ("danger.foreground", "#1a1a1d"),
        ("description_list_label.background", spec.bg),
        ("description_list_label.foreground", spec.fg),
        ("drag_border", spec.accent),
        ("foreground", spec.fg),
        ("info.background", "#06b6d4"),
        ("info.foreground", "#1a1a1d"),
        ("input.border", spec.border),
        ("link.foreground", spec.accent),
        ("link.active.foreground", spec.accent),
        ("link.hover.foreground", spec.fg),
        ("list.background", spec.panel),
        ("list.active.background", spec.control),
        ("list.active.border", spec.accent),
        ("list.hover.background", spec.control),
        ("muted.background", spec.control),
        ("muted.foreground", spec.muted_fg),
        ("overlay", overlay),
        ("popover.background", spec.panel),
        ("popover.foreground", spec.fg),
        ("primary.background", spec.accent),
        ("primary.active.background", spec.accent),
        ("primary.foreground", "#ffffff"),
        ("primary.hover.background", spec.accent),
        ("progress_bar.background", spec.accent),
        ("ring", spec.accent),
        ("scrollbar.background", "#00000000"),
        ("scrollbar.thumb.background", scrollbar_thumb),
        ("scrollbar.thumb.hover.background", scrollbar_hover),
        ("secondary.background", spec.control),
        ("secondary.active.background", spec.border),
        ("secondary.foreground", spec.fg),
        ("secondary.hover.background", spec.border),
        ("selection.background", spec.accent),
        ("sidebar.background", spec.bg),
        ("sidebar.accent.background", spec.control),
        ("sidebar.accent.foreground", spec.fg),
        ("sidebar.border", spec.border),
        ("sidebar.foreground", spec.fg),
        ("sidebar.primary.background", spec.accent),
        ("sidebar.primary.foreground", "#ffffff"),
        ("skeleton.background", spec.control),
        ("slider.bar.background", spec.accent),
        ("slider.thumb.background", slider_thumb),
        ("success.background", "#22c55e"),
        ("success.foreground", "#1a1a1d"),
        ("switch.background", spec.border),
        ("tab.background", "#00000000"),
        ("tab.active.background", spec.panel),
        ("tab.active.foreground", spec.fg),
        ("tab_bar.background", spec.bg),
        ("tab_bar.segmented.background", spec.control),
        ("tab.foreground", spec.muted_fg),
        ("table.background", spec.panel),
        ("table.head.foreground", spec.muted_fg),
        ("table.hover.background", spec.control),
        ("table.row.border", spec.border),
        ("tiles.background", spec.bg),
        ("title_bar.background", spec.bg),
        ("title_bar.border", spec.border),
        ("warning.background", "#eab308"),
        ("warning.foreground", "#1a1a1d"),
        ("window.border", spec.border),
    ];
    let colors: serde_json::Map<String, serde_json::Value> = pairs
        .iter()
        .map(|(k, v)| {
            (
                (*k).to_string(),
                serde_json::Value::String((*v).to_string()),
            )
        })
        .collect();

    serde_json::json!({
        "is_default": false,
        "name": spec.name,
        "mode": spec.mode,
        "colors": colors,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use openlogi_ui::de_style::parse_kdeglobals;

    #[test]
    fn parses_kdeglobals_nord_and_breeze_palettes() {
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

    #[test]
    fn generated_de_themes_json_is_valid() {
        let json = build_de_themes_json();
        let parsed: serde_json::Value =
            serde_json::from_str(&json).expect("DE themes JSON must be valid");
        let themes = parsed["themes"]
            .as_array()
            .expect("must contain themes array");
        assert_eq!(themes.len(), 10);
    }

    #[test]
    fn windows_defaults_to_fluent_pair() {
        assert_eq!(
            default_theme_pair(DesktopEnvironment::Windows),
            (WINDOWS_FLUENT_LIGHT, WINDOWS_FLUENT_DARK)
        );
    }
}
