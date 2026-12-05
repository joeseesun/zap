//! Read-only per-window playback facts published for other features.
//!
//! Each window (main and secondary) constructs its own [`PlaybackFacts`] bound
//! to its `player_surface`. Consumers read derived predicates here instead of
//! reaching into [`crate::PlaybackUi`] or duplicating `playing || on_demand`
//! checks.

use iptv_core::playback::PlaySource;
use nsh_core::prelude::*;

use crate::{Playback, PlaybackUi};

/// Read-only projection of one window's playback state.
#[derive(Clone, Copy)]
pub(crate) struct PlaybackFacts {
    surface: usize,
    playing: Signal<Option<usize>>,
    playback: Signal<Playback>,
    paused: Signal<bool>,
    stream_key: Signal<Option<String>>,
    main_key: Signal<Option<String>>,
    vod: Signal<Option<(iptv_core::vod::Playing, PlaySource)>>,
    recorded: Signal<Option<(iptv_core::recording::Job, PlaySource)>>,
    multiview_open: Signal<Option<crate::playback::multiview::State>>,
    pip: Signal<iptv_presentation::pip::Pip>,
}

impl PlaybackFacts {
    /// Builds read-only facts for one window's [`PlaybackUi`].
    pub(crate) fn of(playback: PlaybackUi) -> Self {
        Self {
            surface: playback.player_surface,
            playing: playback.playing,
            playback: playback.playback,
            paused: playback.paused,
            stream_key: playback.player.stream(playback.player_surface).key,
            main_key: playback.player.main().key,
            vod: playback.player.vod,
            recorded: playback.player.recorded,
            multiview_open: playback.multiview,
            pip: playback.pip,
        }
    }

    pub(crate) fn is_secondary_window(self) -> bool {
        self.surface != 0
    }

    pub(crate) fn playing_channel(self) -> Option<usize> {
        self.playing.get()
    }

    pub(crate) fn playing_channel_untracked(self) -> Option<usize> {
        self.playing.get_untracked()
    }

    pub(crate) fn is_playing_live_untracked(self, channel: usize) -> bool {
        self.playing.get_untracked() == Some(channel)
            && self.playback.get_untracked() == Playback::Live
    }

    pub(crate) fn is_paused(self) -> bool {
        self.paused.get()
    }

    pub(crate) fn stream_key(self) -> Option<String> {
        if self.surface == 0 && self.is_on_demand() {
            return None;
        }
        self.stream_key.get()
    }

    pub(crate) fn main_stream_key(self) -> Option<String> {
        self.main_key.get()
    }

    pub(crate) fn main_stream_key_untracked(self) -> Option<String> {
        self.main_key.get_untracked()
    }

    pub(crate) fn can_cast_live(self) -> bool {
        self.surface == 0
            && self
                .multiview_open
                .with(|m| !m.as_ref().is_some_and(|m| m.detour().is_none()))
            && self.pip.with(|p| !p.in_window())
            && self.playing.get().is_some()
            && self.playback.get() == Playback::Live
    }

    pub(crate) fn is_on_demand(self) -> bool {
        self.recorded.with(Option::is_some) || self.vod.with(Option::is_some)
    }

    pub(crate) fn is_on_demand_untracked(self) -> bool {
        self.recorded.with_untracked(Option::is_some) || self.vod.with_untracked(Option::is_some)
    }

    /// Whether this window has any active playback (live channel, replay, VOD, or recording).
    pub(crate) fn has_active_playback(self) -> bool {
        self.playing.get().is_some() || self.is_on_demand()
    }

    pub(crate) fn has_active_playback_untracked(self) -> bool {
        self.playing.get_untracked().is_some() || self.is_on_demand_untracked()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nsh_core::element::create_root;

    #[test]
    fn secondary_window_facts_are_isolated_from_main_surface() {
        let rt = nsh_core::element::Runtime::default();
        let _entered = rt.enter();
        let (owner, ()) = create_root(|| {
            let main = PlaybackFacts {
                surface: 0,
                playing: signal(Some(3)),
                playback: signal(Playback::Live),
                paused: signal(false),
                stream_key: signal(Some("ch-3".to_owned())),
                main_key: signal(Some("ch-3".to_owned())),
                vod: signal(None),
                recorded: signal(None),
                multiview_open: signal(None),
                pip: signal(Default::default()),
            };
            let aux = PlaybackFacts {
                surface: 1,
                playing: signal(Some(9)),
                playback: signal(Playback::Live),
                paused: signal(true),
                stream_key: signal(Some("ch-9".to_owned())),
                main_key: signal(Some("ch-3".to_owned())),
                vod: signal(None),
                recorded: signal(None),
                multiview_open: signal(None),
                pip: signal(Default::default()),
            };
            assert!(!main.is_secondary_window());
            assert!(aux.is_secondary_window());
            assert_eq!(main.playing_channel(), Some(3));
            assert_eq!(aux.playing_channel(), Some(9));
            assert!(main.can_cast_live());
            assert!(!aux.can_cast_live());
            assert!(!main.is_paused());
            assert!(aux.is_paused());
            assert_eq!(main.main_stream_key().as_deref(), Some("ch-3"));
            assert_eq!(main.main_stream_key_untracked().as_deref(), Some("ch-3"));
            assert!(main.has_active_playback());
            assert!(aux.has_active_playback());
        });
        owner.dispose();
    }

    #[test]
    fn can_cast_live_allows_multiview_detour_and_android_pip_but_blocks_grid_and_desktop_pip() {
        let rt = nsh_core::element::Runtime::default();
        let _entered = rt.enter();
        let (owner, ()) = create_root(|| {
            let multiview_open = signal(None);
            let pip = signal(iptv_presentation::pip::Pip::default());
            let facts = PlaybackFacts {
                surface: 0,
                playing: signal(Some(1)),
                playback: signal(Playback::Live),
                paused: signal(false),
                stream_key: signal(Some("ch-1".to_owned())),
                main_key: signal(Some("ch-1".to_owned())),
                vod: signal(None),
                recorded: signal(None),
                multiview_open,
                pip,
            };
            assert!(facts.can_cast_live());

            // Android / in-activity PiP (active, not separate window) still allows casting.
            pip.set(iptv_presentation::pip::Pip {
                active: true,
                separate: false,
                ..Default::default()
            });
            assert!(facts.can_cast_live());

            // Desktop separate PiP window blocks casting.
            pip.set(iptv_presentation::pip::Pip {
                active: true,
                separate: true,
                ..Default::default()
            });
            assert!(!facts.can_cast_live());
            pip.set(iptv_presentation::pip::Pip::default());
            assert!(facts.can_cast_live());

            // Open multiview grid blocks casting, while a full-screen detour tile allows it.
            let mut mv = crate::playback::multiview::State::open(
                1,
                iptv_presentation::multiview::Limits {
                    decoders: 4,
                    connections: None,
                },
            );
            multiview_open.set(Some(mv.clone()));
            assert!(!facts.can_cast_live());

            mv.tap(0, |_| false);
            let full = match mv.dialog() {
                Some(iptv_presentation::multiview::Dialog::Options { items, .. }) => items
                    .iter()
                    .position(|a| *a == iptv_presentation::multiview::TileAction::FullScreen),
                _ => None,
            }
            .expect("FullScreen tile option");
            assert_eq!(
                mv.choose(full),
                iptv_presentation::multiview::Outcome::FullScreen
            );
            assert!(mv.detour().is_some());
            multiview_open.set(Some(mv));
            assert!(facts.can_cast_live());
        });
        owner.dispose();
    }
}
