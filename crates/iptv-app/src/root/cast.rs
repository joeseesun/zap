//! Cross-feature root coordinator for Cast, AirPlay, and receiver pairing.

use std::rc::Rc;

use iptv_core::cast::{Command, Receiver};
use iptv_nav::Action;
use nsh_core::prelude::*;

use crate::stores::cast::{CastChooserAction, CastHooks, CastStore, PairingAction};
use crate::stores::window::WindowStores;
use crate::wiring::navigation::{ChooserKind, close_chooser, open_chooser, show_cast_receivers};
use crate::{Playback, PlaybackUi, Ui};

fn store(owner: Owner) -> Option<CastStore> {
    WindowStores::of(owner).cast
}

pub(crate) fn airplay_ports() -> (u16, u16) {
    crate::shell::ports::cast::airplay_ports()
}

pub(crate) fn is_remote(owner: Owner) -> bool {
    store(owner).is_some_and(|s| s.is_remote())
}

pub(crate) fn is_busy(owner: Owner) -> bool {
    store(owner).is_some_and(|s| s.is_busy())
}

pub(crate) fn paused_intent(owner: Owner) -> Option<bool> {
    store(owner).and_then(|s| s.paused_intent())
}

pub(crate) fn picker_open(owner: Owner) -> bool {
    store(owner).is_some_and(|s| s.picker_open())
}

pub(crate) fn pairing_open(owner: Owner) -> bool {
    store(owner).is_some_and(|s| s.pairing_open())
}

pub(crate) fn available(owner: Owner) -> bool {
    store(owner).is_some_and(|s| s.available())
}

pub(crate) fn airplay_beside_cast(owner: Owner) -> bool {
    store(owner).is_some_and(|s| s.airplay_beside_cast())
}

pub(crate) fn airplay_in_use(owner: Owner) -> bool {
    store(owner).is_some_and(|s| s.airplay_in_use())
}

pub(crate) fn airplay_offered(owner: Owner) -> bool {
    store(owner).is_some_and(|s| s.airplay_offered())
}

pub(crate) fn supports(owner: Owner, command: Command) -> bool {
    store(owner).is_none_or(|s| s.supports(command))
}

pub(crate) fn destination_selected(owner: Owner, value: &str) -> bool {
    store(owner).is_some_and(|s| s.destination_selected(value))
}

pub(crate) fn local_blocked(owner: Owner) -> bool {
    store(owner).is_some_and(|s| s.local_blocked())
}

pub(crate) fn paused(owner: Owner, playback: PlaybackUi) -> bool {
    paused_intent(owner).unwrap_or_else(|| playback.paused.get())
}

pub(crate) fn paused_now(owner: Owner, playback: PlaybackUi) -> bool {
    untracked(|| paused_intent(owner)).unwrap_or_else(|| playback.paused.get_untracked())
}

pub(crate) fn hold_paused(owner: Owner, paused: bool) -> bool {
    store(owner).is_some_and(|s| s.hold_paused(paused))
}

pub(crate) fn open(owner: Owner) {
    if let Some(s) = store(owner) {
        s.open();
    }
}

pub(crate) fn play_here(owner: Owner) {
    if let Some(s) = store(owner) {
        s.play_here();
    }
}

pub(crate) fn select(owner: Owner, receiver: Receiver) {
    if let Some(s) = store(owner) {
        s.select(receiver);
    }
}

pub(crate) fn select_airplay(owner: Owner) {
    if let Some(s) = store(owner) {
        s.select_airplay();
    }
}

pub(crate) fn bump_airplay_menu(owner: Owner) {
    if let Some(s) = store(owner) {
        s.bump_airplay_menu();
    }
}

pub(crate) fn change(owner: Owner, channel: usize) -> bool {
    store(owner).is_some_and(|s| s.change(channel))
}

pub(crate) fn set_paused(owner: Owner, paused: bool) {
    if let Some(s) = store(owner) {
        s.set_paused(paused);
    }
}

pub(crate) fn stop(owner: Owner) {
    if let Some(s) = store(owner) {
        s.stop();
    }
}

pub(crate) fn volume(owner: Owner, command: Command) -> bool {
    store(owner).is_some_and(|s| s.volume(command))
}

