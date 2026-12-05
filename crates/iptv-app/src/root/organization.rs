//! Cross-feature root operations for channel, group, and playlist organization.

use std::collections::HashMap;
use std::rc::Rc;

use iptv_library::{OrganizationScope as Kind, SourceId};
use iptv_presentation::lists::ListId;
use iptv_presentation::organization::{Placement, Scope};
use nsh_core::prelude::Owner;

use crate::kit::reorder_drag::DragCallbacks;
use crate::stores::organization::{OrganizationStore, is_contents_hidden};
use crate::stores::window::WindowSet;

fn store(owner: Owner) -> Option<OrganizationStore> {
    owner.run(WindowSet::lookup).organization()
}

pub(crate) fn open_playlist_reorder(owner: Owner, preferred: Option<SourceId>) {
    if let Some(s) = store(owner) {
        s.open_playlist_reorder(preferred);
    }
}

pub(crate) fn guide_order_open(owner: Owner) -> bool {
    store(owner)
        .and_then(|s| s.read_screen(|o| matches!(o.placement, Placement::Guide { .. })))
        .unwrap_or(false)
}

pub(crate) fn guide_order_accessible(ui: nsh_core::prelude::Owner) -> bool {
    store(ui)
        .and_then(|s| {
            s.read_screen(|o| {
                matches!(o.placement, Placement::Guide { .. })
                    && crate::wiring::navigation::top_overlay(ui)
                        == Some(crate::kit::overlay::Overlay::Organization)
                    && !is_contents_hidden(o)
            })
        })
        .unwrap_or(false)
}

pub(crate) fn inline_layout(owner: Owner) -> (f32, f32, f32) {
    (
        crate::root::guide::guide_header_now().height,
        owner
            .run(WindowSet::lookup)
            .guide()
            .map_or(0.0, crate::guide::rail::width),
        owner
            .run(WindowSet::lookup)
            .guide()
            .map_or(0.0, crate::guide::panels::groups_width),
    )
}

