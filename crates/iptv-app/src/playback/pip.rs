//! Picture in picture: the playing channel in a small window over other
//! apps, video only. The state is `iptv_presentation::pip`.
//!
//! **Android phones and tablets**: a system window. It opens from the
//! control strip's button, or by itself when the viewer leaves the app
//! (Home) while a channel plays full screen (not the guide's preview) and
//! `player.pip_on_leave` allows it. The window's buttons
//! play/pause and change channel; a tap on it brings the app back full
//! screen; closing it stops playback (the host stops its players when the
//! activity stops, as for Home without it). The host's side is surface
//! 0's `tv.player` (`video.rs`):
//! - prop `pip` `{auto, enter}`: `auto`, whether leaving the app opens the
//!   window now; a new `enter` (a count) opens it now;
//! - event `pip` `{supported, tv, active}`: once mounted, and whenever the
//!   window opens or closes;
//! - event `pipAction` `{action: play|pause|next|previous}`: its buttons.
//!
//! In Android's window only the video shows (`lib.rs` hides every other
//! layer, [`ui_shown`]).
//!
//! **The iPad**: the system's window too, from the same button only (leaving
//! the app opens nothing: the window would need the video playing inline in
//! its own layer). Surface 0's player reports it as Android's does, when
//! AVKit says the device supports it (`mpv/ios_pip.rs`): the same prop and
//! events, its window's buttons playing, pausing and changing channel. The
//! window floats beside the app ([`Pip::beside`]): as it opens the app
//! leaves the full-screen player for where the viewer came from (the
//! guide, a title's details), usable, its video shown only in the window
//! ([`beside_app`]); choosing a channel there plays it in the window. The
//! window's button back to the app returns to the full-screen player on
//! the channel playing; its ✕ stops playback where the viewer is.
//!
//! **Android TV** has none, on every build: no control, no setting, no
//! entry on Home (its host reports it unsupported and refuses to enter,
//! `PipHost.kt`). Nor do the browser TVs, which have no window: where the
//! host has none the control strip and the play bar leave the control out
//! rather than show it disabled.
//!
//! **The desktops** (Linux, macOS, Windows), from the same buttons (leaving
//! the app opens nothing there): the window the viewer is in becomes the
//! compact picture-in-picture window (`pip_window.rs`,
//! `iptv_presentation::pip_window`), the main one and every player window
//! alike. Only its video shows, filling it, with the compact controls over
//! it: the same player and stream, nothing left behind. Back (its ⇱, a
//! double click on it, Escape or Back in it) brings the window back where
//! and as it was, the video full screen; its ✕, or the system closing it,
//! stops its playback: the main window comes back on its guide, a player
//! window closes (never surface zero). Multiview, or nothing playing any
//! more, ends it too.
//!
//! As the window opens, the panels, the play bar, the channel list and
//! any chooser or menu close, and multiview leaves to its active tile,
//! which plays on in the window (its other tiles stop).

use iptv_player_mpv::PipAction;
use iptv_presentation::pip::{Change, OnLeave};
use iptv_presentation::pip_window::Exit;
use iptv_settings::keys::PIP_ON_LEAVE;
use nsh_core::prelude::*;

use crate::{Ui, ViewMode};

/// A channel plays full screen: what the window would show.
pub(crate) fn playing(ui: Ui) -> bool {
    ui.chrome.mode.get() == ViewMode::Fullscreen && ui.playback.playing.get().is_some()
}

/// Whether the player shows in the desktops' window of its own now
/// (reading subscribes).
pub fn in_window(playback: crate::PlaybackUi) -> bool {
    playback.pip.with(|p| p.in_window())
}

/// Whether the window is the picture-in-picture window now (Android's,
/// or a desktop's compact one): it then shows only the video, filling it.
pub fn fills_app(playback: crate::PlaybackUi) -> bool {
    playback.pip.with(|p| p.fills_app())
}

/// Whether the iPad's window is open beside the app (reading subscribes):
/// the app browses meanwhile, and its own player shows nothing (the video
/// plays in the window) unless the viewer goes back to it full screen.
pub fn beside_app(playback: crate::PlaybackUi) -> bool {
    playback.pip.with(|p| p.active && p.beside)
}

