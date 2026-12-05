use std::rc::Rc;

use iptv_core::cast::Receiver;
use iptv_presentation::i18n;
use iptv_runtime::model::SourceId;

use crate::stores::{
    chooser::{ChooserHooks, ChooserPort, HistoryItem},
    ports::BoxFuture,
};

/// A chooser with a fixed language and no runtime, host, or provider I/O.
#[derive(Default)]
pub(crate) struct FakeChooserPort {
    pub(crate) history: Vec<HistoryItem>,
}

impl ChooserPort for FakeChooserPort {
    fn active_cast_receiver(&self) -> Option<Receiver> {
        None
    }

    fn find_channel(&self, key: &str) -> Option<usize> {
        self.history
            .iter()
            .find(|item| item.key == key)
            .map(|item| item.channel)
    }

    fn history_entries(
        &self,
        playing: Option<usize>,
        _now_minute: i32,
    ) -> (Vec<HistoryItem>, Option<usize>) {
        let current = self
            .history
            .iter()
            .position(|item| Some(item.channel) == playing);
        (self.history.clone(), current)
    }

    fn favorite_channel_of(&self, _key: &str) -> Option<usize> {
        None
    }

    fn remove_missing_favorites(&self, _keys: Vec<(SourceId, String)>) -> BoxFuture<()> {
        Box::pin(async {})
    }

    fn leave_app(&self) {}

    fn language(&self) -> &'static i18n::Language {
        i18n::resolve("en", None)
    }
}

/// Defaults for window callbacks. Tests can replace the callbacks they exercise.
pub(crate) fn hooks() -> ChooserHooks {
    ChooserHooks {
        main_stream_key: Rc::new(|| None),
        playing_channel: Rc::new(|| None),
        resume_after_cast: Rc::new(|_| {}),
        play_recent: Rc::new(|_| {}),
        guide_now: Rc::new(|| 0),
        channel_number: Rc::new(|_| 0),
        cast_state: Rc::new(|_| false),
        cast_action: Rc::new(|_| {}),
        touch_zap: Rc::new(|| {}),
    }
}

/// Open a generic presented choice without providing a playback controller to the fixture.
pub(crate) fn open(owner: nsh_core::prelude::Owner, key: &'static str) {
    use crate::stores::chooser::{
        PresentedEntries, PresentedFeed, PresentedHooks, PresentedInput, PresentedRow,
    };
    crate::root::chooser::open_presented(
        owner,
        key,
        PresentedHooks {
            entries: Rc::new(|input| match input {
                PresentedInput::Open => PresentedFeed::Rows(PresentedEntries {
                    rows: vec![Rc::new(PresentedRow {
                        key: "sample".into(),
                        label: Rc::new(|| "Sample".into()),
                        checked: None,
                        is_action: true,
                        touch_zap: false,
                        token: Rc::new(|| {}),
                    })],
                    checked: None,
                }),
                PresentedInput::Refresh(_) => PresentedFeed::Keep,
            }),
            initial_focus: Rc::new(|_| 0),
            title: Rc::new(|| "Sample"),
            pick: Rc::new(|token| token()),
        },
    );
}
