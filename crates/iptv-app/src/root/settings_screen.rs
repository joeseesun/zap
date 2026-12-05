//! Root wiring for [`SettingsStore`].

use std::rc::Rc;

use iptv_runtime::Runtime;
use iptv_runtime::model::{SaveFailure, SourceId};
use iptv_settings::Value;
use nsh_core::prelude::Owner;

use crate::Ui;
use crate::shell::ports::settings::LiveSettingsPort;
use crate::shell::ports::{LiveKeyboardPort, LiveNoticePort, LiveTaskPort};
use crate::stores::settings_screen::{
    BackupCommand, SettingsHooks, SettingsPlaylistAction, SettingsStore,
};
use crate::stores::window::WindowStores;
use crate::wiring::settings::SaveError;

fn store(owner: Owner) -> Option<SettingsStore> {
    WindowStores::of(owner).settings
}

/// Creates the main-window [`SettingsStore`] with its live port and hooks.
pub(crate) fn build_settings_store(ui: Ui, rt: Rc<Runtime>) -> SettingsStore {
    let hooks = SettingsHooks {
        request_parental_settings: Rc::new(move |done| {
            crate::wiring::navigation::request(
                ui.owner,
                iptv_core::parental::Target::settings(),
                done,
            );
        }),
        protected_settings: Rc::new(move |done| {
            if let Some(parental) = WindowStores::of(ui.owner).parental {
                parental.protected_settings(done);
            }
        }),
        settings_guarded: Rc::new(move |done| {
            crate::wiring::navigation::settings_guarded(ui.owner, done);
        }),
        change_pin: Rc::new(move |still_open, on_done| {
            if let Some(parental) = WindowStores::of(ui.owner).parental {
                parental.change_pin(still_open, on_done);
            }
        }),
        backup_command: Rc::new(move |cmd| match cmd {
            BackupCommand::ProbePickers => crate::root::backup::probe_pickers(ui),
            BackupCommand::Export => crate::root::backup::export(ui),
            BackupCommand::RequestRestore => crate::root::backup::request_restore(ui),
        }),
        backup_create_picker: Rc::new(move || crate::root::backup::pickers().create),
        open_updates: Rc::new(move || crate::root::updates::open(ui.owner)),
        open_remote_editor: Rc::new(move || crate::root::remote_editor::open(ui.owner)),
        clear_search_history: Rc::new(move || crate::root::search::clear_history(ui.owner)),
        show_airplay_setup: Rc::new(move || crate::root::cast::show_airplay_setup(ui.owner)),
        airplay_ports: Rc::new(crate::root::cast::airplay_ports),
        playlist_action: Rc::new(move |action| match action {
            SettingsPlaylistAction::Manage => {
                crate::wiring::navigation::manage_playlists(ui.owner);
            }
            SettingsPlaylistAction::Add => crate::wiring::navigation::add_playlist(ui),
            SettingsPlaylistAction::Reorder => crate::wiring::navigation::reorder_playlists(ui),
            SettingsPlaylistAction::Options(id) => {
                crate::wiring::navigation::open_playlist_options(ui.owner, id);
            }
            SettingsPlaylistAction::Delete(id) => {
                crate::root::playlists::open_only(
                    ui.owner,
                    id,
                    iptv_presentation::library::playlists::Only::Delete,
                );
            }
            SettingsPlaylistAction::GuideSources(source) => {
                crate::wiring::navigation::guide_sources(ui, source);
            }
        }),
        playlist_summary: Rc::new(move |p| crate::root::playlists::summary(ui, p).0),
        playlists_task_hint: Rc::new(move || {
            crate::root::playlists::task_open(ui.owner).then(|| crate::root::playlists::hint(ui))
        }),
        reset_watch_history: Rc::new(move || {
            crate::playback::player::watch_time::reset(ui.playback);
            ui.playback
                .player
                .history
                .set(iptv_presentation::playback::ChannelHistory::default());
        }),
        pacing_so_far: Rc::new(move || crate::playback::pacing::so_far(ui.playback)),
        favorites_changed: Rc::new(move || crate::guide::lists::favorites_changed(ui)),
        format_timestamp: Rc::new(|unix| {
            crate::guide::clock::label(unix, crate::guide::clock::wall_unix())
        }),
        refresh_settings_ui: Rc::new(move || crate::wiring::settings_wiring::refresh(ui.app)),
    };
    let store = SettingsStore::new(
        LiveSettingsPort::new(rt),
        LiveTaskPort,
        LiveNoticePort,
        LiveKeyboardPort,
        hooks,
    );
    nsh_core::prelude::effect(move || {
        ui.app.settings.get();
        ui.app.data_version.get();
        ui.playback.pip.with(|p| p.supported);
        nsh_core::prelude::untracked(|| store.on_external_changed());
    });
    nsh_core::prelude::effect(move || {
        ui.app.library.version.get();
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

pub(crate) fn close(owner: Owner) {
    if let Some(s) = store(owner) {
        s.close();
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

pub(crate) fn focused_playlist(owner: Owner) -> Option<i64> {
    store(owner).and_then(|s| s.focused_playlist())
}

pub(crate) fn set_playlist_visibility(owner: Owner, id: SourceId, show: bool) {
    if let Some(s) = store(owner) {
        s.set_playlist_visibility(id, show);
        return;
    }
    crate::wiring::navigation::settings_guarded(owner, move || {
        crate::wiring::tasks::spawn_in_app(async move {
            let rt = crate::wiring::runtime_owner::runtime();
            if let Err(error) =
                iptv_runtime::data::update_policy(&rt, id, move |policy| policy.enabled = show)
                    .await
            {
                log::warn!("iptv settings: the store refused a playlist's check box: {error}");
                if error.settings_locked() {
                    notify_setting_error(owner, SaveError::ParentalLocked);
                } else {
                    crate::kit::toast::notify(crate::kit::i18n::tr(
                        "The change could not be saved. Reopen the list and try again.",
                    ));
                }
            }
        });
    });
}

pub(crate) fn save_setting(owner: Owner, key: &str, value: Value) -> Result<(), SaveError> {
    if let Some(s) = store(owner) {
        s.save_setting(key, value)
    } else {
        crate::wiring::settings::set(key, value)
    }
}

pub(crate) fn notify_setting_error(owner: Owner, error: SaveError) {
    if let Some(s) = store(owner) {
        s.notify_setting_error(error);
    } else {
        match error {
            SaveError::ParentalLocked => crate::kit::toast::notify(crate::kit::i18n::tr(
                "Unlock parental controls before changing settings",
            )),
            SaveError::Storage(_) => crate::kit::toast::notify(
                crate::kit::settings_words::save_failure(SaveFailure::NotPublished),
            ),
            SaveError::Durability(_) => crate::kit::toast::notify(
                crate::kit::settings_words::save_failure(SaveFailure::DurabilityUnconfirmed),
            ),
            SaveError::Invalid(_) => crate::kit::toast::notify(&error.to_string()),
        }
    }
}

/// Reports a settings save failure from runtime events.
pub(crate) fn save_failed(failure: SaveFailure) {
    crate::kit::toast::notify(crate::kit::settings_words::save_failure(failure));
}

pub(crate) fn accessibility_covered(ui: Ui) -> bool {
    crate::kit::overlay::Overlay::Settings.accessibility_covered(ui)
}
