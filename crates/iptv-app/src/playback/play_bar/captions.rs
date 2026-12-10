// [INPUT]: depends on `nsh_core::prelude`, `crate::host::{caption_snapshot, CaptionMode, CaptionSnapshot, CaptionStatus}`, `crate::kit::content_image::zap_logo_src`, `crate::kit::fonts::EDITORIAL_SANS`, `crate::kit::i18n::tr`, and `crate::theme`.
// [OUTPUT]: exports `layer` — Silent-sync Cinema Bilingual Subtitles (zero technical countdown exposed) + Fullscreen Ambient Audio-Only 24-Band CAVA FFT Level Visualizer Stage.
// [POS]: live caption & audio-visualizer overlay subview of `crates/iptv-app/src/playback/play_bar`.
// [PROTOCOL]: Update this header on change, then check ../../../../GEMINI.md

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use nsh_core::prelude::*;

use crate::host::{CaptionMode, CaptionSnapshot, CaptionStatus};
use crate::kit::fonts::EDITORIAL_SANS;
use crate::kit::i18n::tr;
use crate::theme::{
    BRIGHT_TEXT, GLASS_BG_ALPHA, GLASS_TOP_ALPHA, RADIO_GREEN, SYNC_DRIFT, TEXT_SECONDARY_ALPHA,
    TS_CAPTION_MAIN, TS_CAPTION_SRC, ZAP_AZURE, ZAP_BLUE, ZAP_CYAN,
};
use crate::tint;

const CAPTION_POLL: Duration = Duration::from_millis(85);
const CAPTION_BG: u32 = 0x07080B;
const CAPTION_RADIUS: f32 = 14.0;
const BAR_COUNT: usize = 24;

fn bottom_cinema_vignette() -> nsh_core::element::ImageSrc {
    nsh_core::element::ImageSrc::svg_markup(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100" preserveAspectRatio="none">
  <defs>
    <linearGradient id="vig" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0%" stop-color="#07080B" stop-opacity="0"/>
      <stop offset="55%" stop-color="#07080B" stop-opacity="0.28"/>
      <stop offset="100%" stop-color="#07080B" stop-opacity="0.68"/>
    </linearGradient>
  </defs>
  <rect width="100" height="100" fill="url(#vig)"/>
</svg>"##,
    )
}

fn audio_stage_bg_svg() -> nsh_core::element::ImageSrc {
    nsh_core::element::ImageSrc::svg_markup(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1200 720" preserveAspectRatio="xMidYMid slice">
  <defs>
    <radialGradient id="aud1" cx="50%" cy="38%" r="58%">
      <stop offset="0%" stop-color="#0EA5E9" stop-opacity="0.28"/>
      <stop offset="48%" stop-color="#2563EB" stop-opacity="0.12"/>
      <stop offset="100%" stop-color="#07080B" stop-opacity="0.98"/>
    </radialGradient>
    <radialGradient id="aud2" cx="50%" cy="80%" r="44%">
      <stop offset="0%" stop-color="#10B981" stop-opacity="0.16"/>
      <stop offset="100%" stop-color="#07080B" stop-opacity="0"/>
    </radialGradient>
  </defs>
  <rect width="1200" height="720" fill="#07080B"/>
  <rect width="1200" height="720" fill="url(#aud1)"/>
  <rect width="1200" height="720" fill="url(#aud2)"/>
</svg>"##,
    )
}

fn schedule_poll(
    alive: Rc<Cell<bool>>,
    snap: Signal<CaptionSnapshot>,
    tick: Signal<u64>,
    visible: Rc<dyn Fn() -> bool>,
) {
    let _task = set_timeout(CAPTION_POLL, move || {
        if !alive.get() {
            return;
        }
        if !visible() {
            return;
        }
        let next = crate::host::caption_snapshot();
        if snap.with_untracked(|cur| *cur != next) {
            snap.set(next);
        }
        tick.set(tick.get_untracked().wrapping_add(1));
        schedule_poll(alive, snap, tick, visible);
    });
}

fn primary_font_size(scale: u8) -> f32 {
    match scale {
        0 => 17.5,
        2 => 25.0,
        _ => TS_CAPTION_MAIN,
    }
}

