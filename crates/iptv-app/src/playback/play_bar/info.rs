//! Compact single-line program metadata above the transport controls.

use iptv_core::guide::Listing;
use iptv_presentation::tracks::fps_label;
use nsh_core::platform::Idiom;
use nsh_core::prelude::*;

use crate::host::CaptionMode;
use crate::kit::clock::clock;
use crate::kit::fonts::{
    EDITORIAL_SANS, OSD_BADGE, OSD_COMPACT_DETAIL, OSD_COMPACT_TITLE, OSD_COMPACT_TV_TITLE,
    OSD_DETAIL,
};
use crate::kit::i18n::tr;
use crate::stores::play_bar::PlayBarStore;
use crate::theme::{
    BRIGHT_TEXT, FOCUSED_TEXT, RADIUS, RESTING_ALPHA, SURFACE_BORDER_ALPHA, TEXT_SECONDARY_ALPHA,
    ZAP_GOLD,
};
use crate::{Playback, tint};

use super::{WHITE, progress};

/// Estimated single-line header height including vertical padding.
pub(super) const ESTIMATED_HEIGHT: f32 = 30.0;
const LIVE_BG: u32 = crate::theme::RECORDING;
/// Minimum viewport width to show the inline "Next" preview.
const NEXT_MIN_WIDTH: f32 = 720.0;
/// Minimum viewport width to show secondary stream quality badges (resolution, fps).
const QUALITY_MIN_WIDTH: f32 = 480.0;

#[derive(Clone, PartialEq, Eq)]
struct ProgramInfo {
    channel: String,
    title: String,
    next: Option<(String, String)>,
}

fn program_info(store: PlayBarStore) -> Option<ProgramInfo> {
    let hooks = store.hooks();
    if (hooks.on_demand_active)() || (hooks.playing_channel)().is_none() {
        return None;
    }
    let (channel, program) = progress::program(store);
    let catalog = (hooks.catalog)();
    let next = if (hooks.playback_kind)() == Playback::Live {
        let next = catalog.program_at(channel, program.end);
        match catalog.listing(channel, next) {
            Some(Listing::Title(title))
                if next.start >= program.end && !title.trim().is_empty() =>
            {
                Some((clock(next.start), title))
            }
            _ => None,
        }
    } else {
        None
    };
    let title = match catalog.listing(channel, program) {
        Some(Listing::Gap) if !cfg!(feature = "test-support") => String::new(),
        other => crate::kit::listing_labels::listing(other),
    };
    Some(ProgramInfo {
        channel: format!(
            "{}  {}",
            (hooks.channel_number)(channel),
            (hooks.channel_name)(channel)
        ),
        title,
        next,
    })
}

