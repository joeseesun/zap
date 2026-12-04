//! Live runtime port for [`crate::stores::guide_assign::GuideAssignStore`].
//!
//! Holds the window's `Rc<Runtime>` explicitly (no ambient `runtime()` or
//! `schedule()` calls) and imports no feature pages.

use std::rc::Rc;

use iptv_runtime::Runtime;
use iptv_runtime::data::{assign, combined};
use iptv_runtime::model::SourceId;

use crate::kit::guide_source;
use crate::stores::guide_assign::{GuideAssignPort, LoadedGuideData, ResolvedChannel};
use crate::stores::ports::BoxFuture;

pub(crate) struct LiveGuideAssignPort(Rc<Runtime>);

impl LiveGuideAssignPort {
    pub(crate) fn new(runtime: Rc<Runtime>) -> Self {
        Self(runtime)
    }
}

impl GuideAssignPort for LiveGuideAssignPort {
    fn resolve_channel(&self, channel: usize) -> Option<ResolvedChannel> {
        let schedule = self.0.schedule();
        let (playlist, key) = schedule
            .channel_key(channel)
            .and_then(|key| combined::owner(&self.0, &key))?;
        Some(ResolvedChannel {
            playlist,
            key,
            name: schedule.channel_name(channel),
        })
    }

    fn load(&self, playlist: SourceId, key: String) -> BoxFuture<LoadedGuideData> {
        let rt = Rc::clone(&self.0);
        Box::pin(async move {
            let channels = assign::guide_channels(&rt, playlist).await;
            if channels.is_empty() {
                return LoadedGuideData {
                    channels,
                    feeds: Vec::new(),
                    current: assign::Current::default(),
                };
            }
            let feeds = rt
                .source_lines(playlist)
                .iter()
                .map(|line| (line.source.feed, guide_source::title(&line.source)))
                .collect();
            let current = assign::current(&rt, playlist, &key).await;
            LoadedGuideData {
                channels,
                feeds,
                current,
            }
        })
    }

    fn choose(
        &self,
        playlist: SourceId,
        key: String,
        choice: assign::Choice,
        on_done: Box<dyn FnOnce(assign::Applied)>,
    ) {
        assign::choose(&self.0, playlist, key, choice, on_done);
    }
}