fn secondary_font_size(scale: u8) -> f32 {
    match scale {
        0 => 12.5,
        2 => 16.5,
        _ => TS_CAPTION_SRC,
    }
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

fn bar_height_px(levels: &[u8; BAR_COUNT], idx: usize, tick: u64, max_h: f32) -> f32 {
    let has_real = levels.iter().any(|&v| v > 2);
    let pct = if has_real {
        f32::from(levels[idx]) / 100.0
    } else {
        // Gentle breathing wave while stream audio warms up or if captions are toggled off.
        let t = tick as f32 * 0.22;
        let p = idx as f32 * 0.42;
        let w = 0.22
            + 0.16 * (t + p).sin().abs()
            + 0.12 * (t * 0.65 - p * 1.3).cos().abs();
        w.clamp(0.10, 0.56)
    };
    (max_h * pct).clamp(6.0, max_h)
}

/// Cinema bilingual subtitle overlay (silent sync — never exposes countdown/buffering banners)
/// plus Fullscreen Ambient Audio-Only 24-Band FFT Level Visualizer.
pub(super) fn layer(
    visible: Rc<dyn Fn() -> bool>,
    audio_only: Rc<dyn Fn() -> bool>,
    station_title: Rc<dyn Fn() -> String>,
    bottom_offset: Rc<dyn Fn() -> f32>,
) -> impl IntoElement {
    let alive = Rc::new(Cell::new(true));
    let cleanup_alive = Rc::clone(&alive);
    cleanup(move || cleanup_alive.set(false));

    let snap = signal(CaptionSnapshot::default());
    let tick = signal(0u64);
    let effect_visible = Rc::clone(&visible);
    effect(move || {
        if effect_visible() {
            let next = crate::host::caption_snapshot();
            if snap.with_untracked(|cur| *cur != next) {
                snap.set(next);
            }
            schedule_poll(Rc::clone(&alive), snap, tick, Rc::clone(&effect_visible));
        }
    });

    let show_visible = Rc::clone(&visible);
    let show_audio = Rc::clone(&audio_only);
    let has_real_cue = move || {
        snap.with(|s| {
            !s.source.is_empty()
                || !s.target.is_empty()
                || matches!(s.status, CaptionStatus::Error(_))
        })
    };
    let show_bilingual_pair = move || {
        snap.with(|s| {
            s.mode == CaptionMode::Bilingual
                && !s.source.is_empty()
                && !s.target.is_empty()
                && s.source != s.target
        })
    };

    view()
        .absolute()
        .inset_0()
        .pointer_events(PointerEvents::None)
        // Fullscreen Audio-Only Ambient Visualizer Stage (24-Band CAVA FFT Level Bars)
        .child(when(
            move || !cfg!(feature = "test-support") && show_audio(),
            move || {
                let station_title = Rc::clone(&station_title);
                view()
                    .test_id("fullscreen-audio-visualizer")
                    .absolute()
                    .inset_0()
                    .pointer_events(PointerEvents::None)
                    .items_center()
                    .justify_center()
                    .child(svg(audio_stage_bg_svg()).absolute().inset_0())
                    .child(
                        view()
                            .items_center()
                            .gap(px(22.0))
                            .pb(px(96.0))
                            .child(
                                view()
                                    .w(px(124.0))
                                    .h(px(124.0))
                                    .rounded(px(30.0))
                                    .border(px(1.5))
                                    .border_color(tint(ZAP_CYAN, 0x55))
                                    .bg(tint(0x0B0F19, 0xCC))
                                    .items_center()
                                    .justify_center()
                                    .child(
                                        image(crate::kit::content_image::zap_logo_src())
                                            .w(px(88.0))
                                            .h(px(88.0))
                                            .rounded(px(20.0))
                                            .object_fit(ResizeMode::Contain),
                                    ),
                            )
                            .child(
                                text(move || {
                                    let t = station_title();
                                    if t.is_empty() {
                                        tr("Zap Radio").to_owned()
                                    } else {
                                        t
                                    }
                                })
                                .font_family(EDITORIAL_SANS)
                                .font_weight(FontWeight::BOLD)
                                .text_size(px(26.0))
                                .text_color(rgb(BRIGHT_TEXT)),
                            )
                            // 24-Band Real-Time CAVA FFT Audio Level Bars
                            .child(
                                view()
                                    .h(px(92.0))
                                    .flex_row()
                                    .items_end()
                                    .justify_center()
                                    .gap(px(6.0))
                                    .px(px(22.0))
                                    .py(px(12.0))
                                    .rounded(px(18.0))
                                    .border(px(1.0))
                                    .border_color(tint(0xFFFFFF, GLASS_TOP_ALPHA))
                                    .bg(tint(0x0B0F19, 0xB8))
                                    .children((0..BAR_COUNT).map(move |idx| {
                                        view()
                                            .w(px(8.0))
                                            .h(move || {
                                                let t = tick.get();
                                                px(snap.with(|s| {
                                                    bar_height_px(&s.audio_levels, idx, t, 68.0)
                                                }))
                                            })
                                            .rounded(px(4.0))
                                            .bg(bar_color(idx))
                                    })),
                            ),
                    )
            },
        ))
        // Silent-Sync Bilingual Subtitles Overlay (only renders real speech or fatal errors)
        .child(when(
            move || show_visible() && has_real_cue(),
            move || {
                let bottom_offset = Rc::clone(&bottom_offset);
                view()
                    .test_id("live-captions-overlay")
                    .absolute()
                    .inset_0()
                    .pointer_events(PointerEvents::None)
                    .child(
                        view()
                            .absolute()
                            .left(px(0.0))
                            .right(px(0.0))
                            .bottom(px(0.0))
                            .h(percentage(0.30))
                            .pointer_events(PointerEvents::None)
                            .child(svg(bottom_cinema_vignette()).absolute().inset_0()),
                    )
                    .child(
                        view()
                            .absolute()
                            .left(px(48.0))
                            .right(px(48.0))
                            .bottom(move || px(bottom_offset()))
                            .items_center()
                            .pointer_events(PointerEvents::None)
                            .child(
                                view()
                                    .max_w(px(900.0))
                                    .rounded(px(CAPTION_RADIUS))
                                    .overflow_hidden()
                                    .bg(tint(CAPTION_BG, GLASS_BG_ALPHA))
                                    .border(px(1.0))
                                    .border_color(tint(0xFFFFFF, GLASS_TOP_ALPHA))
                                    .px(px(22.0))
                                    .py(px(12.0))
                                    .items_center()
                                    .gap(px(6.0))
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
                                            text(move || snap.with(|s| s.source.clone()))
                                                .font_family(EDITORIAL_SANS)
                                                .text_size(move || {
                                                    px(secondary_font_size(
                                                        snap.with(|s| s.font_scale),
                                                    ))
                                                })
                                                .text_color(tint(0xFFFFFF, TEXT_SECONDARY_ALPHA))
                                                .text_center()
                                                .number_of_lines(2)
                                        },
                                    ))
                                    .child(when(show_bilingual_pair, move || {
                                        view()
                                            .w(px(56.0))
                                            .h(px(0.5))
                                            .bg(tint(0xFFFFFF, 0x30))
                                    }))
                                    .child(
                                        text(move || {
                                            snap.with(|s| {
                                                if !s.target.is_empty() || !s.source.is_empty() {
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
                                                } else if let CaptionStatus::Error(msg) = &s.status
                                                {
                                                    msg.clone()
                                                } else {
                                                    String::new()
                                                }
                                            })
                                        })
                                        .font_family(EDITORIAL_SANS)
                                        .font_weight(FontWeight::BOLD)
                                        .text_size(move || {
                                            px(primary_font_size(snap.with(|s| s.font_scale)))
                                        })
                                        .text_color(move || {
                                            snap.with(|s| match s.status {
                                                CaptionStatus::Error(_) => rgb(SYNC_DRIFT),
                                                _ => rgb(BRIGHT_TEXT),
                                            })
                                        })
                                        .text_center()
                                        .number_of_lines(3),
                                    ),
                            ),
                    )
            },
        ))
}
