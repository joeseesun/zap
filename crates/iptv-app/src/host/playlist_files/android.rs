//! Android: playlist files through the Storage Access Framework (#551).
//! Filled in by the Android half of the fix; until then file playlists
//! stay saved copies.

use super::PickedOrigin;
use std::sync::Arc;

pub(super) fn available() -> bool {
    false
}

pub(super) async fn pick() -> Option<PickedOrigin> {
    None
}

pub(super) fn documents() -> Option<Arc<dyn iptv_runtime::file_host::documents::Documents>> {
    None
}
