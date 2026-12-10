// [INPUT]: depends on `GuideStore`, `Kit`, `TouchHook`, `crate::host::{CaptionMode, CaptionSnapshot, CaptionStatus}`, `super::channel::{monogram_color, monogram_text, no_logo}`, `crate::kit::fonts::EDITORIAL_SANS`, and `crate::theme`.
// [OUTPUT]: exports `stage` — P3 Dedicated Zap Radio Ambient Listening Stage with mood radial field, precision SVG vinyl cover, and 4-line rolling bilingual transcript.
// [POS]: ambient audio/radio listening view under `crates/iptv-app/src/guide/grid`, keeping `iptv-radio` 100% portable and wasm32-clean.
// [PROTOCOL]: Update this header on change, then check ../../../../GEMINI.md

use std::time::Duration;

use nsh_core::prelude::*;

use crate::host::{CaptionMode, CaptionSnapshot, CaptionStatus};
use crate::kit::facts::{Kit, TouchHook};
use crate::kit::fonts::EDITORIAL_SANS;
use crate::kit::i18n::{tr, trf};
use crate::stores::guide::{GuideCommand, GuideStore};
use crate::theme::{
    AMBIENT_ELECTRONIC, AMBIENT_JAZZ, AMBIENT_NATURE, AMBIENT_NEWS, AMBIENT_POP, AMBIENT_WORLD,
    BRIGHT_TEXT, FOCUSED_CELL, FOCUSED_TEXT, GLASS_BG_ALPHA, GLASS_TOP_ALPHA, PAD_PAGE,
    RADIO_GREEN, RADIUS_CARD, RADIUS_PILL, RESTING_ALPHA, SURFACE_BORDER_ALPHA, SYNC_BAR_W,
    SYNC_BUFFERING, SYNC_DRIFT, SYNC_READY, TEXT_SECONDARY_ALPHA, ZAP_GOLD,
};
use crate::tint;

use super::channel::{monogram_color, monogram_text, no_logo};

const WHITE: u32 = 0xFFFFFF;
const VINYL_SIZE: f32 = 196.0;

fn mood_color(group: &str, name: &str) -> u32 {
    let hay = format!("{group} {name}").to_ascii_lowercase();
    if group.contains("新闻")
        || hay.contains("news")
        || hay.contains("bbc")
        || hay.contains("cgtn")
        || hay.contains("cna")
        || hay.contains("france 24")
        || hay.contains("npr")
    {
        AMBIENT_NEWS
    } else if group.contains("爵士") || hay.contains("jazz") || hay.contains("blues") {
        AMBIENT_JAZZ
    } else if group.contains("流行") || hay.contains("pop") || hay.contains("hits") {
        AMBIENT_POP
    } else if group.contains("轻音乐")
        || group.contains("白噪音")
        || hay.contains("classical")
        || hay.contains("chill")
        || hay.contains("piano")
    {
        AMBIENT_NATURE
    } else if group.contains("世界") || hay.contains("world") || hay.contains("fip") {
        AMBIENT_WORLD
    } else if group.contains("电子")
        || group.contains("氛围")
        || hay.contains("groove")
        || hay.contains("synth")
        || hay.contains("lofi")
        || hay.contains("electronic")
    {
        AMBIENT_ELECTRONIC
    } else {
        monogram_color(name)
    }
}

fn ambient_field_svg(hex: u32) -> nsh_core::element::ImageSrc {
    let r = (hex >> 16) & 0xFF;
    let g = (hex >> 8) & 0xFF;
    let b = hex & 0xFF;
    let markup = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1200 600" preserveAspectRatio="xMidYMid slice">
  <defs>
    <radialGradient id="aura" cx="22%" cy="42%" r="64%">
      <stop offset="0%" stop-color="rgb({r},{g},{b})" stop-opacity="0.34"/>
      <stop offset="52%" stop-color="rgb({r},{g},{b})" stop-opacity="0.11"/>
      <stop offset="100%" stop-color="#07080B" stop-opacity="0.98"/>
    </radialGradient>
  </defs>
  <rect width="1200" height="600" fill="#07080B"/>
  <rect width="1200" height="600" fill="url(#aura)"/>
</svg>"##
    );
    nsh_core::element::ImageSrc::svg_markup(&markup)
}

