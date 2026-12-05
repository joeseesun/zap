//! Read-only per-window playback facts published for other features.
//!
//! Each window (main and secondary) constructs its own [`PlaybackFacts`] bound
//! to its `player_surface`. Consumers read derived predicates here instead of
//! reaching into [`crate::PlaybackUi`] or duplicating `playing || on_demand`
//! checks.

use iptv_core::playback::PlaySource;
use nsh_core::prelude::*;

use crate::PlaybackUi;

/// Read-only projection of one window's playback state.
#[derive(Clone, Copy)]
pub(crate) struct PlaybackFacts {
    surface: usize,
    playing: Signal<Option<usize>>,
    vod: Signal<Option<(iptv_core::vod::Playing, PlaySource)>>,
    recorded: Signal<Option<(iptv_core::recording::Job, PlaySource)>>,
}

impl PlaybackFacts {
    /// Builds read-only facts for one window's [`PlaybackUi`].
    pub(crate) fn of(playback: PlaybackUi) -> Self {
        Self {
            surface: playback.player_surface,
            playing: playback.playing,
            vod: playback.player.vod,
            recorded: playback.player.recorded,
        }
    }

    pub(crate) fn is_secondary_window(self) -> bool {
        self.surface != 0
    }

    pub(crate) fn playing_channel(self) -> Option<usize> {
        self.playing.get()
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
                vod: signal(None),
                recorded: signal(None),
            };
            let aux = PlaybackFacts {
                surface: 1,
                playing: signal(Some(9)),
                vod: signal(None),
                recorded: signal(None),
            };
            assert!(!main.is_secondary_window());
            assert!(aux.is_secondary_window());
            assert_eq!(main.playing_channel(), Some(3));
            assert_eq!(aux.playing_channel(), Some(9));
            assert!(main.has_active_playback());
            assert!(aux.has_active_playback());
        });
        owner.dispose();
    }
}
