//! Actions consumed by the visible modal or overlay.
use super::{Action, Ui};
use crate::shell::overlays::Overlay;

pub(super) fn apply(ui: Ui, action: Action) -> bool {
    let top = ui.top_overlay();
    match top {
        Some(Overlay::QuitConfirm) => crate::shell::desktop::quit_confirm::key(ui, action),
        Some(Overlay::StoreStartupFailure) => {
            crate::shell::startup_view::store_failure_key(ui, action)
        }
        Some(Overlay::KeepPictureMode) => {
            crate::playback::rate_match::key(ui.app, ui.playback, action)
        }
        Some(Overlay::Vod) => {
            if let Some(store) = crate::stores::window::WindowStores::of(ui.owner).vod {
                store.key(action);
            }
        }
        Some(Overlay::Parental) => {
            if let Some(store) = crate::stores::window::WindowStores::of(ui.owner).parental {
                store.key(action);
            }
        }
        Some(Overlay::CastPairing) => crate::root::cast::pairing_key(ui.owner, action),
        Some(Overlay::RestoreReview) => {
            if let Some(store) = crate::stores::window::WindowStores::of(ui.owner).backup {
                store.key(action);
            }
        }
        Some(Overlay::Recordings) => {
            if let Some(store) = crate::stores::window::WindowStores::of(ui.owner).recordings {
                store.key(action);
            }
        }
        Some(Overlay::Wizard) => {
            if let Some(store) = crate::stores::window::WindowStores::of(ui.owner).wizard {
                store.key(action);
            }
        }
        Some(Overlay::GuideRepair) => {
            if let Some(store) = crate::stores::window::WindowStores::of(ui.owner).guide_repair {
                store.key(action);
            }
        }
        Some(Overlay::GuideInspection) => {
            if let Some(store) = crate::stores::window::WindowStores::of(ui.owner).guide_inspect {
                store.key(action);
            }
        }
        Some(Overlay::GuideSources) => {
            if let Some(store) = crate::stores::window::WindowStores::of(ui.owner).epg_sources {
                store.key(action);
            }
        }
        Some(Overlay::RemoteEditor) => {
            if let Some(store) = crate::stores::window::WindowStores::of(ui.owner).remote_editor {
                store.key(action);
            }
        }
        Some(Overlay::Organization) => {
            if let Some(store) = crate::stores::window::WindowStores::of(ui.owner).organization {
                store.key(action);
            }
        }
        Some(Overlay::CustomGroups) => {
            if let Some(store) = crate::stores::window::WindowStores::of(ui.owner).custom_groups {
                store.key(action);
            }
        }
        Some(Overlay::Playlists) => {
            if let Some(store) = crate::stores::window::WindowStores::of(ui.owner).playlists {
                store.key(action);
            }
        }
        Some(Overlay::AppUpdateNotice) => crate::root::updates::notice_key(ui.owner, action),
        Some(Overlay::AppUpdate) => crate::root::updates::key(ui.owner, action),
        Some(Overlay::Settings) => crate::root::settings_screen::key(ui.owner, action),
        Some(Overlay::GuideAssign) => {
            if let Some(store) = crate::stores::window::WindowStores::of(ui.owner).guide_assign {
                store.key(action);
            }
        }
        Some(Overlay::FavoritesEditor) => {
            if let Some(store) = crate::stores::window::WindowStores::of(ui.owner).favorites_editor
            {
                store.key(action);
            }
        }
        Some(Overlay::ChannelPicker) => crate::playback::multiview_picker::key(ui, action),
        Some(Overlay::ChannelList) => crate::root::channels_list::key(ui.owner, action),
        Some(Overlay::Search) => crate::root::search::key(ui.owner, action),
        Some(Overlay::Chooser | Overlay::Leave) => chooser(ui, action, top == Some(Overlay::Leave)),
        Some(Overlay::Description) => description(ui, action),
        Some(Overlay::Menu | Overlay::PlaylistMenu) => menu(ui, action),
        None => return false,
    }
    true
}

fn chooser(ui: Ui, action: Action, leave: bool) {
    let Some(store) = crate::stores::window::WindowStores::of(ui.owner).chooser else {
        return;
    };
    match action {
        Action::MoveUp => store.move_focus(-1),
        Action::MoveDown => store.move_focus(1),
        Action::MoveLeft if leave => store.focus_leave(false),
        Action::MoveRight if leave => store.focus_leave(true),
        Action::Select => store.pick_focused(),
        Action::Back | Action::ShowMenu => store.close(),
        _ => {}
    }
}

fn description(ui: Ui, action: Action) {
    crate::root::menu::key_description(ui.owner, action);
}

fn menu(ui: Ui, action: Action) {
    crate::root::menu::key_menu(ui.owner, action);
}
