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
        Some(Overlay::Settings) => crate::screens::settings_view::key(ui, action),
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
        Some(Overlay::ChannelList) => crate::screens::channels_view::key(ui, action),
        Some(Overlay::Search) => crate::root::search::key(ui.owner, action),
        Some(Overlay::Chooser | Overlay::Leave) => chooser(ui, action, top == Some(Overlay::Leave)),
        Some(Overlay::Description) => description(ui, action),
        Some(Overlay::Menu | Overlay::PlaylistMenu) => menu(ui, action),
        None => return false,
    }
    true
}

fn chooser(ui: Ui, action: Action, leave: bool) {
    match action {
        Action::MoveUp => crate::shell::chooser::move_focus(ui.screens, -1),
        Action::MoveDown => crate::shell::chooser::move_focus(ui.screens, 1),
        Action::MoveLeft if leave => crate::shell::chooser::focus_leave(ui.screens, false),
        Action::MoveRight if leave => crate::shell::chooser::focus_leave(ui.screens, true),
        Action::Select => {
            if let Some(i) = ui
                .screens
                .chooser
                .with(|c| c.as_ref().map(|c| c.list.focus))
            {
                crate::shell::chooser::pick(ui, i);
            }
        }
        Action::Back | Action::ShowMenu => crate::shell::chooser::close(ui),
        _ => {}
    }
}

fn description(ui: Ui, action: Action) {
    // Select and Record press the details' Record button, which only a
    // program on now shows (`recordings_view::record_details`).
    if matches!(action, Action::Select | Action::Record)
        && let Some(origin) = ui.screens.description.get_untracked()
    {
        crate::root::recordings::record_details(ui.owner, origin);
        return;
    }
    // Back (or Menu) closes program details.
    match action {
        Action::MoveUp => crate::shell::menu_view::scroll_description(ui.screens, -1.0),
        Action::MoveDown => crate::shell::menu_view::scroll_description(ui.screens, 1.0),
        Action::Back => crate::shell::menu_view::back(ui),
        Action::ShowMenu => crate::shell::menu_view::close(ui),
        _ => {}
    }
}

fn menu(ui: Ui, action: Action) {
    match action {
        Action::MoveUp => ui
            .screens
            .menu
            .update(|m| m.as_mut().into_iter().for_each(|m| m.move_focus(-1))),
        Action::MoveDown => ui
            .screens
            .menu
            .update(|m| m.as_mut().into_iter().for_each(|m| m.move_focus(1))),
        Action::MoveLeft | Action::MoveRight => ui.screens.menu.update(|menu| {
            if let Some(menu) = menu {
                menu.step_group_offset(if action == Action::MoveLeft { -1 } else { 1 });
            }
        }),
        Action::Select => {
            if let Some(item) = ui
                .screens
                .menu
                .with(|m| m.as_ref().and_then(|m| m.focused()))
            {
                crate::shell::menu_view::perform(ui, item);
            }
        }
        Action::Back => crate::shell::menu_view::back(ui),
        Action::ShowMenu => crate::shell::menu_view::close(ui),
        _ => {}
    }
}
