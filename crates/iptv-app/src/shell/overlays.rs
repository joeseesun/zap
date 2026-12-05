//! Everything that opens above the guide and the video, in one list.
//!
//! Each screen keeps its own state and its own `is_open`; this module
//! wires [`Overlay`] to the live screens so code that asks "is something
//! open over the video?" asks one question instead of listing the screens
//! again (and forgetting the newest).
//!
//! The order of [`Overlay::ALL`] is the layers', topmost first
//! (`ui_layers` mounts them bottom to top). Key routing
//! (`input::context`) and Back (`go_back`) use that same topmost query.

use crate::Ui;
pub(crate) use crate::kit::overlay::Overlay;
use crate::stores::window::WindowStores;

impl Overlay {
    /// Whether it is open (a tracked read, like each screen's `is_open`).
    pub(crate) fn is_open(self, ui: Ui) -> bool {
        match self {
            Overlay::QuitConfirm => crate::shell::desktop::quit_confirm::is_open(ui.chrome),
            Overlay::Leave => crate::shell::chooser::is_open(ui.screens, true),
            Overlay::KeepPictureMode => crate::playback::rate_match::prompt_open(ui.playback),
            Overlay::StoreStartupFailure => ui.chrome.store_startup_failure.with(Option::is_some),
            Overlay::Parental => crate::stores::window::WindowStores::of(ui.owner)
                .parental
                .is_some_and(|store| store.is_open()),
            Overlay::CastPairing => crate::root::cast::pairing_open(ui.owner),
            Overlay::RestoreReview => crate::stores::window::WindowStores::of(ui.owner)
                .backup
                .is_some_and(|store| store.is_open()),
            Overlay::Wizard => WindowStores::of(ui.owner)
                .wizard
                .is_some_and(|store| store.is_open()),
            Overlay::Vod => crate::stores::window::WindowStores::of(ui.owner)
                .vod
                .is_some_and(|store| store.is_open()),
            Overlay::Recordings => WindowStores::of(ui.owner)
                .recordings
                .is_some_and(|store| store.is_open()),
            Overlay::GuideRepair => WindowStores::of(ui.owner)
                .guide_repair
                .is_some_and(|store| store.is_open()),
            Overlay::GuideInspection => WindowStores::of(ui.owner)
                .guide_inspect
                .is_some_and(|store| store.is_open()),
            Overlay::GuideSources => crate::stores::window::WindowStores::of(ui.owner)
                .epg_sources
                .is_some_and(|store| store.is_open()),
            Overlay::Organization => WindowStores::of(ui.owner)
                .organization
                .is_some_and(|store| store.is_open()),
            Overlay::CustomGroups => crate::stores::window::WindowStores::of(ui.owner)
                .custom_groups
                .is_some_and(|store| store.is_open()),
            Overlay::RemoteEditor => WindowStores::of(ui.owner)
                .remote_editor
                .is_some_and(|store| store.is_open()),
            Overlay::Playlists => WindowStores::of(ui.owner)
                .playlists
                .is_some_and(|store| store.is_open()),
            Overlay::GuideAssign => WindowStores::of(ui.owner)
                .guide_assign
                .is_some_and(|store| store.is_open()),
            Overlay::AppUpdateNotice => crate::root::updates::notice_open(ui.owner),
            Overlay::AppUpdate => crate::root::updates::overlay_open(ui.owner),
            Overlay::Settings => crate::screens::settings_view::is_open(ui.screens),
            Overlay::FavoritesEditor => WindowStores::of(ui.owner)
                .favorites_editor
                .is_some_and(|store| store.is_open()),
            Overlay::Chooser => crate::shell::chooser::is_open(ui.screens, false),
            Overlay::Description => ui.screens.description.with(Option::is_some),
            Overlay::PlaylistMenu => crate::shell::menu_view::playlist_popup_open(ui.screens),
            Overlay::Menu => {
                ui.screens.menu.with(Option::is_some)
                    && !crate::shell::menu_view::playlist_popup_open(ui.screens)
            }
            Overlay::Search => crate::root::search::is_open(ui.owner),
            Overlay::ChannelPicker => crate::playback::multiview_picker::is_open(ui.playback),
            Overlay::ChannelList => crate::screens::channels_view::is_open(ui.playback),
        }
    }

    /// Whether a higher UI layer currently covers this one's controls.
    /// This follows the existing paint order only; it changes neither the
    /// input owner nor any screen's state. Screen readers must not activate
    /// controls through a modal backdrop.
    pub(crate) fn accessibility_covered(self, ui: Ui) -> bool {
        Self::ALL
            .into_iter()
            .take_while(|overlay| *overlay != self)
            .any(|overlay| overlay.is_open(ui))
    }

    /// A persistent UI subtree is exposed only while open and unobscured.
    pub(crate) fn accessibility_hidden(self, ui: Ui) -> bool {
        !self.is_open(ui) || self.accessibility_covered(ui)
    }
}

impl Ui {
    /// The visually highest open overlay owns keys and Back.
    pub(crate) fn top_overlay(self) -> Option<Overlay> {
        Overlay::top(|overlay| overlay.is_open(self))
    }

    /// Whether an overlay that `is` holds for is open.
    pub(crate) fn overlay_open(self, is: impl Fn(Overlay) -> bool) -> bool {
        Overlay::ALL
            .into_iter()
            .any(|overlay| is(overlay) && overlay.is_open(self))
    }

    /// Whether anything at all is open above the guide and the video.
    pub(crate) fn any_overlay_open(self) -> bool {
        self.overlay_open(|_| true)
    }
}
