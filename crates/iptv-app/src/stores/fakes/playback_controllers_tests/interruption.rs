//! Baseline pins for `playback/interruption.rs`.

use iptv_core::playback::PlaySource;
use iptv_player_mpv::AudioChange;

use super::{record_effect, with_fixture};
use crate::Playback;
use crate::playback::{interruption, multiview};
use crate::root::{self, chrome::ChromeCommand, player::PlayerCommand};

#[test]
fn interruption_on_change_pauses_and_resumes_unless_viewer_acted() {
    with_fixture(|fx| {
        let ui = fx.owner;
        let main = fx.player.main();
        main.token.set(5);
        main.source
            .set(Some(PlaySource::new("http://127.0.0.1:8089/live.m3u8")));
        root::player::command(ui, PlayerCommand::SetPlaying(Some(0)));
        root::player::command(ui, PlayerCommand::SetPaused(false));

        let trace = record_effect(ui, move || root::player::paused(ui));
        trace.borrow_mut().clear();

        // Non-zero surface reports are ignored.
        interruption::on_change(ui, 1, AudioChange::FocusLossTransient);
        assert!(trace.borrow().is_empty());
        assert!(!root::player::paused(ui));

        // Surface 0 FocusLossTransient pauses playback, FocusGain resumes it.
        interruption::on_change(ui, 0, AudioChange::FocusLossTransient);
        assert_eq!(*trace.borrow(), vec![true]);

        interruption::on_change(ui, 0, AudioChange::FocusGain);
        assert_eq!(*trace.borrow(), vec![true, false]);

        // If viewer_acted() is called while paused by interruption, FocusGain does NOT resume.
        interruption::on_change(ui, 0, AudioChange::FocusLossTransient);
        assert_eq!(*trace.borrow(), vec![true, false, true]);
        interruption::viewer_acted(ui);
        interruption::on_change(ui, 0, AudioChange::FocusGain);
        assert_eq!(*trace.borrow(), vec![true, false, true]);
        assert!(root::player::paused(ui));

        fx.dispose();
    });
}

#[test]
fn interruption_targets_multiview_heard_tile_and_bind_observes_changes() {
    with_fixture(|fx| {
        let ui = fx.owner;
        root::chrome::apply(
            ui,
            ChromeCommand::ApplyMode(crate::kit::mode::Action::EnterFullscreen),
        );
        root::player::command(ui, PlayerCommand::SetPlayback(Playback::Live));
        root::player::command(ui, PlayerCommand::SetPlaying(Some(0)));
        ui.run(move || interruption::bind(ui));

        // Open multiview with 2 tiles; move audio to tile 1 (surface 1).
        multiview::open(ui);
        assert!(multiview::picked(ui, 1));
        multiview::listen(ui, 1);
        fx.player
            .stream(1)
            .source
            .set(Some(PlaySource::new("http://127.0.0.1:8089/live1.m3u8")));
        fx.player.stream(1).token.set(12);

        // FocusLossTransient pauses tile 1 (heard tile), leaving surface 0's player.paused untouched.
        assert!(!multiview::paused(ui, 1));
        interruption::on_change(ui, 0, AudioChange::FocusLossTransient);
        assert!(multiview::paused(ui, 1));
        assert!(!root::player::paused(ui));

        // FocusGain resumes tile 1.
        interruption::on_change(ui, 0, AudioChange::FocusGain);
        assert!(!multiview::paused(ui, 1));

        // Changing stream token away and back while paused triggers bind()'s
        // ObservedInterruption so FocusGain does not resume even though token==12 again.
        interruption::on_change(ui, 0, AudioChange::FocusLossTransient);
        assert!(multiview::paused(ui, 1));
        fx.player.stream(1).token.set(13);
        fx.player.stream(1).token.set(12);
        interruption::on_change(ui, 0, AudioChange::FocusGain);
        assert!(multiview::paused(ui, 1));

        fx.dispose();
    });
}
