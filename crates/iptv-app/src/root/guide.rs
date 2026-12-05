//! Root coordinator for [`GuideStore`].

use std::rc::Rc;

use iptv_presentation::browse::{Columns, Outcome};
use iptv_presentation::browse_playback::{BrowsePlayback, Effect as BrowseEffect, PanAnchor};
use iptv_presentation::guide::{Focus, Pane};
use iptv_presentation::lists::{ChannelList, ListView};
use nsh_core::prelude::*;

pub(crate) use crate::stores::guide::{FocusStep, GuideCommand, GuideFacts, GuideStore};
use crate::stores::window::WindowStores;

pub(crate) fn build_guide_store() -> GuideStore {
    let initial = Rc::new(ChannelList::build(
        iptv_presentation::lists::ALL,
        &*crate::wiring::runtime_owner::schedule(),
        &[],
        &[],
    ));
    GuideStore::new(initial)
}

pub(crate) fn build_secondary_guide_store(parent: Owner) -> GuideStore {
    store(parent)
        .map(GuideStore::new_secondary)
        .unwrap_or_else(|| GuideStore::new(Rc::new(ChannelList::new(0, Vec::new()))))
}

fn store(owner: Owner) -> Option<GuideStore> {
    WindowStores::of(owner).guide
}

pub(crate) fn facts(owner: Owner) -> Option<GuideFacts> {
    store(owner).map(|s| s.facts())
}

pub(crate) fn focus(owner: Owner) -> Focus {
    store(owner).map(|s| s.focus()).unwrap_or_default()
}

pub(crate) fn focus_untracked(owner: Owner) -> Focus {
    store(owner)
        .map(|s| s.focus_untracked())
        .unwrap_or_default()
}

pub(crate) fn focus_now(owner: Owner) -> i32 {
    store(owner).map_or(0, |s| s.focus_now())
}

pub(crate) fn focus_now_untracked(owner: Owner) -> i32 {
    store(owner).map_or(0, |s| s.focus_now_untracked())
}

pub(crate) fn focus_channel(owner: Owner) -> usize {
    store(owner).map_or(0, |s| s.focus_channel())
}

pub(crate) fn focus_channel_untracked(owner: Owner) -> usize {
    store(owner).map_or(0, |s| s.focus_channel_untracked())
}

pub(crate) fn focus_visible(owner: Owner) -> i32 {
    store(owner).map_or(0, |s| s.focus_visible())
}

pub(crate) fn focus_pane(owner: Owner) -> Pane {
    store(owner).map_or(Pane::Guide, |s| s.focus_pane())
}

pub(crate) fn list_rc(owner: Owner) -> Rc<ChannelList> {
    store(owner)
        .map(|s| s.list_rc())
        .unwrap_or_else(|| Rc::new(ChannelList::new(0, Vec::new())))
}

pub(crate) fn list_rc_untracked(owner: Owner) -> Rc<ChannelList> {
    store(owner)
        .map(|s| s.list_rc_untracked())
        .unwrap_or_else(|| Rc::new(ChannelList::new(0, Vec::new())))
}

pub(crate) fn list_len(owner: Owner) -> usize {
    store(owner).map_or(0, |s| s.list_len())
}

pub(crate) fn list_entry(owner: Owner) -> usize {
    store(owner).map_or(0, |s| s.list_entry())
}

pub(crate) fn list_entry_untracked(owner: Owner) -> usize {
    store(owner).map_or(0, |s| s.list_entry_untracked())
}

pub(crate) fn list_channel(owner: Owner, row: usize) -> Option<usize> {
    store(owner).and_then(|s| s.list_channel(row))
}

pub(crate) fn list_channel_untracked(owner: Owner, row: usize) -> Option<usize> {
    store(owner).and_then(|s| s.list_channel_untracked(row))
}

pub(crate) fn visible_rows(owner: Owner) -> Option<(usize, usize)> {
    store(owner).and_then(|s| s.visible_rows())
}

pub(crate) fn visible_rows_untracked(owner: Owner) -> Option<(usize, usize)> {
    store(owner).and_then(|s| s.visible_rows_untracked())
}

pub(crate) fn default_row(owner: Owner) -> bool {
    store(owner).is_some_and(|s| s.default_row())
}

pub(crate) fn bump_preview_wait(owner: Owner) -> u64 {
    store(owner).map_or(0, |s| s.bump_preview_wait())
}

pub(crate) fn preview_wait_matches(owner: Owner, generation: u64) -> bool {
    store(owner).is_some_and(|s| s.preview_wait_matches(generation))
}

pub(crate) fn browse_playback_untracked(owner: Owner) -> BrowsePlayback {
    store(owner)
        .map(|s| s.browse_playback_untracked())
        .unwrap_or_default()
}

pub(crate) fn browse_deadline_untracked(owner: Owner) -> Option<u64> {
    store(owner).and_then(|s| s.browse_deadline_untracked())
}

pub(crate) fn autoplay_held(owner: Owner) -> Option<Option<String>> {
    store(owner).and_then(|s| s.autoplay_held())
}

pub(crate) fn pan_anchor(owner: Owner) -> Option<PanAnchor> {
    store(owner).and_then(|s| s.pan_anchor())
}

pub(crate) fn pan_anchor_untracked(owner: Owner) -> Option<PanAnchor> {
    store(owner).and_then(|s| s.pan_anchor_untracked())
}

pub(crate) fn browse_tick(owner: Owner, now_ms: u64) -> Option<BrowseEffect> {
    store(owner).and_then(|s| s.browse_tick(now_ms))
}

pub(crate) fn step_focus(
    owner: Owner,
    cols: &Columns,
    view: &ListView,
    step: FocusStep,
) -> Outcome {
    store(owner).map_or(Outcome::None, |s| s.step_focus(cols, view, step))
}

pub(crate) fn focus_preview(owner: Owner, has_active_playback: bool) -> bool {
    store(owner).is_some_and(|s| s.focus_preview(has_active_playback))
}

pub(crate) fn command(owner: Owner, cmd: GuideCommand) {
    if let Some(store) = store(owner) {
        store.command(cmd);
    }
}