fn vinyl_disc_svg(hex: u32) -> nsh_core::element::ImageSrc {
    let r = (hex >> 16) & 0xFF;
    let g = (hex >> 8) & 0xFF;
    let b = hex & 0xFF;
    let markup = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 220 220">
  <defs>
    <radialGradient id="disc" cx="50%" cy="50%" r="50%">
      <stop offset="0%" stop-color="#1E212B"/>
      <stop offset="55%" stop-color="#0E1016"/>
      <stop offset="100%" stop-color="#090A0E"/>
    </radialGradient>
    <radialGradient id="rim" cx="50%" cy="50%" r="50%">
      <stop offset="72%" stop-color="rgb({r},{g},{b})" stop-opacity="0"/>
      <stop offset="94%" stop-color="rgb({r},{g},{b})" stop-opacity="0.36"/>
      <stop offset="100%" stop-color="rgb({r},{g},{b})" stop-opacity="0.06"/>
    </radialGradient>
  </defs>
  <circle cx="110" cy="110" r="106" fill="url(#rim)"/>
  <circle cx="110" cy="110" r="98" fill="url(#disc)" stroke="#FFFFFF" stroke-opacity="0.12" stroke-width="1"/>
  <circle cx="110" cy="110" r="86" fill="none" stroke="#FFFFFF" stroke-opacity="0.06" stroke-width="1"/>
  <circle cx="110" cy="110" r="74" fill="none" stroke="#FFFFFF" stroke-opacity="0.06" stroke-width="1"/>
  <circle cx="110" cy="110" r="62" fill="none" stroke="#FFFFFF" stroke-opacity="0.06" stroke-width="1"/>
  <circle cx="110" cy="110" r="48" fill="rgb({r},{g},{b})" fill-opacity="0.82" stroke="#FFFFFF" stroke-opacity="0.22" stroke-width="1.2"/>
</svg>"##
    );
    nsh_core::element::ImageSrc::svg_markup(&markup)
}

fn short_group(raw: &str) -> String {
    raw.split_once(" · ")
        .map_or(raw, |(_, rest)| rest)
        .trim()
        .to_owned()
}

