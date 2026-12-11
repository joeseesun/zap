//! A row's channel: its place in the list (right-aligned), its logo in a
//! box, and its name, cut with two dots where it is too long. The playing
//! channel's number, name and ▶ marker take the accent.

use nsh_core::prelude::*;

use super::{CELL_H, CELL_RADIUS};
use crate::kit::facts::{Kit, TouchHook};
use crate::kit::fonts::{CHANNEL, SANS};
use crate::kit::scale::Scale;
use crate::stores::guide::{GuideCommand, GuideStore};
use crate::theme::BRIGHT_TEXT;

/// The logo box, as tall as a program: missing or broken logos leave
/// it empty (sizes at full size, scaled with the grid).
const LOGO_W: f32 = 60.0;
/// Inside the logo box around the logo.
const LOGO_PAD: f32 = 4.0;
/// Before the number, between the parts, after the name.
const PAD: f32 = 8.0;
const GAP: f32 = 14.0;
/// The ▶ marker after the playing channel's name (its text is empty on
/// the other rows, but still takes a gap).
const MARKER_W: f32 = 20.0;

/// Shown where a channel has no logo (an image needs a source).
pub(crate) use crate::kit::content_image::no_logo;

/// Curated Spotify/Apple TV+ high-contrast badge palette for channels without logos.
const BADGE_PALETTE: [u32; 8] = [
    0x168A41, // Spotify emerald
    0xC81E27, // Netflix crimson
    0x1D4ED8, // Electric cobalt
    0x6D28D9, // Royal violet
    0xB45309, // Sunset amber
    0x0E7490, // Deep teal
    0xBE123C, // Cinema rose
    0x4338CA, // Indigo
];

pub(super) fn monogram_color(name: &str) -> u32 {
    let mut hash: u32 = 2166136261;
    for b in name.bytes() {
        hash ^= u32::from(b);
        hash = hash.wrapping_mul(16777619);
    }
    BADGE_PALETTE[(hash as usize) % BADGE_PALETTE.len()]
}

