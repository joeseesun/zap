//! Zap Cinema Obsidian: Netflix × Spotify layered dark surfaces, electric gold
//! & crimson status accents, crisp pure-white spotlight focus, and verified WCAG
//! contrast across every saved palette. Saved color names remain stable so
//! existing preferences select the corresponding updated tones.

use iptv_settings::{Settings, Target, keys};

use crate::kit::i18n::key;

/// An accent bundle: lighter tone and main accent (`0xRRGGBB`). The focus
/// fill is an opaque dark main accent.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Accent {
    pub name: &'static str,
    pub light: u32,
    pub main: u32,
}

/// A background bundle: panel, window and alternate (elevated) surfaces.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Background {
    pub name: &'static str,
    pub panel: u32,
    pub window: u32,
    pub alt: u32,
}

const fn a(name: &'static str, light: u32, main: u32) -> Accent {
    Accent { name, light, main }
}
const fn b(name: &'static str, panel: u32, window: u32, alt: u32) -> Background {
    Background {
        name,
        panel,
        window,
        alt,
    }
}

pub const ACCENTS: [Accent; 16] = [
    a(key("Amber"), 0xFACC15, 0x7A5709),
    a(key("Black"), 0xD4DAE3, 0x353C47),
    a(key("Blue"), 0x60B8FF, 0x1D4F85),
    a(key("Blue gray"), 0xA8C0D6, 0x384E63),
    a(key("Brown"), 0xE4C3A3, 0x634832),
    a(key("Cyan"), 0x5EEAD4, 0x155E63),
    a(key("Green"), 0x4ADE80, 0x166534),
    a(key("Gray"), 0xD1D5DB, 0x464D57),
    a(key("Indigo"), 0xA5B4FC, 0x3730A3),
    a(key("Lime"), 0xBEF264, 0x3F6212),
    a(key("Orange"), 0xFDBA74, 0x854116),
    a(key("Pink"), 0xF9A8D4, 0x831843),
    a(key("Purple"), 0xD8B4FE, 0x5B21B6),
    a(key("Red"), 0xFFA4A9, 0x991B22),
    a(key("Teal"), 0x5EEAD4, 0x115E59),
    a(key("Yellow"), 0xFDE047, 0x6E560E),
];

pub const BACKGROUNDS: [Background; 18] = [
    b(key("Amber"), 0x1A1712, 0x100E0A, 0x26221B),
    b(key("Black"), 0x101216, 0x07080B, 0x191C22),
    b(key("Blue"), 0x121A24, 0x0A1018, 0x1C2634),
    b(key("Blue gray"), 0x161B22, 0x0D1117, 0x212832),
    b(key("Brown"), 0x1C1714, 0x120E0C, 0x28211D),
    b(key("Cyan"), 0x111C1E, 0x0A1214, 0x1B292C),
    b(key("Dark"), 0x14161D, 0x0B0C10, 0x1E222D),
    b(key("Dark gray"), 0x18181B, 0x111114, 0x242429),
    b(key("Green"), 0x111B15, 0x0A120D, 0x1A2820),
    b(key("Gray"), 0x1E2025, 0x15171C, 0x2A2D35),
    b(key("Indigo"), 0x151624, 0x0D0E18, 0x202236),
    b(key("Lime"), 0x181B12, 0x0F120A, 0x24281B),
    b(key("Orange"), 0x1D1612, 0x130D0A, 0x2A201A),
    b(key("Pink"), 0x1E141A, 0x140C11, 0x2B1E26),
    b(key("Purple"), 0x1A1421, 0x110C17, 0x261E30),
    b(key("Red"), 0x1E1315, 0x140B0D, 0x2A1B1E),
    b(key("Teal"), 0x111C1A, 0x0A1311, 0x1B2926),
    b(key("Yellow"), 0x1D1B12, 0x13110A, 0x2A271B),
];

