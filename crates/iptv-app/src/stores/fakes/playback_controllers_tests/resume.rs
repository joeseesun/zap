//! Baseline pins for `playback/player/resume.rs`.

use std::task::{Context, Poll, Waker};

use iptv_library::{SourceId, StoredSource};
use iptv_providers::model::{M3uSourceConfig, Source, SourceConfig};
use iptv_providers::secret::SecretUrl;

use super::{record_effect, with_fixture};
use crate::playback::player::resume;
use crate::root::{self, player::PlayerCommand};

fn dummy_stored_source() -> StoredSource {
    StoredSource {
        id: SourceId(1),
        incarnation: "inc-1".to_owned(),
        source: Source {
            name: "Synthetic".to_owned(),
            config: SourceConfig::M3u(M3uSourceConfig {
                location: SecretUrl::new("http://127.0.0.1:8089/playlist.m3u"),
                user_agent: None,
                referrer: None,
                origin: None,
            }),
        },
        position: 0,
        created_at: 0,
        updated_at: 0,
    }
}

#[test]
fn resume_idle_queries_and_adopt_return_false_without_early_stream() {
    with_fixture(|fx| {
        let ui = fx.owner;
        let playing_trace = record_effect(ui, move || resume::playing(ui));
        let source_trace = record_effect(ui, move || resume::source(ui).is_some());
        assert_eq!(*playing_trace.borrow(), vec![false]);
        assert_eq!(*source_trace.borrow(), vec![false]);
        assert!(!resume::adopt(ui));

        // Mutating unrelated player signals does not re-run resume::playing or source.
        root::player::command(ui, PlayerCommand::SetPlaying(Some(0)));
        assert_eq!(playing_trace.borrow().len(), 1);
        assert_eq!(source_trace.borrow().len(), 1);

        fx.dispose();
    });
}

#[test]
fn resume_early_returns_false_immediately_when_already_playing() {
    with_fixture(|fx| {
        let ui = fx.owner;
        root::player::command(ui, PlayerCommand::SetPlaying(Some(0)));
        let stored = dummy_stored_source();

        // When a channel is already playing, resume::early short-circuits synchronously
        // to false without touching playback state or entering fullscreen.
        let mut fut = Box::pin(resume::early(ui, &stored));
        let poll = fut.as_mut().poll(&mut Context::from_waker(Waker::noop()));
        assert_eq!(poll, Poll::Ready(false));
        assert!(!resume::playing(ui));
        assert_eq!(resume::source(ui), None);

        fx.dispose();
    });
}
