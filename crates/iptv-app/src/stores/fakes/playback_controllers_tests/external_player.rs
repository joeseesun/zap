//! Baseline pins for `playback/external_player.rs`.

use iptv_core::parental::Target;
use iptv_presentation::lists::ListId;

use super::{record_effect, with_fixture};
use crate::playback::external_player;
use crate::root;

fn sample_target(id: &str) -> Target {
    Target::live(1, id)
}

#[test]
fn external_player_pending_target_handoff_target_and_cancel_pending_order() {
    with_fixture(|fx| {
        let ui = fx.owner;
        let target = sample_target("ch-1");
        assert_eq!(external_player::pending_target(ui), None);
        assert_eq!(external_player::handoff_target(ui), None);
        assert!(!external_player::is_playing(ui));

        let initial_ticket = root::external_player::request_untracked(ui);
        // Pin that pending_target() is untracked (does not subscribe to mark_pending).
        let pending_trace =
            record_effect(ui, move || external_player::pending_target(ui).is_some());
        assert_eq!(*pending_trace.borrow(), vec![false]);

        root::external_player::mark_pending(ui, initial_ticket, target.clone());
        assert_eq!(*pending_trace.borrow(), vec![false]);
        assert_eq!(external_player::pending_target(ui), Some(target.clone()));
        assert_eq!(external_player::handoff_target(ui), Some(target.clone()));

        // Pin that cancel_pending bumps the request ticket (supersede), which
        // immediately invalidates pending_target in the same reactive turn.
        let trace = record_effect(ui, move || {
            (
                fx.external_player.request(),
                external_player::pending_target(ui).is_some(),
            )
        });
        trace.borrow_mut().clear();

        external_player::cancel_pending(ui);

        assert_eq!(*trace.borrow(), vec![(initial_ticket + 1, false)]);
        assert_eq!(external_player::pending_target(ui), None);
        assert_eq!(external_player::handoff_target(ui), None);

        fx.dispose();
    });
}

#[test]
fn external_player_stop_returned_and_enforce_without_active_session() {
    with_fixture(|fx| {
        let ui = fx.owner;
        let target = sample_target("ch-2");
        let ticket = root::external_player::request_untracked(ui);
        root::external_player::mark_pending(ui, ticket, target);

        // stop() runs cancel_pending() (bumps ticket + clears pending target).
        external_player::stop(ui);
        assert_eq!(root::external_player::request_untracked(ui), ticket + 1);
        assert_eq!(external_player::pending_target(ui), None);

        // returned() delegates to stop() + host::external_player_returned().
        let ticket2 = root::external_player::request_untracked(ui);
        root::external_player::mark_pending(ui, ticket2, sample_target("ch-3"));
        external_player::returned(ui);
        assert_eq!(root::external_player::request_untracked(ui), ticket2 + 1);
        assert_eq!(external_player::pending_target(ui), None);

        // enforce() with no active session is a clean no-op.
        external_player::enforce(ui);
        assert!(!external_player::is_playing(ui));

        fx.dispose();
    });
}

#[test]
fn external_player_maybe_open_returns_false_without_external_group_and_missing_handler_opens_reset()
{
    with_fixture(|fx| {
        let ui = fx.owner;

        // Without a group enabled for external playback, maybe_open returns false (Internal).
        assert!(!external_player::maybe_open(ui, 0, None));

        // missing_handler opens the external-player reset menu for the given list.
        assert!(!root::menu::is_menu_open(ui));
        external_player::missing_handler(ui, ListId::All);
        assert!(root::menu::is_menu_open(ui));

        // Disposed window: enforce/cancel_pending/stop/pending_target are safe no-ops.
        fx.dispose();
        assert_eq!(external_player::pending_target(ui), None);
        assert_eq!(external_player::handoff_target(ui), None);
        assert!(!external_player::is_playing(ui));
        external_player::enforce(ui);
        external_player::cancel_pending(ui);
        external_player::stop(ui);
    });
}
