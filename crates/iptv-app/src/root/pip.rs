//! Root wiring for [`PipStore`].

use iptv_presentation::capabilities;
use iptv_presentation::pip::{Change, OnLeave};
use nsh_core::prelude::*;

use crate::stores::pip::PipStore;
use crate::stores::window::WindowStores;

fn store(owner: Owner) -> Option<PipStore> {
    WindowStores::of(owner).pip
}

/// Creates a window's [`PipStore`].
pub(crate) fn build_pip_store() -> PipStore {
    PipStore::new()
}

pub(crate) fn in_window(owner: Owner) -> bool {
    store(owner).is_some_and(PipStore::in_window)
}

pub(crate) fn in_window_untracked(owner: Owner) -> bool {
    store(owner).is_some_and(PipStore::in_window_untracked)
}

pub(crate) fn active(owner: Owner) -> bool {
    store(owner).is_some_and(PipStore::active)
}

pub(crate) fn beside_app(owner: Owner, is_ipad: bool) -> bool {
    store(owner).is_some_and(|s| s.beside_app(is_ipad))
}

pub(crate) fn ui_shown(owner: Owner) -> bool {
    store(owner).is_none_or(PipStore::ui_shown)
}

pub(crate) fn supported(owner: Owner) -> bool {
    store(owner).is_some_and(PipStore::supported)
}

pub(crate) fn offered_in_strip(owner: Owner) -> bool {
    store(owner).is_some_and(PipStore::offered_in_strip)
}

pub(crate) fn can_enter(owner: Owner, playing: bool) -> bool {
    store(owner).is_some_and(|s| s.can_enter(playing))
}

pub(crate) fn disabled_reason(owner: Owner, playing: bool) -> Option<capabilities::Reason> {
    store(owner).and_then(|s| s.disabled_reason(playing))
}

pub(crate) fn disabled_reason_untracked(
    owner: Owner,
    playing: bool,
) -> Option<capabilities::Reason> {
    store(owner).and_then(|s| s.disabled_reason_untracked(playing))
}

pub(crate) fn prop(owner: Owner, on_leave: OnLeave, playing: bool) -> (bool, u64) {
    store(owner).map_or((false, 0), |s| s.prop(on_leave, playing))
}

pub(crate) fn configure_desktop(owner: Owner) {
    if let Some(s) = store(owner) {
        s.configure_desktop();
    }
}

pub(crate) fn configure_unsupported(owner: Owner) {
    if let Some(s) = store(owner) {
        s.configure_unsupported();
    }
}

pub(crate) fn request(owner: Owner, playing: bool) -> bool {
    store(owner).is_some_and(|s| s.request(playing))
}

pub(crate) fn apply_report(
    owner: Owner,
    supported: bool,
    tv: bool,
    active: bool,
) -> Option<(Change, bool)> {
    store(owner).and_then(|s| s.apply_report(supported, tv, active))
}
