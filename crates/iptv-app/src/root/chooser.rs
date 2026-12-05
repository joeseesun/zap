//! Root wiring for [`ChooserStore`].

use std::rc::Rc;
use std::time::Duration;

use iptv_core::cast::Receiver;
use iptv_presentation::chooser::Kind;
use iptv_presentation::play_bar::Control;
use iptv_runtime::Runtime;
use iptv_runtime::model::SourceId;
use nsh_core::element::desktop::WindowRef;
use nsh_core::prelude::*;

use crate::shell::ports::LiveTaskPort;
use crate::shell::ports::chooser::LiveChooserPort;
use crate::stores::chooser::{CastAction, CastQuery, ChooserHooks, ChooserStore};
use crate::stores::window::WindowStores;
use crate::{Playback, Ui};

fn store(owner: Owner) -> Option<ChooserStore> {
    WindowStores::of(owner).chooser
}

/// Starts the sleep timer; when it fires, playback stops.
fn start_sleep(ui: Ui, minutes: u32) {
    let now = ui.now_ms();
    ui.playback.sleep.update(|t| t.set(minutes, now));
    let _task = set_timeout(Duration::from_secs(u64::from(minutes) * 60), move || {
        let mut fired = false;
        let now = ui.now_ms();
        ui.playback.sleep.update(|t| fired = t.fire_if_due(now));
        if fired {
            log::info!("iptv sleep timer: stopping playback");
            crate::playback::player_keys::stop_playback(ui);
        }
    });
}

/// History: plays a recent channel live, full screen, with its card.
fn play_recent(ui: Ui, channel: usize) {
    crate::guide::lists::show_channel(ui, channel);
    let live = ui.playback.playback.get_untracked() == Playback::Live;
    if ui.playback.playing.get_untracked() != Some(channel) || !live {
        ui.play(channel, Playback::Live);
    }
    ui.chrome
        .mode
        .apply(crate::kit::mode::Action::EnterFullscreen);
    ui.update_panels(|p, now| {
        p.hide();
        p.show_banner(now);
    });
}

/// Creates a window's [`ChooserStore`] with its live port and hooks.
pub(crate) fn build_chooser_store(ui: Ui, rt: Rc<Runtime>) -> ChooserStore {
    let hooks = ChooserHooks {
        picture_size: Rc::new(move |ch| ui.app.picture.with_untracked(|p| p.for_channel(ch))),
        set_picture_size: Rc::new(move |ch, size| match size {
            Some(size) => ui.app.picture.update(|p| p.set_channel(ch, size)),
            None => ui.app.picture.update(|p| p.apply_to_all(ch)),
        }),
        stream_key: Rc::new(move || {
            let surface = ui.playback.player_surface;
            if surface == 0 && crate::playback::on_demand::active(ui.playback) {
                return None;
            }
            ui.playback.player.stream(surface).key.get()
        }),
        main_stream_key: Rc::new(move || ui.playback.player.main().key.get_untracked()),
        tracks: Rc::new(move || ui.playback.player.main().tracks.get_untracked()),
        choose_track: Rc::new(move |k, value| {
            crate::playback::media::choose(ui.playback, k, value)
        }),
        sleep_minutes: Rc::new(move || ui.playback.sleep.with_untracked(|t| t.minutes())),
        set_sleep: Rc::new(move |minutes| match minutes {
            None => ui.playback.sleep.update(|t| t.cancel()),
            Some(m) => start_sleep(ui, m),
        }),
        audio_delay_ms: Rc::new(move || ui.playback.media.delay_ms.get_untracked()),
        set_audio_delay_ms: Rc::new(move |ms| ui.playback.media.delay_ms.set(ms)),
        audible_volume: Rc::new(move || crate::playback::media::audible_volume(ui.playback)),
        set_volume: Rc::new(move |v| crate::playback::media::set_volume(ui, v)),
        playing_channel: Rc::new(move || ui.playback.playing.get_untracked()),
        play_live: Rc::new(move |channel, cast_return| {
            #[cfg(feature = "test-support")]
            let _prep_hint = cast_return
                .then(|| iptv_runtime::Runtime::source_preparation_hint(0, "cast_return"));
            #[cfg(not(feature = "test-support"))]
            let _ = cast_return;
            ui.play(channel, Playback::Live);
        }),
        play_recent: Rc::new(move |channel| play_recent(ui, channel)),
        guide_now: Rc::new(move || ui.guide.focus.with_untracked(|f| f.now)),
        channel_number: Rc::new(move |ch| crate::guide::lists::number(ui.guide, ch)),
        play_bar_label: Rc::new(move |control| crate::playback::play_bar::label(ui, control)),
        play_bar_activate: Rc::new(move |control, window| {
            crate::playback::play_bar::activate(ui, control, window);
        }),
        play_bar_overflow: Rc::new(move |width| crate::playback::play_bar::overflow(ui, width)),
        cast_state: Rc::new(move |query| match query {
            CastQuery::IsBusy => crate::root::cast::is_busy(ui.owner),
            CastQuery::DestinationSelected(value) => {
                crate::root::cast::destination_selected(ui.owner, &value)
            }
        }),
        cast_action: Rc::new(move |action| match action {
            CastAction::PlayHere => crate::root::cast::play_here(ui.owner),
            CastAction::Select(receiver) => crate::root::cast::select(ui.owner, receiver),
        }),
        touch_zap: Rc::new(move || crate::playback::touch_zap::touched(ui)),
    };
    ChooserStore::new(LiveChooserPort::new(rt), LiveTaskPort, hooks)
}

