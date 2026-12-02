//! Short / long press detection from key down, auto-repeat and release.
//!
//! A key with no long binding in the current context acts immediately on
//! press (and again on each auto-repeat, so holding a direction scrolls).
//! A key with a long binding defers: it becomes `Long` once held for the
//! threshold — detected on an auto-repeat (Android remotes), by [`poll`]
//! (IR remotes that never repeat), or on release if the timer was delayed —
//! and `Short` on an earlier release, so the
//! short action never fires before or alongside the long one.
//!
//! [`poll`]: PressDetector::poll

use crate::RemoteKey;

/// Android's default long-press timeout (`ViewConfiguration`), in ms.
pub const DEFAULT_LONG_PRESS_MS: u64 = 400;

/// A key event's phase as the platform reports it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Down,
    /// An auto-repeat of a held key.
    Repeat,
    Up,
}

/// What a press amounted to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    Short,
    Long,
}

/// Monotonic timestamps supplied by the input source, kept strictly separate
/// from the app clock that drives timers and UI timeouts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SourceTime {
    /// When the physical press began (e.g. Android `KeyEvent.getDownTime()`).
    pub down_ms: u64,
    /// When this transition occurred (e.g. Android `KeyEvent.getEventTime()`).
    pub event_ms: u64,
}

#[derive(Clone, Copy, Debug)]
struct Held {
    key: RemoteKey,
    /// App clock (`now_ms`) when this press was received; drives timer deadlines.
    since_ms: u64,
    /// Source clock (`down_ms`) identifying this physical press, for matching
    /// subsequent repeats and the matching release.
    source_down_ms: Option<u64>,
    /// Source clock timestamp from which hold duration is measured (`down_ms`
    /// on a normal press, or the first repeat's `event_ms` when focus arrives
    /// mid-hold).
    source_start_ms: Option<u64>,
    /// Waiting to tell short from long (the key has a long binding).
    deferred: bool,
    long_fired: bool,
}

#[derive(Debug)]
pub struct PressDetector {
    threshold_ms: u64,
    held: Option<Held>,
}

impl PressDetector {
    pub fn new(threshold_ms: u64) -> Self {
        PressDetector {
            threshold_ms,
            held: None,
        }
    }

    pub fn threshold_ms(&self) -> u64 {
        self.threshold_ms
    }

    /// Feeds one key event at app time `now_ms`, without source timestamps.
    /// `has_long` says whether `key` has a long binding in the current context.
    /// Returns the press to act on, if any.
    pub fn feed(
        &mut self,
        key: RemoteKey,
        phase: Phase,
        now_ms: u64,
        has_long: bool,
    ) -> Option<(RemoteKey, Press)> {
        self.feed_timed(key, phase, now_ms, None, has_long)
    }

