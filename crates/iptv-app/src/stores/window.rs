//! Typed feature-store contexts for the main window and player windows.

use std::rc::Rc;

use nsh_core::prelude::{Owner, provide_context, use_context};

use crate::stores::backup::BackupStore;
use crate::stores::cast::CastStore;
use crate::stores::channels_list::ChannelsListStore;
use crate::stores::chooser::ChooserStore;
use crate::stores::chrome::ChromeStore;
use crate::stores::custom_groups::CustomGroupsStore;
use crate::stores::epg_sources::EpgSourcesStore;
use crate::stores::external_player::ExternalPlayerStore;
use crate::stores::favorites_editor::FavoritesEditorStore;
use crate::stores::guide::GuideStore;
use crate::stores::guide_assign::GuideAssignStore;
use crate::stores::guide_inspect::GuideInspectStore;
use crate::stores::guide_repair::GuideRepairStore;
use crate::stores::media::MediaStore;
use crate::stores::menu::MenuStore;
use crate::stores::multiview::MultiviewStore;
use crate::stores::organization::OrganizationStore;
use crate::stores::panels::PanelsStore;
use crate::stores::parental::ParentalStore;
use crate::stores::pip::PipStore;
use crate::stores::play_bar::PlayBarStore;
use crate::stores::player::PlayerStore;
use crate::stores::player_windows::PlayerWindowsStore;
use crate::stores::playlists::PlaylistsStore;
use crate::stores::rate_match::RateMatchStore;
use crate::stores::recordings::RecordingsStore;
use crate::stores::remote_editor::RemoteEditorStore;
use crate::stores::search::SearchStore;
use crate::stores::settings_screen::SettingsStore;
use crate::stores::shared::SharedStore;
use crate::stores::updates::UpdatesStore;
use crate::stores::vod::VodStore;
use crate::stores::wizard::WizardStore;

/// The main window installs every production store.
#[derive(Clone, Copy)]
pub(crate) struct MainStores {
    pub(crate) backup: BackupStore,
    pub(crate) cast: CastStore,
    pub(crate) channels_list: ChannelsListStore,
    pub(crate) chooser: ChooserStore,
    pub(crate) chrome: ChromeStore,
    pub(crate) custom_groups: CustomGroupsStore,
    pub(crate) epg_sources: EpgSourcesStore,
    pub(crate) external_player: ExternalPlayerStore,
    pub(crate) favorites_editor: FavoritesEditorStore,
    pub(crate) guide: GuideStore,
    pub(crate) guide_assign: GuideAssignStore,
    pub(crate) guide_inspect: GuideInspectStore,
    pub(crate) guide_repair: GuideRepairStore,
    pub(crate) media: MediaStore,
    pub(crate) menu: MenuStore,
    pub(crate) multiview: MultiviewStore,
    pub(crate) organization: OrganizationStore,
    pub(crate) panels: PanelsStore,
    pub(crate) parental: ParentalStore,
    pub(crate) pip: PipStore,
    pub(crate) play_bar: PlayBarStore,
    pub(crate) player: PlayerStore,
    pub(crate) player_windows: PlayerWindowsStore,
    pub(crate) playlists: PlaylistsStore,
    pub(crate) rate_match: RateMatchStore,
    pub(crate) recordings: RecordingsStore,
    pub(crate) remote_editor: RemoteEditorStore,
    pub(crate) search: SearchStore,
    pub(crate) settings: SettingsStore,
    pub(crate) shared: SharedStore,
    pub(crate) updates: UpdatesStore,
    pub(crate) vod: VodStore,
    pub(crate) wizard: WizardStore,
}

/// Feature stores installed for each secondary player window.
#[derive(Clone, Copy)]
pub(crate) struct SecondaryStores {
    pub(crate) channels_list: ChannelsListStore,
    pub(crate) chooser: ChooserStore,
    pub(crate) chrome: ChromeStore,
    pub(crate) guide: GuideStore,
    pub(crate) media: MediaStore,
    pub(crate) menu: MenuStore,
    pub(crate) organization: OrganizationStore,
    pub(crate) panels: PanelsStore,
    pub(crate) parental: ParentalStore,
    pub(crate) pip: PipStore,
    pub(crate) play_bar: PlayBarStore,
    pub(crate) player: PlayerStore,
    pub(crate) player_windows: PlayerWindowsStore,
    pub(crate) search: SearchStore,
    pub(crate) shared: SharedStore,
}

/// The store set provided by a window's root.
#[derive(Clone, Copy)]
pub(crate) enum WindowSet {
    Main(MainStores),
    Secondary(SecondaryStores),
}

#[derive(Clone)]
enum WindowContext {
    Installing,
    Ready(Rc<WindowSet>),
    #[cfg(test)]
    Fixture(FixtureStores),
}

impl WindowSet {
    /// Shadows the parent while the secondary root constructs its stores.
    pub(crate) fn begin_secondary() {
        provide_context(WindowContext::Installing);
    }