/// Genre-aware cinema poster art SVG for 16:9 editorial thumbnails (Chinese Crimson-Gold,
/// Global News Midnight Globe, Documentary Emerald Horizon, Studio Acoustic Waves).
pub(super) fn signal_cover_svg(group: &str, name: &str) -> nsh_core::element::ImageSrc {
    let (c1, c2, motif) = if group.contains("中文")
        || name.contains("卫视")
        || name.contains("CCTV")
    {
        (
            "#DC2626",
            "#F59E0B",
            r##"<path d="M0 92 Q120 58 240 82 L240 135 L0 135 Z" fill="#F59E0B" fill-opacity="0.10"/><line x1="18" y1="22" x2="88" y2="22" stroke="#FFFFFF" stroke-opacity="0.14" stroke-width="1.2"/><line x1="18" y1="29" x2="54" y2="29" stroke="#FFFFFF" stroke-opacity="0.08" stroke-width="1.2"/>"##,
        )
    } else if group.contains("纪录")
        || group.contains("旅行")
        || name.contains("Documentary")
        || name.contains("China")
    {
        (
            "#059669",
            "#0EA5E9",
            r##"<path d="M0 102 Q72 64 148 86 T240 74 L240 135 L0 135 Z" fill="#38BDF8" fill-opacity="0.12"/><path d="M0 116 Q96 86 180 104 T240 94 L240 135 L0 135 Z" fill="#10B981" fill-opacity="0.14"/>"##,
        )
    } else if group.contains("新闻")
        || name.contains("BBC")
        || name.contains("CNA")
        || name.contains("France")
        || name.contains("CGTN")
        || name.contains("TRT")
        || name.contains("WION")
    {
        (
            "#2563EB",
            "#38BDF8",
            r##"<circle cx="206" cy="112" r="56" fill="none" stroke="#38BDF8" stroke-opacity="0.16" stroke-width="1"/><circle cx="206" cy="112" r="88" fill="none" stroke="#FFFFFF" stroke-opacity="0.08" stroke-width="1"/><ellipse cx="206" cy="112" rx="88" ry="30" fill="none" stroke="#38BDF8" stroke-opacity="0.10" stroke-width="1"/>"##,
        )
    } else {
        let hex = monogram_color(name);
        let r = (hex >> 16) & 0xFF;
        let g = (hex >> 8) & 0xFF;
        let b = hex & 0xFF;
        let fallback = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 240 135" preserveAspectRatio="xMidYMid slice">
  <defs>
    <radialGradient id="fg1" cx="24%" cy="22%" r="86%">
      <stop offset="0%" stop-color="rgb({r},{g},{b})" stop-opacity="0.55"/>
      <stop offset="56%" stop-color="rgb({r},{g},{b})" stop-opacity="0.18"/>
      <stop offset="100%" stop-color="#0B0D14" stop-opacity="0.98"/>
    </radialGradient>
    <linearGradient id="fg2" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0%" stop-color="#FFFFFF" stop-opacity="0.05"/>
      <stop offset="68%" stop-color="#07080B" stop-opacity="0.0"/>
      <stop offset="100%" stop-color="#07080B" stop-opacity="0.88"/>
    </linearGradient>
  </defs>
  <rect width="240" height="135" fill="#0B0D14"/>
  <rect width="240" height="135" fill="url(#fg1)"/>
  <circle cx="210" cy="115" r="52" fill="none" stroke="#FFFFFF" stroke-opacity="0.09" stroke-width="1"/>
  <circle cx="210" cy="115" r="84" fill="none" stroke="#FFFFFF" stroke-opacity="0.05" stroke-width="1"/>
  <rect width="240" height="135" fill="url(#fg2)"/>
</svg>"##
        );
        return nsh_core::element::ImageSrc::svg_markup(&fallback);
    };
    let svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 240 135" preserveAspectRatio="xMidYMid slice">
  <defs>
    <radialGradient id="cg1" cx="22%" cy="20%" r="86%">
      <stop offset="0%" stop-color="{c1}" stop-opacity="0.56"/>
      <stop offset="52%" stop-color="{c2}" stop-opacity="0.22"/>
      <stop offset="100%" stop-color="#0A0D14" stop-opacity="0.98"/>
    </radialGradient>
    <linearGradient id="cg2" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0%" stop-color="#FFFFFF" stop-opacity="0.06"/>
      <stop offset="64%" stop-color="#07080B" stop-opacity="0.0"/>
      <stop offset="100%" stop-color="#07080B" stop-opacity="0.86"/>
    </linearGradient>
  </defs>
  <rect width="240" height="135" fill="#0A0D14"/>
  <rect width="240" height="135" fill="url(#cg1)"/>
  {motif}
  <rect width="240" height="135" fill="url(#cg2)"/>
</svg>"##
    );
    nsh_core::element::ImageSrc::svg_markup(&svg)
}

pub(super) fn monogram_text(name: &str) -> String {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return "Z".to_owned();
    }
    let first = trimmed.chars().next().unwrap();
    if !first.is_ascii() {
        // CJK / non-Latin: take up to 2 meaningful characters.
        return trimmed
            .chars()
            .filter(|c| !c.is_whitespace() && !c.is_ascii_punctuation())
            .take(2)
            .collect();
    }
    let initials: String = trimmed
        .split(|c: char| c.is_whitespace() || c == '-' || c == '_' || c == '/')
        .filter_map(|part| part.chars().find(|c| c.is_ascii_alphanumeric()))
        .take(2)
        .map(|c| c.to_ascii_uppercase())
        .collect();
    if initials.len() >= 2 {
        initials
    } else {
        trimmed
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .take(2)
            .map(|c| c.to_ascii_uppercase())
            .collect()
    }
}

/// The width the name has in a column `column` wide after a number
/// `number` wide (`numbers.rs`), at size scale `scale`.
fn name_width(column: f32, number: f32, playing: bool, scale: f32) -> f32 {
    let marker = if playing { MARKER_W } else { 0.0 };
    let logo = (LOGO_W * scale).round();
    column - number - logo - scale * (2.0 * PAD + 3.0 * GAP + marker)
}

