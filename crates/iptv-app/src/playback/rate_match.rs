//! Pure view for the frame-rate matching notice and trial prompt overlay.
//!
//! Policy and state live in [`crate::stores::rate_match::RateMatchStore`].

use iptv_presentation::rate_match::Answer;
use nsh_core::prelude::*;

use crate::kit::facts::{Kit, TouchHook};
use crate::kit::i18n::{tr, trf};
use crate::kit::scale::Scale;
use crate::kit::ui_kit;
use crate::stores::rate_match::RateMatchStore;

/// The notice before a switch, and the trial prompt over everything on the
/// video but the question before leaving.
pub(crate) fn layer(store: RateMatchStore, kit: Kit, touch: TouchHook) -> impl IntoElement {
    let notice = move || {
        store.notice_shown().then(|| {
            tr("The picture goes black briefly to match the frame rate. Back cancels.").to_owned()
        })
    };
    let size = Scale::new();
    let buttons = [element_ref(), element_ref()];
    effect(move || {
        let open = store.prompt_open();
        let focus = store.focus();
        if open && let Some(&button) = buttons.get(focus) {
            drop(request_animation_frame(move |_| {
                button.set_accessibility_focus()
            }));
        }
    });
    let mode = move || {
        store.prompt().map_or_else(String::new, |p| {
            let hz = iptv_presentation::i18n::decimal(crate::kit::i18n::language(), p.hz, 3);
            let seconds = store.remaining_seconds();
            trf(
                "{lines}p, {hz} Hz. Going back in {seconds} s.",
                &[
                    ("lines", p.lines.into()),
                    ("hz", (&hz).into()),
                    ("seconds", seconds.into()),
                ],
            )
        })
    };
    view()
        .absolute()
        .inset_0()
        .pointer_events(PointerEvents::BoxNone)
        .child(crate::kit::toast::line("rate-match-notice", notice))
        .child(when(
            move || store.prompt_open(),
            move || {
                let serial = store.prompt_serial_untracked();
                view()
                    .absolute()
                    .inset_0()
                    .items_center()
                    .justify_center()
                    .child(
                        ui_kit::card_kit(kit, size, 560.0)
                            .test_id("keep-picture-mode")
                            .child(ui_kit::question(size, tr("Keep this picture mode?")))
                            .child(ui_kit::body(size, mode))
                            .child(
                                view()
                                    .flex_row()
                                    .gap(move || size.px(12.0))
                                    .child(
                                        ui_kit::button_kit(
                                            kit,
                                            touch,
                                            size,
                                            tr("Revert"),
                                            move || store.focus() == 0,
                                            move || store.answer_to(serial, Answer::Revert),
                                        )
                                        .element_ref(&buttons[0]),
                                    )
                                    .child(
                                        ui_kit::button_kit(
                                            kit,
                                            touch,
                                            size,
                                            tr("Keep mode"),
                                            move || store.focus() == 1,
                                            move || store.answer_to(serial, Answer::Keep),
                                        )
                                        .element_ref(&buttons[1]),
                                    ),
                            ),
                    )
            },
        ))
}
