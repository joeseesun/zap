//! Picking a playlist file the app can read again (#551).
//!
//! Where a platform can keep access to a picked file (a desktop path, an
//! Android document with a persisted read grant), [`pick`] answers its
//! [`PickedOrigin`] and [`documents`] gives the runtime the
//! [`Documents`](iptv_runtime::documents::Documents) that copies it again
//! on refresh. Elsewhere [`available`] is false and the wizard keeps a
//! one-time copy of the picked file, as before.

#[cfg(not(target_family = "wasm"))]
use std::sync::Arc;

#[cfg(target_os = "android")]
mod android;

/// A picked playlist file: what to read it from again, and its display
/// name (never a path).
#[derive(Clone, Debug, PartialEq, Eq)]
#[allow(dead_code, reason = "wired into the wizard by the #551 fix")]
pub(crate) struct PickedOrigin {
    /// Desktop: an absolute path. Android: a `content://` document URI the
    /// app holds a persisted read grant for. Kept as a secret: it can name
    /// the user's folders.
    pub origin: String,
    /// The file's name, for the playlist's default name and the copy.
    pub name: String,
}

/// Whether this device can pick a playlist file and read it again later.
/// False on a TV without a real document picker, in browsers and on hosts
/// not wired yet.
#[allow(dead_code, reason = "wired into the wizard by the #551 fix")]
pub(crate) fn available() -> bool {
    #[cfg(target_os = "android")]
    return android::available();
    #[cfg(not(target_os = "android"))]
    false
}

/// Shows the platform's picker for one playlist file. `None`: cancelled,
/// or no picker here.
#[allow(dead_code, reason = "wired into the wizard by the #551 fix")]
pub(crate) async fn pick() -> Option<PickedOrigin> {
    #[cfg(target_os = "android")]
    return android::pick().await;
    #[cfg(not(target_os = "android"))]
    None
}

/// The runtime's access to picked files on this host, for
/// [`iptv_runtime::Ports::documents`].
#[cfg(not(target_family = "wasm"))]
pub(crate) fn documents() -> Option<Arc<dyn iptv_runtime::documents::Documents>> {
    #[cfg(target_os = "android")]
    return android::documents();
    #[cfg(not(target_os = "android"))]
    None
}