/// Opaque focus fills keep control contrast independent of the video.
pub const FOCUS_ALPHA: u8 = 0xFF;
/// Alpha of a subtle resting button (`#14FFFFFF`, ~7.8%).
pub const RESTING_ALPHA: u8 = 0x14;
/// Alpha of crisp glass hairline borders on cards and floating panels (`#1CFFFFFF`, ~11%).
pub const SURFACE_BORDER_ALPHA: u8 = 0x1C;
/// Text: primary white; secondary and disabled are white at these alphas.
pub const TEXT_SECONDARY_ALPHA: u8 = 0xB8;
pub const TEXT_DISABLED_ALPHA: u8 = 0x5C;
/// Corner radii: focus shape and larger rounded surfaces, in dp.
pub const RADIUS: f32 = 10.0;
pub const RADIUS_CARD: f32 = 14.0;
pub const RADIUS_LARGE: f32 = 20.0;
pub const RADIUS_PILL: f32 = 999.0;
/// List padding (dp).
pub const LIST_PADDING: f32 = 18.0;
/// Active recording and LIVE badge crimson.
pub const RECORDING: u32 = 0xE50914;
/// Active radio ON AIR emerald.
pub const RADIO_GREEN: u32 = 0x1DB954;
/// Signature Zap electric lightning gold.
pub const ZAP_GOLD: u32 = 0xFBBF24;
/// Zap Ember Studio primary brand orange (harmonized with the 3D Ember Bolt icon).
pub const ZAP_CYAN: u32 = 0xFF832B;
/// Zap Ember Studio vibrant tangerine (active accents & live highlights).
pub const ZAP_AZURE: u32 = 0xFF6B14;
/// Zap Ember Studio deep molten orange (spectrum gradient base).
pub const ZAP_BLUE: u32 = 0xD94808;
/// Zap Crimson Origami alternate icon & brand accent.
pub const ZAP_CRIMSON: u32 = 0xFF564A;

/// Radio-Glass floating surface alphas (84% deep obsidian + 11% crisp top highlight).
pub const GLASS_BG_ALPHA: u8 = 0xD6;
pub const GLASS_TOP_ALPHA: u8 = SURFACE_BORDER_ALPHA;
/// Subtitle lookahead sync signal bar tokens (3dp auto-vanishing vertical line).
pub const SYNC_BUFFERING: u32 = ZAP_GOLD;
pub const SYNC_READY: u32 = RADIO_GREEN;
pub const SYNC_DRIFT: u32 = RECORDING;
pub const SYNC_BAR_W: f32 = 3.0;
/// 16:10 Editorial Signal-Cover card geometry.
pub const GAP_CARD: f32 = 12.0;
pub const PAD_PAGE: f32 = 20.0;
pub const CARD_H_16X10: f32 = 128.0;
/// Unified editorial typography scale (sp).
pub const TS_HERO: f32 = 26.0;
pub const TS_CAPTION_MAIN: f32 = 21.0;
pub const TS_CAPTION_SRC: f32 = 14.0;
pub const TS_CARD_NAME: f32 = 14.0;
pub const TS_CARD_TAG: f32 = 11.5;
/// Ambient color fields for the 6 Zap Radio mood frequencies.
pub const AMBIENT_NEWS: u32 = 0x0A1828;
pub const AMBIENT_JAZZ: u32 = 0x1A1510;
pub const AMBIENT_POP: u32 = 0x160F1E;
pub const AMBIENT_NATURE: u32 = 0x0A1410;
pub const AMBIENT_WORLD: u32 = 0x1D1208;
pub const AMBIENT_ELECTRONIC: u32 = 0x07080B;

/// The theme in use: one accent and one background bundle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    pub accent: Accent,
    pub background: Background,
}

impl Default for Theme {
    fn default() -> Self {
        Theme {
            accent: ACCENTS[2],
            background: BACKGROUNDS[6],
        } // Blue on Dark
    }
}

/// `0xRRGGBB` with alpha `a` as `0xRRGGBBAA` (NSH's `rgba`).
pub const fn with_alpha(rgb: u32, a: u8) -> u32 {
    (rgb << 8) | a as u32
}

/// `over` at alpha `a` drawn on `under` (both `0xRRGGBB`), rounded.
pub const fn blend(under: u32, over: u32, a: u8) -> u32 {
    let mut out = 0;
    let mut shift = 0;
    while shift < 24 {
        let (u, o) = ((under >> shift) & 0xFF, (over >> shift) & 0xFF);
        let c = (o * a as u32 + u * (255 - a as u32) + 127) / 255;
        out |= c << shift;
        shift += 8;
    }
    out
}

const WHITE: u32 = 0xFFFFFF;
/// The focused program: a crisp cinema-white spotlight pill whatever the
/// background, with obsidian text (contrast > 18:1).
pub const FOCUSED_CELL: u32 = 0xF4F6FA;
pub const FOCUSED_TEXT: u32 = 0x0B0C10;
/// Titles of the focused row and channel names: pure crisp cinema white.
pub const BRIGHT_TEXT: u32 = 0xFFFFFF;
/// Names in the lists (groups, channels, results, menu items) on the
/// window and panel colors — warm editorial ivory to avoid pure-white halation.
pub const LIST_TEXT: u32 = 0xF3F1EE;
/// Error text on dark surfaces and its ink counterpart on white focus.
pub const ERROR: u32 = 0xFCA5A5;
pub const ERROR_FOCUSED: u32 = 0x991B1B;
/// Lift the focused row slightly above the resting dark surface.
pub const ROW_ALPHA: u8 = 0x14;

