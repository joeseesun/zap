//! Menu action admission, revalidation, and dispatch.
use super::*;

pub fn perform(ui: Ui, item: MenuItem) {
    let Some((target, list, offset, playing_context)) = ui.screens.menu.with(|menu| {
        let menu = menu.as_ref()?;
        menu.rows
            .contains(&Row::Action {
                item,
                enabled: true,
            })
            .then(|| {
                (
                    menu.target.clone(),
                    menu.list.clone(),
                    menu.group_offset,
                    menu.playing_context,
                )
            })
    }) else {
        return;
    };
    let playlist_order = match item {
        MenuItem::PlaylistOrderAdded => Some("added"),
        MenuItem::PlaylistOrderByName => Some("name"),
        MenuItem::PlaylistOrderManual => Some("manual"),
        _ => None,
    };
    if let Some(value) = playlist_order {
        ui.screens.menu.set(None);
        crate::wiring::navigation::settings_guarded(ui.owner, move || {
            if let Err(error) = crate::root::settings_screen::save_setting(
                ui.owner,
                iptv_settings::keys::PLAYLIST_SORT.as_str(),
                iptv_settings::Value::Enum(value.to_owned()),
            ) {
                crate::root::settings_screen::notify_setting_error(ui.owner, error);
            }
        });
        return;
    }
    if let MenuItem::TogglePlaylist(id) = item {
        focus_item(ui.screens, item);
        if let Some(playlist) = playlist_by_id(id) {
            crate::root::settings_screen::set_playlist_visibility(
                ui.owner,
                id,
                !playlist.policy.enabled,
            );
        }
        return;
    }
    if offset.is_some() && item != MenuItem::SaveEpgOffset {
        ui.screens.menu.update(|menu| {
            if let Some(menu) = menu {
                match item {
                    MenuItem::DecreaseEpgOffset => menu.step_group_offset(-1),
                    MenuItem::IncreaseEpgOffset => menu.step_group_offset(1),
                    MenuItem::ResetEpgOffset => menu.group_offset = Some(0),
                    _ => {}
                }
            }
        });
        return;
    }
    let parent = matches!(
        item,
        MenuItem::ProgramActions | MenuItem::GroupSettings | MenuItem::GroupEpgOffset
    )
    .then(|| ui.screens.menu.get_untracked())
    .flatten()
    .map(|mut parent| {
        // Touch and pointer activation do not move key focus first.
        // Back returns to the action that opened the full options.
        parent.focus_on(item);
        parent
    });
    ui.screens.menu.set(None);
    let scope = list
        .resolve(&*crate::wiring::runtime_owner::schedule())
        .and_then(|_| channel_scope(ui.app, &list));
    // All playlists' Favorites belong to no one playlist: their group menu
    // acts on the one list.
    let one_list = super::all_favorites(&list)
        && matches!(
            item,
            MenuItem::ReorderChannels
                | MenuItem::RemoveMissingFavorites
                | MenuItem::DismissMissingFavorites
        );
    if target == Target::Group && scope.is_none() && item != MenuItem::ReorderPlaylists && !one_list
    {
        return;
    }
    let channel = menu_channel(&target);
    if channel.is_none() && target != Target::Group {
        return;
    }
    dispatch(
        ui,
        item,
        Selection {
            target,
            list,
            scope,
            channel,
            offset,
            playing_context,
            parent,
        },
    );
}

struct Selection {
    target: Target,
    list: ListId,
    scope: Option<(SourceId, Kind)>,
    channel: Option<usize>,
    offset: Option<i32>,
    playing_context: bool,
    parent: Option<Menu>,
}