pub(super) fn cell(
    store: GuideStore,
    (kit, touch): (Kit, TouchHook),
    at: Position,
    channel: Memo<Option<usize>>,
    (column, size): (fn() -> f32, Scale),
    number_w: Memo<f32>,
    (editing, order_ready): (Memo<Option<bool>>, Memo<bool>),
) -> impl IntoElement {
    let playing =
        move || channel.get().is_some() && (store.hooks().playing_channel)() == channel.get();
    let color = move || {
        if editing.get() == Some(false) {
            rgb(crate::theme::FOCUSED_TEXT)
        } else if playing() {
            rgb(kit.with_theme(|t| t.guide().playing))
        } else {
            rgb(BRIGHT_TEXT)
        }
    };
    let show_logo = move || (store.hooks().show_channel_logos)();
    let has_logo = move || {
        (store.hooks().guide_data)();
        channel
            .get()
            .and_then(|ch| (store.hooks().catalog)().channel_logo(ch))
            .is_some_and(|url| !url.is_empty())
    };
    let logo = move || {
        (store.hooks().guide_data)();
        channel
            .get()
            .and_then(|ch| (store.hooks().catalog)().channel_logo(ch))
            .unwrap_or_else(no_logo)
    };
    let badge_name = move || {
        (store.hooks().guide_data)();
        channel
            .get()
            .map(|ch| (store.hooks().catalog)().channel_name(ch))
            .unwrap_or_default()
    };
    let is_selected = move || {
        if (store.hooks().guide_order_open)() {
            editing.get() == Some(true)
        } else {
            store.focus_channel() == at.index()
        }
    };
    // Only the resolved draft has rows that can be picked up and moved.
    let grips = move || order_ready.get() && crate::drag_editing();
    view()
        .accessible(true)
        .label(move || {
            (store.hooks().guide_data)();
            let Some(ch) = channel.get() else {
                return String::new();
            };
            let name = (store.hooks().catalog)().channel_name(ch);
            match (store.hooks().draft_playlist)(ch) {
                Some(playlist) => format!("{name}, {playlist}"),
                None => name,
            }
        })
        .on_long_press(move || {
            if (store.hooks().guide_order_open)() {
                return;
            }
            if let Some(ch) = channel.get() {
                (store.hooks().forgo_preview)();
                touch.notify();
                (store.hooks().open_menu_at)(ch);
            }
        })
        .on_context_menu(move |_: &nsh_core::ContextMenuEvent| {
            // Every desktop: the menu itself leaves out what a platform
            // lacks.
            if !(store.hooks().guide_order_open)()
                && let Some(ch) = channel.get()
            {
                (store.hooks().forgo_preview)();
                touch.notify();
                (store.hooks().open_menu_at)(ch);
            }
        })
        .role(move || {
            if (store.hooks().guide_order_open)() {
                AccessibilityRole::Row
            } else {
                AccessibilityRole::Button
            }
        })
        .accessibility_state(move || AccessibilityState {
            selected: is_selected(),
            ..Default::default()
        })
        .rounded(px(CELL_RADIUS))
        .bg(move || {
            if editing.get() == Some(false) {
                rgb(crate::theme::FOCUSED_CELL)
            } else {
                crate::tint(0, 0)
            }
        })
        .w(move || px(column()))
        .px(move || size.px(PAD))
        .flex_row()
        .items_center()
        .gap(move || size.px(GAP))
        .on_press(move || {
            touch.notify();
            if crate::IOS {
                (store.hooks().settle_list)();
            }
            if (store.hooks().guide_order_open)() || super::closed_columns(store) {
                return;
            }
            (store.hooks().forgo_preview)();
            let view = (store.hooks().list_view)();
            let now = store.focus_now_untracked();
            store.command(GuideCommand::Tap {
                row: at.index(),
                minute: now,
                view,
            });
            (store.hooks().watch_focused)();
        })
        .child(
            // The place in the list on screen.
            text(move || {
                if (store.hooks().show_channel_numbers)() {
                    (at.index() + 1).to_string()
                } else {
                    String::new()
                }
            })
            .test_id("guide-channel-number")
            .w(move || px(number_w.get()))
            .number_of_lines(1)
            .text_right()
            .font_family(SANS)
            .text_size(move || size.text_px(CHANNEL))
            .text_color(color),
        )
        .child(
            view()
                .test_id("guide-channel-logo")
                .w(move || px(if show_logo() { size.whole(LOGO_W) } else { 0.0 }))
                .h(move || px(size.whole(CELL_H)))
                .p(move || {
                    size.px(if show_logo() && has_logo() {
                        LOGO_PAD
                    } else {
                        0.0
                    })
                })
                .rounded(move || size.px(CELL_RADIUS))
                .border(move || px(if show_logo() { 1.0 } else { 0.0 }))
                .border_color(crate::tint(0xFFFFFF, crate::theme::SURFACE_BORDER_ALPHA))
                .bg(move || {
                    if !has_logo() && show_logo() {
                        crate::guide::panels::grid_fill(store, monogram_color(&badge_name()))
                    } else {
                        crate::guide::panels::grid_fill(store, kit.with_theme(|t| t.guide().cell))
                    }
                })
                .items_center()
                .justify_center()
                .overflow_hidden()
                .child(when(
                    move || show_logo() && has_logo(),
                    move || {
                        image(crate::kit::content_image::source(logo))
                            .w(move || px(size.whole(LOGO_W) - 2.0 * size.of(LOGO_PAD)))
                            .h(move || px(size.whole(CELL_H) - 2.0 * size.of(LOGO_PAD)))
                            .object_fit(ResizeMode::Contain)
                    },
                ))
                .child(when(
                    move || show_logo() && !has_logo(),
                    move || {
                        text(move || monogram_text(&badge_name()))
                            .number_of_lines(1)
                            .font_family(SANS)
                            .font_weight(FontWeight::BOLD)
                            .text_size(move || size.text_px(15.0))
                            .text_color(rgb(BRIGHT_TEXT))
                    },
                )),
        )
        .child(
            text(move || {
                // Cells are made once per recycled slot: the index
                // alone does not change when the data does.
                (store.hooks().guide_data)();
                let Some(ch) = channel.get() else {
                    return String::new();
                };
                let star = (store.hooks().favorites_contains)(ch);
                let mut name = format!(
                    "{}{}",
                    if star { "★ " } else { "" },
                    (store.hooks().catalog)().channel_name(ch)
                );
                if let Some(playlist) = (store.hooks().draft_playlist)(ch) {
                    name = format!("{name} · {playlist}");
                }
                let scale = size.get();
                crate::kit::fonts::fit(
                    &name,
                    name_width(column(), number_w.get(), playing(), scale)
                        + if show_logo() { 0.0 } else { size.whole(LOGO_W) }
                        - if grips() {
                            size.whole(crate::kit::reorder_drag::GRIP_COLUMN)
                        } else {
                            0.0
                        },
                    CHANNEL * scale * (store.hooks().font_factor)(),
                )
            })
            .test_id("guide-channel-name")
            .flex_shrink(1.0)
            .number_of_lines(1)
            .font_family(SANS)
            .text_size(move || size.text_px(CHANNEL))
            .text_color(color),
        )
        .child(
            // The playing marker, after the name.
            crate::kit::list_rows::triangle(size, move || if playing() { "▶" } else { "" })
                .test_id("guide-playing-marker")
                .text_color(move || rgb(kit.with_theme(|t| t.guide().playing))),
        )
        .child(when(grips, move || {
            view()
                .test_id("guide-reorder-handle")
                .absolute()
                .right(px(0.0))
                .top(px(0.0))
                .bottom(px(0.0))
                .w(move || size.px(crate::kit::reorder_drag::GRIP_COLUMN))
                .items_center()
                .justify_center()
                .cursor(Cursor::Grab)
                .child(crate::kit::reorder_drag::grip(size))
        }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_have_the_room_the_column_leaves() {
        // A 1280 dp window: 36 % is 461 dp; three digits take about 42.
        assert_eq!(
            name_width(461.0, 42.0, false, 1.0),
            461.0 - 16.0 - 42.0 - 60.0 - 3.0 * 14.0
        );
        assert_eq!(
            name_width(461.0, 42.0, true, 1.0),
            name_width(461.0, 42.0, false, 1.0) - MARKER_W
        );
        // Scaled: the logo in whole px, the gaps with it.
        assert_eq!(
            name_width(461.0, 42.0, false, 0.875),
            461.0 - 42.0 - 53.0 - 0.875 * (16.0 + 3.0 * 14.0)
        );
    }
}
