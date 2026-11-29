//! Apple owns the named-device picker. Its transient controls share one
//! persistent runtime player; the play bar remains the playback remote.
//!
//! With no network sender (iPad) the play bar's Cast button is Apple's
//! button ([`direct`]). Beside a network sender (macOS) the bar has its own
//! AirPlay control ([`beside_cast`]): Patina draws the icon, and Apple's
//! button lies on top of it, its glyph cleared, so a click opens Apple's
//! menu. Apple has no public call that opens that menu, so only a click on
//! its button can.
use crate::{Ui, wiring::runtime_owner::runtime};
use iptv_core::cast::Target;
use nsh_core::prelude::*;
use serde_json::json;

pub(crate) fn direct() -> bool {
    runtime().native_cast_view().is_some() && !runtime().network_cast_available()
}

/// AirPlay has its own play-bar control beside Cast's network receivers.
pub(crate) fn beside_cast() -> bool {
    runtime().native_cast_available() && runtime().network_cast_available()
}

/// AirPlay owns the current remote playback.
pub(crate) fn in_use(ui: Ui) -> bool {
    ui.cast.remote.get()
        && runtime()
            .cast_target()
            .is_some_and(|(target, _)| target == Target::AirPlay)
}

/// The AirPlay control shows while Apple reports AirPlay destinations, its
/// menu is open or AirPlay plays. A port without Apple's view (the
/// headless fixtures) has no detector and always offers it.
pub(crate) fn offered(ui: Ui) -> bool {
    beside_cast()
        && crate::screens::casting::available(ui)
        && (runtime().native_cast_view().is_none()
            || ui.cast.airplay_routes.get()
            || ui.cast.picker_open.get()
            || in_use(ui))
}

/// Apple's button over Patina's AirPlay icon: invisible, but it takes the
/// click (its glyph is cleared; it is neither hidden nor transparent, which
/// would stop AppKit's hit test from reaching it).
pub(crate) fn overlay(ui: Ui, size: f32) -> View {
    view().absolute().inset_0().child(
        native("tv.cast-picker")
            .test_id("play-bar-airplay-picker")
            .w(px(size))
            .h(px(size))
            .accessibility_state(move || AccessibilityState {
                busy: ui.cast.busy.get(),
                has_popup: true,
                expanded: Some(ui.cast.picker_open.get()),
                selected: in_use(ui),
                ..Default::default()
            })
            .label(move || crate::kit::i18n::tr("AirPlay"))
            .prop("owner", move || json!(runtime().native_cast_view()))
            .prop("glyph", move || json!("hidden")),
    )
}

pub(crate) fn button(ui: Ui, size: f32, id: &'static str) -> View {
    view().w(px(size)).h(px(size)).child(
        native("tv.cast-picker")
            .test_id(id)
            .accessibility_state(move || AccessibilityState {
                busy: ui.cast.busy.get(),
                has_popup: true,
                expanded: Some(ui.cast.picker_open.get()),
                ..Default::default()
            })
            .w(px(size))
            .h(px(size))
            .label(move || crate::kit::i18n::tr("Cast to TV"))
            .prop("owner", move || json!(runtime().native_cast_view()))
            .prop("accent", move || {
                json!(ui.app.theme.with(|t| t.accent.light))
            }),
    )
}

pub(crate) fn picker(ui: Ui, _shown: impl Fn() -> bool + Copy + 'static) -> View {
    if ui.playback.player_surface != 0
        || crate::playback::pip::in_window(ui.playback)
        || runtime().native_cast_view().is_none()
    {
        return view();
    }
    let pending_choice = std::cell::RefCell::new(None);
    // Return the serial as soon as this handoff settles (or immediately if
    // rejected). Native cleanup only touches that choice's priming item.
    let choice_reply = signal(None::<(u64, bool)>);
    view()
        // This host is always mounted, including while the play bar disappears.
        .w(px(0.0))
        .h(px(0.0))
        .accessibility_elements_hidden(true)
        .pointer_events(PointerEvents::None)
        .child(
            native("tv.airplay")
                .w(px(0.0))
                .h(px(0.0))
                .prop("owner", move || json!(runtime().native_cast_view()))
                .prop("finishedChoice", move || {
                    json!(choice_reply.get().and_then(|(serial, started)| {
                        (!started || !ui.cast.busy.get()).then_some(serial)
                    }))
                })
                .on_native_event(move |event: &NativeEvent| match event.name.as_ref() {
                    "routes-detected" => {
                        let detected = event.data.as_bool().unwrap_or(false);
                        if ui.cast.airplay_routes.get_untracked() != detected {
                            ui.cast.airplay_routes.set(detected);
                        }
                    }
                    "routes-open" => {
                        pending_choice.replace(Some((
                            runtime().cast_intent(),
                            ui.playback.player.main().key.get_untracked(),
                        )));
                        ui.cast.state.update(|state| state.picker_open = true);
                        ui.touched();
                    }
                    "routes-closed" => {
                        ui.cast.state.update(|state| state.picker_open = false);
                        if !ui.cast.busy.get_untracked() {
                            crate::wiring::navigation::close_chooser(ui);
                        }
                    }
                    "route-selected" => {
                        let valid = pending_choice.take().is_some_and(|(ticket, channel)| {
                            runtime().cast_intent_current(ticket)
                                && channel.is_some()
                                && channel == ui.playback.player.main().key.get_untracked()
                                && crate::screens::casting::available(ui)
                        });
                        let started = if valid && !ui.cast.busy.get_untracked() {
                            crate::screens::casting::select_airplay(ui);
                            ui.cast.busy.get_untracked()
                        } else {
                            false
                        };
                        choice_reply.set(event.data.as_u64().map(|serial| (serial, started)));
                    }
                    "local-selected" => crate::screens::casting::play_here(ui),
                    _ => {}
                }),
        )
}
