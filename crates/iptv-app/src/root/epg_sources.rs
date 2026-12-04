//! Cross-feature root operations for per-playlist guide sources.

use iptv_library::SourceId;

use crate::Ui;
use crate::stores::window::WindowStores;

pub(crate) fn open(ui: Ui, playlist: SourceId) {
    if let Some(store) = WindowStores::of(ui.owner).epg_sources {
        store.open(playlist);
    }
}