/// Whether the app's layers over the video show: not in Android's window,
/// nor in a desktop's compact one.
pub fn ui_shown(playback: crate::PlaybackUi) -> bool {
    playback.pip.with(|p| p.ui_shown())
}

/// Whether this device has the window at all (reading subscribes): the
/// play bar shows its button only then, and the control strip once the
/// host reported (`player_panels::offered`).
pub fn supported(playback: crate::PlaybackUi) -> bool {
    playback.pip.with(|p| p.supported)
}

/// Whether the control strip's button can open the window now.
pub fn can_enter(ui: Ui) -> bool {
    if ui.cast.remote.get() {
        return false;
    }
    let playing = playing(ui);
    ui.playback.pip.with(|p| p.can_enter(playing))
}

/// The desktops: their window can (Android's host reports its own), and
/// closes when nothing plays any more or multiview opens.
pub fn bind(ui: Ui) {
    if !crate::host::DESKTOP {
        // Android and the iPad report through their persistent player. Other
        // hosts have no native PiP implementation to acknowledge
        // availability later.
        if !crate::host::ANDROID && !crate::host::IPAD {
            ui.playback.pip.update(|p| {
                p.report(false, false, false);
            });
        }
        if crate::host::IPAD {
            ui.playback.pip.update(|p| p.beside = true);
        }
        return;
    }
    ui.playback.pip.update(|p| {
        p.separate = true;
        p.report(true, false, false);
    });
    // On the change only: the window may open from multiview, which then
    // leaves to its tile.
    let was = std::cell::Cell::new(false);
    effect(move || {
        let gone =
            ui.playback.playing.get().is_none() || crate::playback::multiview::is_open(ui.playback);
        let became = !was.replace(gone) && gone;
        if became && ui.playback.pip.with_untracked(|p| p.in_window()) {
            log::info!("iptv pip: nothing for the window to show");
            untracked(|| report(ui, false));
        }
    });
}

/// The control strip's button: asks the host to open the window (on the
/// desktops, opens the app's own).
pub fn enter(ui: Ui) {
    if ui.cast.remote.get_untracked() {
        crate::kit::toast::notify(crate::kit::i18n::tr(
            "Stop casting to open picture in picture.",
        ));
        return;
    }
    let playing = untracked(|| playing(ui));
    let mut asked = false;
    ui.playback.pip.update(|p| asked = p.request(playing));
    if crate::host::IPAD {
        // The device console shows standard output, not the log.
        println!("iptv pip: the button asked for the window (accepted {asked})");
    }
    if !asked {
        if let Some(reason) = ui
            .playback
            .pip
            .with_untracked(|p| iptv_presentation::capabilities::pip(p, playing).reason())
        {
            crate::kit::toast::notify(crate::wiring::capabilities::reason(reason));
        }
        return;
    }
    log::info!("iptv pip: asked to enter");
    if crate::host::DESKTOP {
        report(ui, true);
    }
}

/// A desktop's compact window ends: back as it was (the video full screen)
/// or closed (its playback stops; the main window comes back on its
/// guide). False when the window is not compact.
pub fn exit(ui: Ui, how: Exit) -> bool {
    if !ui.playback.pip.with_untracked(|p| p.in_window()) {
        return false;
    }
    log::info!("iptv pip: {how:?}");
    if ui.playback.player_surface != 0 {
        // Auxiliary PiP is a presentation of its own player window. It
        // never returns to, focuses or stops the main player's surface.
        // Its close closes that window as it is: nothing is restored on a
        // window going away.
        if how == Exit::Close
            && let Some(id) =
                crate::playback::player_windows::session_on(ui.playback, ui.playback.player_surface)
        {
            crate::playback::player_windows::close(ui, id);
        } else {
            report(ui, false);
        }
        return true;
    }
    report(ui, false);
    match how {
        Exit::BackToApp => {
            ui.chrome.mode.apply(crate::kit::mode::Action::PipBackToApp);
            crate::wiring::navigation::focus_main();
        }
        Exit::Close => crate::playback::player_keys::stop_playback(ui),
    }
    true
}

/// The desktop window opened or closed.
fn report(ui: Ui, active: bool) {
    on_state(ui, true, false, active);
}

