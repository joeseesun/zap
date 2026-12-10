// [INPUT]: depends on `GuideStore`, `Kit`, `TouchHook`, `crate::host::{CaptionMode, CaptionSnapshot}`, `super::cards::is_radio_channel`, `super::channel::{monogram_color, monogram_text, no_logo}`, `crate::kit::fonts::EDITORIAL_SANS`, and `crate::theme`.
// [OUTPUT]: exports `stage` — Dedicated Audio-Only Zap Radio Stage with 24-Band Real-Time CAVA FFT Audio Level Equalizer, precision SVG vinyl cover, silent-sync 4-line rolling bilingual transcript, and audio-only station switcher.
// [POS]: ambient audio/radio listening view under `crates/iptv-app/src/guide/grid`, keeping `iptv-radio` 100% portable and wasm32-clean.
// [PROTOCOL]: Update this header on change, then check ../../../../GEMINI.md

use std::time::Duration;

use nsh_core::prelude::*;

use crate::host::{CaptionMode, CaptionSnapshot};
use crate::kit::facts::{Kit, TouchHook};
use crate::kit::fonts::EDITORIAL_SANS;
use crate::kit::i18n::tr;
use crate::stores::guide::{GuideCommand, GuideStore};
use crate::theme::{
    AMBIENT_ELECTRONIC, AMBIENT_JAZZ, AMBIENT_NATURE, AMBIENT_NEWS, AMBIENT_POP, AMBIENT_WORLD,
    BRIGHT_TEXT, FOCUSED_CELL, FOCUSED_TEXT, GLASS_BG_ALPHA, GLASS_TOP_ALPHA, PAD_PAGE,
    RADIO_GREEN, RADIUS_CARD, RADIUS_PILL, RESTING_ALPHA, SURFACE_BORDER_ALPHA,
    TEXT_SECONDARY_ALPHA, ZAP_AZURE, ZAP_BLUE, ZAP_CYAN, ZAP_GOLD,
};
use crate::tint;

use super::cards::{is_radio_channel, short_group_label};
use super::channel::{monogram_color, monogram_text, no_logo};

const WHITE: u32 = 0xFFFFFF;
const VINYL_SIZE: f32 = 166.0;
const BAR_COUNT: usize = 24;

