//! Standalone store for full-screen player panels (info banner/card/controls),
//! touch-zap swipe preview, and numeric channel-number entry.

use std::rc::Rc;

use iptv_presentation::channel_number::ChannelNumber;
use iptv_presentation::panels::{Control, Panels, Pick, Shown, Timeouts};
use iptv_search::ChannelId;
use nsh_core::prelude::*;

/// The banner a swipe under way drags: the channel it would change to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SwipePreview {
    pub channel: usize,
    /// The finger's height in the window (dp).
    pub y: f32,
    /// Released now, the swipe would change channel.
    pub committing: bool,
}

/// Host clock, timer, and assistive-mode port for [`PanelsStore`].
pub(crate) trait PanelsPort {
    /// Current monotonic app time in milliseconds.
    fn now_ms(&self) -> u64;
    /// Whether assistive navigation (screen reader / switch) holds panels open.
    fn assistive(&self) -> bool;
    /// Schedules `on_fire` to run when the monotonic clock reaches `at_ms`.
    fn schedule_at(&self, at_ms: u64, on_fire: Box<dyn FnOnce()>);
}

/// Named commands for mutating the player's OSD panels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PanelCommand {
    Hide,
    ShowBanner,
    HideAndShowBanner,
    ShowCard,
    ShowInfo,
    ShowControls,
    ToggleControls,
    MoveFocus(isize),
    Touch,
    ReleaseHold,
    KeepUntil(u64),
    SetTimeouts(Timeouts),
    FocusQuick(usize),
    FocusControl(Control),
}

/// Per-window store for OSD panels, swipe preview, and channel-number digits.
#[derive(Clone, Copy)]
pub(crate) struct PanelsStore {
    panels: Signal<Panels>,
    swipe: Signal<Option<SwipePreview>>,
    channel_number: Signal<ChannelNumber<ChannelId>>,
    port: Stored<Rc<dyn PanelsPort>>,
}

impl PanelsStore {
    pub(crate) fn new(port: impl PanelsPort + 'static) -> Self {
        Self {
            panels: signal(Panels::default()),
            swipe: signal(None),
            channel_number: signal(ChannelNumber::default()),
            port: stored(Rc::new(port) as Rc<dyn PanelsPort>),
        }
    }

    fn port(self) -> Rc<dyn PanelsPort> {
        self.port.with(|p| Rc::clone(p))
    }

    /// Binds assistive-mode hold and auto-hide deadline effects to the current window owner.
    pub(crate) fn bind_auto_hide(self) {
        effect(move || {
            let port = self.port();
            let on = port.assistive();
            if untracked(|| self.panels.with(|p| p.waits_for_assistive() != on)) {
                let now = port.now_ms();
                untracked(|| self.panels.update(|p| p.assistive(on, now)));
            }
        });
        let deadline = computed(move || self.panels.with(|p| p.hide_at_ms()));
        effect(move || {
            if let Some(at) = deadline.get() {
                let port = self.port();
                port.schedule_at(
                    at,
                    Box::new(move || {
                        let now = self.port().now_ms();
                        if self.panels.with_untracked(|p| p.hide_at_ms()) != Some(at) {
                            return;
                        }
                        self.panels.update(|p| {
                            if p.tick(now) {
                                log::info!("iptv panels auto-hide now={now} at={at}");
                            }
                        });
                    }),
                );
            }
        });
    }

    pub(crate) fn shown(self) -> Shown {
        self.panels.with(|p| p.shown)
    }

    pub(crate) fn shown_untracked(self) -> Shown {
        self.panels.with_untracked(|p| p.shown)
    }

    pub(crate) fn captures_input(self) -> bool {
        self.panels.with(|p| p.captures_input())
    }

    pub(crate) fn panels_snapshot(self) -> Panels {
        self.panels.get()
    }

    pub(crate) fn panels_snapshot_untracked(self) -> Panels {
        self.panels.get_untracked()
    }

    pub(crate) fn command(self, cmd: PanelCommand) {
        let now = self.port().now_ms();
        match cmd {
            PanelCommand::Hide => self.panels.update(|p| p.hide()),
            PanelCommand::ShowBanner => self.panels.update(|p| p.show_banner(now)),
            PanelCommand::HideAndShowBanner => self.panels.update(|p| {
                p.hide();
                p.show_banner(now);
            }),
            PanelCommand::ShowCard => self.panels.update(|p| p.show_card(now)),
            PanelCommand::ShowInfo => self.panels.update(|p| p.show_info(now)),
            PanelCommand::ShowControls => self.panels.update(|p| p.show_controls(now)),
            PanelCommand::ToggleControls => self.panels.update(|p| p.toggle_controls(now)),
            PanelCommand::MoveFocus(delta) => self.panels.update(|p| p.move_focus(delta, now)),
            PanelCommand::Touch => self.panels.update(|p| p.touch(now)),
            PanelCommand::ReleaseHold => self.panels.update(|p| p.release_hold()),
            PanelCommand::KeepUntil(at) => self.panels.update(|p| p.keep_until(at)),
            PanelCommand::SetTimeouts(timeouts) => {
                if self.panels.with_untracked(|p| p.timeouts) != timeouts {
                    self.panels.update(|p| p.set_timeouts(timeouts, now));
                }
            }
            PanelCommand::FocusQuick(index) => self.panels.update(|p| p.quick = Some(index)),
            PanelCommand::FocusControl(control) => self.panels.update(|p| p.focus_control(control)),
        }
    }

