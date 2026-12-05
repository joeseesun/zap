//! Window entry points against live, absent, and disposed store owners.

use std::rc::Rc;
use std::task::{Context, Waker};

use iptv_library::{Playlist, SourceId};
use iptv_nav::Action;
use iptv_presentation::{
    chooser::Kind,
    lists::{ALL, ListId},
    menu::{MenuItem, Origin},
    search::SearchAction,
};
use iptv_providers::model::SourceKind;
use nsh_core::element::{Root, Runtime, create_root};
use nsh_core::prelude::*;

use super::{NoTasks, chooser, menu, search};
use crate::{
    root,
    stores::{
        chooser::ChooserStore,
        menu::{MenuPort, MenuStore},
        ports::{BoxFuture, KeyboardPort, NoticePort, StoreNotice, TaskPort},
        search::{SearchRegistry, SearchStore},
        window::{FixtureStores, SecondaryStores, WindowSet},
    },
};

struct ReadyTasks;

impl TaskPort for ReadyTasks {
    fn spawn(&self, mut task: BoxFuture<()>) {
        assert!(
            task.as_mut()
                .poll(&mut Context::from_waker(Waker::noop()))
                .is_ready(),
            "the in-memory fixture task should complete on its first poll"
        );
    }
}

struct NoUi;

impl NoticePort for NoUi {
    fn notify(&self, notice: StoreNotice) {
        panic!("unexpected window store notice: {notice:?}");
    }
}

impl KeyboardPort for NoUi {
    fn dismiss_keyboard(&self) {}
}

fn modal_stores(
    surface: usize,
    registry: SearchRegistry,
    menu_port: menu::FakeMenuPort,
    search_port: search::FakeSearchPort,
) -> (ChooserStore, MenuStore, SearchStore) {
    let chooser = ChooserStore::new(
        chooser::FakeChooserPort::default(),
        NoTasks,
        chooser::hooks(),
    );
    let menu = MenuStore::new(surface, menu_port, ReadyTasks, NoUi, menu::hooks());
    let search = SearchStore::new(
        surface,
        registry,
        search_port,
        ReadyTasks,
        NoUi,
        NoUi,
        search::hooks(),
    );
    (chooser, menu, search)
}

fn main_stores(
    registry: SearchRegistry,
    menu_port: menu::FakeMenuPort,
    search_port: search::FakeSearchPort,
) -> FixtureStores {
    let (chooser, menu, search) = modal_stores(0, registry, menu_port, search_port);
    let (player, _) = root::player::build_player_store();
    FixtureStores::default()
        .with(chooser)
        .with(menu)
        .with(search)
        .with(player)
}

fn secondary_stores(
    parent: Owner,
    registry: SearchRegistry,
    menu_port: menu::FakeMenuPort,
    search_port: search::FakeSearchPort,
) -> WindowSet {
    WindowSet::begin_secondary();
    let owner = Owner::current();
    assert!(WindowSet::of(owner).is_none());
    assert!(owner.run(WindowSet::lookup).chooser().is_none());
    assert!(owner.run(WindowSet::lookup).menu().is_none());
    assert!(owner.run(WindowSet::lookup).search().is_none());

    let directory = tempfile::tempdir().unwrap();
    let runtime = Rc::new(crate::wiring::runtime_owner::new_runtime(
        directory.path().to_owned(),
    ));
    let (chooser, menu, search) = modal_stores(1, registry, menu_port, search_port);
    let shared = root::shared::build_shared_store();
    let (player, _) = root::player::build_secondary_player_store(parent, 1);
    WindowSet::Secondary(Rc::new(SecondaryStores {
        channels_list: root::channels_list::build_channels_list_store(owner),
        chooser,
        chrome: root::chrome::build_chrome_store(owner, shared.settings_facts()),
        guide: root::guide::build_secondary_guide_store(parent, owner),
        media: root::media::build_media_store(owner, 1, shared.epoch()),
        menu,
        organization: crate::stores::organization::OrganizationStore::new(
            crate::shell::ports::organization::LiveOrganizationPort::new(runtime.clone()),
            NoTasks,
            NoUi,
            NoUi,
            root::organization::hooks(owner),
        ),
        panels: root::panels::build_panels_store(shared.epoch()),
        parental: crate::stores::parental::ParentalStore::new(
            crate::shell::ports::parental::LiveParentalPort::new(runtime),
            NoTasks,
            NoUi,
            NoUi,
            crate::stores::parental::ParentalHooks::default(),
        ),
        pip: root::pip::build_pip_store(owner, false),
        play_bar: root::play_bar::build_play_bar_store(owner, shared.epoch()),
        player,
        player_windows: root::player_windows::build_player_windows_store(),
        search,
        shared,
    }))
}