pub(super) fn header(store: PlayBarStore) -> impl IntoElement {
    let hooks = store.hooks();
    let program = computed(move || program_info(store));
    let next = computed(move || program.with(|p| p.as_ref().and_then(|p| p.next.clone())));
    let video_size_a = hooks.video_size.clone();
    let video_size_b = hooks.video_size.clone();
    let stream_fps = hooks.stream_fps.clone();
    let fps = computed(move || fps_label(stream_fps()));
    let is_paused_live = hooks.is_paused.clone();
    let playback_kind = hooks.playback_kind.clone();
    let live = move || !is_paused_live() && playback_kind() == Playback::Live;
    let is_paused_badge = hooks.is_paused.clone();
    let show_quality = move || {
        crate::kit::viewport::size().width.0 >= QUALITY_MIN_WIDTH && !crate::kit::scale::phone()
    };
    let show_next = move || {
        next.with(Option::is_some) && crate::kit::viewport::size().width.0 >= NEXT_MIN_WIDTH
    };
    let on_demand_title_a = hooks.on_demand_title.clone();
    let has_title = move || {
        on_demand_title_a()
            .or_else(|| program.with(|p| p.as_ref().map(|p| p.title.clone())))
            .is_some_and(|title| !title.trim().is_empty())
    };
    let on_demand_title_b = hooks.on_demand_title.clone();
    let on_demand_active = hooks.on_demand_active.clone();
    let playing_channel = hooks.playing_channel.clone();
    let channel_name = hooks.channel_name.clone();
    let title_size = if idiom() == Idiom::Tv {
        OSD_COMPACT_TV_TITLE
    } else {
        OSD_COMPACT_TITLE
    };
    let detail_size = if idiom() == Idiom::Tv {
        OSD_DETAIL
    } else {
        OSD_COMPACT_DETAIL
    };
    let caption_tick = signal(0u64);
    let caption_on = move || {
        let _ = caption_tick.get();
        crate::host::caption_snapshot().enabled
    };
    let caption_mode_label = move || {
        let _ = caption_tick.get();
        match crate::host::caption_snapshot().mode {
            CaptionMode::Bilingual => tr("Bilingual"),
            CaptionMode::ChineseOnly => tr("Chinese only"),
            CaptionMode::OriginalOnly => tr("Original only"),
        }
    };
    let caption_font_label = move || {
        let _ = caption_tick.get();
        match crate::host::caption_snapshot().font_scale {
            0 => "A-",
            2 => "A+",
            _ => "A",
        }
    };
    let caption_sync_label = move || {
        let _ = caption_tick.get();
        let ms = crate::host::caption_snapshot().sync_offset_ms;
        if ms == 0 {
            "0.0s".to_owned()
        } else {
            format!("{:+.1}s", ms as f32 / 1000.0)
        }
    };
    let show_caption_controls = move || {
        !cfg!(feature = "test-support") && crate::host::DESKTOP && idiom() != Idiom::Tv
    };
    let secondary = tint(WHITE, TEXT_SECONDARY_ALPHA);
    view()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .px(px(4.0))
        .py(px(1.0))
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .child(when(
                    move || program.with(Option::is_some),
                    move || {
                        text(move || {
                            program.with(|p| {
                                p.as_ref().map_or_else(String::new, |p| p.channel.clone())
                            })
                        })
                        .flex_shrink(2.0)
                        .min_w(px(0.0))
                        .max_w(percentage(0.35))
                        .number_of_lines(1)
                        .font_family(EDITORIAL_SANS)
                        .font_weight(FontWeight::BOLD)
                        .text_size(px(if idiom() == Idiom::Tv { detail_size } else { 14.5 }))
                        .text_color(rgb(BRIGHT_TEXT))
                    },
                ))
                .child(when(
                    move || program.with(Option::is_some) && has_title(),
                    move || {
                        text("·")
                            .flex_shrink_0()
                            .text_size(px(detail_size))
                            .text_color(secondary)
                    },
                ))
                .child(
                    text(move || {
                        on_demand_title_b()
                            .or_else(|| program.with(|p| p.as_ref().map(|p| p.title.clone())))
                            .filter(|title| !title.trim().is_empty())
                            .or_else(|| {
                                (!on_demand_active() && program.with(Option::is_none))
                                    .then(|| playing_channel().map(|ch| channel_name(ch)))
                                    .flatten()
                            })
                            .unwrap_or_default()
                    })
                    .test_id("bar-title")
                    .flex_shrink(1.0)
                    .min_w(px(0.0))
                    .number_of_lines(1)
                    .font_family(EDITORIAL_SANS)
                    .text_size(px(title_size))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(WHITE)),
                )
                .child(when(
                    move || program.with(Option::is_some),
                    move || {
                        let is_paused_badge = is_paused_badge.clone();
                        let live_a = live.clone();
                        let live_b = live.clone();
                        badge(
                            move || {
                                let label = if is_paused_badge() {
                                    tr("PAUSED")
                                } else if live_a() {
                                    tr("LIVE")
                                } else {
                                    tr("CATCH-UP")
                                };
                                label.to_owned()
                            },
                            move || if live_b() { rgb(LIVE_BG) } else { quality_bg() },
                        )
                    },
                ))
                .child(when(
                    move || show_quality() && video_size_a().is_some(),
                    move || {
                        let video_size_b = video_size_b.clone();
                        badge(
                            move || {
                                video_size_b()
                                    .map(|(_, h)| format!("{h}p"))
                                    .unwrap_or_default()
                            },
                            quality_bg,
                        )
                    },
                ))
                .child(when(
                    move || show_quality() && fps.with(Option::is_some),
                    move || {
                        text(move || fps.get().unwrap_or_default())
                            .flex_shrink_0()
                            .text_size(px(OSD_BADGE))
                            .text_color(secondary)
                    },
                )),
        )
        .child(when(show_caption_controls, move || {
            view()
                .flex_row()
                .items_center()
                .flex_shrink_0()
                .gap(px(6.0))
                .child(
                    view()
                        .test_id("play-bar-bilingual-captions")
                        .role(AccessibilityRole::Button)
                        .accessible(true)
                        .label(move || tr("Bilingual captions").to_owned())
                        .cursor(Cursor::Pointer)
                        .px(px(10.0))
                        .py(px(3.0))
                        .rounded(px(999.0))
                        .border(px(1.0))
                        .border_color(move || {
                            if caption_on() {
                                tint(ZAP_GOLD, 0xCC)
                            } else {
                                tint(WHITE, SURFACE_BORDER_ALPHA)
                            }
                        })
                        .bg(move || {
                            if caption_on() {
                                rgb(ZAP_GOLD)
                            } else {
                                tint(WHITE, RESTING_ALPHA * 2)
                            }
                        })
                        .hover(|s| s.border_color(tint(WHITE, 0x48)))
                        .on_press(move || {
                            crate::host::toggle_captions();
                            caption_tick.set(caption_tick.get_untracked().wrapping_add(1));
                        })
                        .child(
                            text(move || tr("Bilingual captions"))
                                .font_family(EDITORIAL_SANS)
                                .font_weight(FontWeight::BOLD)
                                .text_size(px(11.5))
                                .text_color(move || {
                                    rgb(if caption_on() { FOCUSED_TEXT } else { WHITE })
                                }),
                        ),
                )
                .child(when(caption_on, move || {
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(4.0))
                        .child(
                            view()
                                .role(AccessibilityRole::Button)
                                .accessible(true)
                                .label(move || caption_mode_label().to_owned())
                                .cursor(Cursor::Pointer)
                                .px(px(8.0))
                                .py(px(3.0))
                                .rounded(px(999.0))
                                .border(px(1.0))
                                .border_color(tint(WHITE, SURFACE_BORDER_ALPHA))
                                .bg(tint(WHITE, RESTING_ALPHA * 2))
                                .hover(|s| s.border_color(tint(WHITE, 0x48)))
                                .on_press(move || {
                                    crate::host::cycle_caption_mode();
                                    caption_tick.set(caption_tick.get_untracked().wrapping_add(1));
                                })
                                .child(
                                    text(caption_mode_label)
                                        .font_family(EDITORIAL_SANS)
                                        .text_size(px(11.0))
                                        .text_color(rgb(WHITE)),
                                ),
                        )
                        .child(
                            view()
                                .role(AccessibilityRole::Button)
                                .accessible(true)
                                .label(caption_font_label)
                                .cursor(Cursor::Pointer)
                                .px(px(7.0))
                                .py(px(3.0))
                                .rounded(px(999.0))
                                .border(px(1.0))
                                .border_color(tint(WHITE, SURFACE_BORDER_ALPHA))
                                .bg(tint(WHITE, RESTING_ALPHA * 2))
                                .hover(|s| s.border_color(tint(WHITE, 0x48)))
                                .on_press(move || {
                                    crate::host::cycle_caption_font();
                                    caption_tick.set(caption_tick.get_untracked().wrapping_add(1));
                                })
                                .child(
                                    text(caption_font_label)
                                        .font_family(EDITORIAL_SANS)
                                        .font_weight(FontWeight::BOLD)
                                        .text_size(px(11.0))
                                        .text_color(rgb(WHITE)),
                                ),
                        )
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .rounded(px(999.0))
                                .border(px(1.0))
                                .border_color(tint(WHITE, SURFACE_BORDER_ALPHA))
                                .bg(tint(WHITE, RESTING_ALPHA * 2))
                                .child(
                                    view()
                                        .role(AccessibilityRole::Button)
                                        .accessible(true)
                                        .label("-0.5s")
                                        .cursor(Cursor::Pointer)
                                        .px(px(6.0))
                                        .py(px(3.0))
                                        .on_press(move || {
                                            crate::host::nudge_caption_sync(-500);
                                            caption_tick.set(
                                                caption_tick.get_untracked().wrapping_add(1),
                                            );
                                        })
                                        .child(
                                            text("−")
                                                .font_family(EDITORIAL_SANS)
                                                .font_weight(FontWeight::BOLD)
                                                .text_size(px(11.0))
                                                .text_color(rgb(WHITE)),
                                        ),
                                )
                                .child(
                                    text(caption_sync_label)
                                        .font_family(EDITORIAL_SANS)
                                        .text_size(px(10.5))
                                        .text_color(tint(WHITE, TEXT_SECONDARY_ALPHA)),
                                )
                                .child(
                                    view()
                                        .role(AccessibilityRole::Button)
                                        .accessible(true)
                                        .label("+0.5s")
                                        .cursor(Cursor::Pointer)
                                        .px(px(6.0))
                                        .py(px(3.0))
                                        .on_press(move || {
                                            crate::host::nudge_caption_sync(500);
                                            caption_tick.set(
                                                caption_tick.get_untracked().wrapping_add(1),
                                            );
                                        })
                                        .child(
                                            text("+")
                                                .font_family(EDITORIAL_SANS)
                                                .font_weight(FontWeight::BOLD)
                                                .text_size(px(11.0))
                                                .text_color(rgb(WHITE)),
                                        ),
                                ),
                        )
                }))
        }))
        .child(when(show_next, move || {
            text(move || {
                next.with(|p| {
                    p.as_ref().map_or_else(String::new, |(time, title)| {
                        format!("{} {time} · {title}", tr("Next"))
                    })
                })
            })
            .flex_shrink(1.0)
            .min_w(px(0.0))
            .max_w(percentage(0.28))
            .number_of_lines(1)
            .text_right()
            .text_size(px(detail_size))
            .text_color(secondary)
        }))
}

fn quality_bg() -> Rgba {
    tint(WHITE, RESTING_ALPHA * 3)
}

fn badge(
    label: impl Fn() -> String + 'static,
    bg: impl Fn() -> Rgba + 'static,
) -> impl IntoElement {
    text(label)
        .flex_shrink_0()
        .px(px(5.0))
        .py(px(1.0))
        .rounded(px(RADIUS))
        .text_size(px(OSD_BADGE))
        .font_weight(FontWeight::BOLD)
        .text_color(rgb(WHITE))
        .bg(bg)
}