fn dispatch(ui: Ui, item: MenuItem, selection: Selection) {
    let Selection {
        target,
        list,
        scope,
        channel,
        offset,
        playing_context,
        parent,
    } = selection;
    if item == MenuItem::ProgramActions {
        open_child_program(ui, target, list, playing_context, parent);
        return;
    }
    if let Target::Channel {
        program, offset, ..
    } = target
        && matches!(
            item,
            MenuItem::RecordNow | MenuItem::CancelRecording | MenuItem::StopRecording
        )
    {
        let Some(origin) = program_origin(&target) else {
            return;
        };
        let schedule = crate::wiring::runtime_owner::schedule();
        if crate::playback::player::guide_offset(&*schedule, origin.channel) != offset
            || origin_program(&*schedule, origin) != program
            || !crate::root::recordings::perform_channel_action(ui.owner, origin, item)
        {
            open_channel_at(ui, origin.channel, program.start, list, playing_context);
        }
        return;
    }
    match item {
        MenuItem::ChannelActions => {
            if let Some(origin) = program_origin(&target) {
                open_channel_at(
                    ui,
                    origin.channel,
                    origin.program_start,
                    list,
                    playing_context,
                );
            }
        }
        MenuItem::BlockChannel | MenuItem::BlockGroup => {
            if item == MenuItem::BlockChannel
                && channel.is_some_and(|ch| {
                    crate::wiring::runtime_owner::schedule().channel_block(ch) == Block::Group
                })
            {
                crate::kit::toast::notify(tr("This channel is blocked by a group."));
                return;
            }
            if let Some(target) = block_target(ui, item, channel, scope.as_ref()) {
                let kind = if item == MenuItem::BlockGroup {
                    BlockKind::Group
                } else {
                    BlockKind::Channel
                };
                let blocked = !directly_blocked(&list, item, channel);
                crate::root::organization::set_block(
                    ui.owner,
                    SourceId(target.source),
                    kind,
                    target.id,
                    blocked,
                );
            }
        }
        MenuItem::ProtectChannel | MenuItem::ProtectGroup => {
            if let Some(target) = block_target(ui, item, channel, scope.as_ref())
                && let Some(store) = crate::stores::window::WindowStores::of(ui.owner).parental
            {
                store.block(target, true);
            }
        }
        MenuItem::ManageParentalBlocks => {
            if let Some(store) = crate::stores::window::WindowStores::of(ui.owner).parental {
                store.manage();
            }
        }
        MenuItem::ReorderChannels if scope.is_none() && super::all_favorites(&list) => {
            let focus =
                channel.and_then(|ch| crate::wiring::runtime_owner::schedule().channel_key(ch));
            crate::root::organization::open_context_reorder(
                ui.owner,
                Scope::AllFavorites,
                focus,
                list,
            );
        }
        MenuItem::RemoveMissingFavorites => {
            crate::guide::missing_favorites::confirm_removal(ui.owner);
        }
        MenuItem::DismissMissingFavorites => crate::guide::missing_favorites::dismiss(ui.app),
        MenuItem::ReorderChannels => {
            if let Some((source, kind)) = scope {
                let focus = channel
                    .and_then(|ch| crate::root::live_tune::live_target(ui.app, ch))
                    .filter(|target| target.source == source.0)
                    .map(|target| target.id);
                crate::root::organization::open_context_reorder(
                    ui.owner,
                    Scope::Playlist(source, kind),
                    focus,
                    list,
                );
            }
        }
        MenuItem::ManageBlocked | MenuItem::ManageHidden => {
            let mode = if item == MenuItem::ManageBlocked {
                Mode::Blocking
            } else {
                Mode::Visibility
            };
            if let Some(channel) = channel {
                open_channel_editor(ui, channel, mode, scope);
            } else if let Some((source, kind)) = scope {
                crate::root::organization::open_mode(ui.owner, source, kind, None, mode);
            }
        }
        MenuItem::Record
        | MenuItem::StopRecording
        | MenuItem::CancelRecording
        | MenuItem::Description
        | MenuItem::StartFromBeginning => {
            if let Some(origin) = program_origin(&target) {
                perform_program(ui, item, origin, list, playing_context);
            }
        }
        MenuItem::WatchInNewWindow => {
            if let Some(channel) = channel {
                crate::playback::player_windows::open(ui, channel);
            }
        }
        MenuItem::ManageFavorites => {
            if let Some(store) = crate::stores::window::WindowStores::of(ui.owner).favorites_editor
            {
                store.open(&list, channel);
            }
        }
        MenuItem::Search => crate::root::search::open(ui.owner),
        MenuItem::Settings => crate::root::settings_screen::open(ui.owner),
        MenuItem::ToggleFavorite => {
            if let Some(channel) = channel {
                crate::guide::favorites::toggle(ui, channel);
            }
        }
        MenuItem::HideChannel => hide_channel(ui.app, channel),
        MenuItem::CreateGroup => {
            if let Some(source) = management_source(ui.app, &list, scope.as_ref())
                && let Some(store) = crate::stores::window::WindowStores::of(ui.owner).custom_groups
            {
                store.open(source);
            }
        }
        MenuItem::CopyChannels => {
            if let Some((source, channels)) = copy_scope(ui.app, &list, scope.as_ref())
                && let Some(store) = crate::stores::window::WindowStores::of(ui.owner).custom_groups
            {
                store.open_copy(source, channels);
            }
        }
        MenuItem::ChannelOptions => {
            if let Some(channel) = channel {
                open_channel_editor(ui, channel, Mode::Options, scope);
            }
        }
        MenuItem::SortChannels => {
            if let Some((source, kind)) = scope {
                crate::root::organization::open_sort(ui.owner, source, kind, Some(list));
            }
        }
        MenuItem::GroupOptions
        | MenuItem::GroupSettings
        | MenuItem::ShowFavoritesOnly
        | MenuItem::GroupExternalPlayer
        | MenuItem::StopExternalPlayer
        | MenuItem::SaveEpgOffset
        | MenuItem::GroupEpgOffset
        | MenuItem::ReorderPlaylists
        | MenuItem::RenameGroup
        | MenuItem::ResetGroupName
        | MenuItem::SortGroups
        | MenuItem::ReorderGroups
        | MenuItem::ManageGroups
        | MenuItem::HideGroup => group(ui, item, list, scope, offset, parent),
        // The chooser opens over the guide; the guide's focus stays.
        MenuItem::AssignEpg => {
            if let Some(channel) = channel
                && let Some(store) = crate::stores::window::WindowStores::of(ui.owner).guide_assign
            {
                store.open(channel);
            }
        }
        other => {
            log::info!("iptv menu {other:?} not implemented yet");
        }
    }
}

