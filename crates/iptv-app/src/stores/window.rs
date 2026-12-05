//! Typed feature-store contexts for the main window and player windows.

use std::rc::Rc;

use nsh_core::prelude::{Owner, provide_context, use_context};

use crate::playback::picker::Picker;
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
    pub(crate) picker: Picker,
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

/// The store set provided by a window's root.
#[derive(Clone)]
pub(crate) enum WindowSet {
    Main(Rc<MainStores>),
    Secondary(Rc<SecondaryStores>),
}

#[derive(Clone)]
pub(crate) enum WindowLookup {
    Installing,
    Ready(WindowSet),
    #[cfg(test)]
    Fixture(FixtureStores),
}

impl WindowSet {
    /// Shadows the parent while the secondary root constructs its stores.
    pub(crate) fn begin_secondary(owner: Owner) {
        owner.run(|| provide_context(WindowLookup::Installing));
    }

    /// Installs a complete set on the current window root.
    pub(crate) fn provide(self) {
        provide_context(WindowLookup::Ready(self));
    }

    /// Resolves a live, fully constructed window.
    pub(crate) fn of(owner: Owner) -> Option<Self> {
        match owner.run(Self::lookup) {
            WindowLookup::Ready(window) => Some(window),
            _ => None,
        }
    }

    /// Resolves the current window while running under its owner.
    pub(crate) fn lookup() -> WindowLookup {
        use_context().unwrap_or(WindowLookup::Installing)
    }
}

// The secondary layout and the projections share the same field list.
macro_rules! shared_stores {
    ($($field:ident: $ty:ty),+ $(,)?) => {
        pub(crate) struct SecondaryStores {
            $(pub(crate) $field: $ty,)+
            pub(crate) picker: Picker,
        }
        impl WindowLookup {
            $(pub(crate) fn $field(self) -> Option<$ty> {
                self.both(|main| main.$field, |secondary| secondary.$field)
            })+
        }
    };
}

impl WindowLookup {
    fn project<T: Clone + 'static>(
        self,
        select: impl FnOnce(&WindowSet) -> Option<T>,
    ) -> Option<T> {
        match self {
            WindowLookup::Installing => None,
            WindowLookup::Ready(window) => select(&window),
            #[cfg(test)]
            WindowLookup::Fixture(stores) => stores.get(),
        }
    }

    /// Select a handle available only in the main window.
    pub(crate) fn main<T: Clone + 'static>(
        self,
        select: impl FnOnce(&MainStores) -> T,
    ) -> Option<T> {
        self.project(|window| match window {
            WindowSet::Main(stores) => Some(select(stores)),
            WindowSet::Secondary(_) => None,
        })
    }

    /// Select a handle both kinds of window provide.
    pub(crate) fn both<T: Clone + 'static>(
        self,
        main: impl FnOnce(&MainStores) -> T,
        secondary: impl FnOnce(&SecondaryStores) -> T,
    ) -> Option<T> {
        self.project(|window| {
            Some(match window {
                WindowSet::Main(stores) => main(stores),
                WindowSet::Secondary(stores) => secondary(stores),
            })
        })
    }
}

shared_stores!(
    channels_list: ChannelsListStore,
    chooser: ChooserStore,
    chrome: ChromeStore,
    guide: GuideStore,
    media: MediaStore,
    menu: MenuStore,
    organization: OrganizationStore,
    panels: PanelsStore,
    parental: ParentalStore,
    pip: PipStore,
    play_bar: PlayBarStore,
    player: PlayerStore,
    player_windows: PlayerWindowsStore,
    search: SearchStore,
    shared: SharedStore,
);

/// The stores a focused test explicitly provides. Its context shadows every
/// ancestor as a unit, including when the fixture contains no stores.
#[cfg(test)]
#[derive(Clone, Default)]
pub(crate) struct FixtureStores(Vec<Rc<dyn std::any::Any>>);

#[cfg(test)]
impl FixtureStores {
    pub(crate) fn with<T: Clone + 'static>(mut self, store: T) -> Self {
        self.0.push(Rc::new(store));
        self
    }

    pub(crate) fn provide(self) {
        provide_context(WindowLookup::Fixture(self));
    }

    fn get<T: Clone + 'static>(&self) -> Option<T> {
        self.0
            .iter()
            .find_map(|store| store.downcast_ref::<T>().cloned())
    }
}
