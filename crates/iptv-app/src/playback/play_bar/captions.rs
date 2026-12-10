// [INPUT]: depends on `nsh_core::prelude`, `crate::host::{caption_snapshot, CaptionMode, CaptionSnapshot, CaptionStatus}`, `crate::kit::fonts`, `crate::kit::i18n`, and `crate::theme`.
// [OUTPUT]: exports `layer`, a Netflix-style real-time bilingual subtitle overlay over active video playback with status feedback and mode/font customization.
// [POS]: live caption subview of `crates/iptv-app/src/playback/play_bar`, fed by Zap's built-in Earshot CaptionManager.
// [PROTOCOL]: Update this header on change, then check ../../../../GEMINI.md

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use nsh_core::prelude::*;

use crate::host::{CaptionMode, CaptionSnapshot, CaptionStatus};
use crate::kit::fonts::SANS;
use crate::kit::i18n::{tr, trf};
use crate::theme::{BRIGHT_TEXT, SURFACE_BORDER_ALPHA, TEXT_SECONDARY_ALPHA, ZAP_GOLD};
use crate::tint;

const CAPTION_POLL: Duration = Duration::from_millis(250);
const CAPTION_BG: u32 = 0x0B0C10;
const CAPTION_BG_ALPHA: u8 = 0xDE;
const CAPTION_RADIUS: f32 = 12.0;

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
        0 => 17.0,
        2 => 25.0,
        _ => 21.0,
    }
}

fn secondary_font_size(scale: u8) -> f32 {
    match scale {
        0 => 12.5,
        2 => 16.5,
        _ => 14.0,
    }
}

/// Netflix-style bilingual subtitle overlay hovering cleanly above the play bar.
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

    when(
        move || show_visible() && has_content(),
        move || {
            let bottom_offset = Rc::clone(&bottom_offset);
            view()
                .test_id("live-captions-overlay")
                .absolute()
                .left(px(0.0))
                .right(px(0.0))
                .bottom(move || px(bottom_offset().max(32.0)))
                .items_center()
                .px(px(28.0))
                .pointer_events(PointerEvents::None)
                .child(
                    view()
                        .max_w(percentage(0.84))
                        .px(px(22.0))
                        .py(px(11.0))
                        .gap(px(4.0))
                        .rounded(px(CAPTION_RADIUS))
                        .border(px(1.0))
                        .border_color(tint(0xFFFFFF, SURFACE_BORDER_ALPHA))
                        .bg(tint(CAPTION_BG, CAPTION_BG_ALPHA))
                        .items_center()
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
                                .font_family(SANS)
                                .text_size(px(14.0))
                                .text_color(rgb(ZAP_GOLD))
                                .number_of_lines(2)
                            },
                        ))
                        .child(when(
                            move || {
                                snap.with(|s| {
                                    s.mode == CaptionMode::Bilingual
                                        && !s.source.is_empty()
                                        && !s.target.is_empty()
                                        && s.source != s.target
                                })
                            },
                            move || {
                                text(move || snap.with(|s| s.source.clone()))
                                    .font_family(SANS)
                                    .text_size(move || px(secondary_font_size(snap.with(|s| s.font_scale))))
                                    .text_color(tint(0xFFFFFF, TEXT_SECONDARY_ALPHA))
                                    .number_of_lines(2)
                            },
                        ))
                        .child(when(
                            move || snap.with(|s| !s.source.is_empty() || !s.target.is_empty()),
                            move || {
                                text(move || {
                                    snap.with(|s| match s.mode {
                                        CaptionMode::OriginalOnly => s.source.clone(),
                                        CaptionMode::ChineseOnly | CaptionMode::Bilingual => {
                                            if !s.target.is_empty() {
                                                s.target.clone()
                                            } else {
                                                s.source.clone()
                                            }
                                        }
                                    })
                                })
                                .font_family(SANS)
                                .font_weight(FontWeight::BOLD)
                                .text_size(move || px(primary_font_size(snap.with(|s| s.font_scale))))
                                .text_color(rgb(BRIGHT_TEXT))
                                .number_of_lines(2)
                            },
                        )),
                )
        },
    )
}
