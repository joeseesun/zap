//! Apple owns the named-device picker. Its transient controls share one
//! persistent runtime player; the play bar remains the playback remote.
//!
//! On macOS and iPad the play bar has its own AirPlay control: Patina draws
//! the icon, and Apple's button lies on top of it, its glyph cleared, so a
//! click or a tap opens Apple's menu. Apple has no public call that opens
//! that menu, so only a press on its button can. Beside a network sender
//! (macOS) the Cast control lists the network receivers; without one
//! (iPad) AirPlay is the only destination control.
use crate::{Ui, wiring::runtime_owner::runtime};
use iptv_core::cast::Target;
use nsh_core::prelude::*;
use serde_json::json;

/// AirPlay's control sits beside Cast's network receivers (macOS).
pub(crate) fn beside_cast() -> bool {
    runtime().native_cast_available() && runtime().network_cast_available()
}

/// AirPlay owns the current remote playback.
pub(crate) fn in_use(cast: crate::screens::casting::CastUi) -> bool {
    cast.remote.get()
        && runtime()
            .cast_target()
            .is_some_and(|(target, _)| target == Target::AirPlay)
}

/// The AirPlay control. Beside Cast (macOS) it shows while Apple reports
/// AirPlay destinations, its menu is open or AirPlay plays; alone (iPad) it
/// always shows, as the iPad's only destination control. A port without
/// Apple's view (the headless fixtures) has no detector and always offers it.
pub(crate) fn offered(ui: Ui) -> bool {
    runtime().native_cast_available()
        && crate::screens::casting::available(ui)
        && (!runtime().network_cast_available()
            || runtime().native_cast_view().is_none()
            || ui.cast.airplay_routes.get()
            || ui.cast.picker_open.get()
            || in_use(ui.cast))
}

/// Whether Apple's route detector should run (macOS): while casting is
/// possible here and the play bar or Apple's menu shows. Its last report
/// stands meanwhile (`offered`).
pub(crate) fn detects_routes(ui: Ui) -> bool {
    crate::screens::casting::available(ui)
        && (crate::playback::play_bar::shows(ui) || ui.cast.picker_open.get())
}

/// Apple's button over Patina's AirPlay icon: invisible, but it takes the
/// click or tap (its glyph is cleared; it is neither hidden nor transparent, which
/// would stop AppKit's and UIKit's hit tests from reaching it). It is the one
/// AirPlay element VoiceOver reaches: this host is no element of its own (its
/// label and states stay for the headless scenarios), and Patina's control
/// under it is none either (`play_bar::button`). A key or the remote on
/// Patina's control opens Apple's menu through `open`.
pub(crate) fn overlay(cast: crate::screens::casting::CastUi, size: f32) -> View {
    // Apple's menu cannot outlive the button that opened it, which then
    // never reports it closed: forget it, or the play bar stays held open.
    cleanup(move || {
        if untracked(|| cast.picker_open.try_get()).unwrap_or(false) {
            cast.state.update(|state| state.picker_open = false);
        }
    });
    view().absolute().inset_0().child(
        native("tv.cast-picker")
            .test_id("play-bar-airplay-picker")
            .w(px(size))
            .h(px(size))
            .accessibility_state(move || AccessibilityState {
                busy: cast.busy.get(),
                has_popup: true,
                expanded: Some(cast.picker_open.get()),
                selected: in_use(cast),
                ..Default::default()
            })
            .label(move || crate::kit::i18n::tr("AirPlay"))
            .accessible(false)
            .prop("owner", move || json!(runtime().native_cast_view()))
            .prop("glyph", move || json!("hidden"))
            .prop("open", move || json!(cast.airplay_menu.get())),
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
                .test_id("airplay-host")
                .w(px(0.0))
                .h(px(0.0))
                .prop("owner", move || json!(runtime().native_cast_view()))
                // Apple's detector costs power: it runs only while the
                // control could show (`detects_routes`).
                .prop("detectRoutes", move || json!(detects_routes(ui)))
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
