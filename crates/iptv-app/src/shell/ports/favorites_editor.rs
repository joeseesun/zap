//! Live shell port for `FavoritesEditorStore`.

use std::collections::BTreeSet;
use std::rc::Rc;

use iptv_core::guide::GroupName;
use iptv_presentation::lists::{ChannelList, ListId};
use iptv_runtime::Runtime;

use crate::stores::favorites_editor::FavoritesEditorPort;

/// Live implementation of [`FavoritesEditorPort`] backed by an explicit [`Runtime`].
pub(crate) struct LiveFavoritesEditorPort {
    runtime: Rc<Runtime>,
}

impl LiveFavoritesEditorPort {
    pub(crate) fn new(runtime: Rc<Runtime>) -> Self {
        Self { runtime }
    }
}

impl FavoritesEditorPort for LiveFavoritesEditorPort {
    fn resolve_list(&self, list: &ListId) -> Option<usize> {
        let catalog = self.runtime.schedule();
        list.resolve(&*catalog)
    }

    fn build_channel_list(&self, group: usize) -> Rc<ChannelList> {
        let catalog = self.runtime.schedule();
        Rc::new(ChannelList::build(
            group,
            &*catalog,
            &self.runtime.favorite_channels(),
            &self.runtime.recent_channels(),
        ))
    }

    fn entry_name(&self, group: usize) -> GroupName {
        let catalog = self.runtime.schedule();
        iptv_presentation::lists::entry_name(group, &*catalog)
    }

    fn channel_name(&self, channel: usize) -> String {
        self.runtime.schedule().channel_name(channel)
    }

    fn edit_favorites(&self, change: &mut dyn FnMut(&mut BTreeSet<usize>)) {
        self.runtime.edit_favorites(change);
    }
}