    pub(crate) fn select(self) -> Pick {
        let now = self.port().now_ms();
        let mut pick = Pick::Nothing;
        self.panels.update(|p| pick = p.select(now));
        pick
    }

    pub(crate) fn offer_controls(self, shown: &[Control]) {
        if self
            .panels
            .with_untracked(|p| p.controls().eq(shown.iter().copied()))
        {
            return;
        }
        untracked(|| {
            self.panels
                .update(|p| p.offer(|control| shown.contains(&control)))
        });
    }

    pub(crate) fn swipe_preview(self) -> Option<SwipePreview> {
        self.swipe.get()
    }

    pub(crate) fn set_swipe(self, preview: Option<SwipePreview>) {
        if self.swipe.get_untracked() != preview {
            self.swipe.set(preview);
        }
    }

    pub(crate) fn clear_swipe(self) {
        if untracked(|| self.swipe.try_get()).flatten().is_some() {
            self.swipe.set(None);
        }
    }

    pub(crate) fn channel_number_active(self) -> bool {
        self.channel_number.with(|entry| entry.active())
    }

    pub(crate) fn channel_number_digits(self) -> String {
        self.channel_number.with(|entry| entry.digits().to_owned())
    }

    pub(crate) fn push_digit(
        self,
        digit: u8,
        timeout_ms: u64,
        resolve: impl FnOnce(u32) -> Option<ChannelId>,
    ) {
        let now = self.port().now_ms();
        self.channel_number
            .update(|entry| entry.push(digit, now, timeout_ms, resolve));
    }

    pub(crate) fn backspace_digit(
        self,
        timeout_ms: u64,
        resolve: impl FnOnce(u32) -> Option<ChannelId>,
    ) {
        let now = self.port().now_ms();
        self.channel_number
            .update(|entry| entry.backspace(now, timeout_ms, resolve));
    }

    pub(crate) fn expire_channel_number(self) -> Option<ChannelId> {
        let now = self.port().now_ms();
        let mut target = None;
        self.channel_number
            .update(|entry| target = entry.expire(now));
        target
    }

    pub(crate) fn take_channel_number(self) -> Option<ChannelId> {
        let mut target = None;
        self.channel_number.update(|entry| target = entry.take());
        target
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nsh_core::element::create_root;
    use std::cell::{Cell, RefCell};

    type ScheduledCallback = (u64, Box<dyn FnOnce()>);

    #[derive(Default)]
    struct FakePanelsPort {
        now_ms: Cell<u64>,
        assistive: Cell<bool>,
        scheduled: RefCell<Vec<ScheduledCallback>>,
    }

    impl FakePanelsPort {
        fn advance_and_fire(&self, ms: u64) {
            self.now_ms.set(self.now_ms.get() + ms);
            let pending: Vec<_> = self.scheduled.borrow_mut().drain(..).collect();
            for (_, cb) in pending {
                cb();
            }
        }
    }

    impl PanelsPort for Rc<FakePanelsPort> {
        fn now_ms(&self) -> u64 {
            self.now_ms.get()
        }

        fn assistive(&self) -> bool {
            self.assistive.get()
        }

        fn schedule_at(&self, at_ms: u64, on_fire: Box<dyn FnOnce()>) {
            self.scheduled.borrow_mut().push((at_ms, on_fire));
        }
    }

    #[test]
    fn panels_show_auto_hide_and_channel_number_entry() {
        let rt = nsh_core::element::Runtime::default();
        let _entered = rt.enter();
        let port = Rc::new(FakePanelsPort::default());

        let (owner, store) = create_root(|| {
            let store = PanelsStore::new(Rc::clone(&port));
            store.bind_auto_hide();
            store
        });

        assert_eq!(store.shown(), Shown::Hidden);
        store.command(PanelCommand::ShowBanner);
        assert_eq!(store.shown(), Shown::Banner);

        // Advance past the auto-hide deadline and fire the scheduled callback.
        let hide_at = store.panels_snapshot_untracked().hide_at_ms().unwrap();
        port.advance_and_fire(hide_at + 1);
        assert_eq!(store.shown(), Shown::Hidden);

        // Channel number entry pushes digits, reports active, and cancels via take.
        let target = ChannelId::new(Some(1), "ch-42");
        store.push_digit(4, 1500, |_| None);
        store.push_digit(2, 1500, |n| (n == 42).then(|| target.clone()));
        assert!(store.channel_number_active());
        assert_eq!(store.channel_number_digits(), "42");
        assert_eq!(store.take_channel_number(), Some(target));
        assert!(!store.channel_number_active());

        owner.dispose();
    }
}