pub(crate) fn hooks(
    ui: nsh_core::prelude::Owner,
) -> crate::stores::organization::OrganizationHooks {
    let guide_order_keys_fn = move |scope: &Scope, list: &ListId| {
        crate::root::shared::data_version(ui);
        let catalog = crate::wiring::runtime_owner::schedule();
        let channels = crate::root::guide::list_rc(ui);
        let combined =
            crate::wiring::data::combined::active(&crate::wiring::runtime_owner::runtime());
        let view_gone = match scope {
            Scope::AllFavorites => !combined,
            Scope::Playlist(_, Kind::Favorites) => combined,
            Scope::Playlist(..) => false,
        };
        if view_gone || &ListId::of(channels.entry(), &*catalog) != list {
            return HashMap::new();
        }
        channels
            .channels()
            .iter()
            .filter_map(|&ch| match scope {
                Scope::Playlist(source, _) => {
                    let target = crate::root::live_tune::live_target(ui, ch)?;
                    (target.source == source.0).then_some((target.id, ch))
                }
                Scope::AllFavorites => Some((catalog.channel_key(ch)?, ch)),
            })
            .collect()
    };
    let leave_fullscreen = move || {
        let from_player = crate::root::chrome::mode_untracked(ui) == crate::ViewMode::Fullscreen;
        if from_player {
            crate::root::channels_list::close(ui);
            crate::root::panels::command(ui, crate::root::panels::PanelCommand::Hide);
            crate::root::chrome::apply(
                ui,
                crate::root::chrome::ChromeCommand::ApplyMode(
                    crate::kit::mode::Action::ReturnToBrowse,
                ),
            );
        }
        from_player
    };
    let guide_placement = move |list: ListId| {
        let return_to_groups =
            crate::root::guide::focus_untracked(ui).pane == iptv_presentation::guide::Pane::Groups;
        let entry = list.find(&*crate::wiring::runtime_owner::schedule());
        crate::guide::lists::preview(ui, entry);
        crate::root::guide::command(
            ui,
            crate::root::guide::GuideCommand::CloseColumns { clear_hint: true },
        );
        Placement::Guide {
            list,
            return_to_groups,
        }
    };
    crate::stores::organization::OrganizationHooks {
        settings_guarded: Rc::new(move |done| {
            crate::wiring::navigation::settings_guarded(ui, done);
        }),
        reorder_favorite: Rc::new(move |id, to| {
            crate::guide::favorites::reorder(ui, id, to);
        }),
        prepare_playlist_reorder: Rc::new(move || {
            if crate::root::settings_screen::is_open(ui) {
                if let Some(s) = ui.run(WindowSet::lookup).settings() {
                    s.close();
                };
            }
            crate::root::channels_list::close(ui);
            crate::root::panels::command(ui, crate::root::panels::PanelCommand::Hide);
            crate::root::chrome::apply(
                ui,
                crate::root::chrome::ChromeCommand::ApplyMode(crate::kit::mode::Action::Restore(
                    crate::ViewMode::Guide,
                )),
            );
            crate::guide::lists::open_groups(ui);
            crate::playback::browse_playback::hold(ui);
        }),
        prepare_group_reorder: Rc::new(move |list| {
            leave_fullscreen();
            if let Some(entry) = list.resolve(&*crate::wiring::runtime_owner::schedule()) {
                crate::guide::lists::preview(ui, entry);
            }
            crate::guide::lists::open_groups(ui);
            crate::playback::browse_playback::hold(ui);
        }),
        prepare_context_reorder: Rc::new(move |scope, list, focus| {
            let from_player = leave_fullscreen();
            let placement = guide_placement(list.clone());
            let keys = guide_order_keys_fn(scope, list);
            if from_player
                && let Some(id) = focus
                && let Some(&channel) = keys.get(id)
            {
                let now = crate::root::guide::focus_now_untracked(ui);
                crate::guide::lists::tap(ui, channel, now);
            }
            crate::playback::browse_playback::hold(ui);
            (placement, keys)
        }),
        guide_order_keys: Rc::new(guide_order_keys_fn),
        reorder_placement: Rc::new(move |kind, list| {
            if nsh_core::prelude::idiom() != nsh_core::platform::Idiom::Tv
                || crate::root::chrome::mode_untracked(ui) == crate::ViewMode::Fullscreen
            {
                Placement::Panel(list)
            } else if *kind == Kind::Groups {
                crate::guide::lists::open_groups(ui);
                Placement::Groups
            } else {
                guide_placement(list)
            }
        }),
        open_groups_on_close: Rc::new(move || {
            crate::guide::lists::open_groups(ui);
        }),
        entry_name: Rc::new(move |list| {
            crate::root::shared::guide_data(ui);
            let catalog = crate::wiring::runtime_owner::schedule();
            crate::guide::lists::entry_name(list.find(&*catalog), &*catalog)
        }),
        is_top_overlay: Rc::new(move || {
            crate::wiring::navigation::top_overlay(ui)
                == Some(crate::kit::overlay::Overlay::Organization)
        }),
    }
}

pub(crate) fn drag_callbacks(ui: nsh_core::prelude::Owner, for_guide: bool) -> DragCallbacks {
    let owner = ui;
    DragCallbacks {
        can_grab: Rc::new(move || {
            let Some(s) = store(owner) else {
                return false;
            };
            s.read_screen(|open| {
                crate::drag_editing()
                    && open.editor.reorder.is_some()
                    && !is_contents_hidden(open)
                    && (!for_guide || guide_order_accessible(ui))
            })
            .unwrap_or(false)
        }),
        guide_closed: Rc::new(move || for_guide && !guide_order_accessible(ui)),
        contents_hidden: Rc::new(move || {
            store(owner)
                .and_then(|s| s.read_screen(is_contents_hidden))
                .unwrap_or(false)
        }),
        rows_len: Rc::new(move || {
            store(owner)
                .and_then(|s| s.read_screen(|o| o.editor.rows().len()))
                .unwrap_or(0)
        }),
        start: Rc::new(move |from| store(owner).and_then(|s| s.drag_start(from))),
        move_to: Rc::new(move |id, to| {
            if let Some(s) = store(owner) {
                s.drag_move(id, to);
            }
        }),
        finish: Rc::new(move |id, from, canceled| {
            if let Some(s) = store(owner) {
                s.drag_finish(id, from, canceled);
            }
        }),
    }
}
