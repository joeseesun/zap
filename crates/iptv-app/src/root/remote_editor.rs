//! Root wiring for [`RemoteEditorStore`].

use std::rc::Rc;

use iptv_runtime::Runtime;
use nsh_core::prelude::Owner;

use crate::shell::ports::remote_editor::LiveRemoteEditorPort;
use crate::stores::remote_editor::RemoteEditorStore;
use crate::stores::window::WindowStores;

/// Creates the main-window [`RemoteEditorStore`] with its live port.
pub(crate) fn build_remote_editor_store(rt: Rc<Runtime>) -> RemoteEditorStore {
    RemoteEditorStore::new(LiveRemoteEditorPort::new(rt))
}

/// Opens the remote bindings editor for `owner`.
pub(crate) fn open(owner: Owner) {
    if let Some(store) = WindowStores::of(owner).remote_editor {
        store.open();
    }
}
