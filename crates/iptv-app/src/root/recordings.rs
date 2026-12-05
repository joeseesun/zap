//! Cross-feature root coordinator for recordings.

use std::rc::Rc;

use iptv_presentation::menu::Origin;
use nsh_core::prelude::*;

use crate::stores::recordings::{RecordingsHooks, RecordingsStore};
use crate::stores::window::WindowSet;

fn store(owner: Owner) -> Option<RecordingsStore> {
    owner.run(WindowSet::lookup).recordings()
}

pub(crate) fn library_offered(owner: Owner) -> bool {
    store(owner).is_some_and(|s| s.library_offered())
}

pub(crate) fn open(owner: Owner) {
    if let Some(s) = store(owner) {
        s.open();
    }
}

pub(crate) fn bind(owner: Owner) {
    if let Some(s) = store(owner) {
        s.bind();
    }
}

pub(crate) fn on_startup_recovered(owner: Owner) {
    if let Some(s) = store(owner) {
        s.on_startup_recovered();
    }
}

pub(crate) fn current(owner: Owner) {
    if let Some(s) = store(owner) {
        s.current();
    }
}

pub(crate) fn invalidate_context(owner: Owner, shifted: impl Fn(usize) -> bool) {
    if let Some(s) = store(owner) {
        s.invalidate_context(shifted);
    }
}

pub(crate) fn hooks(ui: Owner, player: crate::playback::player::Player) -> RecordingsHooks {
    RecordingsHooks {
        request_parental: Rc::new(move |target, done| {
            crate::wiring::navigation::request(ui, target, done);
        }),
        playing_recorded: Rc::new(move || {
            player.recorded.with(|r| {
                r.as_ref()
                    .map(|(job, _)| (job.id, job.request.title.clone()))
            })
        }),
        playing_live_channel: Rc::new(move || {
            if crate::root::player::surface(ui) != Some(0)
                || crate::root::player::playback(ui) != crate::Playback::Live
            {
                return None;
            }
            crate::root::player::playing(ui)
        }),
        flush_on_demand: Rc::new(move || {
            if ui.is_live() {
                crate::playback::on_demand::flush(ui, player, false);
            }
        }),
        play_recording: Rc::new(move |job, source, resume_ms| {
            if ui.is_live() {
                crate::playback::player::play_recording(ui, job, source);
                player.main().resume_ms.set(Some(resume_ms));
            }
        }),
        stop_playback: Rc::new(move || {
            crate::playback::player_keys::stop_playback(ui);
        }),
        return_to_player: Rc::new(move || {
            crate::root::chrome::apply(
                ui,
                crate::root::chrome::ChromeCommand::ApplyMode(
                    crate::kit::mode::Action::EnterFullscreen,
                ),
            );
            crate::root::play_bar::tapped(ui);
        }),
        focused_guide_origin: Rc::new(move || {
            let channel = crate::guide::lists::focused_channel(ui)?;
            let program_start = crate::root::guide::focus_untracked(ui).cursor;
            Some(Origin {
                channel,
                program_start,
            })
        }),
        now_minute: Rc::new(crate::guide::clock::now_minute),
        is_fullscreen: Rc::new(move || {
            crate::root::chrome::mode_untracked(ui) == crate::ViewMode::Fullscreen
        }),
        close_description: Rc::new(move || {
            if let Some(s) = ui.run(WindowSet::lookup).menu() {
                s.close_description();
            };
        }),
    }
}
