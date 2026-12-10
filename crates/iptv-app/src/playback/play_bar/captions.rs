// [INPUT]: depends on `nsh_core::prelude`, `crate::host::read_live_caption`, `crate::kit::fonts`, and `crate::theme`.
// [OUTPUT]: exports `layer`, a Netflix-style cinema bilingual subtitle overlay over active video playback.
// [POS]: live caption subview of `crates/iptv-app/src/playback/play_bar`, fed by Earshot sidecar (`live_captions.json`).
// [PROTOCOL]: Update this header on change, then check ../../../../GEMINI.md

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use nsh_core::prelude::*;

use crate::kit::fonts::SANS;
use crate::theme::{BRIGHT_TEXT, SURFACE_BORDER_ALPHA, TEXT_SECONDARY_ALPHA};
use crate::tint;

const CAPTION_POLL: Duration = Duration::from_millis(600);
const CAPTION_BG: u32 = 0x0B0C10;
const CAPTION_BG_ALPHA: u8 = 0xDC;
const CAPTION_RADIUS: f32 = 12.0;

fn schedule_poll(
    alive: Rc<Cell<bool>>,
    cue: Signal<Option<(String, String)>>,
    visible: Rc<dyn Fn() -> bool>,
) {
    let _task = set_timeout(CAPTION_POLL, move || {
        if !alive.get() {
            return;
        }
        if !visible() {
            if cue.with_untracked(Option::is_some) {
                cue.set(None);
            }
            return;
        }
        let next = crate::host::read_live_caption();
        if cue.with_untracked(|cur| *cur != next) {
            cue.set(next);
        }
        schedule_poll(alive, cue, visible);
    });
}

/// Netflix-style bilingual subtitle overlay hovering cleanly above the play bar.
pub(super) fn layer(
    visible: Rc<dyn Fn() -> bool>,
    bottom_offset: Rc<dyn Fn() -> f32>,
) -> impl IntoElement {
    let alive = Rc::new(Cell::new(true));
    let cleanup_alive = Rc::clone(&alive);
    cleanup(move || cleanup_alive.set(false));

    let cue = signal(None::<(String, String)>);
    let effect_visible = Rc::clone(&visible);
    effect(move || {
        if effect_visible() {
            let next = crate::host::read_live_caption();
            if cue.with_untracked(|cur| *cur != next) {
                cue.set(next);
            }
            schedule_poll(Rc::clone(&alive), cue, Rc::clone(&effect_visible));
        } else if cue.with_untracked(Option::is_some) {
            cue.set(None);
        }
    });

    let show_visible = Rc::clone(&visible);
    when(
        move || show_visible() && cue.with(Option::is_some),
        move || {
            let bottom_offset = Rc::clone(&bottom_offset);
            view()
                .test_id("live-captions-overlay")
                .absolute()
                .left(px(0.0))
                .right(px(0.0))
                .bottom(move || px(bottom_offset().max(32.0)))
                .items_center()
                .px(px(24.0))
                .pointer_events(PointerEvents::None)
                .child(
                    view()
                        .max_w(percentage(0.84))
                        .px(px(20.0))
                        .py(px(10.0))
                        .gap(px(4.0))
                        .rounded(px(CAPTION_RADIUS))
                        .border(px(1.0))
                        .border_color(tint(0xFFFFFF, SURFACE_BORDER_ALPHA))
                        .bg(tint(CAPTION_BG, CAPTION_BG_ALPHA))
                        .items_center()
                        .child(when(
                            move || {
                                cue.with(|c| {
                                    c.as_ref().is_some_and(|(source_line, target_line)| {
                                        !source_line.is_empty()
                                            && !target_line.is_empty()
                                            && source_line != target_line
                                    })
                                })
                            },
                            move || {
                                text(move || {
                                    cue.with(|c| {
                                        c.as_ref()
                                            .map(|(source_line, _)| source_line.clone())
                                            .unwrap_or_default()
                                    })
                                })
                                .font_family(SANS)
                                .text_size(px(14.0))
                                .text_color(tint(0xFFFFFF, TEXT_SECONDARY_ALPHA))
                                .number_of_lines(2)
                            },
                        ))
                        .child(
                            text(move || {
                                cue.with(|c| match c.as_ref() {
                                    Some((_, target_line)) if !target_line.is_empty() => {
                                        target_line.clone()
                                    }
                                    Some((source_line, _)) => source_line.clone(),
                                    None => String::new(),
                                })
                            })
                            .font_family(SANS)
                            .font_weight(FontWeight::BOLD)
                            .text_size(px(20.0))
                            .text_color(rgb(BRIGHT_TEXT))
                            .number_of_lines(2),
                        ),
                )
        },
    )
}