pub(crate) fn pairing_key(owner: Owner, action: Action) {
    if let Some(s) = store(owner) {
        s.pairing_action(PairingAction::Key(action));
    }
}

pub(crate) fn close_pairing(owner: Owner) {
    if let Some(s) = store(owner) {
        s.pairing_action(PairingAction::Close);
    }
}

pub(crate) fn show_airplay_setup(owner: Owner) {
    if let Some(s) = store(owner) {
        s.pairing_action(PairingAction::ShowAirPlaySetup);
    }
}

pub(crate) fn airplay_overlay(owner: Owner, size: f32) -> View {
    match store(owner) {
        Some(s) => crate::screens::airplay::overlay(s, size),
        None => view(),
    }
}

pub(crate) fn airplay_picker(ui: Ui, touch: crate::kit::facts::TouchHook) -> View {
    let Some(s) = store(ui.owner) else {
        return view();
    };
    let is_main_non_pip =
        ui.playback.player_surface == 0 && !crate::playback::pip::in_window(ui.playback);
    crate::screens::airplay::picker(
        s,
        is_main_non_pip,
        move || crate::playback::play_bar::shows(ui),
        touch,
    )
}

pub(crate) fn hooks(ui: Ui) -> CastHooks {
    CastHooks {
        can_cast_playback: Rc::new(move || {
            !crate::playback::multiview::is_open(ui.playback)
                && !crate::playback::pip::in_window(ui.playback)
                && ui.playback.playing.get().is_some()
                && ui.playback.playback.get() == Playback::Live
        }),
        playing_channel: Rc::new(move || ui.playback.playing.get()),
        main_channel_key: Rc::new(move || ui.playback.player.main().key.get()),
        is_paused: Rc::new(move || ui.playback.paused.get()),
        set_paused_signal: Rc::new(move |paused| ui.playback.paused.set(paused)),
        set_playing_channel: Rc::new(move |channel| ui.playback.playing.set(channel)),
        set_main_key: Rc::new(move |key| ui.playback.player.main().key.set(key)),
        set_player_paused: Rc::new(move |paused| crate::playback::player::set_paused(ui, paused)),
        play_live_return: Rc::new(move |channel, restore_paused| {
            #[cfg(feature = "test-support")]
            let _prep_hint = iptv_runtime::Runtime::source_preparation_hint(0, "cast_return");
            ui.play(channel, Playback::Live);
            if let Some(old_paused) = restore_paused
                && ui.playback.playing.get_untracked() == Some(channel)
            {
                ui.playback.paused.set(old_paused);
            }
        }),
        live_target: Rc::new(move |channel| crate::root::live_tune::live_target(ui.app, channel)),
        stop_for_handoff: Rc::new(move |target| {
            crate::playback::multiview::close(ui);
            crate::playback::player::stop_for_handoff(ui, target);
        }),
        is_cast_chooser_open: Rc::new(move || {
            ui.screens.chooser.with_untracked(|open| {
                open.as_ref()
                    .is_some_and(|open| open.kind == ChooserKind::Cast)
            })
        }),
        chooser: Rc::new(move |action| match action {
            CastChooserAction::ShowReceivers(receivers) => show_cast_receivers(ui, receivers),
            CastChooserAction::OpenAirPlay => open_chooser(ui, ChooserKind::AirPlay),
            CastChooserAction::OpenCastEnded => open_chooser(ui, ChooserKind::CastEnded),
            CastChooserAction::CloseIfCastOrAirPlay => {
                if ui.screens.chooser.with_untracked(|open| {
                    open.as_ref().is_some_and(|open| {
                        matches!(open.kind, ChooserKind::AirPlay | ChooserKind::Cast)
                    })
                }) {
                    close_chooser(ui);
                }
            }
            CastChooserAction::CloseIfCastOrEnded => {
                if ui.screens.chooser.with_untracked(|open| {
                    open.as_ref().is_some_and(|open| {
                        matches!(
                            open.kind,
                            ChooserKind::Cast | ChooserKind::AirPlay | ChooserKind::CastEnded
                        )
                    })
                }) {
                    close_chooser(ui);
                }
            }
            CastChooserAction::Close => close_chooser(ui),
        }),
    }
}