    /// Feeds one key event at app time `now_ms` with optional monotonic
    /// `source` timestamps.
    ///
    /// When both the initial press and a later `Repeat` or `Up` carry source
    /// timestamps, press duration is measured on the source clock
    /// (`event_ms - down_ms`), so delivery delay between `Down` and `Up` does
    /// not turn a short tap into a hold. App time `now_ms` still drives
    /// [`long_deadline_ms`](Self::long_deadline_ms) and serves as the fallback
    /// when `source` is `None`.
    pub fn feed_timed(
        &mut self,
        key: RemoteKey,
        phase: Phase,
        now_ms: u64,
        source: Option<SourceTime>,
        has_long: bool,
    ) -> Option<(RemoteKey, Press)> {
        match phase {
            Phase::Down => {
                // A new key ends whatever was held (a missed release).
                self.held = Some(Held {
                    key,
                    since_ms: now_ms,
                    source_down_ms: source.map(|s| s.down_ms),
                    source_start_ms: source.map(|s| s.down_ms),
                    deferred: has_long,
                    long_fired: false,
                });
                (!has_long).then_some((key, Press::Short))
            }
            Phase::Repeat => {
                let held = match self.held {
                    Some(h) if h.key == key => {
                        match (h.source_down_ms, source.map(|s| s.down_ms)) {
                            (Some(held_down), Some(incoming_down)) if incoming_down < held_down => {
                                return None;
                            }
                            (Some(held_down), Some(incoming_down)) if incoming_down > held_down => {
                                // Previous release was missed and a newer press's
                                // repeat arrived: replace the stale hold while
                                // keeping the newer press's real `down_ms`.
                                self.held = Some(Held {
                                    key,
                                    since_ms: now_ms,
                                    source_down_ms: Some(incoming_down),
                                    source_start_ms: source.map(|s| s.event_ms),
                                    deferred: has_long,
                                    long_fired: false,
                                });
                                return (!has_long).then_some((key, Press::Short));
                            }
                            _ => h,
                        }
                    }
                    // A repeat without its press (focus arrived mid-hold): keep
                    // the real `down_ms` for matching later repeats/release, and
                    // time the hold from this first observed event.
                    _ => {
                        self.held = Some(Held {
                            key,
                            since_ms: now_ms,
                            source_down_ms: source.map(|s| s.down_ms),
                            source_start_ms: source.map(|s| s.event_ms),
                            deferred: has_long,
                            long_fired: false,
                        });
                        return (!has_long).then_some((key, Press::Short));
                    }
                };
                if !held.deferred {
                    return Some((key, Press::Short));
                }
                let elapsed = elapsed_ms(held, now_ms, source);
                self.long_if_elapsed(elapsed)
            }
            Phase::Up => {
                if !self.matches_press(key, source.map(|s| s.down_ms)) {
                    return None;
                }
                let held = self.held.take()?;
                if !held.deferred || held.long_fired {
                    return None;
                }
                // A repeat can precede the threshold by a millisecond and the
                // release can arrive before a busy host runs its timer.
                let elapsed = elapsed_ms(held, now_ms, source);
                let press = if elapsed >= self.threshold_ms {
                    Press::Long
                } else {
                    Press::Short
                };
                Some((key, press))
            }
        }
    }

    /// Whether the currently held press is for `key` (and matches
    /// `source_down_ms` when both sides supply one).
    pub(crate) fn matches_press(&self, key: RemoteKey, source_down_ms: Option<u64>) -> bool {
        self.held
            .is_some_and(|h| h.key == key && down_matches(h.source_down_ms, source_down_ms))
    }

    /// Whether `source_down_ms` belongs to a newer press of the currently held
    /// `key` (indicating the previous press's release was missed).
    pub(crate) fn is_newer_press(&self, key: RemoteKey, source_down_ms: Option<u64>) -> bool {
        self.held.is_some_and(|h| {
            h.key == key
                && matches!(
                    (h.source_down_ms, source_down_ms),
                    (Some(held_down), Some(incoming_down)) if incoming_down > held_down
                )
        })
    }

    /// Cancels the held press if it matches `key` (and `source_down_ms` when
    /// both are present) without synthesizing a tap or hold. Returns whether a
    /// held press was cancelled.
    pub fn cancel_key(&mut self, key: RemoteKey, source_down_ms: Option<u64>) -> bool {
        if self.matches_press(key, source_down_ms) {
            self.held = None;
            true
        } else {
            false
        }
    }

    /// Cancels any held press without synthesizing a tap or hold.
    pub fn cancel(&mut self) {
        self.held = None;
    }

    /// Timer fallback: call periodically (or once at `since + threshold`)
    /// while a key is held; fires `Long` for remotes that never auto-repeat.
    pub fn poll(&mut self, now_ms: u64) -> Option<(RemoteKey, Press)> {
        let held = self.held?;
        self.long_if_elapsed(now_ms.saturating_sub(held.since_ms))
    }

    /// When the held key (if deferred and undecided) becomes long.
    /// Returns `None` if that deadline exceeds the `u64` timestamp range.
    pub fn long_deadline_ms(&self) -> Option<u64> {
        self.held
            .filter(|h| h.deferred && !h.long_fired)
            .and_then(|h| h.since_ms.checked_add(self.threshold_ms))
    }

    fn long_if_elapsed(&mut self, elapsed: u64) -> Option<(RemoteKey, Press)> {
        let held = self.held.as_mut()?;
        if held.deferred && !held.long_fired && elapsed >= self.threshold_ms {
            held.long_fired = true;
            return Some((held.key, Press::Long));
        }
        None
    }
}

fn down_matches(held: Option<u64>, incoming: Option<u64>) -> bool {
    match (held, incoming) {
        (Some(a), Some(b)) => a == b,
        _ => true,
    }
}

fn elapsed_ms(held: Held, now_ms: u64, source: Option<SourceTime>) -> u64 {
    match (held.source_start_ms, source) {
        (Some(start_ms), Some(src)) => src.event_ms.saturating_sub(start_ms),
        _ => now_ms.saturating_sub(held.since_ms),
    }
}

