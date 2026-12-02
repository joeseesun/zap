//! Presses tied to the surface they began on.
//!
//! A key with a long binding waits before it acts ([`PressDetector`]). If
//! the surface that owns input changes while it waits (a tap plays a channel
//! full screen, a prompt opens, a timer takes the guide to full screen, the
//! info card gives way to the control strip), the press is dropped: neither
//! its long nor its short action runs on a surface the viewer did not press
//! it on. Keys that act at once (no long binding) act on the surface of the
//! moment, so a held arrow keeps scrolling whatever opens.
//!
//! The surface is the caller's: by default the keymap's [`Context`], or any
//! finer identity of what owns input (two surfaces can share a context).

use std::fmt::Debug;

use crate::{Context, Phase, Press, PressDetector, RemoteKey, SourceTime};

/// What a key event amounts to, on surfaces of type `S`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision<S = Context> {
    /// Act on `press` of `key` on surface `context`.
    Act {
        key: RemoteKey,
        press: Press,
        context: S,
    },
    /// A waiting press resolved after its surface changed: nothing acts.
    Dropped {
        key: RemoteKey,
        press: Press,
        began: S,
        now: S,
    },
}

/// A [`PressDetector`] that remembers where a waiting press began.
#[derive(Debug)]
pub struct HeldPresses<S = Context> {
    detector: PressDetector,
    /// The held key and, while it waits, the surface it went down on.
    held: Option<(RemoteKey, Option<S>)>,
    /// Keys with a long binding that another key's press replaced while
    /// they were held: their repeats start nothing until their release or
    /// a fresh press.
    displaced: Vec<RemoteKey>,
    /// Incremented whenever the active press changes, resolves, or is cancelled,
    /// so timers armed for an earlier press cannot fire against a later one.
    generation: u64,
}

impl<S: Copy + PartialEq + Debug> HeldPresses<S> {
    pub fn new(threshold_ms: u64) -> Self {
        HeldPresses {
            detector: PressDetector::new(threshold_ms),
            held: None,
            displaced: Vec::new(),
            generation: 0,
        }
    }

    pub fn threshold_ms(&self) -> u64 {
        self.detector.threshold_ms()
    }

    /// Monotonic token for the current press state: changes whenever a new
    /// press starts, resolves, or is cancelled.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// When the waiting press becomes long ([`PressDetector::long_deadline_ms`]).
    pub fn long_deadline_ms(&self) -> Option<u64> {
        self.detector.long_deadline_ms()
    }

    /// The key held now, if any (waiting or already decided).
    pub fn held_key(&self) -> Option<RemoteKey> {
        self.held.map(|(key, _)| key)
    }

    /// Forgets whatever is held: no tap, hold or timer follows from it
    /// (a prompt took the keys, or the window lost focus). A displaced key
    /// stays displaced.
    pub fn cancel(&mut self) {
        self.detector.cancel();
        self.held = None;
        self.generation = self.generation.wrapping_add(1);
    }

    /// Cancels a matching held press (e.g. Android `FLAG_CANCELED`) without
    /// synthesizing a tap or hold, and invalidates its timer. Returns whether
    /// the active press was cancelled.
    pub fn cancel_key(&mut self, key: RemoteKey, source_down_ms: Option<u64>) -> bool {
        self.displaced.retain(|k| *k != key);
        if self.detector.cancel_key(key, source_down_ms) {
            self.held = None;
            self.generation = self.generation.wrapping_add(1);
            true
        } else {
            false
        }
    }

    /// Feeds one key event at app time `now_ms` on surface `context`; `has_long`:
    /// `key` has a long binding there.
    pub fn feed(
        &mut self,
        context: S,
        key: RemoteKey,
        phase: Phase,
        now_ms: u64,
        has_long: bool,
    ) -> Option<Decision<S>> {
        self.feed_timed(context, key, phase, now_ms, None, has_long)
    }