fn focus_item(screens: crate::ScreensUi, item: MenuItem) {
    screens.menu.update(|menu| {
        if let Some(menu) = menu {
            menu.focus_on(item);
        }
    });
}

fn perform_program(ui: Ui, item: MenuItem, origin: Origin, list: ListId, playing_context: bool) {
    match item {
        MenuItem::Record => crate::root::recordings::record_origin(ui.owner, origin),
        MenuItem::StopRecording | MenuItem::CancelRecording => {
            let program = origin_program(&*crate::wiring::runtime_owner::schedule(), origin);
            if program.start == origin.program_start {
                crate::root::recordings::perform_channel_action(ui.owner, origin, item);
            }
        }
        MenuItem::Description => ui.screens.description.set(Some(origin)),
        MenuItem::StartFromBeginning => {
            let schedule = crate::wiring::runtime_owner::schedule();
            let now = ui.guide.focus.with_untracked(|focus| focus.now);
            let program = origin_program(&*schedule, origin);
            if program.start != origin.program_start
                || !program.can_replay(now, schedule.catchup_days(origin.channel))
                || !crate::playback::player::allow_guide_channel(origin.channel)
            {
                return;
            }
            crate::playback::archive_playback::select(
                ui,
                list,
                origin.channel,
                program,
                playing_context,
            );
        }
        _ => {}
    }
}

fn open_child_program(
    ui: Ui,
    target: Target,
    list: ListId,
    playing_context: bool,
    parent: Option<Menu>,
) {
    let Some(origin) = program_origin(&target) else {
        return;
    };
    let Target::Channel {
        program, offset, ..
    } = &target
    else {
        return;
    };
    let schedule = crate::wiring::runtime_owner::schedule();
    if origin_program(&*schedule, origin) != *program
        || crate::playback::player::guide_offset(&*schedule, origin.channel) != *offset
    {
        open_channel_at(
            ui,
            origin.channel,
            origin.program_start,
            list,
            playing_context,
        );
        return;
    }
    open_program_at(
        ui,
        origin.channel,
        origin.program_start,
        list,
        playing_context,
    );
    ui.screens.menu.update(|menu| {
        if let Some(menu) = menu {
            menu.parent = parent.map(Box::new);
        }
    });
}

fn hide_channel(app: crate::SharedUi, channel: Option<usize>) {
    if let Some(target) = channel.and_then(|ch| crate::root::live_tune::live_target(app, ch)) {
        let source = SourceId(target.source);
        let saved = iptv_runtime::commands::hide_channel(
            &crate::wiring::runtime_owner::runtime(),
            source,
            target.id,
        );
        crate::wiring::tasks::spawn_in_app(async move {
            match saved.await {
                Ok(()) => crate::wiring::data::organization_changed(
                    &crate::wiring::runtime_owner::runtime(),
                    source,
                ),
                Err(_) => crate::kit::toast::notify(tr(
                    "The change could not be saved. Reopen the list and try again.",
                )),
            }
        });
    }
}

