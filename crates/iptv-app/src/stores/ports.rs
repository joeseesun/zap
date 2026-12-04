//! Shared host/shell service ports defined once for all feature stores.
//!
//! Feature stores take only the shared ports they need alongside their narrow
//! runtime-area port. Live implementations live in `shell/ports/`.

use std::future::Future;
use std::pin::Pin;

pub(crate) type BoxFuture<T> = Pin<Box<dyn Future<Output = T>>>;

/// Spawns local async work bound to the app's UI task owner.
pub(crate) trait TaskPort {
    fn spawn(&self, task: BoxFuture<()>);
}

/// Shows a transient user-facing notice (toast).
pub(crate) trait NoticePort {
    fn notify(&self, message: &'static str);
}

/// Dismisses the on-screen keyboard / IME when text entry ends.
pub(crate) trait KeyboardPort {
    fn dismiss_keyboard(&self);
}
