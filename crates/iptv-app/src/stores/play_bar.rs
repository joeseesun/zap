//! Standalone store for the shared playback control bar (pointer & TV bar)
//! and its measured layout bounds.

use std::rc::Rc;
use std::time::Duration;

use iptv_presentation::play_bar::{Control, PlayBar};
use nsh_core::prelude::*;

/// Host clock and timeout port for [`PlayBarStore`].
pub(crate) trait PlayBarPort {
    /// Current monotonic app time in milliseconds.
    fn now_ms(&self) -> u64;
    /// Schedules `on_fire` to run after `duration` on the window's owner.
    fn schedule_timeout(&self, duration: Duration, on_fire: Box<dyn FnOnce()>);
}

/// Named commands for mutating the play bar state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PlayBarCommand {
    PointerMoved,
    Tapped,
    Remote,
    Used,
    Hover(bool),
    KeepUntil(u64),
    ReleaseHold,
    ScreenReader(bool),
    SetIdleMs(u64),
    Hold(bool),
    FocusControl(Control),
    MoveFocus { delta: isize, enabled: Vec<Control> },
}

/// Per-window store for the play bar's visibility, focus, idle deadline, and measured size.
#[derive(Clone, Copy)]
pub(crate) struct PlayBarStore {
    bar: Signal<PlayBar>,
    size: Signal<Option<Size<Points>>>,
    port: Stored<Rc<dyn PlayBarPort>>,
}

impl PlayBarStore {
    pub(crate) fn new(port: impl PlayBarPort + 'static) -> Self {
        Self {
            bar: signal(PlayBar::default()),
            size: signal(None),
            port: stored(Rc::new(port) as Rc<dyn PlayBarPort>),
        }
    }

    fn port(self) -> Rc<dyn PlayBarPort> {
        self.port.with(|p| Rc::clone(p))
    }

    pub(crate) fn shown(self) -> bool {
        self.bar.with(|b| b.shown)
    }

    pub(crate) fn shown_untracked(self) -> bool {
        self.bar.with_untracked(|b| b.shown)
    }

    pub(crate) fn holding_untracked(self) -> bool {
        untracked(|| self.bar.try_get()).is_some_and(|b| b.holding())
    }

    pub(crate) fn focus(self) -> Option<Control> {
        self.bar.with(|b| b.focus)
    }

    pub(crate) fn focus_untracked(self) -> Option<Control> {
        self.bar.with_untracked(|b| b.focus)
    }

    #[cfg(test)]
    pub(crate) fn snapshot_untracked(self) -> PlayBar {
        self.bar.get_untracked()
    }

    pub(crate) fn size(self) -> Option<Size<Points>> {
        self.size.get()
    }

    pub(crate) fn set_size(self, size: Option<Size<Points>>) {
        if self.size.get_untracked() != size {
            self.size.set(size);
        }
    }

    pub(crate) fn clear_size_if_live(self) {
        if untracked(|| self.size.try_get()).flatten().is_some() {
            self.size.set(None);
        }
    }

    pub(crate) fn hide(self) {
        if untracked(|| self.bar.try_get()).is_some() {
            self.bar.update(PlayBar::hide);
        }
    }

    pub(crate) fn command(self, cmd: PlayBarCommand) {
        if untracked(|| self.bar.try_get()).is_none() {
            return;
        }
        let port = self.port();
        let now = port.now_ms();
        match cmd {
            PlayBarCommand::PointerMoved => self.bar.update(|b| b.pointer_moved(now)),
            PlayBarCommand::Tapped => self.bar.update(|b| b.tapped(now)),
            PlayBarCommand::Remote => self.bar.update(|b| b.remote(now)),
            PlayBarCommand::Used => self.bar.update(|b| b.used(now)),
            PlayBarCommand::Hover(over) => self.bar.update(|b| b.hover(over, now)),
            PlayBarCommand::KeepUntil(at) => self.bar.update(|b| b.keep_until(at)),
            PlayBarCommand::ReleaseHold => self.bar.update(|b| b.release_hold()),
            PlayBarCommand::ScreenReader(on) => {
                if self.bar.with_untracked(|b| b.reader == on) {
                    return;
                }
                self.bar.update(|b| b.screen_reader(on, now));
            }
            PlayBarCommand::SetIdleMs(idle) => {
                if self.bar.with_untracked(|b| b.idle_ms() == idle) {
                    return;
                }
                self.bar.update(|b| b.set_idle_ms(idle, now));
            }
            PlayBarCommand::Hold(open) => {
                if self.bar.with_untracked(|b| b.held == open) {
                    return;
                }
                self.bar.update(|b| b.hold(open, now));
            }
            PlayBarCommand::FocusControl(control) => {
                self.bar.update(|b| b.focus_control(control, now))
            }
            PlayBarCommand::MoveFocus { delta, enabled } => {
                self.bar.update(|b| b.move_focus(delta, &enabled, now))
            }
        }
        let Some(at) = self.bar.with_untracked(PlayBar::hide_at_ms) else {
            return;
        };
        port.schedule_timeout(
            Duration::from_millis(at.saturating_sub(now)),
            Box::new(move || {
                let now = self.port().now_ms();
                if untracked(|| self.bar.try_get())
                    .is_some_and(|b| b.hide_at_ms().is_some_and(|at| now >= at))
                {
                    self.bar.update(|b| {
                        b.tick(now);
                    });
                }
            }),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nsh_core::element::create_root;
    use std::cell::{Cell, RefCell};

    type ScheduledTimer = (Duration, Box<dyn FnOnce()>);

    #[derive(Default)]
    struct FakePlayBarPort {
        now_ms: Cell<u64>,
        timers: RefCell<Vec<ScheduledTimer>>,
    }

    impl FakePlayBarPort {
        fn advance_and_fire(&self, ms: u64) {
            self.now_ms.set(self.now_ms.get() + ms);
            let pending: Vec<_> = self.timers.borrow_mut().drain(..).collect();
            for (_, cb) in pending {
                cb();
            }
        }
    }

    impl PlayBarPort for Rc<FakePlayBarPort> {
        fn now_ms(&self) -> u64 {
            self.now_ms.get()
        }

        fn schedule_timeout(&self, duration: Duration, on_fire: Box<dyn FnOnce()>) {
            self.timers.borrow_mut().push((duration, on_fire));
        }
    }

    #[test]
    fn remote_show_auto_hides_unless_held_and_tracks_size() {
        let rt = nsh_core::element::Runtime::default();
        let _entered = rt.enter();
        let port = Rc::new(FakePlayBarPort::default());

        let (owner, store) = create_root(|| PlayBarStore::new(Rc::clone(&port)));
        assert!(!store.shown());

        store.command(PlayBarCommand::Remote);
        assert!(store.shown());
        assert_eq!(store.focus(), Some(Control::PlayPause));

        let hide_at = store.snapshot_untracked().hide_at_ms().unwrap();
        port.advance_and_fire(hide_at + 1);
        assert!(!store.shown());

        // Holding keeps the bar open across timer ticks.
        store.command(PlayBarCommand::Tapped);
        store.command(PlayBarCommand::Hold(true));
        port.advance_and_fire(60_000);
        assert!(store.shown());

        // Measured size updates and clears cleanly.
        let measured = Size::new(px(640.0), px(120.0));
        store.set_size(Some(measured));
        assert_eq!(store.size(), Some(measured));
        store.clear_size_if_live();
        assert_eq!(store.size(), None);

        owner.dispose();
    }
}