fn group(
    ui: Ui,
    item: MenuItem,
    list: ListId,
    scope: Option<(SourceId, Kind)>,
    offset: Option<i32>,
    parent: Option<Menu>,
) {
    match item {
        MenuItem::GroupOptions => {
            show_group_options(ui, list, GroupMenuEntry::Program);
        }
        MenuItem::GroupSettings => open_group_settings(ui.screens, list, parent),
        MenuItem::ShowFavoritesOnly
        | MenuItem::GroupExternalPlayer
        | MenuItem::StopExternalPlayer
        | MenuItem::SaveEpgOffset => {
            if let Some(target) = group_target(scope.as_ref()) {
                let current = list_preferences(&list);
                let preference = match (item, offset) {
                    (MenuItem::ShowFavoritesOnly, _) => {
                        GroupPreference::FavoritesOnly(!current.favorites_only)
                    }
                    (MenuItem::GroupExternalPlayer, _) => {
                        GroupPreference::ExternalPlayer(!current.external_player)
                    }
                    (MenuItem::StopExternalPlayer, _) => GroupPreference::ExternalPlayer(false),
                    (MenuItem::SaveEpgOffset, Some(offset)) => {
                        GroupPreference::EpgOffsetMinutes(offset)
                    }
                    _ => return,
                };
                set_group_preference(target, preference);
            }
        }
        MenuItem::GroupEpgOffset => {
            let minutes = list_preferences(&list).epg_offset_minutes;
            let mut menu = group_offset_menu(list, minutes);
            menu.parent = parent.map(Box::new);
            ui.screens.menu.set(Some(menu));
        }
        MenuItem::ReorderPlaylists => {
            let preferred = heading_playlist(&list);
            crate::wiring::navigation::settings_guarded(ui.owner, move || {
                crate::root::organization::open_playlist_reorder(ui.owner, preferred);
            });
        }
        MenuItem::RenameGroup => {
            if let Some(target) = group_target(scope.as_ref()) {
                crate::root::organization::rename_group(
                    ui.owner,
                    SourceId(target.source),
                    target.id,
                );
            }
        }
        MenuItem::ResetGroupName => {
            if let Some(target) = group_target(scope.as_ref()) {
                let source = SourceId(target.source);
                let owner = crate::wiring::runtime_owner::runtime();
                let save = iptv_runtime::commands::rename_organization_item(
                    &owner,
                    source,
                    Kind::Groups,
                    target.id,
                    String::new(),
                );
                crate::wiring::tasks::spawn_in_app(async move {
                    match save.await {
                        Ok(()) => crate::wiring::data::organization_changed(&owner, source),
                        Err(_) => crate::kit::toast::notify(tr(
                            "The change could not be saved. Reopen the list and try again.",
                        )),
                    }
                });
            }
        }
        MenuItem::SortGroups | MenuItem::ReorderGroups | MenuItem::ManageGroups => {
            if let Some((source, _)) = scope.as_ref() {
                let focus = group_target(scope.as_ref()).map(|target| target.id);
                match item {
                    MenuItem::SortGroups => {
                        crate::root::organization::open_sort(
                            ui.owner,
                            *source,
                            Kind::Groups,
                            Some(list),
                        );
                    }
                    MenuItem::ReorderGroups => {
                        crate::root::organization::open_group_reorder(
                            ui.owner, *source, focus, list,
                        );
                    }
                    _ => crate::root::organization::open(ui.owner, *source, Kind::Groups, focus),
                }
            }
        }
        MenuItem::HideGroup => {
            if let Some(target) = group_target(scope.as_ref()) {
                let source = SourceId(target.source);
                let owner = crate::wiring::runtime_owner::runtime();
                let save = iptv_runtime::commands::hide_group(&owner, source, target.id);
                crate::wiring::tasks::spawn_in_app(async move {
                    match save.await {
                        Ok(()) => crate::wiring::data::organization_changed(&owner, source),
                        Err(_) => crate::kit::toast::notify(tr(
                            "The change could not be saved. Reopen the list and try again.",
                        )),
                    }
                });
            }
        }
        _ => {}
    }
}
