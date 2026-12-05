//! The provider details form on screen: one row per detail (logins and MAC
//! addresses hidden), `tr("Check and save")`, and what the check is doing or
//! why it refused the new details.

use iptv_library::SourceId;
use iptv_presentation::library::details::Param;
use nsh_core::prelude::*;

use super::{ERROR, WHITE, card, mark};
use crate::kit::facts::{Kit, TouchHook};
use crate::kit::i18n::{tr, trf};
use crate::kit::list_rows::{self, ROW_TWO};
use crate::kit::playlists_words::{self as words, PlaylistActivity};
use crate::kit::scale::Scale;
use crate::kit::ui_kit;
use crate::kit::wizard_words;
use crate::stores::playlists::PlaylistsStore;

pub(super) fn details_card(
    store: PlaylistsStore,
    kit: Kit,
    touch: TouchHook,
    size: Scale,
    id: SourceId,
) -> impl IntoElement {
    let Some((kind, params)) = store
        .read_screen(|s| s.details().map(|f| (f.kind(), f.params())))
        .flatten()
    else {
        return view();
    };
    let checking = move || {
        store
            .read_screen(|s| s.details().is_some_and(|f| f.checking))
            .unwrap_or(false)
    };
    // The latest first: a notice from the last key, then the check.
    let status = move || {
        if let Some(n) = store.read_screen(|s| s.notice()).flatten() {
            return (words::notice(n).to_owned(), true);
        }
        match store.read_library(|lib| lib.activity.get(&id).copied()) {
            Some(PlaylistActivity::Checking(progress)) if checking() => (
                trf(
                    "Checking: {stage}",
                    &[("stage", (&wizard_words::stage(progress)).into())],
                ),
                false,
            ),
            Some(PlaylistActivity::Rejected(f)) if !checking() => (words::rejected(f), true),
            _ => (String::new(), false),
        }
    };
    let row = move |p: Param| {
        let focused = move || {
            store
                .read_screen(|s| s.details().is_some_and(|f| f.focus == Some(p)))
                .unwrap_or(false)
        };
        let value = move || {
            store
                .read_screen(|s| s.details().map(|f| words::param_value(f, p)))
                .flatten()
                .unwrap_or_default()
        };
        let error = move || {
            store
                .read_screen(|s| s.details().and_then(|f| f.error))
                .flatten()
                .filter(|(at, _)| *at == p)
                .map(|(_, e)| wizard_words::field_error(e))
        };
        let mark = move || mark(kit, focused());
        // Two lines, and a third for a problem with the detail.
        let pitch = move || ROW_TWO + if error().is_some() { 18.0 } else { 0.0 };
        list_rows::row_with(size, pitch, mark)
            .on_press(move || {
                touch.notify();
                store.edit_param(p);
            })
            .child(ui_kit::detail(size, words::param(p)).text_color(move || mark().secondary()))
            .child(ui_kit::label(size, value).text_color(move || mark().text()))
            .child(when(
                move || error().is_some(),
                move || {
                    ui_kit::caption(size, move || error().unwrap_or(""))
                        .number_of_lines(1)
                        .text_color(rgb(ERROR))
                },
            ))
    };
    let check_focused = move || {
        store
            .read_screen(|s| s.details().is_some_and(|f| f.focus.is_none()))
            .unwrap_or(false)
    };
    let check_label = move || {
        if checking() {
            tr("Checking…")
        } else {
            tr("Check and save")
        }
        .to_owned()
    };
    card(kit, size)
        .child(ui_kit::title(size, words::details_title(kind)))
        .child(ui_kit::body(
            size,
            tr("New details are tried first: the playlist keeps its old ones and its channels unless the new ones work."),
        ))
        .child(view().h(move || size.px(4.0)))
        .children(params.iter().copied().map(row))
        .child(when(
            move || {
                store
                    .read_screen(|s| {
                        s.details().is_some_and(|f| {
                            f.params().iter().any(|p| {
                                p.is_link()
                                    && f.value(*p)
                                        .trim()
                                        .to_ascii_lowercase()
                                        .starts_with("http://")
                            })
                        })
                    })
                    .unwrap_or(false)
            },
            move || {
                ui_kit::caption(
                    size,
                    tr("Not encrypted: HTTP can expose your login and viewing activity."),
                )
            },
        ))
        .child(ui_kit::action_kit(
            kit,
            touch,
            size,
            check_label,
            check_focused,
            WHITE,
            move || store.check_details(),
        ))
        .child(
            ui_kit::body(size, move || status().0).text_color(move || {
                if status().1 {
                    rgb(ERROR)
                } else {
                    ui_kit::secondary()
                }
            }),
        )
}