/// The guide's colors for a theme (`0xRRGGBB`; titles of rows without the
/// focus and the ruler's times are white at [`TEXT_SECONDARY_ALPHA`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GuideColors {
    /// Behind everything: header, ruler, channel column, between cells.
    pub window: u32,
    /// A program.
    pub cell: u32,
    /// The other programs of the focused row.
    pub row_cell: u32,
    /// The playing channel's number, name and marker.
    pub playing: u32,
    /// The ruler's date and time.
    pub ruler_date: u32,
    /// The now line and its dot.
    pub now_line: u32,
    /// The line under the ruler.
    pub separator: u32,
}

impl Theme {
    pub const fn guide(&self) -> GuideColors {
        let (bg, accent) = (self.background, self.accent);
        GuideColors {
            window: bg.window,
            cell: bg.panel,
            row_cell: blend(bg.panel, WHITE, ROW_ALPHA),
            playing: accent.light,
            ruler_date: accent.light,
            now_line: accent.light,
            separator: bg.alt,
        }
    }
}

/// The app-update notice's colors (`0xRRGGBB`). It floats over whatever
/// screen is up (the guide, a list, full-screen video) without a scrim, so
/// it must read as its own layer: an edge in the light accent, which stands
/// out from every guide surface, around a fill tinted with the main accent.
/// No fill alone can: one 3:1 from the dark panels would leave white
/// labels under 4.5:1 on it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NoticeColors {
    /// The outer edge, [`NOTICE_EDGE`] dp wide.
    pub edge: u32,
    /// Inside the edge, behind the question and the buttons.
    pub surface: u32,
}

/// The notice's edge width (dp at full size).
pub const NOTICE_EDGE: f32 = 2.0;
/// How much of the main accent tints the notice's surface.
const NOTICE_TINT: u8 = 0x80;

impl Theme {
    pub const fn notice(&self) -> NoticeColors {
        NoticeColors {
            edge: self.accent.light,
            surface: blend(self.background.alt, self.accent.main, NOTICE_TINT),
        }
    }
}

/// WCAG relative luminance of `0xRRGGBB`.
fn luminance(rgb: u32) -> f64 {
    let channel = |shift| {
        let c = ((rgb >> shift) & 255_u32) as f64 / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0)
}

/// The WCAG contrast ratio of two colors (`0xRRGGBB`), 1 to 21.
pub fn contrast(a: u32, b: u32) -> f64 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// A theme bundle's palette key (`"Blue gray"` → `blue_gray`).
pub(crate) fn palette_key(name: &str) -> String {
    name.to_lowercase().replace(' ', "_")
}

/// The colors chosen in `appearance.*`.
pub(crate) fn theme_of(s: &Settings) -> Theme {
    let at = &Target::Global;
    let (accent, background) = (s.color(keys::ACCENT, at), s.color(keys::BACKGROUND, at));
    let fallback = Theme::default();
    Theme {
        accent: ACCENTS
            .iter()
            .find(|a| palette_key(a.name) == accent)
            .copied()
            .unwrap_or(fallback.accent),
        background: BACKGROUNDS
            .iter()
            .find(|b| palette_key(b.name) == background)
            .copied()
            .unwrap_or(fallback.background),
    }
}

/// Desktop semantic color tokens supporting both Cinema Dark and Editorial Light modes
/// (while fullscreen video playback always stays Cinema Dark).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DesktopPalette {
    pub(crate) light: bool,
    pub(crate) window: u32,
    pub(crate) panel: u32,
    pub(crate) sidebar: u32,
    pub(crate) card: u32,
    pub(crate) input_bg: u32,
    pub(crate) text_primary: u32,
    pub(crate) text_secondary: u32,
    pub(crate) border_rgb: u32,
    pub(crate) border_alpha: u8,
    pub(crate) hover_rgb: u32,
    pub(crate) hover_alpha: u8,
    pub(crate) resting_rgb: u32,
    pub(crate) resting_alpha: u8,
    pub(crate) accent_cyan: u32,
    pub(crate) accent_gold: u32,
    pub(crate) accent_green: u32,
    pub(crate) focused_bg: u32,
    pub(crate) focused_text: u32,
}