impl Default for PressDetector {
    fn default() -> Self {
        PressDetector::new(DEFAULT_LONG_PRESS_MS)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use RemoteKey::{Down, Left, Ok};

    #[test]
    fn keys_without_long_bindings_act_on_press_and_repeat() {
        let mut d = PressDetector::default();
        assert_eq!(
            d.feed(Down, Phase::Down, 0, false),
            Some((Down, Press::Short))
        );
        assert_eq!(
            d.feed(Down, Phase::Repeat, 450, false),
            Some((Down, Press::Short))
        );
        assert_eq!(
            d.feed(Down, Phase::Repeat, 500, false),
            Some((Down, Press::Short))
        );
        assert_eq!(d.feed(Down, Phase::Up, 520, false), None);
    }

    #[test]
    fn a_quick_tap_of_a_key_with_a_long_binding_is_short_on_release() {
        let mut d = PressDetector::default();
        assert_eq!(d.feed(Ok, Phase::Down, 0, true), None);
        assert_eq!(d.feed(Ok, Phase::Up, 120, true), Some((Ok, Press::Short)));
    }

    #[test]
    fn auto_repeat_past_the_threshold_is_long_once_and_never_short() {
        let mut d = PressDetector::default();
        assert_eq!(d.feed(Ok, Phase::Down, 0, true), None);
        assert_eq!(
            d.feed(Ok, Phase::Repeat, 300, true),
            None,
            "before the threshold"
        );
        assert_eq!(
            d.feed(Ok, Phase::Repeat, 420, true),
            Some((Ok, Press::Long))
        );
        assert_eq!(d.feed(Ok, Phase::Repeat, 470, true), None);
        assert_eq!(d.feed(Ok, Phase::Up, 900, true), None);
    }

    #[test]
    fn ir_remotes_without_repeats_go_long_by_poll() {
        let mut d = PressDetector::default();
        d.feed(Left, Phase::Down, 1_000, true);
        assert_eq!(d.long_deadline_ms(), Some(1_400));
        assert_eq!(d.poll(1_399), None);
        assert_eq!(d.poll(1_400), Some((Left, Press::Long)));
        assert_eq!(d.long_deadline_ms(), None);
        assert_eq!(d.feed(Left, Phase::Up, 2_000, true), None);
    }

    #[test]
    fn a_new_key_replaces_a_held_one_and_stray_releases_are_ignored() {
        let mut d = PressDetector::default();
        d.feed(Ok, Phase::Down, 0, true);
        assert_eq!(
            d.feed(Down, Phase::Down, 50, false),
            Some((Down, Press::Short))
        );
        assert_eq!(d.feed(Ok, Phase::Up, 60, true), None);
        assert_eq!(d.feed(Left, Phase::Up, 70, false), None);
    }

    #[test]
    fn an_overlapping_release_preserves_the_new_keys_short_press() {
        let mut d = PressDetector::default();
        assert_eq!(d.feed(Ok, Phase::Down, 0, true), None);
        assert_eq!(d.feed(Left, Phase::Down, 50, true), None);
        assert_eq!(d.feed(Ok, Phase::Up, 60, true), None);
        assert_eq!(d.feed(Down, Phase::Up, 70, false), None);
        assert_eq!(d.long_deadline_ms(), Some(450));
        assert_eq!(
            d.feed(Left, Phase::Up, 120, true),
            Some((Left, Press::Short))
        );
        assert_eq!(d.poll(450), None);
        assert_eq!(d.feed(Left, Phase::Up, 460, true), None);
    }

    #[test]
    fn an_overlapping_release_preserves_long_press_detection() {
        for phase in [None, Some(Phase::Repeat), Some(Phase::Up)] {
            let mut d = PressDetector::default();
            d.feed(Ok, Phase::Down, 0, true);
            d.feed(Left, Phase::Down, 50, true);
            assert_eq!(d.feed(Ok, Phase::Up, 60, true), None);
            assert_eq!(d.poll(449), None);
            let press = match phase {
                None => d.poll(450),
                Some(phase) => d.feed(Left, phase, 450, true),
            };
            assert_eq!(press, Some((Left, Press::Long)), "{phase:?}");
            assert_eq!(d.long_deadline_ms(), None);
            assert_eq!(d.poll(460), None);
            assert_eq!(d.feed(Left, Phase::Up, 470, true), None);
        }
    }

    #[test]
    fn long_deadlines_handle_the_timestamp_limit() {
        for (threshold, since, deadline) in [
            (u64::MAX, 1, None),
            (400, u64::MAX - 399, None),
            (u64::MAX, 0, Some(u64::MAX)),
            (400, u64::MAX - 400, Some(u64::MAX)),
            (0, u64::MAX, Some(u64::MAX)),
        ] {
            let mut d = PressDetector::new(threshold);
            assert_eq!(d.long_deadline_ms(), None);
            assert_eq!(d.feed(Ok, Phase::Down, since, true), None);
            assert_eq!(d.long_deadline_ms(), deadline);
            if deadline.is_some() {
                assert_eq!(d.poll(u64::MAX), Some((Ok, Press::Long)));
                assert_eq!(d.feed(Ok, Phase::Up, u64::MAX, true), None);
            } else {
                assert_eq!(d.poll(u64::MAX), None);
                assert_eq!(
                    d.feed(Ok, Phase::Up, u64::MAX, true),
                    Some((Ok, Press::Short))
                );
            }
            assert_eq!(d.long_deadline_ms(), None);
        }
    }

    #[test]
    fn a_repeat_without_its_press_starts_a_hold() {
        let mut d = PressDetector::default();
        assert_eq!(
            d.feed(Down, Phase::Repeat, 10, false),
            Some((Down, Press::Short))
        );
        assert_eq!(d.feed(Ok, Phase::Repeat, 20, true), None);
        assert_eq!(d.poll(420), Some((Ok, Press::Long)));
    }

    #[test]
    fn source_timestamps_classify_a_late_1ms_tap_as_short() {
        let mut d = PressDetector::new(400);
        // Down arrives at app t=1000, source down=500, event=500.
        assert_eq!(
            d.feed_timed(
                Ok,
                Phase::Down,
                1_000,
                Some(SourceTime {
                    down_ms: 500,
                    event_ms: 500,
                }),
                true,
            ),
            None
        );
        // App clock drives the timer deadline, separate from source clock.
        assert_eq!(d.long_deadline_ms(), Some(1_400));
        // Up arrives 406 ms late on the app clock, but source timestamps are 1 ms apart.
        assert_eq!(
            d.feed_timed(
                Ok,
                Phase::Up,
                1_406,
                Some(SourceTime {
                    down_ms: 500,
                    event_ms: 501,
                }),
                true,
            ),
            Some((Ok, Press::Short))
        );
        assert_eq!(d.long_deadline_ms(), None);
        assert_eq!(d.poll(2_000), None);
    }

    #[test]
    fn repeat_uses_source_timestamps_near_non_default_threshold() {
        let mut d = PressDetector::new(600);
        assert_eq!(
            d.feed_timed(
                Ok,
                Phase::Down,
                1_000,
                Some(SourceTime {
                    down_ms: 500,
                    event_ms: 500,
                }),
                true,
            ),
            None
        );
        // App clock is past 600 ms (1650), but source repeat is at 599 ms -> not long yet.
        assert_eq!(
            d.feed_timed(
                Ok,
                Phase::Repeat,
                1_650,
                Some(SourceTime {
                    down_ms: 500,
                    event_ms: 1_099,
                }),
                true,
            ),
            None
        );
        // Source repeat at 600 ms -> Long!
        assert_eq!(
            d.feed_timed(
                Ok,
                Phase::Repeat,
                1_660,
                Some(SourceTime {
                    down_ms: 500,
                    event_ms: 1_100,
                }),
                true,
            ),
            Some((Ok, Press::Long))
        );
        // Release afterwards does nothing.
        assert_eq!(
            d.feed_timed(
                Ok,
                Phase::Up,
                1_700,
                Some(SourceTime {
                    down_ms: 500,
                    event_ms: 1_150,
                }),
                true,
            ),
            None
        );
    }

    #[test]
    fn cancelled_release_invalidates_hold_and_allows_a_new_press() {
        let mut d = PressDetector::new(400);
        assert_eq!(
            d.feed_timed(
                Ok,
                Phase::Down,
                1_000,
                Some(SourceTime {
                    down_ms: 500,
                    event_ms: 500,
                }),
                true,
            ),
            None
        );
        // Cancelled release clears the hold without synthesizing a tap.
        assert!(d.cancel_key(Ok, Some(500)));
        assert_eq!(d.long_deadline_ms(), None);
        assert_eq!(d.poll(1_500), None);
        // A new press of the same key works normally.
        assert_eq!(
            d.feed_timed(
                Ok,
                Phase::Down,
                1_600,
                Some(SourceTime {
                    down_ms: 1_100,
                    event_ms: 1_100,
                }),
                true,
            ),
            None
        );
        // A stale cancel or stale release from the earlier press does not affect the new press.
        assert!(!d.cancel_key(Ok, Some(500)));
        assert_eq!(
            d.feed_timed(
                Ok,
                Phase::Up,
                1_650,
                Some(SourceTime {
                    down_ms: 500,
                    event_ms: 501,
                }),
                true,
            ),
            None
        );
        assert_eq!(
            d.feed_timed(
                Ok,
                Phase::Up,
                1_700,
                Some(SourceTime {
                    down_ms: 1_100,
                    event_ms: 1_150,
                }),
                true,
            ),
            Some((Ok, Press::Short))
        );
    }

    #[test]
    fn mid_hold_repeat_keeps_real_down_time_for_matching_and_release() {
        let mut d = PressDetector::default();
        // Focus arrived mid-hold: physical down was at 1000 ms, first repeat seen at 1500 ms.
        assert_eq!(
            d.feed_timed(
                Ok,
                Phase::Repeat,
                100,
                Some(SourceTime {
                    down_ms: 1_000,
                    event_ms: 1_500,
                }),
                true,
            ),
            None
        );
        // Subsequent repeat 450 ms after first observed event carries the real down_ms=1000
        // and commits Long once.
        assert_eq!(
            d.feed_timed(
                Ok,
                Phase::Repeat,
                550,
                Some(SourceTime {
                    down_ms: 1_000,
                    event_ms: 1_950,
                }),
                true,
            ),
            Some((Ok, Press::Long))
        );
        // Release with down_ms=1000 must match and clear the held state (not stay stuck).
        assert_eq!(
            d.feed_timed(
                Ok,
                Phase::Up,
                600,
                Some(SourceTime {
                    down_ms: 1_000,
                    event_ms: 2_000,
                }),
                true,
            ),
            None
        );
        assert_eq!(d.long_deadline_ms(), None);

        // Early release 100 ms after a mid-hold repeat must fire Short (timed from first seen
        // event, not physical down) and clear the held state.
        assert_eq!(
            d.feed_timed(
                Ok,
                Phase::Repeat,
                1_000,
                Some(SourceTime {
                    down_ms: 3_000,
                    event_ms: 3_500,
                }),
                true,
            ),
            None
        );
        assert_eq!(
            d.feed_timed(
                Ok,
                Phase::Up,
                1_100,
                Some(SourceTime {
                    down_ms: 3_000,
                    event_ms: 3_600,
                }),
                true,
            ),
            Some((Ok, Press::Short))
        );
        assert_eq!(d.long_deadline_ms(), None);

        // If a previous release was missed and a newer press arrives only as a
        // repeat, the newer press replaces the stale hold; an older repeat is
        // still ignored.
        assert_eq!(
            d.feed_timed(
                Ok,
                Phase::Down,
                2_000,
                Some(SourceTime {
                    down_ms: 5_000,
                    event_ms: 5_000,
                }),
                true,
            ),
            None
        );
        assert_eq!(
            d.feed_timed(
                Ok,
                Phase::Repeat,
                2_100,
                Some(SourceTime {
                    down_ms: 6_000,
                    event_ms: 6_500,
                }),
                true,
            ),
            None
        );
        // Stale repeat from down_ms=5000 is ignored.
        assert_eq!(
            d.feed_timed(
                Ok,
                Phase::Repeat,
                2_150,
                Some(SourceTime {
                    down_ms: 5_000,
                    event_ms: 6_600,
                }),
                true,
            ),
            None
        );
        // Release for down_ms=6000 matches and clears the held state.
        assert_eq!(
            d.feed_timed(
                Ok,
                Phase::Up,
                2_200,
                Some(SourceTime {
                    down_ms: 6_000,
                    event_ms: 6_600,
                }),
                true,
            ),
            Some((Ok, Press::Short))
        );
        assert_eq!(d.long_deadline_ms(), None);
    }
}
