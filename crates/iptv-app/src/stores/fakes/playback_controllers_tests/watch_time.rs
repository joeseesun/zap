//! Baseline pins for `playback/player/watch_time.rs`.

use iptv_core::playback::PlayerState;

use super::with_fixture;
use crate::Playback;
use crate::playback::player::watch_time;
use crate::root::{self, chrome::ChromeCommand, player::PlayerCommand};

#[test]
fn watch_time_bind_observe_reset_flush_and_disposed_window_lifecycle() {
    with_fixture(|fx| {
        let ui = fx.owner;
        let main = fx.player.main();
        let key = fx.runtime.schedule().channel_key(0).unwrap();
        main.key.set(Some(key));
        main.token.set(42);
        main.health.update(|h| {
            h.start(true, 1_000);
            h.on_state(PlayerState::Ready, 1_000);
        });

        ui.run(move || watch_time::bind(ui));

        // Enter Fullscreen + Live + Playing -> eligible becomes Some(42) -> creates Session.
        root::chrome::apply(
            ui,
            ChromeCommand::ApplyMode(crate::kit::mode::Action::EnterFullscreen),
        );
        root::player::command(ui, PlayerCommand::SetPlayback(Playback::Live));
        root::player::command(ui, PlayerCommand::SetPlaying(Some(0)));

        // observe() on surface != 0 is ignored; surface 0 samples watch time.
        watch_time::observe(ui, 1, 5_000);
        watch_time::observe(ui, 0, 1_000);
        watch_time::observe(ui, 0, 6_000);

        // reset() zeroes accumulated time cleanly.
        watch_time::reset(ui);

        // Pausing and unpausing toggles eligibility cleanly.
        root::player::command(ui, PlayerCommand::SetPaused(true));
        root::player::command(ui, PlayerCommand::SetPaused(false));

        // Switching to Guide mode triggers the guide effect which flushes & refreshes watch order.
        root::chrome::apply(
            ui,
            ChromeCommand::ApplyMode(crate::kit::mode::Action::ReturnToBrowse),
        );

        // Explicit flush() / reset() on live and disposed windows are safe no-ops.
        watch_time::flush(ui);
        fx.dispose();
        watch_time::flush(ui);
        watch_time::reset(ui);
    });
}