impl Theme {
    pub(crate) fn desktop_palette(self, light: bool) -> DesktopPalette {
        let crimson = crate::kit::layout::app_icon_crimson();
        if light {
            // Vercel Geist Light: pure architectural white & crisp neutral grays.
            DesktopPalette {
                light: true,
                window: 0xFAFAFA,
                panel: 0xFFFFFF,
                sidebar: 0xF5F5F5,
                card: 0xFFFFFF,
                input_bg: 0xF2F2F2,
                text_primary: 0x171717,
                text_secondary: 0x666666,
                border_rgb: 0x000000,
                border_alpha: 0x14,
                hover_rgb: 0x000000,
                hover_alpha: 0x0A,
                resting_rgb: 0x000000,
                resting_alpha: 0x08,
                accent_cyan: if crimson { 0xD92D20 } else { 0xD44D00 },
                accent_gold: 0xB45309,
                accent_green: 0x15803D,
                focused_bg: 0x171717,
                focused_text: 0xFFFFFF,
            }
        } else {
            DesktopPalette {
                light: false,
                window: 0x0B0A0D,
                panel: 0x131217,
                sidebar: 0x100F13,
                card: 0x1A181F,
                input_bg: 0x1D1B23,
                text_primary: LIST_TEXT,
                text_secondary: 0x9C97A1,
                border_rgb: WHITE,
                border_alpha: 0x0F,
                hover_rgb: WHITE,
                hover_alpha: 0x12,
                resting_rgb: WHITE,
                resting_alpha: 0x0C,
                accent_cyan: if crimson { ZAP_CRIMSON } else { ZAP_CYAN },
                accent_gold: ZAP_GOLD,
                accent_green: RADIO_GREEN,
                focused_bg: 0xF5F2EE,
                focused_text: 0x0F0D10,
            }
        }
    }
}

