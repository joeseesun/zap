//! Root wiring for [`SettingsStore`].

use std::rc::Rc;

use iptv_runtime::Runtime;
use iptv_runtime::model::SaveFailure;
use nsh_core::prelude::Owner;

use crate::shell::ports::settings::LiveSettingsPort;
use crate::shell::ports::{LiveKeyboardPort, LiveNoticePort, LiveTaskPort};
use crate::stores::settings_screen::{
    BackupCommand, SettingsHooks, SettingsPlaylistAction, SettingsStore,
};
use crate::stores::window::WindowSet;

fn store(owner: Owner) -> Option<SettingsStore> {
    owner.run(WindowSet::lookup).settings()
}

/// Creates the main-window [`SettingsStore`] with its live port and hooks.
pub(crate) fn build_settings_store(ui: nsh_core::prelude::Owner, rt: Rc<Runtime>) -> SettingsStore {
    let hooks = SettingsHooks {
        request_parental_settings: Rc::new(move |done| {
            crate::wiring::navigation::request(ui, iptv_core::parental::Target::settings(), done);
        }),
        protected_settings: Rc::new(move |done| {
            if let Some(parental) = ui.run(WindowSet::lookup).parental() {
                parental.protected_settings(done);
            }
        }),
        settings_guarded: Rc::new(move |done| {
            crate::wiring::navigation::settings_guarded(ui, done);
        }),
        change_pin: Rc::new(move |still_open| {
            if let Some(parental) = ui.run(WindowSet::lookup).parental() {
                parental.change_pin(
                    still_open,
                    Box::new(move || crate::wiring::settings_wiring::refresh(ui)),
                );
            }
        }),
        backup_command: Rc::new(move |cmd| match cmd {
            BackupCommand::ProbePickers => {
                if let Some(store) = ui.run(WindowSet::lookup).backup() {
                    store.probe_pickers();
                }
            }
            BackupCommand::Export => {
                if let Some(store) = ui.run(WindowSet::lookup).backup() {
                    store.export();
                }
            }
            BackupCommand::RequestRestore => {
                if let Some(store) = ui.run(WindowSet::lookup).backup() {
                    store.request_restore();
                }
            }
        }),
        backup_create_picker: Rc::new(move || crate::root::backup::pickers().create),
        open_updates: Rc::new(move || {
            if let Some(s) = ui.run(WindowSet::lookup).updates() {
                s.open();
            }
        }),
        open_remote_editor: Rc::new(move || {
            if let Some(store) = ui.run(WindowSet::lookup).remote_editor() {
                store.open();
            }
        }),
        clear_search_history: Rc::new(move || {
            if let Some(s) = ui.run(WindowSet::lookup).search() {
                s.clear_history();
            }
        }),
        show_airplay_setup: Rc::new(move || {
            if let Some(s) = ui.run(WindowSet::lookup).cast() {
                s.pairing_action(crate::stores::cast::PairingAction::ShowAirPlaySetup);
            }
        }),
        airplay_ports: Rc::new(crate::root::cast::airplay_ports),
        playlist_action: Rc::new(move |action| match action {
            SettingsPlaylistAction::Manage => {
                crate::wiring::navigation::manage_playlists(ui);
            }
            SettingsPlaylistAction::Add => crate::wiring::navigation::add_playlist(ui),
            SettingsPlaylistAction::Reorder => crate::wiring::navigation::reorder_playlists(ui),
            SettingsPlaylistAction::Options(id) => {
                let only = iptv_presentation::library::playlists::Only::Actions {
                    manual_order: crate::wiring::settings::playlists_by_hand(),
                };
                if let Some(store) = ui.run(WindowSet::lookup).playlists() {
                    store.open_only(id, only);
                }
            }
            SettingsPlaylistAction::Delete(id) => {
                {
                    let only = iptv_presentation::library::playlists::Only::Delete;
                    if let Some(store) = ui.run(WindowSet::lookup).playlists() {
                        store.open_only(id, only);
                    }
                };
            }
            SettingsPlaylistAction::GuideSources(source) => {
                crate::wiring::navigation::guide_sources(ui, source);
            }
        }),
        playlist_summary: Rc::new(move |p| crate::root::playlists::summary(ui, p).0),
        playlists_task_hint: Rc::new(move || {
            ui.run(WindowSet::lookup)
                .playlists()
                .is_some_and(|store| store.task_open())
                .then(|| crate::root::playlists::hint(ui))
        }),
        reset_watch_history: Rc::new(move || {
            crate::playback::player::watch_time::reset(ui);
            crate::root::player::player(ui)
                .history
                .set(iptv_presentation::playback::ChannelHistory::default());
        }),
        pacing_so_far: Rc::new(move || crate::playback::pacing::so_far(ui)),
        format_timestamp: Rc::new(|unix| {
            crate::guide::clock::label(unix, crate::guide::clock::wall_unix())
        }),
    };
    let store = SettingsStore::new(
        LiveSettingsPort::new(rt),
        LiveTaskPort,
        LiveNoticePort,
        LiveKeyboardPort,
        hooks,
    );
    nsh_core::prelude::effect(move || {
        crate::root::shared::settings_version(ui);
        crate::root::shared::data_version(ui);
        crate::root::pip::supported(ui);
        nsh_core::prelude::untracked(|| store.on_external_changed());
    });
    nsh_core::prelude::effect(move || {
        crate::root::shared::library_version(ui);
        let _later = nsh_core::prelude::set_timeout(std::time::Duration::ZERO, move || {
            store.playlists_changed();
        });
    });
    store
}

pub(crate) fn is_open(owner: Owner) -> bool {
    store(owner).is_some_and(|s| s.is_open())
}

pub(crate) fn open(owner: Owner) {
    if let Some(s) = store(owner) {
        s.open();
    }
}

pub(crate) fn back(owner: Owner) -> bool {
    store(owner).is_some_and(|s| s.back())
}

pub(crate) fn key(owner: Owner, action: iptv_nav::Action) {
    if let Some(s) = store(owner) {
        s.key(action);
    }
}

/// Reports a settings save failure from runtime events.
pub(crate) fn save_failed(failure: SaveFailure) {
    crate::kit::toast::notify(crate::kit::settings_words::save_failure(failure));
}