fn playlist(id: i64, name: &str) -> Playlist {
    Playlist {
        policy: Default::default(),
        id: SourceId(id),
        name: name.to_owned(),
        kind: SourceKind::M3u,
        channels: 1,
        has_movies: false,
        has_series: false,
        movies_failed: None,
        series_failed: None,
        updated_at: None,
        failed: None,
        guides: Vec::new(),
        guide_failed: false,
        user_agent: None,
        from_file: false,
        linked: false,
    }
}

#[derive(Clone, PartialEq, Props)]
struct WindowStoreFixtureProps {
    case: String,
}

#[component]
fn WindowStoreFixture(props: WindowStoreFixtureProps) -> impl IntoElement {
    match props.case.as_str() {
        "menu" => secondary_menu_shares_playlist_visibility_without_sharing_its_overlay(),
        "search" => search_history_is_shared_but_open_screens_are_window_local(),
        "disposed" => window_entry_points_discard_calls_after_the_owner_is_disposed(),
        other => panic!("unknown window store test case {other}"),
    }
    view().child(text("Window store checks finished"))
}

fn run_window_store_fixture(case: &'static str) {
    // MenuStore allocates a scroll element reference during construction.
    let root = Root::new::<WindowStoreFixture>(move || WindowStoreFixtureProps {
        case: case.to_owned(),
    });
    let mut app = nsh_testing::Headless::start(nsh_engine::EngineConfig::new(root)).unwrap();
    app.wait_for("text:Window store checks finished").unwrap();
}

#[test]
fn w_secondary_menu_shares_playlist_visibility_without_sharing_its_overlay() {
    run_window_store_fixture("menu");
}

fn secondary_menu_shares_playlist_visibility_without_sharing_its_overlay() {
    let menus = menu::FakeMenuPort::new(vec![playlist(1, "First"), playlist(2, "Second")]);
    let searches = search::FakeSearchPort::default();
    let registry = SearchRegistry::new();
    let (main, ()) = create_root(|| {
        let main = Owner::current();
        let stores = main_stores(registry.clone(), menus.clone(), searches.clone());
        stores.provide();
        super::chooser::open(main, "fixture-main");
        assert_eq!(
            main.run(WindowSet::lookup)
                .chooser()
                .and_then(|s| s.open_kind()),
            Some(Kind::Presented("fixture-main"))
        );

        let (secondary, ()) = create_root(|| {
            let secondary = Owner::current();
            let stores = secondary_stores(main, registry, menus, searches);
            stores.provide();
            assert_eq!(
                secondary
                    .run(WindowSet::lookup)
                    .chooser()
                    .and_then(|s| s.open_kind()),
                None
            );
            super::chooser::open(secondary, "fixture-secondary");
            assert_eq!(
                secondary
                    .run(WindowSet::lookup)
                    .chooser()
                    .and_then(|s| s.open_kind()),
                Some(Kind::Presented("fixture-secondary"))
            );
            assert_eq!(
                main.run(WindowSet::lookup)
                    .chooser()
                    .and_then(|s| s.open_kind()),
                Some(Kind::Presented("fixture-main"))
            );

            let item = MenuItem::TogglePlaylist(SourceId(1));
            let check = |owner: Owner| {
                owner
                    .run(WindowSet::lookup)
                    .menu()
                    .expect("the fixtures both offer a menu")
                    .panel_view()
                    .rows
                    .into_iter()
                    .find(|row| row.item == Some(item))
                    .and_then(|row| row.playlist_checked)
            };
            assert!(root::menu::open_group_options(secondary, ALL));
            assert_eq!(check(secondary), Some(true));
            assert!(!root::menu::is_menu_open(main));
            root::menu::perform(secondary, item);
            assert_eq!(check(secondary), Some(false));

            assert!(root::menu::open_group_options(main, ALL));
            assert_eq!(check(main), Some(false));
            root::menu::close(secondary);
            assert!(root::menu::is_menu_open(main));
        });
        secondary.dispose();
    });
    main.dispose();
}