/// Surface `surface`'s `pip` prop: `{auto, enter, window}` for surface 0,
/// null for the others. `window` is always false now: a desktop's compact
/// window is the player's own, so no other view draws it.
pub fn prop(ui: Ui, surface: usize) -> Option<iptv_player_mpv::PipProps> {
    if surface != 0 {
        return None;
    }
    ui.app.settings.get();
    let on_leave = OnLeave::from_key(crate::wiring::settings::choice(PIP_ON_LEAVE));
    let playing = playing(ui);
    let (auto, enter) = ui
        .playback
        .pip
        .with(|p| (p.auto_enter(on_leave, playing), p.requests));
    Some(iptv_player_mpv::PipProps {
        auto,
        enter,
        window: false,
    })
}

thread_local! {
    /// The host's last report of support for a picture-in-picture window.
    static PIP_SUPPORTED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub(crate) fn set_supported(supported: bool) {
    PIP_SUPPORTED.set(supported);
}

/// Picture in picture on leaving is offered on an Android handheld whose
/// host says it can open the window.
pub(crate) fn offers_on_leave(host: iptv_core::capabilities::Host) -> bool {
    host.automatic_pip() && PIP_SUPPORTED.get()
}

/// The host's `pip` event.
pub fn on_state(ui: Ui, supported: bool, tv: bool, active: bool) {
    let mut next = ui.playback.pip.get_untracked();
    let change = next.report(supported, tv, active);
    if next == ui.playback.pip.get_untracked() {
        return;
    }
    // Before the signal changes: settings rows that read it then see the
    // setting `player.pip_on_leave` come or go with the window.
    set_supported(next.supported);
    ui.playback.pip.set(next);
    match change {
        Change::Entered => entered(ui),
        Change::Left => left(ui),
        Change::None => log::info!("iptv pip: supported {supported}, tv {tv}"),
    }
}

/// The window closed. Beside the app (the iPad), unless its button brought
/// the viewer back to the full-screen player (or they went there), its ✕
/// stops playback where the viewer is, as everywhere else.
fn left(ui: Ui) {
    log::info!("iptv pip: left");
    let beside = ui.playback.pip.with_untracked(|p| p.beside);
    if beside && ui.chrome.mode.get_untracked() != ViewMode::Fullscreen {
        log::info!("iptv pip: closed beside the app; playback stops");
        crate::playback::player_keys::stop_playback(ui);
    }
}

/// The window opened: one stream, the full-screen player's.
fn entered(ui: Ui) {
    log::info!("iptv pip: entered");
    ui.playback.panels.update(|p| p.hide());
    ui.playback
        .play_bar
        .update(iptv_presentation::play_bar::PlayBar::hide);
    crate::wiring::navigation::close_chooser(ui);
    crate::wiring::navigation::close_menu(ui);
    if ui.playback.channels.with_untracked(Option::is_some) {
        crate::screens::channels_view::close(ui.playback);
    }
    // The grid leaves to its active tile; a tile watched full screen ends
    // the session (its hidden tiles stop).
    if untracked(|| crate::playback::multiview::is_open(ui.playback)) {
        crate::playback::multiview::exit(ui);
    } else {
        crate::playback::multiview::close(ui);
    }
    // Beside the app (the iPad): back to where the viewer came from, the
    // video playing on in the window.
    if ui.playback.pip.with_untracked(|p| p.beside)
        && ui.chrome.mode.get_untracked() == ViewMode::Fullscreen
    {
        crate::shell::back::go_back(ui);
    }
}

/// The host's `pipAction` event: one of the window's buttons.
pub fn on_action(ui: Ui, action: PipAction) {
    log::info!("iptv pip: {}", action.wire());
    // Each accepted action hands playback to the viewer
    // (`interruption.rs`): `toggle_pause` and `Ui::play` say so themselves.
    match action {
        PipAction::Play => crate::playback::player::set_paused(ui, false),
        PipAction::Pause => crate::playback::player::set_paused(ui, true),
        PipAction::Next => crate::playback::player_keys::zap(ui, 1),
        PipAction::Previous => crate::playback::player_keys::zap(ui, -1),
        // The iPad's button back to the app: the full-screen player, on
        // the channel playing (the window then closes).
        PipAction::Restore => {
            ui.chrome.mode.apply(crate::kit::mode::Action::PipBackToApp);
            crate::wiring::navigation::focus_main();
        }
    }
}
