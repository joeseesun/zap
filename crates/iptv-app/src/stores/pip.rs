//! Standalone store for per-window picture-in-picture state.

use iptv_presentation::capabilities;
use iptv_presentation::pip::{Change, OnLeave, Pip};
use nsh_core::prelude::*;

/// Per-window store for picture-in-picture state (`iptv_presentation::pip::Pip`).
#[derive(Clone, Copy)]
pub(crate) struct PipStore {
    state: Signal<Pip>,
}

impl PipStore {
    pub(crate) fn new() -> Self {
        Self {
            state: signal(Pip::default()),
        }
    }

    pub(crate) fn in_window(self) -> bool {
        self.state.with(Pip::in_window)
    }

    pub(crate) fn in_window_untracked(self) -> bool {
        self.state.with_untracked(Pip::in_window)
    }

    pub(crate) fn active(self) -> bool {
        self.state.with(|p| p.active)
    }

    pub(crate) fn beside_app(self, is_ipad: bool) -> bool {
        is_ipad && self.state.with(|p| p.active && !p.separate)
    }

    pub(crate) fn ui_shown(self) -> bool {
        self.state.with(Pip::ui_shown)
    }

    pub(crate) fn supported(self) -> bool {
        self.state.with(|p| p.supported)
    }

    pub(crate) fn offered_in_strip(self) -> bool {
        self.state.with(|p| !p.reported || p.supported)
    }

    pub(crate) fn can_enter(self, playing: bool) -> bool {
        self.state.with(|p| p.can_enter(playing))
    }

    pub(crate) fn disabled_reason(self, playing: bool) -> Option<capabilities::Reason> {
        self.state.with(|p| capabilities::pip(p, playing).reason())
    }

    pub(crate) fn disabled_reason_untracked(self, playing: bool) -> Option<capabilities::Reason> {
        self.state
            .with_untracked(|p| capabilities::pip(p, playing).reason())
    }

    pub(crate) fn prop(self, on_leave: OnLeave, playing: bool) -> (bool, u64) {
        self.state
            .with(|p| (p.auto_enter(on_leave, playing), p.requests))
    }

    pub(crate) fn configure_desktop(self) {
        self.state.update(|p| {
            p.separate = true;
            p.report(true, false, false);
        });
    }

    pub(crate) fn configure_unsupported(self) {
        self.state.update(|p| {
            p.report(false, false, false);
        });
    }

    pub(crate) fn request(self, playing: bool) -> bool {
        let mut asked = false;
        self.state.update(|p| asked = p.request(playing));
        asked
    }

    /// Applies a host `pip` state report. Returns `Some((change, supported))`
    /// only when the state actually changed.
    pub(crate) fn apply_report(
        self,
        supported: bool,
        tv: bool,
        active: bool,
    ) -> Option<(Change, bool)> {
        let current = self.state.get_untracked();
        let mut next = current;
        let change = next.report(supported, tv, active);
        if next == current {
            return None;
        }
        self.state.set(next);
        Some((change, next.supported))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nsh_core::element::create_root;

    #[test]
    fn desktop_android_and_ipad_pip_states_stay_distinct() {
        let rt = nsh_core::element::Runtime::default();
        let _entered = rt.enter();
        let (owner, store) = create_root(PipStore::new);

        assert!(!store.supported());
        assert!(store.offered_in_strip());
        assert!(store.ui_shown());

        // Android / iPad in-activity PiP (separate == false).
        assert_eq!(
            store.apply_report(true, false, false),
            Some((Change::None, true))
        );
        assert!(store.supported());
        assert!(store.can_enter(true));
        assert!(store.request(true));
        assert_eq!(
            store.apply_report(true, false, true),
            Some((Change::Entered, true))
        );
        assert!(store.active());
        assert!(!store.in_window());
        assert!(store.beside_app(true));
        assert!(!store.beside_app(false));
        assert!(!store.ui_shown());

        // Leaving PiP restores ui_shown.
        assert_eq!(
            store.apply_report(true, false, false),
            Some((Change::Left, true))
        );
        assert!(store.ui_shown());

        // Desktop compact window sets separate = true -> in_window() becomes true when active.
        store.configure_desktop();
        assert_eq!(
            store.apply_report(true, false, true),
            Some((Change::Entered, true))
        );
        assert!(store.in_window());
        assert!(!store.beside_app(true));

        owner.dispose();
    }
}