/// Alpha of browsing surfaces drawn over full-screen video, from
/// `appearance.ui_transparency` (percent of the video showing through).
pub(crate) fn overlay_alpha(s: &Settings) -> u8 {
    let percent = s.int(keys::UI_TRANSPARENCY, &Target::Global).clamp(0, 100);
    u8::try_from(255 - percent * 255 / 100).unwrap_or(u8::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use iptv_settings::{Value, catalog};

    #[test]
    fn alpha_packs_after_rgb() {
        assert_eq!(with_alpha(0x123456, FOCUS_ALPHA), 0x123456FF);
    }

    #[test]
    fn blend_mixes_each_channel() {
        assert_eq!(blend(0x000000, 0xFFFFFF, 0xFF), 0xFFFFFF);
        assert_eq!(blend(0x123456, 0xFFFFFF, 0), 0x123456);
        assert_eq!(blend(0x000000, 0xFF8000, 0x80), 0x804000);
    }

    #[test]
    fn text_and_focus_contrast_for_every_saved_palette() {
        assert!(contrast(FOCUSED_TEXT, FOCUSED_CELL) >= 7.0);
        assert!(contrast(ERROR_FOCUSED, FOCUSED_CELL) >= 4.5);
        for accent in ACCENTS {
            assert!(
                contrast(LIST_TEXT, accent.main) >= 4.5,
                "{} control",
                accent.name
            );
            for background in BACKGROUNDS {
                let g = Theme { accent, background }.guide();
                for surface in [g.window, g.cell, g.row_cell, background.alt] {
                    assert!(contrast(LIST_TEXT, surface) >= 4.5);
                    assert!(contrast(ERROR, surface) >= 4.5);
                    assert!(contrast(blend(surface, WHITE, TEXT_SECONDARY_ALPHA), surface) >= 4.5);
                    assert!(contrast(FOCUSED_CELL, surface) >= 3.0);
                }
                // The playback panels use E0 opacity. Black/white video
                // bound every channel of their composited surfaces.
                for video in [0x000000, 0xFFFFFF] {
                    let panel = blend(video, background.panel, 0xE0);
                    let track = blend(panel, WHITE, RESTING_ALPHA * 2);
                    assert!(contrast(accent.light, track) >= 3.0);
                    assert!(contrast(blend(panel, WHITE, TEXT_SECONDARY_ALPHA), panel) >= 4.5);
                }
                assert!(contrast(g.playing, g.window) >= 4.5);
                for surface in [g.cell, g.row_cell, FOCUSED_CELL] {
                    assert!(
                        contrast(g.now_line, surface).max(contrast(FOCUSED_TEXT, surface)) >= 3.0
                    );
                }
                assert!(contrast(accent.main, FOCUSED_CELL) >= 3.0);
                assert!(
                    contrast(accent.light, blend(background.panel, WHITE, RESTING_ALPHA)) >= 3.0
                );
                assert!(
                    contrast(
                        accent.light,
                        blend(background.panel, WHITE, RESTING_ALPHA * 2)
                    ) >= 3.0
                );
            }
        }
    }

    #[test]
    fn the_update_notice_stands_apart_from_every_guide_surface() {
        // `ui_kit::button`'s resting fill.
        let button = RESTING_ALPHA * 2;
        for accent in ACCENTS {
            for background in BACKGROUNDS {
                let theme = Theme { accent, background };
                let (g, n) = (theme.guide(), theme.notice());
                let name = format!("{} on {}", accent.name, background.name);
                for under in [g.window, g.cell, g.row_cell, g.separator, background.panel] {
                    assert!(contrast(n.edge, under) >= 3.0, "{name}: edge on the guide");
                }
                assert!(
                    contrast(n.edge, n.surface) >= 3.0,
                    "{name}: edge on its surface"
                );
                assert_ne!(n.surface, background.panel, "{name}: surface");
                assert!(contrast(LIST_TEXT, n.surface) >= 4.5, "{name}: question");
                let resting = blend(n.surface, WHITE, button);
                assert!(
                    contrast(LIST_TEXT, resting) >= 4.5,
                    "{name}: resting button"
                );
                assert!(
                    contrast(FOCUSED_CELL, n.surface) >= 3.0,
                    "{name}: focused button"
                );
            }
        }
    }

    #[test]
    fn every_bundle_gives_guide_colors_from_its_own_tones() {
        for accent in ACCENTS {
            for background in BACKGROUNDS {
                let g = Theme { accent, background }.guide();
                assert_eq!((g.window, g.cell), (background.window, background.panel));
                assert_eq!((g.playing, g.ruler_date), (accent.light, accent.light));
            }
        }
        let black = Theme {
            accent: ACCENTS[1],
            background: BACKGROUNDS[1],
        };
        assert_eq!(black.background.name, "Black");
        assert_eq!(black.guide().window, 0x07080B);
    }

    #[test]
    fn bundles_are_complete_and_unique() {
        let mut names: Vec<_> = ACCENTS.iter().map(|a| a.name).collect();
        names.dedup();
        assert_eq!(names.len(), 16);
        assert_eq!(BACKGROUNDS.len(), 18);
    }

    #[test]
    fn colors_follow_the_appearance_settings() {
        let mut s = Settings::new();
        assert_eq!(theme_of(&s), Theme::default());
        s.set("appearance.accent", Value::color("red")).unwrap();
        s.set("appearance.background", Value::color("blue_gray"))
            .unwrap();
        let theme = theme_of(&s);
        assert_eq!(theme.accent.name, "Red");
        assert_eq!(theme.background.name, "Blue gray");
        // Every palette key names a bundle.
        for name in catalog::choices::ACCENT.variants {
            s.set("appearance.accent", Value::color(name)).unwrap();
            assert_eq!(palette_key(theme_of(&s).accent.name), *name);
        }
    }

    #[test]
    fn transparency_sets_the_overlay_alpha() {
        let mut s = Settings::new();
        assert_eq!(overlay_alpha(&s), 204, "20 % by default");
        s.set("appearance.ui_transparency", Value::Int(0)).unwrap();
        assert_eq!(overlay_alpha(&s), 255);
        s.set("appearance.ui_transparency", Value::Int(80)).unwrap();
        assert_eq!(overlay_alpha(&s), 51);
    }

    #[test]
    fn desktop_light_palette_meets_wcag_contrast() {
        let p = Theme::default().desktop_palette(true);
        assert!(contrast(p.text_primary, p.window) >= 10.0);
        assert!(contrast(p.text_primary, p.panel) >= 12.0);
        assert!(contrast(p.text_secondary, p.panel) >= 4.5);
        assert!(contrast(p.text_secondary, p.sidebar) >= 4.5);
        assert!(contrast(p.accent_cyan, p.panel) >= 4.0);
        assert!(contrast(p.accent_gold, p.panel) >= 4.5);
        assert!(contrast(p.accent_green, p.panel) >= 4.5);
        assert!(contrast(p.focused_text, p.focused_bg) >= 12.0);
    }
}
