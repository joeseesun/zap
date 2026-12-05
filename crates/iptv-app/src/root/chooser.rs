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

use crate::Ui;
use crate::shell::ports::LiveTaskPort;
use crate::shell::ports::chooser::LiveChooserPort;
use crate::stores::chooser::{CastAction, CastQuery, ChooserHooks, ChooserStore};
use crate::stores::window::WindowStores;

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

/// Creates a window's [`ChooserStore`] with its live port and hooks.
pub(crate) fn build_chooser_store(ui: Ui, rt: Rc<Runtime>) -> ChooserStore {
    let pb_facts = ui.playback.facts();
    let guide_facts = ui.guide.facts();
    let hooks = ChooserHooks {
        picture_size: Rc::new(move |ch| ui.app.picture.with_untracked(|p| p.for_channel(ch))),
        set_picture_size: Rc::new(move |ch, size| match size {
            Some(size) => ui.app.picture.update(|p| p.set_channel(ch, size)),
            None => ui.app.picture.update(|p| p.apply_to_all(ch)),
        }),
        stream_key: Rc::new(move || pb_facts.stream_key()),
        main_stream_key: Rc::new(move || pb_facts.main_stream_key_untracked()),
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
        playing_channel: Rc::new(move || pb_facts.playing_channel_untracked()),
        resume_after_cast: Rc::new(move |channel| {
            crate::root::live_tune::cast_end(ui, Some(channel), None);
        }),
        play_recent: Rc::new(move |channel| crate::root::live_tune::play_recent(ui, channel)),
        guide_now: Rc::new(move || guide_facts.now_minute_untracked()),
        channel_number: Rc::new(move |ch| {
            let schedule = crate::wiring::runtime_owner::schedule();
            guide_facts.channel_number(ch, &*schedule)
        }),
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
