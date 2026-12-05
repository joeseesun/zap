//! Read-only per-window guide facts published for other features.
//!
//! Covers only Shape 1 (pure reads of guide state). Committing an owed group
//! preview (`guide::lists::settle`) and moving focus on purpose
//! (`guide::lists::show_channel` / `show_resumed`) remain distinct commands.

use std::rc::Rc;

use iptv_presentation::guide::Focus;
use iptv_presentation::lists::ChannelList;
use nsh_core::prelude::*;

use crate::GuideUi;

/// Read-only projection of one window's guide state.
#[derive(Clone, Copy)]
pub(crate) struct GuideFacts {
    focus: Signal<Focus>,
    list: Signal<Rc<ChannelList>>,
}

impl GuideFacts {
    /// Builds read-only facts for one window's [`GuideUi`].
    pub(crate) fn of(guide: GuideUi) -> Self {
        Self {
            focus: guide.focus,
            list: guide.list,
        }
    }

    /// The guide's current minute (reactive).
    pub(crate) fn now_minute(self) -> i32 {
        self.focus.with(|f| f.now)
    }

    /// The guide's current minute (untracked).
    pub(crate) fn now_minute_untracked(self) -> i32 {
        self.focus.with_untracked(|f| f.now)
    }

    /// The displayed channel number for `channel` in the current list.
    pub(crate) fn channel_number(
        self,
        channel: usize,
        catalog: &dyn iptv_core::guide::Schedule,
    ) -> u32 {
        self.list.with(|l| l.number_of(channel, catalog))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nsh_core::element::create_root;

    #[test]
    fn guide_facts_tracks_focus_minute_changes() {
        let rt = nsh_core::element::Runtime::default();
        let _entered = rt.enter();
        let (owner, ()) = create_root(|| {
            let focus = signal(Focus::default());
            let list = signal(Rc::new(ChannelList::new(0, Vec::new())));
            let facts = GuideFacts { focus, list };
            let minute = computed(move || facts.now_minute());
            assert_eq!(minute.get(), 0);
            focus.update(|f| f.now = 90);
            assert_eq!(minute.get(), 90);
        });
        owner.dispose();
    }
}