#[test]
fn w_search_history_is_shared_but_open_screens_are_window_local() {
    run_window_store_fixture("search");
}

fn search_history_is_shared_but_open_screens_are_window_local() {
    let menus = menu::FakeMenuPort::default();
    let searches = search::FakeSearchPort::new(vec!["synthetic query".into()]);
    let registry = SearchRegistry::new();
    let history = |owner: Owner| {
        owner
            .run(WindowSet::lookup)
            .search()
            .expect("the fixtures both offer search")
            .read_screen(|screen| screen.state.history().to_list())
    };
    let (main, ()) = create_root(|| {
        let main = Owner::current();
        main_stores(registry.clone(), menus.clone(), searches.clone()).provide();
        root::search::open(main);
        let (secondary, ()) = create_root(|| {
            let secondary = Owner::current();
            secondary_stores(main, registry.clone(), menus.clone(), searches.clone()).provide();
            assert_eq!(history(secondary), None);
            root::search::open(secondary);
            assert_eq!(history(secondary), Some(vec!["synthetic query".into()]));
            if let Some(s) = secondary.run(WindowSet::lookup).search() {
                s.clear_history();
            };
            assert_eq!(history(secondary), Some(Vec::new()));

            assert_eq!(history(main), Some(vec!["synthetic query".into()]));
            root::search::close(secondary);
            assert!(root::search::is_open(main));
        });
        secondary.dispose();
        root::search::load_saved_history(main);
        let (reopened, ()) = create_root(|| {
            let reopened = Owner::current();
            secondary_stores(main, registry, menus, searches).provide();
            root::search::open(reopened);
            assert_eq!(history(reopened), Some(Vec::new()));
            assert_eq!(history(main), Some(vec!["synthetic query".into()]));
        });
        reopened.dispose();
    });
    main.dispose();
}

/// These entry points still receive Owners from observers and delayed tasks.
/// Invoke the operations directly so a stale owner cannot hide behind host filtering.
fn assert_missing_window_entry_points(owner: Owner) {
    let origin = Origin {
        channel: 0,
        program_start: 0,
    };
    let id = SourceId(1);

    super::chooser::open(owner, "fixture-main");
    crate::playback::picker::open_more(owner, Vec::new(), None);
    root::chooser::open_remove_missing(owner, String::new(), Vec::new(), Vec::new());
    {
        let receivers = Vec::new();
        if let Some(s) = owner.run(WindowSet::lookup).chooser() {
            s.show_receivers(receivers);
        }
    };
    if let Some(s) = owner.run(WindowSet::lookup).chooser() {
        s.close_if_cast_or_airplay();
    };
    if let Some(s) = owner.run(WindowSet::lookup).chooser() {
        s.close_if_cast_or_ended();
    };
    root::chooser::close_silent(owner);
    root::chooser::close(owner);
    assert!(!root::chooser::is_open(owner, false));
    assert!(!root::chooser::is_any_open(owner));
    assert!(
        !owner
            .run(WindowSet::lookup)
            .chooser()
            .is_some_and(|s| s.is_any_open_untracked())
    );
    assert!(
        owner
            .run(WindowSet::lookup)
            .chooser()
            .and_then(|s| s.open_kind())
            .is_none()
    );
    assert!(
        owner
            .run(WindowSet::lookup)
            .chooser()
            .and_then(|s| s.open_kind_untracked())
            .is_none()
    );

    root::menu::open(owner);
    root::menu::open_at(owner, 0);
    root::menu::open_timeline_context(owner);
    if let Some(s) = owner.run(WindowSet::lookup).menu() {
        s.open_description(origin);
    };
    root::menu::offer_external_player_reset(owner, ListId::All);
    assert!(!root::menu::open_group_options(owner, ALL));
    assert!(!root::menu::open_empty_group_settings(owner));
    root::menu::key_description(owner, Action::Select);
    root::menu::key_menu(owner, Action::Select);
    root::menu::perform(owner, MenuItem::TogglePlaylist(id));
    root::menu::catalog_changed(owner);
    let schedule = menu::FakeMenuPort::default().schedule();
    root::menu::invalidate_shifted_context(owner, schedule.clone(), schedule);
    if let Some(s) = owner.run(WindowSet::lookup).menu() {
        s.close_description();
    };
    root::menu::back(owner);
    root::menu::close_silent(owner);
    root::menu::close(owner);
    assert!(!root::menu::is_menu_open(owner));
    assert!(!root::menu::is_playlist_popup_open(owner));
    assert!(!root::menu::is_description_open(owner));
    assert!(
        !owner
            .run(WindowSet::lookup)
            .menu()
            .is_some_and(|s| s.is_description_open_untracked())
    );
    assert!(!root::menu::has_horizontal_stepper(owner));

    root::search::open(owner);
    root::search::open_to_pick(owner);
    root::search::load_saved_history(owner);
    root::search::key(owner, Action::Select);
    root::search::apply(owner, SearchAction::Clear);
    if let Some(s) = owner.run(WindowSet::lookup).search() {
        s.clear_history();
    };
    root::search::close(owner);
    assert!(!root::search::is_open(owner));
    assert!(!root::search::picking(owner));
}

