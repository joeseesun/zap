//! Baseline pins for `playback/player/recover.rs`.

use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU64, Ordering},
};
use std::time::Duration;

use iptv_core::playback::{ErrorKind, PlayerState};
use iptv_presentation::playback_health::Phase;
use nsh_core::prelude::*;

use super::{FixtureStores, record_effect, run_headless_timer, with_fixture};
use crate::playback::player;
use crate::root::{self, player::PlayerCommand};

#[test]
fn recover_on_state_ended_sets_finished_before_health_update() {
    with_fixture(|fx| {
        let ui = fx.owner;
        let main = fx.player.main();
        main.health.update(|h| {
            h.start(true, 1_000);
            h.resolved(1_000);
            h.on_state(PlayerState::Ready, 1_000);
        });
        assert!(!main.finished.get_untracked());

        let trace = record_effect(ui, move || {
            (
                main.finished.get(),
                main.health.with(|h| matches!(h.phase(), Phase::Playing)),
            )
        });
        trace.borrow_mut().clear();

        // Expected order in recover::on_state(0, Ended):
        // 1. main.finished.set(true) (while health is still Playing)
        // 2. on_demand::flush(ui, true)
        // 3. main.health.update(on_state(Ended, now)) -> leaves Playing
        player::on_state(ui, 0, PlayerState::Ended);

        assert_eq!(*trace.borrow(), vec![(true, true), (true, false)]);
        fx.dispose();
    });
}

#[test]
fn recover_on_error_and_retry_surface_order_parked_clear_before_health_retry() {
    with_fixture(|fx| {
        let ui = fx.owner;
        root::player::command(ui, PlayerCommand::SetPlaying(Some(0)));
        let main = fx.player.main();
        let initial_session = {
            let mut s = 0;
            main.health.update(|h| {
                s = h.start(true, 1_000);
            });
            s
        };

        // Trigger repeated errors until failure card shows.
        for _ in 0..8 {
            player::on_error(ui, 0, "http", Some(503));
        }
        assert!(player::surface_failed(ui, 0));
        assert!(player::failed(ui));

        let trace = record_effect(ui, move || {
            (
                main.health.with(|h| h.session()),
                main.health.with(|h| h.failure().is_some()),
            )
        });
        trace.borrow_mut().clear();

        // Expected order in recover::retry_surface:
        // 1. stream.health.update(|h| session = h.retry_now(now)) clears failure & bumps session
        // 2. open(ui, surface, session)
        player::retry(ui);

        let samples = trace.borrow();
        assert!(!samples.is_empty(), "expected health retry write");
        assert!(samples[0].0 > initial_session);
        assert!(!samples[0].1);

        // failed() and surface_failed() read health untracked (do not subscribe).
        let read_trace = record_effect(ui, move || player::surface_failed(ui, 0));
        assert_eq!(read_trace.borrow().len(), 1);
        main.health.update(|h| {
            h.on_error(ErrorKind::Http(404), "404".to_owned(), 3_000);
        });
        assert_eq!(
            read_trace.borrow().len(),
            1,
            "surface_failed must stay untracked"
        );

        fx.dispose();
    });
}

#[test]
fn recover_retry_timer_fires_on_live_window_and_is_noop_when_disposed() {
    // 1. Live window: on_error schedules retry timer which updates health when due.
    let before_session = Arc::new(AtomicU64::new(0));
    let saw_retry_phase = Arc::new(AtomicBool::new(false));
    let bs = Arc::clone(&before_session);
    let sr = Arc::clone(&saw_retry_phase);
    run_headless_timer(Duration::from_secs(15), move |rt| {
        let fx = FixtureStores::new(rt);
        let ui = fx.owner;
        root::player::command(ui, PlayerCommand::SetPlaying(Some(0)));
        let main = fx.player.main();
        main.health.update(|h| {
            let s = h.start(true, 1_000);
            bs.store(s, Ordering::SeqCst);
        });
        let sr_obs = Arc::clone(&sr);
        ui.run(move || {
            effect(move || {
                let reconnecting = main.health.with(|h| !matches!(h.phase(), Phase::Idle));
                if reconnecting {
                    sr_obs.store(true, Ordering::SeqCst);
                }
            });
        });
        player::on_error(ui, 0, "io", None);
        Box::new(move || {
            assert!(before_session.load(Ordering::SeqCst) > 0);
            assert!(saw_retry_phase.load(Ordering::SeqCst));
        })
    });

    // 2. Disposed window before retry/stall timers fire: clean no-op, no panic.
    run_headless_timer(Duration::from_secs(30), move |rt| {
        let fx = FixtureStores::new(rt);
        let ui = fx.owner;
        root::player::command(ui, PlayerCommand::SetPlaying(Some(0)));
        let main = fx.player.main();
        main.health.update(|h| {
            h.start(true, 1_000);
        });
        player::on_state(ui, 0, PlayerState::Buffering);
        player::on_error(ui, 0, "io", None);
        fx.dispose();
        Box::new(|| {})
    });
}
