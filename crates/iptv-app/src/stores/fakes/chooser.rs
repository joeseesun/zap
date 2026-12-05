use std::rc::Rc;

use iptv_core::cast::Receiver;
use iptv_presentation::{i18n, player_options::PictureSize};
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

    fn channel_identity_json(&self, _key: &str) -> Option<String> {
        None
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
        picture_size: Rc::new(|_| PictureSize::default()),
        set_picture_size: Rc::new(|_, _| {}),
        stream_key: Rc::new(|| None),
        main_stream_key: Rc::new(|| None),
        tracks: Rc::new(Default::default),
        choose_track: Rc::new(|_, _| {}),
        sleep_minutes: Rc::new(|| None),
        set_sleep: Rc::new(|_| {}),
        audio_delay_ms: Rc::new(|| 0),
        set_audio_delay_ms: Rc::new(|_| {}),
        audible_volume: Rc::new(|| 50),
        set_volume: Rc::new(|_| {}),
        playing_channel: Rc::new(|| None),
        resume_after_cast: Rc::new(|_| {}),
        play_recent: Rc::new(|_| {}),
        guide_now: Rc::new(|| 0),
        channel_number: Rc::new(|_| 0),
        play_bar_label: Rc::new(|_| ""),
        play_bar_activate: Rc::new(|_, _| {}),
        play_bar_overflow: Rc::new(|_| Vec::new()),
        cast_state: Rc::new(|_| false),
        cast_action: Rc::new(|_| {}),
        touch_zap: Rc::new(|| {}),
    }
}