#[test]
fn w_window_entry_points_discard_calls_after_the_owner_is_disposed() {
    run_window_store_fixture("disposed");
}

fn window_entry_points_discard_calls_after_the_owner_is_disposed() {
    let (main, ()) = create_root(|| {
        let main = Owner::current();
        let menus = menu::FakeMenuPort::new(vec![playlist(1, "First"), playlist(2, "Second")]);
        let searches = search::FakeSearchPort::default();
        let registry = SearchRegistry::new();
        main_stores(registry.clone(), menus.clone(), searches.clone()).provide();
        super::chooser::open(main, "fixture-main");
        assert!(root::menu::open_group_options(main, ALL));
        root::search::open(main);

        let (secondary, ()) = create_root(|| {
            let secondary = Owner::current();
            secondary_stores(main, registry, menus, searches).provide();
            super::chooser::open(secondary, "fixture-secondary");
            root::search::open_to_pick(secondary);
            assert_eq!(
                secondary
                    .run(WindowSet::lookup)
                    .chooser()
                    .and_then(|s| s.open_kind()),
                Some(Kind::Presented("fixture-secondary"))
            );
            assert!(root::search::picking(secondary));
        });
        secondary.dispose();
        assert_missing_window_entry_points(secondary);
        assert_missing_main_only_features(secondary);
        assert_missing_playback_facts(secondary);
        assert_eq!(
            main.run(WindowSet::lookup)
                .chooser()
                .and_then(|s| s.open_kind()),
            Some(Kind::Presented("fixture-main"))
        );
        assert!(root::menu::is_menu_open(main));
        assert!(root::search::is_open(main));
        assert!(!root::search::picking(main));
    });
    main.dispose();
}

#[test]
fn w_absent_window_stores_keep_entry_point_fallbacks() {
    let rt = Runtime::default();
    let _entered = rt.enter();
    let (window, ()) = create_root(|| {
        let window = Owner::current();
        FixtureStores::default().provide();
        assert_missing_window_entry_points(window);

        assert_missing_main_only_features(window);
        assert_missing_playback_facts(window);
        for overlay in crate::shell::overlays::Overlay::ALL {
            assert!(!overlay.is_open(window), "{overlay:?} requires its store");
        }
        assert!(crate::shell::overlays::top_overlay(window).is_none());
    });
    window.dispose();
}

#[test]
fn w_moved_playback_bindings_handle_absent_stores() {
    let rt = Runtime::default();
    let _entered = rt.enter();
    let directory = tempfile::tempdir().unwrap();
    let app = Rc::new(crate::wiring::runtime_owner::new_runtime(
        directory.path().to_owned(),
    ));
    crate::wiring::runtime_owner::with_runtime(app, || {
        let (window, ()) = create_root(|| {
            let window = Owner::current();
            FixtureStores::default().provide();
            crate::kit::viewport::provide(Size::new(px(1280.0), px(800.0)));

            root::panels::bind_offered(window);
            root::play_bar::bind(window);
            root::multiview::bind_picker(window);

            // A hook can be created before its store is provided to the window.
            let panels = root::panels::build_panels_store(std::time::Instant::now());
            (panels.hooks().touch_zap_apply)(iptv_presentation::touch_zap::Outcome::Cancel, 0.0);
            assert!(panels.swipe_preview().is_none());
            assert!(!root::play_bar::shown(window));
            assert!(!root::multiview::picker_is_open(window));
        });
        window.dispose();
    });
}