    /// Feeds one key event at app time `now_ms` with optional monotonic
    /// `source` timestamps on surface `context`.
    pub fn feed_timed(
        &mut self,
        context: S,
        key: RemoteKey,
        phase: Phase,
        now_ms: u64,
        source: Option<SourceTime>,
        has_long: bool,
    ) -> Option<Decision<S>> {
        let began = match phase {
            Phase::Down => {
                self.displaced.retain(|k| *k != key);
                self.generation = self.generation.wrapping_add(1);
                self.start(key, context, has_long)
            }
            Phase::Repeat => match self.held {
                Some((held, began)) if held == key => {
                    let down_ms = source.map(|s| s.down_ms);
                    if self.detector.matches_press(key, down_ms) {
                        began
                    } else if self.detector.is_newer_press(key, down_ms) {
                        // Previous release was missed and a newer press arrived
                        // only as a repeat: start a fresh hold and bump the
                        // generation so any timer for the stale press is ignored.
                        self.generation = self.generation.wrapping_add(1);
                        self.start(key, context, has_long)
                    } else {
                        return None;
                    }
                }
                _ if self.displaced.contains(&key) => return None,
                // A repeat whose press was never seen (focus arrived
                // mid-hold) starts a hold, as the detector does.
                _ => {
                    self.generation = self.generation.wrapping_add(1);
                    self.start(key, context, has_long)
                }
            },
            Phase::Up => match self.held {
                Some((held, began))
                    if held == key
                        && self.detector.matches_press(key, source.map(|s| s.down_ms)) =>
                {
                    self.held = None;
                    self.generation = self.generation.wrapping_add(1);
                    began
                }
                // The release of a newer press of the held key whose down
                // and repeats never came: the held press's own release was
                // missed, so it ended too. Neither acts, and its timer is
                // void.
                Some((held, _))
                    if held == key
                        && self.detector.is_newer_press(key, source.map(|s| s.down_ms)) =>
                {
                    self.cancel();
                    return None;
                }
                _ => {
                    self.displaced.retain(|k| *k != key);
                    None
                }
            },
        };
        let (key, press) = self
            .detector
            .feed_timed(key, phase, now_ms, source, has_long)?;
        Some(decide(key, press, began, context))
    }

    /// The long-press timer ([`PressDetector::poll`]), on surface `context`.
    pub fn poll(&mut self, context: S, now_ms: u64) -> Option<Decision<S>> {
        let (key, press) = self.detector.poll(now_ms)?;
        self.generation = self.generation.wrapping_add(1);
        let began = self.held.and_then(|(_, began)| began);
        Some(decide(key, press, began, context))
    }

    fn start(&mut self, key: RemoteKey, context: S, has_long: bool) -> Option<S> {
        // A waiting (or decided) press another key replaces: its repeats
        // must not start a new press where it did not go down.
        if let Some((held, Some(_))) = self.held
            && held != key
            && !self.displaced.contains(&held)
        {
            self.displaced.push(held);
        }
        let began = has_long.then_some(context);
        self.held = Some((key, began));
        began
    }
}

impl<S: Copy + PartialEq + Debug> Default for HeldPresses<S> {
    fn default() -> Self {
        HeldPresses::new(crate::DEFAULT_LONG_PRESS_MS)
    }
}

