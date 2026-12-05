//! Root wiring for [`RemoteEditorStore`].

use std::rc::Rc;

use iptv_runtime::Runtime;

use crate::shell::ports::remote_editor::LiveRemoteEditorPort;
use crate::stores::remote_editor::RemoteEditorStore;

/// Creates the main-window [`RemoteEditorStore`] with its live port.
pub(crate) fn build_remote_editor_store(rt: Rc<Runtime>) -> RemoteEditorStore {
    RemoteEditorStore::new(LiveRemoteEditorPort::new(rt))
}