fn assert_missing_main_only_features(window: Owner) {
    use iptv_core::cast::Command;
    let origin = Origin {
        channel: 0,
        program_start: 0,
    };

    if let Some(s) = window.run(WindowSet::lookup).cast() {
        s.open();
    };
    if let Some(s) = window.run(WindowSet::lookup).cast() {
        s.play_here();
    };
    if let Some(s) = window.run(WindowSet::lookup).cast() {
        s.select_airplay();
    };
    if let Some(s) = window.run(WindowSet::lookup).cast() {
        s.bump_airplay_menu();
    };
    root::cast::set_paused(window, true);
    root::cast::stop(window);
    root::cast::pairing_key(window, Action::Select);
    root::cast::close_pairing(window);
    if let Some(s) = window.run(WindowSet::lookup).cast() {
        s.pairing_action(crate::stores::cast::PairingAction::ShowAirPlaySetup);
    };
    assert!(
        !window
            .run(WindowSet::lookup)
            .cast()
            .is_some_and(|s| s.available())
    );
    assert!(
        !window
            .run(WindowSet::lookup)
            .cast()
            .is_some_and(|s| s.picker_open())
    );
    assert!(!root::cast::pairing_open(window));
    assert!(!root::cast::is_busy(window));
    assert!(!root::cast::is_remote(window));
    assert!(
        !window
            .run(WindowSet::lookup)
            .cast()
            .is_some_and(|s| s.airplay_beside_cast())
    );
    assert!(
        !window
            .run(WindowSet::lookup)
            .cast()
            .is_some_and(|s| s.airplay_in_use())
    );
    assert!(
        !window
            .run(WindowSet::lookup)
            .cast()
            .is_some_and(|s| s.airplay_offered())
    );
    assert!(!root::cast::local_blocked(window));
    assert!(
        !window
            .run(WindowSet::lookup)
            .cast()
            .is_some_and(|s| s.destination_selected("synthetic destination"))
    );
    assert!(!root::cast::hold_paused(window, true));
    assert!(
        !window
            .run(WindowSet::lookup)
            .cast()
            .is_some_and(|s| s.change(0))
    );
    assert!(
        !window
            .run(WindowSet::lookup)
            .cast()
            .is_some_and(|s| s.volume(Command::Volume(45)))
    );
    assert!(
        window
            .run(WindowSet::lookup)
            .cast()
            .is_none_or(|s| s.supports(Command::Pause))
    );

    if let Some(store) = window.run(WindowSet::lookup).backup() {
        store.export();
    };
    if let Some(store) = window.run(WindowSet::lookup).backup() {
        store.probe_pickers();
    };
    if let Some(store) = window.run(WindowSet::lookup).backup() {
        store.request_restore();
    };
    let pickers = crate::stores::backup::Pickers::of(crate::host::PLATFORM);
    assert_eq!(root::backup::pickers().create, pickers.create);
    assert_eq!(root::backup::pickers().open, pickers.open);
    assert_eq!(
        root::backup::offered("general.backup"),
        crate::host::HAS_WORKERS && pickers.create
    );

    root::recordings::open(window);
    root::recordings::bind(window);
    root::recordings::on_startup_recovered(window);
    root::recordings::current(window);
    if let Some(s) = window.run(WindowSet::lookup).recordings() {
        s.toggle_current();
    };
    if let Some(s) = window.run(WindowSet::lookup).recordings() {
        s.record_details(origin);
    };
    if let Some(s) = window.run(WindowSet::lookup).recordings() {
        s.record_origin(origin);
    };
    if let Some(s) = window.run(WindowSet::lookup).recordings() {
        s.remember(origin);
    };
    root::recordings::invalidate_context(window, |_| panic!("no recording store can check shifts"));
    if let Some(s) = window.run(WindowSet::lookup).recordings() {
        s.read_screen(|_| ());
    };
    assert!(!root::recordings::library_offered(window));
    assert!(
        !window
            .run(WindowSet::lookup)
            .recordings()
            .is_some_and(|s| s.available(0))
    );
    assert!(
        !window
            .run(WindowSet::lookup)
            .recordings()
            .is_some_and(|s| s.recording_active())
    );
    assert!(
        !window
            .run(WindowSet::lookup)
            .recordings()
            .is_some_and(|s| s.read_screen(|r| r.busy || r.starting.is_some()))
    );
    assert!(
        !window
            .run(WindowSet::lookup)
            .recordings()
            .is_some_and(|s| s.details_can_record(origin, 0))
    );
    assert!(
        !window
            .run(WindowSet::lookup)
            .recordings()
            .is_some_and(|s| s.perform_channel_action(origin, MenuItem::RecordNow))
    );

    root::settings_screen::open(window);
    root::settings_screen::key(window, Action::Select);
    if let Some(s) = window.run(WindowSet::lookup).settings() {
        s.close();
    };
    assert!(!root::settings_screen::is_open(window));
    assert!(!root::settings_screen::back(window));

    root::playlists::open(window);
    root::playlists::choose_for_management(window);
    root::playlists::close(window);
    assert!(
        !window
            .run(WindowSet::lookup)
            .playlists()
            .is_some_and(|store| store.task_open())
    );

    crate::wiring::navigation::request_if(
        window,
        iptv_core::parental::Target::settings(),
        || panic!("an absent parental store cannot check the request"),
        || panic!("an absent parental store cannot grant the request"),
    );
    if let Some(store) = window.run(WindowSet::lookup).remote_editor() {
        store.open();
    };
    root::epg_sources::open(window, SourceId(1));
    root::wizard::open_add(window);
    root::wizard::open_first_run(window);
    assert!(!root::wizard::is_open_untracked(window));

    if let Some(s) = window.run(WindowSet::lookup).updates() {
        s.open();
    };
    root::updates::key(window, Action::Select);
    root::updates::notice_key(window, Action::Select);
    root::updates::dismiss_notice(window);
    root::updates::back(window);
    assert!(!root::updates::overlay_open(window));
    assert!(!root::updates::notice_open(window));

    {
        let source = SourceId(1);
        let kind = iptv_library::OrganizationScope::Channels;
        if let Some(s) = window.run(WindowSet::lookup).organization() {
            s.open(source, kind, None);
        }
    };
    root::organization::open_playlist_reorder(window, Some(SourceId(1)));
    assert!(
        !window
            .run(WindowSet::lookup)
            .organization()
            .is_some_and(|s| s.is_open())
    );
    assert!(!root::organization::guide_order_open(window));

    root::rate_match::back_from_prompt(window);
    assert!(!root::rate_match::prompt_open(window));
    assert!(!root::rate_match::back(window));
}