fn decide<S: PartialEq>(key: RemoteKey, press: Press, began: Option<S>, now: S) -> Decision<S> {
    match began {
        Some(began) if began != now => Decision::Dropped {
            key,
            press,
            began,
            now,
        },
        _ => Decision::Act {
            key,
            press,
            context: now,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Keymap;
    use Context::{Controls, Guide, Menu, Player};
    use RemoteKey::{Down, Ok};

    fn act(key: RemoteKey, press: Press, context: Context) -> Option<Decision> {
        Some(Decision::Act {
            key,
            press,
            context,
        })
    }

    /// Feeds `key` as the app does: `has_long` from the keymap in `context`.
    fn feed(
        h: &mut HeldPresses,
        keys: &Keymap,
        context: Context,
        key: RemoteKey,
        phase: Phase,
        at: u64,
    ) -> Option<Decision> {
        h.feed(context, key, phase, at, keys.has_long(context, key))
    }

    #[test]
    fn long_ok_fires_once_through_repeats_and_its_release_does_nothing() {
        let keys = Keymap::defaults();
        let mut h = HeldPresses::new(400);
        assert_eq!(feed(&mut h, &keys, Player, Ok, Phase::Down, 0), None);
        for at in [50, 100, 150, 200, 250, 300, 350] {
            assert_eq!(feed(&mut h, &keys, Player, Ok, Phase::Repeat, at), None);
        }
        assert_eq!(
            feed(&mut h, &keys, Player, Ok, Phase::Repeat, 400),
            act(Ok, Press::Long, Player)
        );
        // The long action opened the controls: later repeats and the
        // release, now on Controls, act on nothing there.
        for at in [450, 500, 550] {
            assert_eq!(feed(&mut h, &keys, Controls, Ok, Phase::Repeat, at), None);
        }
        assert_eq!(feed(&mut h, &keys, Controls, Ok, Phase::Up, 600), None);
        assert_eq!(h.poll(Controls, 1_000), None);
    }

    #[test]
    fn rapid_taps_each_act_once_on_release() {
        let keys = Keymap::defaults();
        let mut h = HeldPresses::new(400);
        for tap in 0..5u64 {
            let at = tap * 120;
            assert_eq!(feed(&mut h, &keys, Player, Ok, Phase::Down, at), None);
            assert_eq!(
                feed(&mut h, &keys, Player, Ok, Phase::Up, at + 60),
                act(Ok, Press::Short, Player),
                "tap {tap}"
            );
            assert_eq!(h.poll(Player, at + 400), None, "no late long");
        }
        // Keys without a long binding act on press and on each repeat.
        assert_eq!(
            feed(&mut h, &keys, Player, Down, Phase::Down, 1_000),
            act(Down, Press::Short, Player)
        );
        assert_eq!(
            feed(&mut h, &keys, Player, Down, Phase::Repeat, 1_050),
            act(Down, Press::Short, Player)
        );
        assert_eq!(feed(&mut h, &keys, Player, Down, Phase::Up, 1_100), None);
    }

    #[test]
    fn a_surface_change_during_the_hold_drops_the_waiting_press() {
        let keys = Keymap::defaults();
        // OK held in the guide (Long OK: its menu); a tap plays a channel
        // full screen before the press resolves.
        for resolve in ["timer", "repeat", "short release", "late release"] {
            let mut h = HeldPresses::new(400);
            assert_eq!(feed(&mut h, &keys, Guide, Ok, Phase::Down, 0), None);
            let decision = match resolve {
                "timer" => h.poll(Player, 400),
                "repeat" => feed(&mut h, &keys, Player, Ok, Phase::Repeat, 400),
                "short release" => feed(&mut h, &keys, Player, Ok, Phase::Up, 200),
                _ => feed(&mut h, &keys, Player, Ok, Phase::Up, 450),
            };
            let press = if resolve == "short release" {
                Press::Short
            } else {
                Press::Long
            };
            assert_eq!(
                decision,
                Some(Decision::Dropped {
                    key: Ok,
                    press,
                    began: Guide,
                    now: Player
                }),
                "{resolve}"
            );
            // Nothing follows: no short on release, no second long.
            assert_eq!(feed(&mut h, &keys, Player, Ok, Phase::Up, 700), None);
            assert_eq!(h.poll(Player, 800), None);
        }
    }

    #[test]
    fn a_surface_that_comes_back_before_the_press_resolves_keeps_it() {
        let keys = Keymap::defaults();
        let mut h = HeldPresses::new(400);
        assert_eq!(feed(&mut h, &keys, Guide, Ok, Phase::Down, 0), None);
        // A menu opened and closed again mid-hold.
        assert_eq!(feed(&mut h, &keys, Menu, Ok, Phase::Repeat, 200), None);
        assert_eq!(h.poll(Guide, 400), act(Ok, Press::Long, Guide));
        assert_eq!(feed(&mut h, &keys, Guide, Ok, Phase::Up, 500), None);
    }

    #[test]
    fn a_new_press_takes_its_own_surface() {
        let keys = Keymap::defaults();
        let mut h = HeldPresses::new(400);
        assert_eq!(feed(&mut h, &keys, Guide, Ok, Phase::Down, 0), None);
        // A missed release: the next press starts afresh on Player.
        assert_eq!(feed(&mut h, &keys, Player, Ok, Phase::Down, 100), None);
        assert_eq!(
            feed(&mut h, &keys, Player, Ok, Phase::Up, 150),
            act(Ok, Press::Short, Player)
        );
        // A repeat whose press went elsewhere (focus arrived mid-hold).
        assert_eq!(feed(&mut h, &keys, Player, Ok, Phase::Repeat, 200), None);
        assert_eq!(h.poll(Player, 600), act(Ok, Press::Long, Player));
        // A stray release of another key changes nothing.
        assert_eq!(feed(&mut h, &keys, Player, Down, Phase::Up, 650), None);
        assert_eq!(feed(&mut h, &keys, Player, Ok, Phase::Up, 700), None);
    }

    #[test]
    fn a_displaced_press_does_not_restart_from_its_repeats() {
        let keys = Keymap::defaults();
        let mut h = HeldPresses::new(400);
        // OK held on the controls; Menu goes down over it (the bar hides).
        assert_eq!(feed(&mut h, &keys, Controls, Ok, Phase::Down, 0), None);
        assert_eq!(feed(&mut h, &keys, Controls, Ok, Phase::Repeat, 50), None);
        assert!(feed(&mut h, &keys, Controls, RemoteKey::Menu, Phase::Down, 100).is_some());
        assert_eq!(
            feed(&mut h, &keys, Player, RemoteKey::Menu, Phase::Up, 150),
            None
        );
        // OK's repeats and release on the video start and decide nothing.
        for at in [200, 250, 600, 700] {
            assert_eq!(feed(&mut h, &keys, Player, Ok, Phase::Repeat, at), None);
        }
        assert_eq!(h.poll(Player, 1_000), None);
        assert_eq!(feed(&mut h, &keys, Player, Ok, Phase::Up, 750), None);
        // Released, OK presses afresh as usual.
        assert_eq!(feed(&mut h, &keys, Player, Ok, Phase::Down, 800), None);
        assert_eq!(
            feed(&mut h, &keys, Player, Ok, Phase::Up, 850),
            act(Ok, Press::Short, Player)
        );
        // A repeat of a key whose press was never seen displaces too.
        assert_eq!(feed(&mut h, &keys, Player, Ok, Phase::Down, 860), None);
        assert!(feed(&mut h, &keys, Player, Down, Phase::Repeat, 870).is_some());
        assert_eq!(feed(&mut h, &keys, Player, Ok, Phase::Repeat, 880), None);
        assert_eq!(feed(&mut h, &keys, Player, Ok, Phase::Up, 890), None);
        // A fresh Down of a displaced key also ends its displacement.
        assert_eq!(feed(&mut h, &keys, Player, Ok, Phase::Down, 900), None);
        assert!(feed(&mut h, &keys, Player, Down, Phase::Down, 950).is_some());
        assert_eq!(feed(&mut h, &keys, Player, Ok, Phase::Down, 1_000), None);
        assert_eq!(h.poll(Player, 1_400), act(Ok, Press::Long, Player));
    }

    #[test]
    fn cancel_forgets_the_held_press_and_its_timer() {
        let keys = Keymap::defaults();
        let mut h = HeldPresses::new(400);
        assert_eq!(feed(&mut h, &keys, Guide, Ok, Phase::Down, 0), None);
        // A prompt took the keys: its release and the timer do nothing.
        assert_eq!(h.held_key(), Some(Ok));
        h.cancel();
        assert_eq!(h.held_key(), None);
        assert_eq!(h.long_deadline_ms(), None);
        assert_eq!(h.poll(Guide, 400), None);
        assert_eq!(feed(&mut h, &keys, Guide, Ok, Phase::Up, 450), None);
        assert_eq!(h.threshold_ms(), 400);
    }

    #[test]
    fn a_finer_surface_tells_apart_owners_that_share_a_context() {
        // The info card and the control strip are both `Controls`.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        enum Owner {
            Card,
            Strip,
        }
        let mut h = HeldPresses::<(Context, Owner)>::new(400);
        assert_eq!(
            h.feed((Controls, Owner::Card), Ok, Phase::Down, 0, true),
            None
        );
        assert_eq!(
            h.feed((Controls, Owner::Strip), Ok, Phase::Up, 100, true),
            Some(Decision::Dropped {
                key: Ok,
                press: Press::Short,
                began: (Controls, Owner::Card),
                now: (Controls, Owner::Strip),
            })
        );
    }

    #[test]
    fn timed_cancel_and_generation_invalidate_pending_timers() {
        let keys = Keymap::defaults();
        let mut h = HeldPresses::new(400);
        let src = |down_ms, event_ms| Some(SourceTime { down_ms, event_ms });

        assert_eq!(
            h.feed_timed(Controls, Ok, Phase::Down, 1_000, src(500, 500), true),
            None
        );
        let gen1 = h.generation();
        assert!(h.cancel_key(Ok, Some(500)));
        assert_ne!(h.generation(), gen1);
        assert_eq!(h.held_key(), None);
        assert_eq!(h.long_deadline_ms(), None);
        assert_eq!(h.poll(Controls, 1_500), None);

        // Fresh press of the same key after cancel: 1 ms tap arriving late is Short.
        assert_eq!(
            h.feed_timed(Controls, Ok, Phase::Down, 1_600, src(1_100, 1_100), true),
            None
        );
        let gen2 = h.generation();
        assert_ne!(gen2, gen1);
        assert_eq!(
            h.feed_timed(Controls, Ok, Phase::Up, 2_050, src(1_100, 1_101), true),
            act(Ok, Press::Short, Controls)
        );
        assert_ne!(h.generation(), gen2);
        assert_eq!(h.poll(Controls, 2_100), None);
        let _ = keys;
    }

    #[test]
    fn mid_hold_repeat_and_missed_release_repeat_release_cleanly_through_held_presses() {
        let mut h = HeldPresses::new(400);
        let src = |down_ms, event_ms| Some(SourceTime { down_ms, event_ms });

        // 1) Focus arrives mid-hold: first seen event is Repeat with real down_ms=1000,
        //    event_ms=1500. Hold is timed from first seen event (1500), while matching
        //    uses down_ms=1000 so subsequent repeats and Up release cleanly.
        assert_eq!(
            h.feed_timed(Controls, Ok, Phase::Repeat, 100, src(1_000, 1_500), true),
            None
        );
        assert_eq!(h.held_key(), Some(Ok));
        assert_eq!(
            h.feed_timed(Controls, Ok, Phase::Repeat, 550, src(1_000, 1_950), true),
            act(Ok, Press::Long, Controls)
        );
        let gen_before_up = h.generation();
        assert_eq!(
            h.feed_timed(Controls, Ok, Phase::Up, 600, src(1_000, 2_000), true),
            None
        );
        assert_eq!(h.held_key(), None);
        assert_eq!(h.long_deadline_ms(), None);
        assert_ne!(h.generation(), gen_before_up);

        // 2) Missed release: Down arrives at down_ms=5000, Up is lost, then a newer
        //    press of the same key arrives only as a Repeat (down_ms=6000, event_ms=6500).
        //    HeldPresses must replace the stale hold and bump generation, ignore stale
        //    repeats from down_ms=5000, and release cleanly on down_ms=6000 Up.
        assert_eq!(
            h.feed_timed(Controls, Ok, Phase::Down, 2_000, src(5_000, 5_000), true),
            None
        );
        let gen_old = h.generation();
        assert_eq!(
            h.feed_timed(Controls, Ok, Phase::Repeat, 2_100, src(6_000, 6_500), true),
            None
        );
        assert_ne!(h.generation(), gen_old);
        assert_eq!(h.held_key(), Some(Ok));
        // Stale repeat and stale Up from down_ms=5000 are ignored.
        assert_eq!(
            h.feed_timed(Controls, Ok, Phase::Repeat, 2_150, src(5_000, 6_600), true),
            None
        );
        assert_eq!(
            h.feed_timed(Controls, Ok, Phase::Up, 2_160, src(5_000, 6_610), true),
            None
        );
        assert_eq!(h.held_key(), Some(Ok));
        // Release for the newer press (down_ms=6000, 100 ms after first seen) fires Short
        // and clears held state.
        assert_eq!(
            h.feed_timed(Controls, Ok, Phase::Up, 2_200, src(6_000, 6_600), true),
            act(Ok, Press::Short, Controls)
        );
        assert_eq!(h.held_key(), None);
        assert_eq!(h.long_deadline_ms(), None);
    }

    #[test]
    fn a_newer_press_seen_only_by_its_repeat_voids_the_stale_timer() {
        let mut h = HeldPresses::new(400);
        let src = |down_ms, event_ms| Some(SourceTime { down_ms, event_ms });
        assert_eq!(
            h.feed_timed(Controls, Ok, Phase::Down, 2_000, src(5_000, 5_000), true),
            None
        );
        let stale = (h.generation(), h.long_deadline_ms());
        assert_eq!(
            stale.1,
            Some(2_000 + 400 + crate::NO_REPEAT_HOLD_FALLBACK_MS)
        );
        // The newer press's first repeat, on another surface: it starts a
        // press there, timed from this repeat.
        assert_eq!(
            h.feed_timed(Guide, Ok, Phase::Repeat, 2_100, src(6_000, 6_400), true),
            None
        );
        assert_ne!(h.generation(), stale.0);
        assert_eq!(h.poll(Guide, stale.1.unwrap()), None);
        // Its next repeat past the threshold is long on its own surface.
        assert_eq!(
            h.feed_timed(Guide, Ok, Phase::Repeat, 2_520, src(6_000, 6_800), true),
            act(Ok, Press::Long, Guide)
        );
        assert_eq!(
            h.feed_timed(Guide, Ok, Phase::Up, 2_600, src(6_000, 6_900), true),
            None
        );
        assert_eq!(h.held_key(), None);
    }

    #[test]
    fn the_release_of_a_newer_press_ends_a_stale_hold_without_acting() {
        let mut h = HeldPresses::new(400);
        let src = |down_ms, event_ms| Some(SourceTime { down_ms, event_ms });
        assert_eq!(
            h.feed_timed(Controls, Ok, Phase::Down, 2_000, src(5_000, 5_000), true),
            None
        );
        let stale = h.generation();
        // Its release was missed; so were a newer press's down and repeats.
        assert_eq!(
            h.feed_timed(Controls, Ok, Phase::Up, 2_300, src(6_000, 6_001), true),
            None
        );
        assert_ne!(h.generation(), stale);
        assert_eq!(h.held_key(), None);
        assert_eq!(h.long_deadline_ms(), None);
        assert_eq!(h.poll(Controls, 10_000), None);
        // An older press's release still changes nothing held now.
        assert_eq!(
            h.feed_timed(Controls, Ok, Phase::Down, 3_000, src(8_000, 8_000), true),
            None
        );
        assert_eq!(
            h.feed_timed(Controls, Ok, Phase::Up, 3_050, src(6_000, 6_002), true),
            None
        );
        assert_eq!(h.held_key(), Some(Ok));
        assert_eq!(
            h.feed_timed(Controls, Ok, Phase::Up, 3_100, src(8_000, 8_001), true),
            act(Ok, Press::Short, Controls)
        );
    }

    /// #457 through the surface tracking: the timer due before a 1 ms tap's
    /// release arrives decides nothing; the release is the tap.
    #[test]
    fn a_timed_tap_released_after_the_threshold_acts_as_a_tap() {
        let mut h = HeldPresses::new(400);
        let src = |down_ms, event_ms| Some(SourceTime { down_ms, event_ms });
        assert_eq!(
            h.feed_timed(Controls, Ok, Phase::Down, 1_000, src(500, 500), true),
            None
        );
        assert_eq!(h.poll(Controls, 1_400), None);
        assert_eq!(h.poll(Controls, 1_470), None);
        assert_eq!(
            h.feed_timed(Controls, Ok, Phase::Up, 1_470, src(500, 501), true),
            act(Ok, Press::Short, Controls)
        );
        assert_eq!(h.poll(Controls, 5_000), None);
    }
}
