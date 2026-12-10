// [INPUT]: depends on `nsh_core::prelude`, `crate::host::{caption_snapshot, CaptionMode, CaptionSnapshot, CaptionStatus}`, `crate::kit::fonts::EDITORIAL_SANS`, `crate::kit::i18n`, and `crate::theme`.
// [OUTPUT]: exports `layer`, the Opus 5.5 x Antigravity Cinema Bilingual Subtitle system with bottom atmospheric vignette, 0.5px editorial narrative divider, and auto-vanishing 3dp lookahead sync signal bar.
// [POS]: live caption subview of `crates/iptv-app/src/playback/play_bar`, fed by Zap's built-in Earshot CaptionManager.
// [PROTOCOL]: Update this header on change, then check ../../../../GEMINI.md

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use nsh_core::prelude::*;

use crate::host::{CaptionMode, CaptionSnapshot, CaptionStatus};
use crate::kit::fonts::EDITORIAL_SANS;
use crate::kit::i18n::{tr, trf};
use crate::theme::{
    BRIGHT_TEXT, GLASS_BG_ALPHA, GLASS_TOP_ALPHA, SYNC_BAR_W, SYNC_BUFFERING, SYNC_DRIFT,
    SYNC_READY, TEXT_SECONDARY_ALPHA, TS_CAPTION_MAIN, TS_CAPTION_SRC, ZAP_GOLD,
};
use crate::tint;

const CAPTION_POLL: Duration = Duration::from_millis(200);
const CAPTION_BG: u32 = 0x07080B;
const CAPTION_RADIUS: f32 = 14.0;
const SYNC_BAR_MAX_H: f32 = 44.0;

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