pub(super) fn stage(store: GuideStore, kit: Kit, touch: TouchHook) -> impl IntoElement {
    let snap = signal(crate::host::caption_snapshot());
    let alive = std::rc::Rc::new(std::cell::Cell::new(true));
    let cleanup_alive = std::rc::Rc::clone(&alive);
    cleanup(move || cleanup_alive.set(false));
    if !cfg!(feature = "test-support") && crate::host::DESKTOP {
        fn poll_stage(
            alive: std::rc::Rc<std::cell::Cell<bool>>,
            snap: Signal<CaptionSnapshot>,
        ) {
            let _t = set_timeout(Duration::from_millis(220), move || {
                if !alive.get() {
                    return;
                }
                let next = crate::host::caption_snapshot();
                if snap.with_untracked(|cur| *cur != next) {
                    snap.set(next);
                }
                poll_stage(alive, snap);
            });
        }
        poll_stage(std::rc::Rc::clone(&alive), snap);
    }

    let active_ch = computed(move || {
        (store.hooks().guide_data)();
        (store.hooks().playing_channel)().or_else(|| store.list_channel(store.focus_channel()))
    });
    let ch_name = move || {
        (store.hooks().guide_data)();
        active_ch
            .get()
            .map(|ch| (store.hooks().catalog)().channel_name(ch))
            .unwrap_or_else(|| tr("Zap Radio").to_owned())
    };
    let ch_group = move || {
        (store.hooks().guide_data)();
        active_ch
            .get()
            .and_then(|ch| (store.hooks().catalog)().channel_group_label(ch))
            .map(|g| short_group(&crate::kit::listing_labels::group(g)))
            .unwrap_or_else(|| tr("Zap Radio").to_owned())
    };
    let has_logo = move || {
        (store.hooks().guide_data)();
        active_ch
            .get()
            .and_then(|ch| (store.hooks().catalog)().channel_logo(ch))
            .is_some_and(|u| !u.is_empty())
    };
    let logo_url = move || {
        (store.hooks().guide_data)();
        active_ch
            .get()
            .and_then(|ch| (store.hooks().catalog)().channel_logo(ch))
            .unwrap_or_else(no_logo)
    };
    let ambient = move || mood_color(&ch_group(), &ch_name());
    let cap_on = move || snap.with(|s| s.enabled);
    let cap_mode_label = move || match snap.with(|s| s.mode) {
        CaptionMode::Bilingual => tr("Bilingual"),
        CaptionMode::ChineseOnly => tr("Chinese only"),
        CaptionMode::OriginalOnly => tr("Original only"),
    };
    let sync_offset_label = move || {
        let ms = snap.with(|s| s.sync_offset_ms);
        if ms == 0 {
            "0.0s".to_owned()
        } else {
            format!("{:+.1}s", ms as f32 / 1000.0)
        }
    };
    let show_sync_bar = move || {
        snap.with(|s| {
            matches!(
                s.status,
                CaptionStatus::Starting | CaptionStatus::Buffering(_) | CaptionStatus::Error(_)
            ) || s.sync_ready_flash
        })
    };
    let sync_bar_color = move || {
        snap.with(|s| match s.status {
            CaptionStatus::Error(_) => rgb(SYNC_DRIFT),
            _ if s.sync_ready_flash => rgb(SYNC_READY),
            _ => rgb(SYNC_BUFFERING),
        })
    };
    let quick_stations = computed(move || {
        (store.hooks().guide_data)();
        let len = store.list_len().min(20);
        let catalog = (store.hooks().catalog)();
        (0..len)
            .filter_map(|row| {
                let ch = store.list_channel(row)?;
                Some((row, ch, catalog.channel_name(ch)))
            })
            .collect::<Vec<_>>()
    });

    view()
        .test_id("zap-radio-stage")
        .flex_1()
        .min_h(px(0.0))
        .overflow_hidden()
        .child(
            svg(move || ambient_field_svg(ambient()))
                .absolute()
                .inset_0()
                .pointer_events(PointerEvents::None),
        )
        .child(
            view()
                .flex_1()
                .min_h(px(0.0))
                .px(px(PAD_PAGE + 8.0))
                .py(px(18.0))
                .gap(px(16.0))
                // Main Stage Row: Vinyl Cover & Controls (Left) + 4-Line Rolling Bilingual Transcript (Right)
                .child(
                    view()
                        .flex_1()
                        .min_h(px(0.0))
                        .flex_row()
                        .items_center()
                        .gap(px(28.0))
                        // Left: Vinyl Cover & Station Identity
                        .child(
                            view()
                                .w(px(270.0))
                                .flex_shrink_0()
                                .items_center()
                                .gap(px(12.0))
                                .child(
                                    view()
                                        .w(px(VINYL_SIZE))
                                        .h(px(VINYL_SIZE))
                                        .items_center()
                                        .justify_center()
                                        .child(
                                            svg(move || vinyl_disc_svg(ambient()))
                                                .absolute()
                                                .inset_0(),
                                        )
                                        .child(when(has_logo, move || {
                                            image(crate::kit::content_image::source(logo_url))
                                                .w(px(58.0))
                                                .h(px(58.0))
                                                .rounded(px(29.0))
                                                .object_fit(ResizeMode::Contain)
                                        }))
                                        .child(when(
                                            move || !has_logo(),
                                            move || {
                                                text(move || monogram_text(&ch_name()))
                                                    .number_of_lines(1)
                                                    .font_family(EDITORIAL_SANS)
                                                    .font_weight(FontWeight::BOLD)
                                                    .text_size(px(24.0))
                                                    .text_color(rgb(BRIGHT_TEXT))
                                            },
                                        )),
                                )
                                .child(
                                    text(ch_name)
                                        .number_of_lines(1)
                                        .text_overflow(nsh_core::EllipsizeMode::Tail)
                                        .font_family(EDITORIAL_SANS)
                                        .font_weight(FontWeight::BOLD)
                                        .text_size(px(20.0))
                                        .text_color(rgb(BRIGHT_TEXT)),
                                )
                                .child(
                                    view()
                                        .flex_row()
                                        .items_center()
                                        .gap(px(6.0))
                                        .px(px(12.0))
                                        .py(px(4.0))
                                        .rounded(px(RADIUS_PILL))
                                        .border(px(1.0))
                                        .border_color(tint(WHITE, GLASS_TOP_ALPHA))
                                        .bg(move || {
                                            tint(
                                                kit.with_theme(|t| t.background.panel),
                                                GLASS_BG_ALPHA,
                                            )
                                        })
                                        .child(
                                            view()
                                                .w(px(6.0))
                                                .h(px(6.0))
                                                .rounded(px(3.0))
                                                .bg(rgb(RADIO_GREEN)),
                                        )
                                        .child(
                                            text(ch_group)
                                                .number_of_lines(1)
                                                .font_family(EDITORIAL_SANS)
                                                .text_size(px(12.0))
                                                .text_color(tint(WHITE, TEXT_SECONDARY_ALPHA)),
                                        ),
                                )
                                // Caption controls row
                                .child(
                                    view()
                                        .flex_row()
                                        .flex_wrap()
                                        .items_center()
                                        .justify_center()
                                        .gap(px(6.0))
                                        .child(
                                            view()
                                                .role(AccessibilityRole::Button)
                                                .accessible(true)
                                                .label(move || tr("Bilingual captions").to_owned())
                                                .cursor(Cursor::Pointer)
                                                .px(px(14.0))
                                                .py(px(7.0))
                                                .rounded(px(RADIUS_PILL))
                                                .border(px(1.0))
                                                .border_color(move || {
                                                    if cap_on() {
                                                        tint(ZAP_GOLD, 0xCC)
                                                    } else {
                                                        tint(WHITE, GLASS_TOP_ALPHA)
                                                    }
                                                })
                                                .bg(move || {
                                                    if cap_on() {
                                                        rgb(ZAP_GOLD)
                                                    } else {
                                                        tint(WHITE, RESTING_ALPHA * 2)
                                                    }
                                                })
                                                .hover(|s| s.border_color(tint(WHITE, 0x48)))
                                                .on_press(move || {
                                                    touch.notify();
                                                    crate::host::toggle_captions();
                                                    snap.set(crate::host::caption_snapshot());
                                                })
                                                .child(
                                                    text(move || tr("Bilingual captions"))
                                                        .font_family(EDITORIAL_SANS)
                                                        .font_weight(FontWeight::BOLD)
                                                        .text_size(px(12.5))
                                                        .text_color(move || {
                                                            rgb(if cap_on() {
                                                                FOCUSED_TEXT
                                                            } else {
                                                                BRIGHT_TEXT
                                                            })
                                                        }),
                                                ),
                                        )
                                        .child(when(cap_on, move || {
                                            view()
                                                .role(AccessibilityRole::Button)
                                                .accessible(true)
                                                .label(move || cap_mode_label().to_owned())
                                                .cursor(Cursor::Pointer)
                                                .px(px(10.0))
                                                .py(px(7.0))
                                                .rounded(px(RADIUS_PILL))
                                                .border(px(1.0))
                                                .border_color(tint(WHITE, GLASS_TOP_ALPHA))
                                                .bg(tint(WHITE, RESTING_ALPHA * 2))
                                                .hover(|s| s.border_color(tint(WHITE, 0x48)))
                                                .on_press(move || {
                                                    touch.notify();
                                                    crate::host::cycle_caption_mode();
                                                    snap.set(crate::host::caption_snapshot());
                                                })
                                                .child(
                                                    text(cap_mode_label)
                                                        .font_family(EDITORIAL_SANS)
                                                        .text_size(px(12.0))
                                                        .text_color(rgb(BRIGHT_TEXT)),
                                                )
                                        }))
                                        .child(when(cap_on, move || {
                                            view()
                                                .flex_row()
                                                .items_center()
                                                .rounded(px(RADIUS_PILL))
                                                .border(px(1.0))
                                                .border_color(tint(WHITE, GLASS_TOP_ALPHA))
                                                .bg(tint(WHITE, RESTING_ALPHA * 2))
                                                .child(
                                                    view()
                                                        .role(AccessibilityRole::Button)
                                                        .accessible(true)
                                                        .label("-0.5s")
                                                        .cursor(Cursor::Pointer)
                                                        .px(px(8.0))
                                                        .py(px(6.0))
                                                        .on_press(move || {
                                                            touch.notify();
                                                            crate::host::nudge_caption_sync(-500);
                                                            snap.set(
                                                                crate::host::caption_snapshot(),
                                                            );
                                                        })
                                                        .child(
                                                            text("−")
                                                                .font_family(EDITORIAL_SANS)
                                                                .font_weight(FontWeight::BOLD)
                                                                .text_size(px(12.0))
                                                                .text_color(rgb(BRIGHT_TEXT)),
                                                        ),
                                                )
                                                .child(
                                                    text(sync_offset_label)
                                                        .font_family(EDITORIAL_SANS)
                                                        .text_size(px(11.5))
                                                        .text_color(tint(
                                                            WHITE,
                                                            TEXT_SECONDARY_ALPHA,
                                                        )),
                                                )
                                                .child(
                                                    view()
                                                        .role(AccessibilityRole::Button)
                                                        .accessible(true)
                                                        .label("+0.5s")
                                                        .cursor(Cursor::Pointer)
                                                        .px(px(8.0))
                                                        .py(px(6.0))
                                                        .on_press(move || {
                                                            touch.notify();
                                                            crate::host::nudge_caption_sync(500);
                                                            snap.set(
                                                                crate::host::caption_snapshot(),
                                                            );
                                                        })
                                                        .child(
                                                            text("+")
                                                                .font_family(EDITORIAL_SANS)
                                                                .font_weight(FontWeight::BOLD)
                                                                .text_size(px(12.0))
                                                                .text_color(rgb(BRIGHT_TEXT)),
                                                        ),
                                                )
                                        })),
                                ),
                        )
                        // Right: 4-Line Rolling Bilingual Transcript Card (Radio-Glass)
                        .child(
                            view()
                                .flex_1()
                                .min_w(px(0.0))
                                .min_h(px(230.0))
                                .rounded(px(RADIUS_CARD + 4.0))
                                .overflow_hidden()
                                .border(px(1.0))
                                .border_color(tint(WHITE, GLASS_TOP_ALPHA))
                                .bg(move || {
                                    tint(kit.with_theme(|t| t.background.panel), GLASS_BG_ALPHA)
                                })
                                .flex_row()
                                .child(when(show_sync_bar, move || {
                                    view()
                                        .w(px(SYNC_BAR_W))
                                        .h_full()
                                        .bg(sync_bar_color)
                                }))
                                .child(
                                    view()
                                        .flex_1()
                                        .min_w(px(0.0))
                                        .px(px(26.0))
                                        .py(px(22.0))
                                        .justify_center()
                                        .gap(px(10.0))
                                        // Line 1: Previous spoken Chinese cue (faded)
                                        .child(when(
                                            move || snap.with(|s| !s.prev_target.is_empty()),
                                            move || {
                                                text(move || snap.with(|s| s.prev_target.clone()))
                                                    .number_of_lines(1)
                                                    .text_overflow(nsh_core::EllipsizeMode::Tail)
                                                    .font_family(EDITORIAL_SANS)
                                                    .text_size(px(14.0))
                                                    .text_color(tint(WHITE, 0x62))
                                            },
                                        ))
                                        // Line 2: Active source text
                                        .child(when(
                                            move || {
                                                snap.with(|s| {
                                                    !s.source.is_empty()
                                                        && !matches!(
                                                            s.mode,
                                                            CaptionMode::ChineseOnly
                                                        )
                                                })
                                            },
                                            move || {
                                                text(move || snap.with(|s| s.source.clone()))
                                                    .number_of_lines(2)
                                                    .font_family(EDITORIAL_SANS)
                                                    .text_size(px(15.0))
                                                    .text_color(tint(WHITE, 0xC2))
                                            },
                                        ))
                                        // 0.5dp Editorial Narrative Divider
                                        .child(when(
                                            move || {
                                                snap.with(|s| {
                                                    matches!(s.mode, CaptionMode::Bilingual)
                                                        && !s.source.is_empty()
                                                        && !s.target.is_empty()
                                                        && s.source != s.target
                                                })
                                            },
                                            move || {
                                                view()
                                                    .w(px(64.0))
                                                    .h(px(0.5))
                                                    .bg(tint(WHITE, 0x30))
                                            },
                                        ))
                                        // Line 3: Active Chinese translation (or calm status/invite)
                                        .child(
                                            text(move || {
                                                snap.with(|s| {
                                                    if !s.target.is_empty() || !s.source.is_empty()
                                                    {
                                                        match s.mode {
                                                            CaptionMode::OriginalOnly => {
                                                                s.source.clone()
                                                            }
                                                            CaptionMode::ChineseOnly
                                                            | CaptionMode::Bilingual => {
                                                                if !s.target.is_empty() {
                                                                    s.target.clone()
                                                                } else {
                                                                    s.source.clone()
                                                                }
                                                            }
                                                        }
                                                    } else {
                                                        match &s.status {
                                                            CaptionStatus::Off => tr("Tap Bilingual captions to see real-time Chinese translation here.").to_owned(),
                                                            CaptionStatus::Starting => tr("Starting live captions…").to_owned(),
                                                            CaptionStatus::Buffering(secs) => trf(
                                                                "Syncing live captions ({secs}s)…",
                                                                &[("secs", (*secs).into())],
                                                            ),
                                                            CaptionStatus::Listening => tr("Listening for speech…").to_owned(),
                                                            CaptionStatus::Error(msg) => msg.clone(),
                                                            CaptionStatus::Live => String::new(),
                                                        }
                                                    }
                                                })
                                            })
                                            .number_of_lines(3)
                                            .font_family(EDITORIAL_SANS)
                                            .font_weight(FontWeight::BOLD)
                                            .text_size(px(22.0))
                                            .text_color(move || {
                                                if snap.with(|s| {
                                                    s.target.is_empty() && s.source.is_empty()
                                                }) {
                                                    tint(WHITE, TEXT_SECONDARY_ALPHA)
                                                } else {
                                                    rgb(BRIGHT_TEXT)
                                                }
                                            }),
                                        )
                                        // Line 4: Queued Lookahead preview cue
                                        .child(when(
                                            move || snap.with(|s| !s.next_target.is_empty()),
                                            move || {
                                                text(move || snap.with(|s| s.next_target.clone()))
                                                    .number_of_lines(1)
                                                    .text_overflow(nsh_core::EllipsizeMode::Tail)
                                                    .font_family(EDITORIAL_SANS)
                                                    .text_size(px(13.0))
                                                    .text_color(tint(WHITE, 0x52))
                                            },
                                        )),
                                ),
                        ),
                )
                // Bottom Strip: Quick Station Switcher Pills
                .child(
                    scroll()
                        .horizontal()
                        .scrollbar(false)
                        .child(dynamic(move || {
                            let stations = quick_stations.get();
                            view().flex_row().items_center().gap(px(8.0)).children(
                                stations.into_iter().map(move |(row, ch, name)| {
                                    let is_playing =
                                        move || (store.hooks().playing_channel)() == Some(ch);
                                    view()
                                        .role(AccessibilityRole::Button)
                                        .accessible(true)
                                        .label(name.clone())
                                        .cursor(Cursor::Pointer)
                                        .flex_row()
                                        .items_center()
                                        .gap(px(6.0))
                                        .px(px(12.0))
                                        .py(px(7.0))
                                        .rounded(px(RADIUS_PILL))
                                        .border(px(1.0))
                                        .border_color(move || {
                                            if is_playing() {
                                                tint(WHITE, 0x00)
                                            } else {
                                                tint(WHITE, SURFACE_BORDER_ALPHA)
                                            }
                                        })
                                        .bg(move || {
                                            if is_playing() {
                                                rgb(FOCUSED_CELL)
                                            } else {
                                                tint(
                                                    kit.with_theme(|t| t.background.panel),
                                                    GLASS_BG_ALPHA,
                                                )
                                            }
                                        })
                                        .hover(|s| s.border_color(tint(WHITE, 0x48)))
                                        .on_press(move || {
                                            touch.notify();
                                            (store.hooks().forgo_preview)();
                                            let lv = (store.hooks().list_view)();
                                            let now = store.focus_now_untracked();
                                            store.command(GuideCommand::Tap {
                                                row,
                                                minute: now,
                                                view: lv,
                                            });
                                            (store.hooks().watch_focused)();
                                        })
                                        .child(
                                            text(name)
                                                .number_of_lines(1)
                                                .font_family(EDITORIAL_SANS)
                                                .font_weight(FontWeight::BOLD)
                                                .text_size(px(12.0))
                                                .text_color(move || {
                                                    rgb(if is_playing() {
                                                        FOCUSED_TEXT
                                                    } else {
                                                        BRIGHT_TEXT
                                                    })
                                                }),
                                        )
                                }),
                            )
                        })),
                ),
        )
}
