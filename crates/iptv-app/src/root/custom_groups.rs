//! Cross-feature root operations for custom groups.

use iptv_library::SourceId;

use crate::Ui;
use crate::stores::window::WindowStores;

pub(crate) fn open(ui: Ui, source: SourceId) {
    if let Some(store) = WindowStores::of(ui.owner).custom_groups {
        store.open(source);
    }
}