fn assert_missing_playback_facts(window: Owner) {
    use iptv_presentation::panels::{Pick, Shown};
    assert_eq!(root::chrome::input(window), crate::Input::Keys);
    assert_eq!(
        window
            .run(WindowSet::lookup)
            .chrome()
            .map_or(crate::Input::Keys, |s| s.input_untracked()),
        crate::Input::Keys
    );
    assert!(!root::chrome::keys_shown(window));
    assert!(
        !window
            .run(WindowSet::lookup)
            .chrome()
            .is_some_and(|s| s.back_controls())
    );
    assert!(matches!(root::chrome::mode(window), crate::ViewMode::Guide));
    assert!(matches!(
        root::chrome::mode_untracked(window),
        crate::ViewMode::Guide
    ));
    assert!(!root::chrome::is_alive(window));
    assert!(!root::chrome::has_store_startup_failure(window));
    assert!(!root::chrome::back_guard_armed(window));
    assert!(!root::chrome::back_guard_armed_reactive(window));
    assert!(!root::chrome::expire_back_guard(window, 100));
    assert!(!root::chrome::take_back_guard(window, 100));

    assert_eq!(root::guide::focus_now(window), 0);
    assert_eq!(root::guide::focus_now_untracked(window), 0);
    assert_eq!(root::guide::focus_channel(window), 0);
    assert_eq!(root::guide::focus_channel_untracked(window), 0);
    assert!(matches!(
        root::guide::focus_pane(window),
        crate::guide::Pane::Guide
    ));
    assert_eq!(root::guide::list_len(window), 0);
    assert_eq!(root::guide::list_entry(window), 0);
    assert_eq!(root::guide::list_entry_untracked(window), 0);
    assert!(!root::guide::default_row(window));
    assert_eq!(root::guide::bump_preview_wait(window), 0);
    assert!(!root::guide::preview_wait_matches(window, 0));
    assert!(!root::guide::focus_preview(window, true));

    if let Some(s) = window.run(WindowSet::lookup).media() {
        s.set_delay_ms(25);
    };
    {
        let minutes = Some(5);
        if let Some(s) = window.run(WindowSet::lookup).media() {
            s.set_sleep(minutes);
        }
    };
    if let Some(s) = window.run(WindowSet::lookup).media() {
        s.set_volume(45);
    };
    root::media::step_volume(window, true);
    root::media::toggle_mute(window);
    root::media::unmute_if_muted(window);
    assert_eq!(root::media::delay_ms(window), 0);
    assert_eq!(root::media::delay_ms_untracked(window), 0);
    assert_eq!(root::media::audible_volume(window), 0);
    assert!(!root::media::is_local_muted(window));
    assert!(!root::media::is_muted(window));

    root::panels::push_digit(window, 1, 1, |_| {
        panic!("no panels store can resolve digits")
    });
    root::panels::backspace_digit(window, 1, |_| panic!("no panels store can resolve digits"));
    assert!(matches!(root::panels::shown(window), Shown::Hidden));
    assert!(matches!(
        root::panels::shown_untracked(window),
        Shown::Hidden
    ));
    assert!(matches!(root::panels::select(window), Pick::Nothing));
    assert!(root::panels::channel_number_digits(window).is_empty());
    assert!(!root::panels::channel_number_active(window));
    assert!(!root::panels::captures_input(window));

    root::pip::configure_unsupported(window);
    assert!(!root::pip::supported(window));
    assert_eq!(root::pip::offered_in_strip(window), None);
    assert!(!root::pip::active(window));
    assert!(!root::pip::beside_app(window, true));
    assert!(!root::pip::in_window(window));
    assert!(!root::pip::in_window_untracked(window));
    assert!(!root::pip::can_enter(window, true));
    assert!(root::pip::ui_shown(window));

    root::play_bar::hide(window);
    assert!(!root::play_bar::shown(window));
    assert!(!root::play_bar::holding_untracked(window));

    assert_eq!(root::player::surface(window), None);
    assert!(matches!(
        root::player::playback(window),
        crate::Playback::Live
    ));
    assert!(matches!(
        root::player::playback_untracked(window),
        crate::Playback::Live
    ));
    assert!(!root::player::paused(window));
    assert!(!root::player::paused_untracked(window));
    assert!(!root::player::touch_zapped_untracked(window));

    root::player_windows::admit_auxiliary(window, "synthetic".into(), |_| {
        panic!("a missing window store must not admit playback");
    });
    if let Some(s) = window.run(WindowSet::lookup).player_windows() {
        s.subscribe();
    };
    assert_eq!(root::player_windows::session_count(window), 0);
    assert!(root::player_windows::sessions(window).is_empty());
    assert!(root::player_windows::sessions_untracked(window).is_empty());
    assert!(!root::player_windows::any_open(window));
    assert!(!root::player_windows::is_playing_channel(
        window,
        "synthetic"
    ));
    assert!(!root::player_windows::is_playing_channel_untracked(
        window,
        "synthetic"
    ));
    assert!(!root::player_windows::is_surface_sounding(window, 1));
    assert!(!root::multiview::is_open(window));
    assert!(!root::multiview::picker_is_open(window));

    assert_eq!(root::shared::guide_data(window), 0);
    assert_eq!(
        window
            .run(WindowSet::lookup)
            .shared()
            .map_or(0, |s| s.guide_pages()),
        0
    );
    assert_eq!(root::shared::data_version(window), 0);
    assert_eq!(root::shared::list_version(window), 0);
    assert_eq!(root::shared::settings_version(window), 0);
    assert_eq!(root::shared::now_ms(window), 0);
    assert!(
        !window
            .run(WindowSet::lookup)
            .shared()
            .is_some_and(|s| s.favorites_contains(0))
    );
    assert!(!root::shared::library_catalog_shown(window));
    assert!(!root::shared::library_catalog_shown_untracked(window));
    assert!(!root::shared::has_vod(window));
    assert!(!root::shared::has_vod_untracked(window));
    assert!(!root::shared::any_vod(window));
    assert!(!root::shared::any_vod_untracked(window));
}
