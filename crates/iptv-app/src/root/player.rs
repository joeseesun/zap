//! Root coordinator for [`PlayerStore`] and per-window [`Player`] handles.

use iptv_core::interruption::Interruption;
use iptv_presentation::browse_playback::Target as ZapTarget;
use iptv_presentation::interruption::Response as InterruptionResponse;
use nsh_core::prelude::*;

use crate::Playback;
use crate::playback::player::Player;
pub(crate) use crate::stores::player::{PlaybackFacts, PlayerCommand, PlayerStore, SurfaceHandles};
use crate::stores::window::WindowStores;

pub(crate) fn build_player_store() -> (PlayerStore, Player) {
    let player = Player::new();
    provide_context(player);
    let store = PlayerStore::new(SurfaceHandles::new(
        0,
        signal(None),
        player.stream(0).key,
        player.main().key,
        player.vod,
        player.recorded,
    ));
    (store, player)
}

pub(crate) fn build_secondary_player_store(parent: Owner, surface: usize) -> (PlayerStore, Player) {
    let parent_player = player(parent);
    let local = parent_player.for_window(surface);
    provide_context(local);
    let store = PlayerStore::new(SurfaceHandles::new(
        surface,
        parent_player.stream(surface).channel,
        local.stream(surface).key,
        local.main().key,
        local.vod,
        local.recorded,
    ));
    (store, local)
}

fn store(owner: Owner) -> Option<PlayerStore> {
    WindowStores::of(owner).player
}

pub(crate) fn surface(owner: Owner) -> usize {
    store(owner).map_or(0, |s| s.surface())
}

pub(crate) fn player(owner: Owner) -> Player {
    owner
        .run(use_context::<Player>)
        .expect("Player context must be installed on window owner")
}

pub(crate) fn try_player(owner: Owner) -> Option<Player> {
    owner.run(use_context::<Player>)
}

pub(crate) fn set_surface_channel(owner: Owner, surface: usize, channel: Option<usize>) {
    if let Some(p) = try_player(owner) {
        p.stream(surface).channel.set(channel);
    }
}

pub(crate) fn facts(owner: Owner) -> Option<PlaybackFacts> {
    store(owner).map(|s| s.facts())
}

pub(crate) fn playing(owner: Owner) -> Option<usize> {
    store(owner).and_then(|s| s.playing())
}

pub(crate) fn playing_untracked(owner: Owner) -> Option<usize> {
    store(owner).and_then(|s| s.playing_untracked())
}

pub(crate) fn playback(owner: Owner) -> Playback {
    store(owner).map_or(Playback::Live, |s| s.playback())
}

pub(crate) fn playback_untracked(owner: Owner) -> Playback {
    store(owner).map_or(Playback::Live, |s| s.playback_untracked())
}

pub(crate) fn paused(owner: Owner) -> bool {
    store(owner).is_some_and(|s| s.paused())
}

pub(crate) fn paused_untracked(owner: Owner) -> bool {
    store(owner).is_some_and(|s| s.paused_untracked())
}

pub(crate) fn pending_zap(owner: Owner) -> Option<ZapTarget> {
    store(owner).and_then(|s| s.pending_zap())
}

pub(crate) fn pending_zap_untracked(owner: Owner) -> Option<ZapTarget> {
    store(owner).and_then(|s| s.pending_zap_untracked())
}

pub(crate) fn touch_zapped_untracked(owner: Owner) -> bool {
    store(owner).is_some_and(|s| s.touch_zapped_untracked())
}

pub(crate) fn seek_target(owner: Owner) -> Option<i32> {
    store(owner).and_then(|s| s.seek_target())
}

pub(crate) fn seek_target_untracked(owner: Owner) -> Option<i32> {
    store(owner).and_then(|s| s.seek_target_untracked())
}

pub(crate) fn report_interruption(
    owner: Owner,
    interruption: Interruption,
    stream_id: u64,
    playing: bool,
) -> Option<InterruptionResponse> {
    store(owner).and_then(|s| s.report_interruption(interruption, stream_id, playing))
}

pub(crate) fn command(owner: Owner, cmd: PlayerCommand) {
    if let Some(store) = store(owner) {
        store.command(cmd);
    }
}
