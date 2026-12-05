//! Root wiring for [`MenuStore`].

use std::rc::Rc;

use iptv_core::guide::Schedule;
use iptv_presentation::lists::ListId;
use iptv_runtime::Runtime;
use nsh_core::prelude::*;

use crate::ViewMode;
use crate::shell::ports::menu::LiveMenuPort;
use crate::shell::ports::{LiveNoticePort, LiveTaskPort};
use crate::stores::menu::{MenuHooks, MenuOrgAction, MenuRecordingAction, MenuStore};
use crate::stores::window::WindowSet;

fn store(owner: Owner) -> Option<MenuStore> {
    owner.run(WindowSet::lookup).menu()
}

/// Creates a window's [`MenuStore`] with its live port, hooks, and reactive sync effects.
pub(crate) fn build_menu_store(
    ui: nsh_core::prelude::Owner,
    rt: Rc<Runtime>,
    surface: usize,
) -> MenuStore {
    let hooks = MenuHooks {
        clock_text: Rc::new(crate::clock),
        guide_context: Rc::new(move || {
            let focus = crate::root::guide::focus(ui);
            let (now, cursor) = (focus.now, focus.cursor);
            let list = crate::root::guide::list_rc(ui);
            let (entry, empty) = (list.entry(), list.is_empty());
            let focused = crate::guide::lists::focused_channel(ui);
            (now, cursor, entry, empty, focused)
        }),
        guide_tap: Rc::new(move |ch, minute| crate::guide::lists::tap(ui, ch, minute)),
        guide_contains_channel: Rc::new(move |ch| {
            crate::root::guide::list_rc(ui).row_of(ch).is_some()
        }),
        now_minute: Rc::new(crate::guide::clock::now_minute),
        program_description: Rc::new(crate::guide::header::program_description),
        guide_offset: Rc::new(crate::playback::player::guide_offset),
        allow_guide_channel: Rc::new(crate::playback::player::allow_guide_channel),
        missing_favorites_banner: Rc::new(move || {
            crate::guide::missing_favorites::banner_shown(ui)
        }),
        missing_favorites_confirm: Rc::new(move || {
            crate::guide::missing_favorites::confirm_removal(ui);
        }),
        missing_favorites_dismiss: Rc::new(move || {
            crate::guide::missing_favorites::dismiss(ui);
        }),
        playback_context: Rc::new(move || {
            (
                crate::root::chrome::mode_untracked(ui) == ViewMode::Fullscreen,
                crate::root::player::playing_untracked(ui),
            )
        }),
        hold_browse_playback: Rc::new(move || crate::playback::browse_playback::hold(ui)),
        can_open_player_window: Rc::new(move |ch| {
            crate::playback::player_windows::can_open(ui, ch)
        }),
        open_player_window: Rc::new(move |ch| crate::playback::player_windows::open(ui, ch)),
        select_archive: Rc::new(move |list, ch, program, playing_context| {
            crate::playback::archive_playback::select(ui, list, ch, program, playing_context);
        }),
        live_target: Rc::new(move |ch| crate::root::live_tune::live_target(ui, ch)),
        shown_source: Rc::new(move || crate::root::shared::library_shown_untracked(ui)),
        is_favorite: Rc::new(move |ch| {
            ui.run(WindowSet::lookup)
                .shared()
                .is_some_and(|s| s.favorites_contains(ch))
        }),
        recording_channel_action: Rc::new(move |origin| {
            ui.run(WindowSet::lookup)
                .recordings()
                .and_then(|store| store.channel_menu_action(origin))
        }),
        recording_details_can_record: Rc::new(move |origin, now| {
            ui.run(WindowSet::lookup)
                .recordings()
                .is_some_and(|s| s.details_can_record(origin, now))
        }),
        recording_action: Rc::new(move |action| match action {
            MenuRecordingAction::Remember(origin) => {
                if let Some(s) = ui.run(WindowSet::lookup).recordings() {
                    s.remember(origin);
                };
                true
            }
            MenuRecordingAction::RecordOrigin(origin) => {
                if let Some(s) = ui.run(WindowSet::lookup).recordings() {
                    s.record_origin(origin);
                };
                true
            }
            MenuRecordingAction::RecordDetails(origin) => {
                if let Some(s) = ui.run(WindowSet::lookup).recordings() {
                    s.record_details(origin);
                };
                true
            }
            MenuRecordingAction::PerformChannel(origin, item) => ui
                .run(WindowSet::lookup)
                .recordings()
                .is_some_and(|s| s.perform_channel_action(origin, item)),
        }),
        parental_block: Rc::new(move |target| {
            if let Some(p) = ui.run(WindowSet::lookup).parental() {
                p.block(target, true);
            }
        }),
        parental_manage: Rc::new(move || {
            if let Some(p) = ui.run(WindowSet::lookup).parental() {
                p.manage();
            }
        }),
        settings_guarded: Rc::new(move |done| {
            crate::wiring::navigation::settings_guarded(ui, done);
        }),
        open_settings: Rc::new(move || crate::root::settings_screen::open(ui)),
        open_playlist_guide_actions: Rc::new(move |id| {
            {
                let only = iptv_presentation::library::playlists::Only::GuideActions;
                if let Some(store) = ui.run(WindowSet::lookup).playlists() {
                    store.open_only(id, only);
                }
            };
        }),
        open_search: Rc::new(move || crate::root::search::open(ui)),
        open_favorites_editor: Rc::new(move |list, ch| {
            if let Some(fe) = ui.run(WindowSet::lookup).favorites_editor() {
                fe.open(list, ch);
            }
        }),
        open_guide_assign: Rc::new(move |ch| {
            if let Some(ga) = ui.run(WindowSet::lookup).guide_assign() {
                ga.open(ch);
            }
        }),
        open_custom_group_create: Rc::new(move |source| {
            if let Some(cg) = ui.run(WindowSet::lookup).custom_groups() {
                cg.open(source);
            }
        }),
        open_custom_group_copy: Rc::new(move |source, channels| {
            if let Some(cg) = ui.run(WindowSet::lookup).custom_groups() {
                cg.open_copy(source, channels);
            }
        }),
        organization_action: Rc::new(move |action| match action {
            MenuOrgAction::SetBlock {
                source,
                kind,
                id,
                blocked,
            } => {
                if let Some(s) = ui.run(WindowSet::lookup).organization() {
                    s.set_block(source, kind, id, blocked);
                }
            }
            MenuOrgAction::OpenContextReorder { scope, focus, list } => {
                if let Some(s) = ui.run(WindowSet::lookup).organization() {
                    s.open_context_reorder(scope, focus, list);
                };
            }
            MenuOrgAction::OpenMode {
                source,
                kind,
                focus,
                mode,
            } => {
                if let Some(s) = ui.run(WindowSet::lookup).organization() {
                    s.open_mode(source, kind, focus, mode);
                }
            }
            MenuOrgAction::OpenSort { source, kind, list } => {
                if let Some(s) = ui.run(WindowSet::lookup).organization() {
                    s.open_sort(source, kind, list);
                };
            }
            MenuOrgAction::OpenGroupReorder {
                source,
                focus,
                list,
            } => {
                if let Some(s) = ui.run(WindowSet::lookup).organization() {
                    s.open_group_reorder(source, focus, list);
                }
            }
            MenuOrgAction::OpenGroups { source, focus } => {
                {
                    let kind = iptv_library::OrganizationScope::Groups;
                    if let Some(s) = ui.run(WindowSet::lookup).organization() {
                        s.open(source, kind, focus);
                    }
                };
            }
            MenuOrgAction::RenameGroup { source, id } => {
                if let Some(s) = ui.run(WindowSet::lookup).organization() {
                    s.rename_group(source, id);
                };
            }
            MenuOrgAction::OpenPlaylistReorder(preferred) => {
                crate::root::organization::open_playlist_reorder(ui, preferred);
            }
        }),
    };
    MenuStore::new(
        surface,
        LiveMenuPort::new(rt),
        LiveTaskPort,
        LiveNoticePort,
        hooks,
    )
}