    /// Installs a complete set on the current window root.
    pub(crate) fn provide(self) {
        provide_context(WindowContext::Ready(Rc::new(self)));
    }

    /// Resolves a live, fully constructed window.
    pub(crate) fn of(owner: Owner) -> Option<Self> {
        match owner.run(Self::lookup).0? {
            WindowContext::Ready(window) => Some(*window),
            _ => None,
        }
    }

    /// Resolves the current window while running under its owner.
    pub(crate) fn lookup() -> WindowLookup {
        WindowLookup(use_context::<WindowContext>())
    }
}

/// A per-call lookup, with an empty result for an absent or retired window.
pub(crate) struct WindowLookup(Option<WindowContext>);

impl WindowLookup {
    fn project<T: Copy + 'static>(self, select: impl FnOnce(&WindowSet) -> Option<T>) -> Option<T> {
        match self.0? {
            WindowContext::Installing => None,
            WindowContext::Ready(window) => select(&window),
            #[cfg(test)]
            WindowContext::Fixture(stores) => stores.get(),
        }
    }

    pub(crate) fn backup(self) -> Option<BackupStore> {
        self.project(|window| match window {
            WindowSet::Main(stores) => Some(stores.backup),
            WindowSet::Secondary(_) => None,
        })
    }

    pub(crate) fn cast(self) -> Option<CastStore> {
        self.project(|window| match window {
            WindowSet::Main(stores) => Some(stores.cast),
            WindowSet::Secondary(_) => None,
        })
    }

    pub(crate) fn channels_list(self) -> Option<ChannelsListStore> {
        self.project(|window| match window {
            WindowSet::Main(stores) => Some(stores.channels_list),
            WindowSet::Secondary(stores) => Some(stores.channels_list),
        })
    }

    pub(crate) fn chooser(self) -> Option<ChooserStore> {
        self.project(|window| match window {
            WindowSet::Main(stores) => Some(stores.chooser),
            WindowSet::Secondary(stores) => Some(stores.chooser),
        })
    }

    pub(crate) fn chrome(self) -> Option<ChromeStore> {
        self.project(|window| match window {
            WindowSet::Main(stores) => Some(stores.chrome),
            WindowSet::Secondary(stores) => Some(stores.chrome),
        })
    }

    pub(crate) fn custom_groups(self) -> Option<CustomGroupsStore> {
        self.project(|window| match window {
            WindowSet::Main(stores) => Some(stores.custom_groups),
            WindowSet::Secondary(_) => None,
        })
    }

    pub(crate) fn epg_sources(self) -> Option<EpgSourcesStore> {
        self.project(|window| match window {
            WindowSet::Main(stores) => Some(stores.epg_sources),
            WindowSet::Secondary(_) => None,
        })
    }

    pub(crate) fn external_player(self) -> Option<ExternalPlayerStore> {
        self.project(|window| match window {
            WindowSet::Main(stores) => Some(stores.external_player),
            WindowSet::Secondary(_) => None,
        })
    }

    pub(crate) fn favorites_editor(self) -> Option<FavoritesEditorStore> {
        self.project(|window| match window {
            WindowSet::Main(stores) => Some(stores.favorites_editor),
            WindowSet::Secondary(_) => None,
        })
    }

    pub(crate) fn guide(self) -> Option<GuideStore> {
        self.project(|window| match window {
            WindowSet::Main(stores) => Some(stores.guide),
            WindowSet::Secondary(stores) => Some(stores.guide),
        })
    }

    pub(crate) fn guide_assign(self) -> Option<GuideAssignStore> {
        self.project(|window| match window {
            WindowSet::Main(stores) => Some(stores.guide_assign),
            WindowSet::Secondary(_) => None,
        })
    }

    pub(crate) fn guide_inspect(self) -> Option<GuideInspectStore> {
        self.project(|window| match window {
            WindowSet::Main(stores) => Some(stores.guide_inspect),
            WindowSet::Secondary(_) => None,
        })
    }

    pub(crate) fn guide_repair(self) -> Option<GuideRepairStore> {
        self.project(|window| match window {
            WindowSet::Main(stores) => Some(stores.guide_repair),
            WindowSet::Secondary(_) => None,
        })
    }

    pub(crate) fn media(self) -> Option<MediaStore> {
        self.project(|window| match window {
            WindowSet::Main(stores) => Some(stores.media),
            WindowSet::Secondary(stores) => Some(stores.media),
        })
    }

    pub(crate) fn menu(self) -> Option<MenuStore> {
        self.project(|window| match window {
            WindowSet::Main(stores) => Some(stores.menu),
            WindowSet::Secondary(stores) => Some(stores.menu),
        })
    }

    pub(crate) fn multiview(self) -> Option<MultiviewStore> {
        self.project(|window| match window {
            WindowSet::Main(stores) => Some(stores.multiview),
            WindowSet::Secondary(_) => None,
        })
    }

    pub(crate) fn organization(self) -> Option<OrganizationStore> {
        self.project(|window| match window {
            WindowSet::Main(stores) => Some(stores.organization),
            WindowSet::Secondary(stores) => Some(stores.organization),
        })
    }

    pub(crate) fn panels(self) -> Option<PanelsStore> {
        self.project(|window| match window {
            WindowSet::Main(stores) => Some(stores.panels),
            WindowSet::Secondary(stores) => Some(stores.panels),
        })
    }

    pub(crate) fn parental(self) -> Option<ParentalStore> {
        self.project(|window| match window {
            WindowSet::Main(stores) => Some(stores.parental),
            WindowSet::Secondary(stores) => Some(stores.parental),
        })
    }

    pub(crate) fn pip(self) -> Option<PipStore> {
        self.project(|window| match window {
            WindowSet::Main(stores) => Some(stores.pip),
            WindowSet::Secondary(stores) => Some(stores.pip),
        })
    }

    pub(crate) fn play_bar(self) -> Option<PlayBarStore> {
        self.project(|window| match window {
            WindowSet::Main(stores) => Some(stores.play_bar),
            WindowSet::Secondary(stores) => Some(stores.play_bar),
        })
    }

    pub(crate) fn player(self) -> Option<PlayerStore> {
        self.project(|window| match window {
            WindowSet::Main(stores) => Some(stores.player),
            WindowSet::Secondary(stores) => Some(stores.player),
        })
    }

    pub(crate) fn player_windows(self) -> Option<PlayerWindowsStore> {
        self.project(|window| match window {
            WindowSet::Main(stores) => Some(stores.player_windows),
            WindowSet::Secondary(stores) => Some(stores.player_windows),
        })
    }

    pub(crate) fn playlists(self) -> Option<PlaylistsStore> {
        self.project(|window| match window {
            WindowSet::Main(stores) => Some(stores.playlists),
            WindowSet::Secondary(_) => None,
        })
    }

    pub(crate) fn rate_match(self) -> Option<RateMatchStore> {
        self.project(|window| match window {
            WindowSet::Main(stores) => Some(stores.rate_match),
            WindowSet::Secondary(_) => None,
        })
    }

    pub(crate) fn recordings(self) -> Option<RecordingsStore> {
        self.project(|window| match window {
            WindowSet::Main(stores) => Some(stores.recordings),
            WindowSet::Secondary(_) => None,
        })
    }

    pub(crate) fn remote_editor(self) -> Option<RemoteEditorStore> {
        self.project(|window| match window {
            WindowSet::Main(stores) => Some(stores.remote_editor),
            WindowSet::Secondary(_) => None,
        })
    }

    pub(crate) fn search(self) -> Option<SearchStore> {
        self.project(|window| match window {
            WindowSet::Main(stores) => Some(stores.search),
            WindowSet::Secondary(stores) => Some(stores.search),
        })
    }

    pub(crate) fn settings(self) -> Option<SettingsStore> {
        self.project(|window| match window {
            WindowSet::Main(stores) => Some(stores.settings),
            WindowSet::Secondary(_) => None,
        })
    }

    pub(crate) fn shared(self) -> Option<SharedStore> {
        self.project(|window| match window {
            WindowSet::Main(stores) => Some(stores.shared),
            WindowSet::Secondary(stores) => Some(stores.shared),
        })
    }

    pub(crate) fn updates(self) -> Option<UpdatesStore> {
        self.project(|window| match window {
            WindowSet::Main(stores) => Some(stores.updates),
            WindowSet::Secondary(_) => None,
        })
    }

    pub(crate) fn vod(self) -> Option<VodStore> {
        self.project(|window| match window {
            WindowSet::Main(stores) => Some(stores.vod),
            WindowSet::Secondary(_) => None,
        })
    }

    pub(crate) fn wizard(self) -> Option<WizardStore> {
        self.project(|window| match window {
            WindowSet::Main(stores) => Some(stores.wizard),
            WindowSet::Secondary(_) => None,
        })
    }
}

/// The stores a focused test explicitly provides. Its context shadows every
/// ancestor as a unit, including when the fixture contains no stores.
#[cfg(test)]
#[derive(Clone, Default)]
pub(crate) struct FixtureStores(Vec<Rc<dyn std::any::Any>>);

#[cfg(test)]
impl FixtureStores {
    pub(crate) fn with<T: Copy + 'static>(mut self, store: T) -> Self {
        self.0.push(Rc::new(store));
        self
    }

    pub(crate) fn provide(self) {
        provide_context(WindowContext::Fixture(self));
    }

    fn get<T: Copy + 'static>(&self) -> Option<T> {
        self.0
            .iter()
            .find_map(|store| store.downcast_ref::<T>().copied())
    }
}