pub(crate) fn is_open(owner: Owner, leave: bool) -> bool {
    store(owner).is_some_and(|s| s.is_open(leave))
}

pub(crate) fn is_any_open(owner: Owner) -> bool {
    store(owner).is_some_and(|s| s.is_any_open())
}

pub(crate) fn is_any_open_untracked(owner: Owner) -> bool {
    store(owner).is_some_and(|s| s.is_any_open_untracked())
}

pub(crate) fn open_kind(owner: Owner) -> Option<Kind> {
    store(owner).and_then(|s| s.open_kind())
}

pub(crate) fn open_kind_untracked(owner: Owner) -> Option<Kind> {
    store(owner).and_then(|s| s.open_kind_untracked())
}

pub(crate) fn open(owner: Owner, kind: Kind) {
    if let Some(s) = store(owner) {
        s.open(kind);
    }
}

pub(crate) fn open_more(owner: Owner, controls: Vec<Control>, window: Option<WindowRef>) {
    if let Some(s) = store(owner) {
        s.open_more(controls, window);
    }
}

pub(crate) fn open_remove_missing(
    owner: Owner,
    heading: String,
    labels: Vec<String>,
    keys: Vec<(SourceId, String)>,
) {
    if let Some(s) = store(owner) {
        s.open_remove_missing(heading, labels, keys);
    }
}

pub(crate) fn show_receivers(owner: Owner, receivers: Vec<Receiver>) {
    if let Some(s) = store(owner) {
        s.show_receivers(receivers);
    }
}

pub(crate) fn close(owner: Owner) {
    if let Some(s) = store(owner) {
        s.close();
    }
}

pub(crate) fn close_silent(owner: Owner) {
    if let Some(s) = store(owner) {
        s.close_silent();
    }
}

pub(crate) fn close_if_cast_or_airplay(owner: Owner) {
    if let Some(s) = store(owner) {
        s.close_if_cast_or_airplay();
    }
}

pub(crate) fn close_if_cast_or_ended(owner: Owner) {
    if let Some(s) = store(owner) {
        s.close_if_cast_or_ended();
    }
}

pub(crate) fn ask_to_leave(owner: Owner) -> bool {
    open(owner, Kind::Leave);
    true
}