fn schedule_poll(
    alive: Rc<Cell<bool>>,
    snap: Signal<CaptionSnapshot>,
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
        schedule_poll(alive, snap, visible);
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

/// Cinema bilingual subtitle overlay with bottom ambient vignette, 0.5px editorial narrative
/// divider, and auto-vanishing 3dp lookahead sync signal bar.
pub(super) fn layer(
    visible: Rc<dyn Fn() -> bool>,
    bottom_offset: Rc<dyn Fn() -> f32>,
) -> impl IntoElement {
    let alive = Rc::new(Cell::new(true));
    let cleanup_alive = Rc::clone(&alive);
    cleanup(move || cleanup_alive.set(false));

    let snap = signal(CaptionSnapshot::default());
    let effect_visible = Rc::clone(&visible);
    effect(move || {
        if effect_visible() {
            let next = crate::host::caption_snapshot();
            if snap.with_untracked(|cur| *cur != next) {
                snap.set(next);
            }
            schedule_poll(Rc::clone(&alive), snap, Rc::clone(&effect_visible));
        }
    });

    let show_visible = Rc::clone(&visible);
    let has_content = move || {
        snap.with(|s| {
            !matches!(s.status, CaptionStatus::Off)
                || !s.source.is_empty()
                || !s.target.is_empty()
        })
    };
    let show_sync_bar = move || {
        snap.with(|s| {
            matches!(s.status, CaptionStatus::Buffering(_) | CaptionStatus::Error(_))
                || s.sync_ready_flash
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

    when(
        move || show_visible() && has_content(),
        move || {
            let bottom_offset = Rc::clone(&bottom_offset);
            view()
                .test_id("live-captions-overlay")
                .absolute()
                .inset_0()
                .pointer_events(PointerEvents::None)
                // Natural growing cinema vignette along the lower 30% of the screen.
                .child(
                    view()
                        .absolute()
                        .left(px(0.0))
                        .right(px(0.0))
                        .bottom(px(0.0))
                        .h(percentage(0.32))
                        .pointer_events(PointerEvents::None)
                        .child(svg(bottom_cinema_vignette()).absolute().inset_0()),
                )
                .child(
                    view()
                        .absolute()
                        .left(px(0.0))
                        .right(px(0.0))
                        .bottom(move || px(bottom_offset().max(34.0)))
                        .items_center()
                        .px(px(28.0))
                        .pointer_events(PointerEvents::None)
                        .child(
                            view()
                                .max_w(percentage(0.84))
                                .flex_row()
                                .items_center()
                                .gap(px(12.0))
                                .px(px(22.0))
                                .py(px(12.0))
                                .rounded(px(CAPTION_RADIUS))
                                .border(px(1.0))
                                .border_color(tint(0xFFFFFF, GLASS_TOP_ALPHA))
                                .bg(tint(CAPTION_BG, GLASS_BG_ALPHA))
                                // Auto-vanishing 3dp Lookahead Sync Signal Bar (gold growing -> emerald flash -> gone).
                                .child(when(show_sync_bar, move || {
                                    view()
                                        .w(px(SYNC_BAR_W))
                                        .h(px(SYNC_BAR_MAX_H))
                                        .rounded(px(SYNC_BAR_W))
                                        .bg(tint(0xFFFFFF, 0x18))
                                        .justify_end()
                                        .overflow_hidden()
                                        .child(
                                            view()
                                                .w(px(SYNC_BAR_W))
                                                .rounded(px(SYNC_BAR_W))
                                                .h(move || {
                                                    let p = snap.with(|s| match s.status {
                                                        CaptionStatus::Buffering(_) => {
                                                            s.sync_progress.max(0.12)
                                                        }
                                                        _ => 1.0,
                                                    });
                                                    px(SYNC_BAR_MAX_H * p)
                                                })
                                                .bg(move || {
                                                    rgb(snap.with(|s| match s.status {
                                                        CaptionStatus::Buffering(_) => {
                                                            SYNC_BUFFERING
                                                        }
                                                        CaptionStatus::Error(_) => SYNC_DRIFT,
                                                        _ => SYNC_READY,
                                                    }))
                                                }),
                                        )
                                }))
                                .child(
                                    view()
                                        .flex_shrink(1.0)
                                        .items_center()
                                        .gap(px(6.0))
                                        .child(when(
                                            move || {
                                                snap.with(|s| {
                                                    matches!(
                                                        s.status,
                                                        CaptionStatus::Starting
                                                            | CaptionStatus::Buffering(_)
                                                            | CaptionStatus::Listening
                                                            | CaptionStatus::Error(_)
                                                    ) && s.source.is_empty()
                                                        && s.target.is_empty()
                                                })
                                            },
                                            move || {
                                                text(move || {
                                                    snap.with(|s| match &s.status {
                                                        CaptionStatus::Starting => {
                                                            tr("Starting live captions…").to_owned()
                                                        }
                                                        CaptionStatus::Buffering(secs) => trf(
                                                            "Syncing live captions ({secs}s)…",
                                                            &[("secs", (*secs).into())],
                                                        ),
                                                        CaptionStatus::Listening => {
                                                            tr("Listening for speech…").to_owned()
                                                        }
                                                        CaptionStatus::Error(msg) => msg.clone(),
                                                        _ => String::new(),
                                                    })
                                                })
                                                .font_family(EDITORIAL_SANS)
                                                .text_size(px(14.0))
                                                .text_color(rgb(ZAP_GOLD))
                                                .number_of_lines(2)
                                            },
                                        ))
                                        // Source language context line (top)
                                        .child(when(show_bilingual_pair, move || {
                                            text(move || snap.with(|s| s.source.clone()))
                                                .font_family(EDITORIAL_SANS)
                                                .text_size(move || {
                                                    px(secondary_font_size(
                                                        snap.with(|s| s.font_scale),
                                                    ))
                                                })
                                                .text_color(tint(0xFFFFFF, TEXT_SECONDARY_ALPHA))
                                                .number_of_lines(2)
                                        }))
                                        // 0.5dp editorial narrative divider separating context from meaning
                                        .child(when(show_bilingual_pair, move || {
                                            view()
                                                .w(px(120.0))
                                                .h(px(0.5))
                                                .bg(tint(0xFFFFFF, 0x24))
                                        }))
                                        // Primary Chinese translation line (bottom focal point)
                                        .child(when(
                                            move || {
                                                snap.with(|s| {
                                                    !s.source.is_empty() || !s.target.is_empty()
                                                })
                                            },
                                            move || {
                                                text(move || {
                                                    snap.with(|s| match s.mode {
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
                                                    })
                                                })
                                                .font_family(EDITORIAL_SANS)
                                                .font_weight(FontWeight::BOLD)
                                                .text_size(move || {
                                                    px(primary_font_size(
                                                        snap.with(|s| s.font_scale),
                                                    ))
                                                })
                                                .text_color(rgb(BRIGHT_TEXT))
                                                .number_of_lines(2)
                                            },
                                        )),
                                ),
                        ),
                )
        },
    )
}
