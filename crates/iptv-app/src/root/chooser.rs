//! Root wiring for [`ChooserStore`].

use std::rc::Rc;

use iptv_presentation::chooser::Kind;
use iptv_runtime::Runtime;
use iptv_runtime::model::SourceId;
use nsh_core::prelude::*;

use crate::shell::ports::LiveTaskPort;
use crate::shell::ports::chooser::LiveChooserPort;
use crate::stores::chooser::{CastAction, CastQuery, ChooserHooks, ChooserStore, PresentedHooks};
use crate::stores::window::WindowSet;

fn store(owner: Owner) -> Option<ChooserStore> {
    owner.run(WindowSet::lookup).chooser()
}

/// Creates a window's [`ChooserStore`] with its live port and hooks.
pub(crate) fn build_chooser_store(ui: nsh_core::prelude::Owner, rt: Rc<Runtime>) -> ChooserStore {
    let hooks = ChooserHooks {
        main_stream_key: Rc::new(move || {
            crate::root::player::facts(ui).and_then(|f| f.main_stream_key_untracked())
        }),
        playing_channel: Rc::new(move || crate::root::player::playing_untracked(ui)),
        resume_after_cast: Rc::new(move |channel| {
            crate::root::live_tune::cast_return(ui, channel, None);
        }),
        play_recent: Rc::new(move |channel| crate::root::live_tune::play_recent(ui, channel)),
        guide_now: Rc::new(move || crate::root::guide::focus_now_untracked(ui)),
        channel_number: Rc::new(move |ch| {
            let schedule = crate::wiring::runtime_owner::schedule();
            crate::root::guide::facts(ui).map_or(0, |f| f.channel_number(ch, &*schedule))
        }),
        cast_state: Rc::new(move |query| match query {
            CastQuery::IsBusy => crate::root::cast::is_busy(ui),
            CastQuery::DestinationSelected(value) => ui
                .run(WindowSet::lookup)
                .cast()
                .is_some_and(|s| s.destination_selected(&value)),
        }),
        cast_action: Rc::new(move |action| match action {
            CastAction::PlayHere => {
                if let Some(s) = ui.run(WindowSet::lookup).cast() {
                    s.play_here();
                }
            }
            CastAction::Select(receiver) => {
                if let Some(s) = ui.run(WindowSet::lookup).cast() {
                    s.select(receiver);
                }
            }
        }),
        touch_zap: Rc::new(move || crate::root::panels::touch_zap_touched(ui)),
    };
    ChooserStore::new(LiveChooserPort::new(rt), LiveTaskPort, hooks)
}

pub(crate) fn is_open(owner: Owner, leave: bool) -> bool {
    store(owner).is_some_and(|s| s.is_open(leave))
}

pub(crate) fn is_any_open(owner: Owner) -> bool {
    store(owner).is_some_and(|s| s.is_any_open())
}

pub(crate) fn open(owner: Owner, kind: Kind) {
    if let Some(s) = store(owner) {
        s.open(kind);
    }
}

pub(crate) fn open_presented(owner: Owner, key: &'static str, hooks: PresentedHooks) {
    if let Some(s) = store(owner) {
        s.open_presented(key, hooks);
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
