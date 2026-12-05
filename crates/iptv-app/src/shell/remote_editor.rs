//! Pure view for the remote/keyboard bindings editor (`RemoteEditorStore`).

use iptv_nav::Press;
use iptv_nav::remap::{Confirm, Field};
use iptv_presentation::capabilities::Keys;
use nsh_core::prelude::*;

use crate::kit::facts::{Kit, TouchHook};
use crate::kit::i18n::{tr, trf};
use crate::kit::remote_keys::{action_name, context_name, key_name};
use crate::kit::scale::Scale;
use crate::kit::ui_kit;
use crate::stores::remote_editor::{RemoteEditorStore, RemoteSnapshot, RemoteStatus};

/// Under the screen's title: how the rows are used.
const CAPTION: &str = crate::kit::i18n::key(
    "Up/Down chooses a row; Left/Right or tap changes it. \
     Save applies immediately. Back remains available.",
);

fn field_label(s: &RemoteSnapshot, field: Field) -> String {
    match field {
        Field::Context => trf(
            "Context: {context}",
            &[("context", context_name(s.context).into())],
        ),
        Field::Key => trf("Key: {key}", &[("key", (&key_name(s.key)).into())]),
        Field::Press => {
            let press = if s.press == Press::Long {
                tr("Hold")
            } else {
                tr("Short")
            };
            trf("Press: {press}", &[("press", press.into())])
        }
        Field::Action => trf(
            "Action: {action}",
            &[("action", action_name(s.action).into())],
        ),
        Field::Capture => tr("Capture next remote key").into(),
        Field::Save => {
            if s.can_save {
                tr("Save binding").into()
            } else {
                tr("Choose an allowed action (short Back is reserved)").into()
            }
        }
        Field::Clear => tr("Clear this override / use default").into(),
        Field::Reset => tr("Restore all default bindings").into(),
    }
}

fn status_text(store: RemoteEditorStore) -> String {
    match store.status() {
        Some(RemoteStatus::Capturing) => tr("Press a key now. Back cancels capture.").into(),
        Some(RemoteStatus::Binding { effective, custom }) => {
            let effective = effective.map_or(tr("Nothing"), action_name);
            let action = [("action", effective.into())];
            if custom {
                trf("Currently: {action} · custom binding", &action)
            } else {
                trf("Currently: {action} · default binding", &action)
            }
        }
        None => String::new(),
    }
}

fn title(store: RemoteEditorStore) -> &'static str {
    match store.keys_kind() {
        Keys::Keyboard => tr("Keyboard shortcuts"),
        Keys::Remote => tr("Remote bindings"),
    }
}

fn field_row(
    store: RemoteEditorStore,
    kit: Kit,
    touch: TouchHook,
    size: Scale,
    field: Field,
) -> impl IntoElement {
    ui_kit::action_kit(
        kit,
        touch,
        size,
        move || {
            store
                .snapshot()
                .map(|s| field_label(&s, field))
                .unwrap_or_default()
        },
        move || store.snapshot().is_some_and(|s| s.focus == field),
        0xFFFFFF,
        move || store.activate(field),
    )
    .test_id(&format!("remote-{field:?}"))
    .accessibility_elements_hidden(move || store.confirm().is_some())
}

fn confirm_sheet(
    store: RemoteEditorStore,
    kit: Kit,
    touch: TouchHook,
    size: Scale,
) -> impl IntoElement {
    let question = move || {
        if store.confirm() == Some(Confirm::Replace) {
            tr("Replace the existing binding?")
        } else {
            tr("Restore all defaults?")
        }
    };
    view()
        .absolute()
        .inset_0()
        .items_center()
        .justify_center()
        .bg(crate::tint(0, 190))
        .child(
            ui_kit::card_kit(kit, size, 600.0)
                .child(ui_kit::title(size, question))
                .child(ui_kit::action_kit(
                    kit,
                    touch,
                    size,
                    move || tr("Cancel"),
                    move || !store.accept(),
                    0xFFFFFF,
                    move || store.cancel_confirm(),
                ))
                .child(ui_kit::action_kit(
                    kit,
                    touch,
                    size,
                    move || tr("Confirm"),
                    move || store.accept(),
                    0xFFFFFF,
                    move || store.confirm_accept(),
                )),
        )
}

pub(crate) fn layer(
    store: RemoteEditorStore,
    kit: Kit,
    touch: TouchHook,
    covered: impl Fn() -> bool + Copy + 'static,
) -> impl IntoElement {
    let size = Scale::new();
    when(
        move || store.is_open(),
        move || {
            ui_kit::screen_kit(kit, size)
                .test_id("remote-editor-screen")
                .accessibility_elements_hidden(covered)
                .child(
                    ui_kit::header_kit(kit, touch, size, title(store), move || store.close())
                        .accessibility_elements_hidden(move || store.confirm().is_some()),
                )
                .child(
                    ui_kit::caption(size, tr(CAPTION))
                        .accessibility_elements_hidden(move || store.confirm().is_some()),
                )
                .child(
                    ui_kit::body(size, move || status_text(store))
                        .accessibility_elements_hidden(move || store.confirm().is_some()),
                )
                .children(
                    store
                        .fields()
                        .into_iter()
                        .map(move |field| field_row(store, kit, touch, size, field)),
                )
                .child(when(
                    move || store.confirm().is_some(),
                    move || confirm_sheet(store, kit, touch, size),
                ))
        },
    )
}