/// Binds reactive external-state sync for `store` (must run after [`WindowSet::provide`]).
pub(crate) fn bind(owner: Owner, store: MenuStore) {
    effect(move || {
        store.is_menu_open();
        crate::root::shared::guide_data(owner);
        crate::root::shared::library_version(owner);
        crate::root::shared::settings_version(owner);
        crate::root::shared::with_favorites(owner, |_| {});
        crate::root::guide::focus_now(owner);
        if let Some(s) = owner.run(WindowSet::lookup).player_windows() {
            s.subscribe();
        };
        if let Some(store) = owner.run(WindowSet::lookup).multiview() {
            store.subscribe();
        };
        if let Some(s) = owner.run(WindowSet::lookup).recordings() {
            s.read_screen(|_| ());
        };
        untracked(|| {
            store.on_external_changed();
            store.sync_rows();
        });
    });
}

pub(crate) fn is_menu_open(owner: Owner) -> bool {
    store(owner).is_some_and(|s| s.is_menu_open())
}

pub(crate) fn is_playlist_popup_open(owner: Owner) -> bool {
    store(owner).is_some_and(|s| s.is_playlist_popup_open())
}

pub(crate) fn is_description_open(owner: Owner) -> bool {
    store(owner).is_some_and(|s| s.is_description_open())
}

pub(crate) fn has_horizontal_stepper(owner: Owner) -> bool {
    store(owner).is_some_and(|s| s.has_horizontal_stepper())
}

pub(crate) fn open(owner: Owner) {
    if let Some(s) = store(owner) {
        s.open();
    }
}

pub(crate) fn open_at(owner: Owner, channel: usize) {
    if let Some(s) = store(owner) {
        s.open_at(channel);
    }
}

pub(crate) fn open_timeline_context(owner: Owner) {
    if let Some(s) = store(owner) {
        s.open_timeline_context();
    }
}

pub(crate) fn open_group_options(owner: Owner, entry: usize) -> bool {
    store(owner).is_some_and(|s| s.open_group_options(entry))
}

pub(crate) fn open_empty_group_settings(owner: Owner) -> bool {
    store(owner).is_some_and(|s| s.open_empty_group_settings())
}

pub(crate) fn offer_external_player_reset(owner: Owner, list: ListId) {
    if let Some(s) = store(owner) {
        s.offer_external_player_reset(list);
    }
}

pub(crate) fn back(owner: Owner) {
    if let Some(s) = store(owner) {
        s.back();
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

pub(crate) fn catalog_changed(owner: Owner) {
    if let Some(s) = store(owner) {
        s.catalog_changed();
    }
}

pub(crate) fn invalidate_shifted_context(
    owner: Owner,
    before: Rc<dyn Schedule>,
    after: Rc<dyn Schedule>,
) {
    if let Some(s) = store(owner) {
        s.invalidate_shifted_context(before, after);
    }
}

pub(crate) fn key_description(owner: Owner, action: iptv_nav::Action) {
    if let Some(s) = store(owner) {
        s.key_description(action);
    }
}

pub(crate) fn key_menu(owner: Owner, action: iptv_nav::Action) {
    if let Some(s) = store(owner) {
        s.key_menu(action);
    }
}

#[cfg(any(test, feature = "test-support"))]
pub(crate) fn perform(owner: Owner, item: iptv_presentation::menu::MenuItem) {
    if let Some(s) = store(owner) {
        s.perform(item);
    }
}