fn mood_color(group: &str, name: &str) -> u32 {
    let hay = format!("{group} {name}").to_ascii_lowercase();
    if group.contains("新闻") || hay.contains("news") || hay.contains("bbc") || hay.contains("npr")
    {
        AMBIENT_NEWS
    } else if group.contains("爵士") || hay.contains("jazz") || hay.contains("blues") {
        AMBIENT_JAZZ
    } else if group.contains("流行") || hay.contains("pop") || hay.contains("hits") {
        AMBIENT_POP
    } else if group.contains("古典")
        || group.contains("轻音乐")
        || group.contains("白噪音")
        || hay.contains("classical")
        || hay.contains("chill")
    {
        AMBIENT_NATURE
    } else if group.contains("世界") || hay.contains("world") || hay.contains("fip") {
        AMBIENT_WORLD
    } else if group.contains("能量")
        || group.contains("专注")
        || hay.contains("groove")
        || hay.contains("lofi")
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

fn bar_color(idx: usize) -> Rgba {
    if idx < 8 {
        rgb(ZAP_BLUE)
    } else if idx < 16 {
        rgb(ZAP_AZURE)
    } else if idx < 21 {
        rgb(ZAP_CYAN)
    } else {
        rgb(RADIO_GREEN)
    }
}

fn bar_height(levels: &[u8; BAR_COUNT], idx: usize, tick: u64, playing: bool) -> f32 {
    if !playing {
        return 4.0;
    }
    let has_real = levels.iter().any(|&v| v > 2);
    let pct = if has_real {
        f32::from(levels[idx]) / 100.0
    } else {
        let t = tick as f32 * 0.24;
        let p = idx as f32 * 0.44;
        (0.20 + 0.18 * (t + p).sin().abs() + 0.12 * (t * 0.68 - p * 1.2).cos().abs())
            .clamp(0.08, 0.56)
    };
    (44.0 * pct).clamp(4.0, 44.0)
}

pub(super) fn stage(store: GuideStore, kit: Kit, touch: TouchHook) -> impl IntoElement {
    let snap = signal(crate::host::caption_snapshot());
    let tick = signal(0u64);
    let alive = std::rc::Rc::new(std::cell::Cell::new(true));
    let cleanup_alive = std::rc::Rc::clone(&alive);
    cleanup(move || cleanup_alive.set(false));
    if !cfg!(feature = "test-support") && crate::host::DESKTOP {
        fn poll_stage(
            alive: std::rc::Rc<std::cell::Cell<bool>>,
            snap: Signal<CaptionSnapshot>,
            tick: Signal<u64>,
        ) {
            let _t = set_timeout(Duration::from_millis(85), move || {
                if !alive.get() {
                    return;
                }
                let next = crate::host::caption_snapshot();
                if snap.with_untracked(|cur| *cur != next) {
                    snap.set(next);
                }
                tick.set(tick.get_untracked().wrapping_add(1));
                poll_stage(alive, snap, tick);
            });
        }
        poll_stage(std::rc::Rc::clone(&alive), snap, tick);
    }

    let quick_stations = computed(move || {
        (store.hooks().guide_data)();
        let len = store.list_len();
        let catalog = (store.hooks().catalog)();
        (0..len)
            .filter_map(|row| {
                let ch = store.list_channel(row)?;
                let name = catalog.channel_name(ch);
                let grp = catalog
                    .channel_group_label(ch)
                    .map(crate::kit::listing_labels::group)
                    .unwrap_or_default();
                if is_radio_channel(&grp, &name) {
                    Some((row, ch, name))
                } else {
                    None
                }
            })
            .take(36)
            .collect::<Vec<_>>()
    });

    let active_ch = computed(move || {
        (store.hooks().guide_data)();
        (store.hooks().playing_channel)()
            .filter(|ch| {
                quick_stations.with(|stations| stations.iter().any(|(_, radio, _)| radio == ch))
            })
            .or_else(|| quick_stations.with(|s| s.first().map(|(_, ch, _)| *ch)))
    });
    let is_playing_any = move || {
        (store.hooks().has_active_playback)()
            && active_ch.get() == (store.hooks().playing_channel)()
    };
    let is_paused = move || (store.hooks().paused)();
    let is_actively_sounding = move || is_playing_any() && !is_paused();
    let ch_name = move || {
        (store.hooks().guide_data)();
        active_ch
            .get()
            .map(|ch| (store.hooks().catalog)().channel_name(ch))
            .unwrap_or_else(|| tr("Zap Radio").to_owned())
    };
    let ch_group_raw = move || {
        (store.hooks().guide_data)();
        active_ch
            .get()
            .and_then(|ch| (store.hooks().catalog)().channel_group_label(ch))
            .map(crate::kit::listing_labels::group)
            .unwrap_or_default()
    };
    let ch_group = move || {
        let raw = ch_group_raw();
        if raw.is_empty() {
            tr("Zap Radio").to_owned()
        } else {
            short_group_label(&raw)
        }
    };
    let ch_lang = move || crate::kit::listing_labels::detect_channel_language(&ch_group_raw(), &ch_name());
    let is_chinese_station = move || ch_lang() == "zh";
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
    let cap_mode_label = move || {
        if is_chinese_station() {
            tr("Single language")
        } else {
            match snap.with(|s| s.mode) {
                CaptionMode::Bilingual => tr("Bilingual"),
                CaptionMode::ChineseOnly => tr("Chinese only"),
                CaptionMode::OriginalOnly => tr("Original only"),
            }
        }
    };
    let tune_station_at = move |row: usize, ch: usize| {
        touch.notify();
        (store.hooks().forgo_preview)();
        let list_view = (store.hooks().list_view)();
        let now = store.focus_now_untracked();
        store.command(GuideCommand::Tap {
            row,
            minute: now,
            view: list_view,
        });
        (store.hooks().tune_channel)(ch);
    };
    let step_station = move |delta: isize| {
        let stations = quick_stations.get_untracked();
        if stations.is_empty() {
            return;
        }
        let cur = active_ch.get_untracked();
        let cur_idx = cur
            .and_then(|c| stations.iter().position(|(_, ch, _)| *ch == c))
            .unwrap_or(0);
        let len = stations.len() as isize;
        let next_idx = (cur_idx as isize + delta).rem_euclid(len) as usize;
        let (row, ch, _) = stations[next_idx];
        tune_station_at(row, ch);
    };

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
                .pr(px(PAD_PAGE + 4.0))
                .pl(px(8.0))
                .py(px(14.0))
                .gap(px(14.0))
                // Main Stage Row: Vinyl Cover & 24-Band FFT Visualizer (Left) + Rolling Bilingual Transcript (Right)
                .child(
                    view()
                        .flex_1()
                        .min_h(px(0.0))
                        .flex_row()
                        .items_center()
                        .gap(px(24.0))
                        // Left: Vinyl Cover + Real-Time 24-Band Audio Level Visualizer + Controls
                        .child(
                            view()
                                .w(px(284.0))
                                .flex_shrink_0()
                                .items_center()
                                .gap(px(10.0))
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
                                                .w(px(52.0))
                                                .h(px(52.0))
                                                .rounded(px(26.0))
                                                .object_fit(ResizeMode::Contain)
                                        }))
                                        .child(when(
                                            move || !has_logo(),
                                            move || {
                                                text(move || monogram_text(&ch_name()))
                                                    .number_of_lines(1)
                                                    .font_family(EDITORIAL_SANS)
                                                    .font_weight(FontWeight::BOLD)
                                                    .text_size(px(22.0))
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
                                        .text_size(px(18.5))
                                        .text_color(rgb(BRIGHT_TEXT)),
                                )
                                // 24-Band Real-Time CAVA FFT Audio Level Equalizer
                                .child(
                                    view()
                                        .test_id("radio-stage-visualizer")
                                        .h(px(58.0))
                                        .flex_row()
                                        .items_end()
                                        .justify_center()
                                        .gap(px(4.5))
                                        .px(px(14.0))
                                        .py(px(7.0))
                                        .rounded(px(14.0))
                                        .border(px(1.0))
                                        .border_color(tint(WHITE, GLASS_TOP_ALPHA))
                                        .bg(move || {
                                            tint(
                                                kit.with_theme(|t| t.background.panel),
                                                GLASS_BG_ALPHA,
                                            )
                                        })
                                        .children((0..BAR_COUNT).map(move |idx| {
                                            view()
                                                .w(px(5.0))
                                                .h(move || {
                                                    let t = tick.get();
                                                    let p = is_actively_sounding();
                                                    px(snap.with(|s| {
                                                        bar_height(&s.audio_levels, idx, t, p)
                                                    }))
                                                })
                                                .rounded(px(2.5))
                                                .bg(bar_color(idx))
                                        })),
                                )
                                // Primary Audio Playback Transport Controls (Prev / Play-Pause / Next)
                                .child(
                                    view()
                                        .test_id("radio-stage-transport")
                                        .flex_row()
                                        .items_center()
                                        .justify_center()
                                        .gap(px(8.0))
                                        .child(
                                            view()
                                                .role(AccessibilityRole::Button)
                                                .accessible(true)
                                                .label(move || tr("Previous station").to_owned())
                                                .cursor(Cursor::Pointer)
                                                .w(px(36.0))
                                                .h(px(36.0))
                                                .rounded(px(18.0))
                                                .border(px(1.0))
                                                .border_color(tint(WHITE, GLASS_TOP_ALPHA))
                                                .bg(tint(WHITE, RESTING_ALPHA * 2))
                                                .hover(|s| s.border_color(tint(WHITE, 0x52)))
                                                .items_center()
                                                .justify_center()
                                                .on_press(move || step_station(-1))
                                                .child(
                                                    text("⏮")
                                                        .font_family(EDITORIAL_SANS)
                                                        .text_size(px(13.0))
                                                        .text_color(rgb(BRIGHT_TEXT)),
                                                ),
                                        )
                                        .child(
                                            view()
                                                .test_id("radio-stage-play-pause")
                                                .role(AccessibilityRole::Button)
                                                .accessible(true)
                                                .label(move || {
                                                    if is_actively_sounding() {
                                                        tr("Pause").to_owned()
                                                    } else {
                                                        tr("Play").to_owned()
                                                    }
                                                })
                                                .cursor(Cursor::Pointer)
                                                .px(px(20.0))
                                                .h(px(38.0))
                                                .rounded(px(RADIUS_PILL))
                                                .border(px(1.0))
                                                .border_color(tint(WHITE, 0x22))
                                                .bg(rgb(FOCUSED_CELL))
                                                .hover(|s| s.bg(rgb(WHITE)))
                                                .items_center()
                                                .justify_center()
                                                .on_press(move || {
                                                    touch.notify();
                                                    if is_playing_any() {
                                                        (store.hooks().player_action)(
                                                            iptv_presentation::play_bar::Control::PlayPause,
                                                        );
                                                    } else if let Some(ch) = active_ch.get_untracked() {
                                                        let row = quick_stations
                                                            .get_untracked()
                                                            .iter()
                                                            .find(|(_, c, _)| *c == ch)
                                                            .map(|(r, _, _)| *r)
                                                            .unwrap_or(0);
                                                        tune_station_at(row, ch);
                                                    }
                                                })
                                                .child(
                                                    text(move || {
                                                        if is_actively_sounding() {
                                                            format!("⏸  {}", tr("Pause"))
                                                        } else {
                                                            format!("▶  {}", tr("Play"))
                                                        }
                                                    })
                                                    .font_family(EDITORIAL_SANS)
                                                    .font_weight(FontWeight::BOLD)
                                                    .text_size(px(13.0))
                                                    .text_color(rgb(FOCUSED_TEXT)),
                                                ),
                                        )
                                        .child(
                                            view()
                                                .role(AccessibilityRole::Button)
                                                .accessible(true)
                                                .label(move || tr("Next station").to_owned())
                                                .cursor(Cursor::Pointer)
                                                .w(px(36.0))
                                                .h(px(36.0))
                                                .rounded(px(18.0))
                                                .border(px(1.0))
                                                .border_color(tint(WHITE, GLASS_TOP_ALPHA))
                                                .bg(tint(WHITE, RESTING_ALPHA * 2))
                                                .hover(|s| s.border_color(tint(WHITE, 0x52)))
                                                .items_center()
                                                .justify_center()
                                                .on_press(move || step_station(1))
                                                .child(
                                                    text("⏭")
                                                        .font_family(EDITORIAL_SANS)
                                                        .text_size(px(13.0))
                                                        .text_color(rgb(BRIGHT_TEXT)),
                                                ),
                                        ),
                                )
                                // Clean Live Captions Toggle + Auto Language Mode Pill
                                .child(
                                    view()
                                        .flex_row()
                                        .items_center()
                                        .justify_center()
                                        .gap(px(6.0))
                                        .child(
                                            view()
                                                .role(AccessibilityRole::Button)
                                                .accessible(true)
                                                .label(move || tr("Bilingual captions").to_owned())
                                                .cursor(Cursor::Pointer)
                                                .px(px(13.0))
                                                .py(px(6.5))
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
                                                        .text_size(px(12.0))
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
                                                .cursor(move || {
                                                    if is_chinese_station() {
                                                        Cursor::Default
                                                    } else {
                                                        Cursor::Pointer
                                                    }
                                                })
                                                .px(px(10.0))
                                                .py(px(6.5))
                                                .rounded(px(RADIUS_PILL))
                                                .border(px(1.0))
                                                .border_color(tint(WHITE, GLASS_TOP_ALPHA))
                                                .bg(tint(WHITE, RESTING_ALPHA * 2))
                                                .hover(|s| s.border_color(tint(WHITE, 0x48)))
                                                .on_press(move || {
                                                    if !is_chinese_station() {
                                                        touch.notify();
                                                        crate::host::cycle_caption_mode();
                                                        snap.set(crate::host::caption_snapshot());
                                                    }
                                                })
                                                .child(
                                                    text(cap_mode_label)
                                                        .font_family(EDITORIAL_SANS)
                                                        .text_size(px(12.0))
                                                        .text_color(rgb(BRIGHT_TEXT)),
                                                )
                                        })),
                                ),
                        )
                        // Right: 4-Line Rolling Bilingual Transcript Card (Zero exposed sync banners)
                        .child(
                            view()
                                .flex_1()
                                .min_w(px(0.0))
                                .min_h(px(210.0))
                                .rounded(px(RADIUS_CARD + 4.0))
                                .overflow_hidden()
                                .border(px(1.0))
                                .border_color(tint(WHITE, GLASS_TOP_ALPHA))
                                .bg(move || {
                                    tint(kit.with_theme(|t| t.background.panel), GLASS_BG_ALPHA)
                                })
                                .px(px(26.0))
                                .py(px(22.0))
                                .justify_center()
                                .gap(px(10.0))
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
                                .child(when(
                                    move || {
                                        snap.with(|s| {
                                            s.source_lang != "zh"
                                                && !s.source.is_empty()
                                                && !s.target.is_empty()
                                                && s.source != s.target
                                                && !matches!(s.mode, CaptionMode::ChineseOnly)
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
                                .child(when(
                                    move || {
                                        snap.with(|s| {
                                            s.source_lang != "zh"
                                                && matches!(s.mode, CaptionMode::Bilingual)
                                                && !s.source.is_empty()
                                                && !s.target.is_empty()
                                                && s.source != s.target
                                        })
                                    },
                                    move || view().w(px(64.0)).h(px(0.5)).bg(tint(WHITE, 0x30)),
                                ))
                                .child(
                                    text(move || {
                                        snap.with(|s| {
                                            if !s.target.is_empty() || !s.source.is_empty() {
                                                match s.mode {
                                                    CaptionMode::OriginalOnly => s.source.clone(),
                                                    CaptionMode::ChineseOnly
                                                    | CaptionMode::Bilingual => {
                                                        if !s.target.is_empty() {
                                                            s.target.clone()
                                                        } else {
                                                            s.source.clone()
                                                        }
                                                    }
                                                }
                                            } else if !s.enabled {
                                                tr("Tap Bilingual captions to see real-time Chinese translation here.").to_owned()
                                            } else {
                                                ch_name()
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
                )
                // Bottom Strip: Audio-Only Radio Station Switcher Pills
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
                                        .px(px(13.0))
                                        .py(px(7.5))
                                        .rounded(px(RADIUS_PILL))
                                        .border(px(1.0))
                                        .border_color(move || {
                                            if is_playing() {
                                                tint(ZAP_CYAN, 0x88)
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
                                        .hover(|s| s.border_color(tint(ZAP_CYAN, 0x88)))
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
