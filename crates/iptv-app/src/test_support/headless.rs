//! Shared headless runner for `iptv-app` unit tests that fails on caught
//! panics on the engine thread.

use std::ops::{Deref, DerefMut};

use nsh_core::{ApproxTextEngine, TextEngine};
use nsh_engine::EngineConfig;

use super::panic_guard::PanicGuard;

/// Wrapper around [`nsh_testing::Headless`] whose [`PanicGuard`] drops after
/// the engine shuts down so panics in handlers, effects, timers, or disposal
/// fail the test.
pub(crate) struct Headless {
    // Dropped first: shuts down and joins the engine thread.
    inner: nsh_testing::Headless,
    // Dropped second: checks panics recorded on the engine thread.
    panics: PanicGuard,
}

impl Headless {
    /// Starts a headless engine with [`ApproxTextEngine`] and a [`PanicGuard`].
    pub(crate) fn start(config: EngineConfig) -> std::io::Result<Self> {
        Self::start_with_text_engine(config, || ApproxTextEngine)
    }

    /// Starts a headless engine with a custom text engine factory and a
    /// [`PanicGuard`].
    pub(crate) fn start_with_text_engine<M, F>(
        config: EngineConfig,
        factory: F,
    ) -> std::io::Result<Self>
    where
        M: TextEngine + 'static,
        F: FnOnce() -> M + Send + 'static,
    {
        let (panics, recorder) = PanicGuard::new();
        match nsh_testing::Headless::start_with_text_engine(config, move || {
            recorder.register_current_thread();
            factory()
        }) {
            Ok(inner) => Ok(Self { inner, panics }),
            Err(err) => {
                let _ = panics.into_panics();
                Err(err)
            }
        }
    }

    /// Drains panics caught on this engine thread so far.
    #[allow(dead_code)]
    pub(crate) fn take_panics(&mut self) -> Vec<String> {
        self.panics.take_panics()
    }

    /// Shuts down the engine and returns all panics caught on its thread
    /// without asserting.
    pub(crate) fn into_panics(self) -> Vec<String> {
        let Self { inner, panics } = self;
        drop(inner);
        panics.into_panics()
    }
}

impl Deref for Headless {
    type Target = nsh_testing::Headless;

    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}

impl DerefMut for Headless {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.inner
    }
}

#[cfg(test)]
mod tests {
    use std::{
        panic::{AssertUnwindSafe, catch_unwind},
        time::Duration,
    };

    use nsh_core::{
        element::{Root, effect, signal},
        prelude::*,
        time::Clock,
    };
    use nsh_engine::EngineConfig;

    use super::Headless;

    #[component]
    fn HandlerPanicHarness() -> impl IntoElement {
        view().child(text("Trigger panic").on_press(|| panic!("deliberate unit handler panic")))
    }

    #[component]
    fn EffectPanicHarness() -> impl IntoElement {
        let trigger = signal(false);
        effect(move || {
            if trigger.get() {
                panic!("deliberate unit effect panic");
            }
        });
        view().child(text("Trigger effect").on_press(move || trigger.set(true)))
    }

    #[component]
    fn TimerPanicHarness() -> impl IntoElement {
        let _timer = set_timeout(Duration::from_millis(50), || {
            panic!("deliberate unit timer panic");
        });
        view().child(text("Timer armed"))
    }

    #[component]
    fn ShutdownPanicHarness() -> impl IntoElement {
        nsh_core::element::desktop::on_app_quit(|| {
            panic!("deliberate unit shutdown panic");
            #[allow(unreachable_code)]
            async {}
        });
        view().child(text("Shutdown armed"))
    }

    #[component]
    fn CleanHarness() -> impl IntoElement {
        view().child(text("All good"))
    }

    #[test]
    fn caught_panic_in_handler_fails_on_drop() {
        let err = catch_unwind(AssertUnwindSafe(|| {
            let mut app =
                Headless::start(EngineConfig::new(Root::of::<HandlerPanicHarness>())).unwrap();
            app.wait_for("text:Trigger panic").unwrap();
            app.press("text:Trigger panic").unwrap();
        }))
        .expect_err("handler panic must fail when Headless drops");
        let msg = err
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| err.downcast_ref::<&str>().copied())
            .unwrap_or_default();
        assert!(
            msg.contains("deliberate unit handler panic"),
            "unexpected panic message: {msg}"
        );
    }

    #[test]
    fn caught_panic_in_effect_fails_on_drop() {
        let err = catch_unwind(AssertUnwindSafe(|| {
            let mut app =
                Headless::start(EngineConfig::new(Root::of::<EffectPanicHarness>())).unwrap();
            app.wait_for("text:Trigger effect").unwrap();
            app.press("text:Trigger effect").unwrap();
        }))
        .expect_err("effect panic must fail when Headless drops");
        let msg = err
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| err.downcast_ref::<&str>().copied())
            .unwrap_or_default();
        assert!(
            msg.contains("deliberate unit effect panic"),
            "unexpected panic message: {msg}"
        );
    }

    #[test]
    fn caught_panic_in_timer_fails_on_drop() {
        let err = catch_unwind(AssertUnwindSafe(|| {
            let mut config = EngineConfig::new(Root::of::<TimerPanicHarness>());
            config.clock = Clock::manual(std::time::SystemTime::now());
            let mut app = Headless::start(config).unwrap();
            app.wait_for("text:Timer armed").unwrap();
            app.run_for(Duration::from_millis(100)).unwrap();
        }))
        .expect_err("timer panic must fail when Headless drops");
        let msg = err
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| err.downcast_ref::<&str>().copied())
            .unwrap_or_default();
        assert!(
            msg.contains("deliberate unit timer panic"),
            "unexpected panic message: {msg}"
        );
    }

    #[test]
    fn caught_panic_during_shutdown_fails_on_drop() {
        let err = catch_unwind(AssertUnwindSafe(|| {
            let mut app =
                Headless::start(EngineConfig::new(Root::of::<ShutdownPanicHarness>())).unwrap();
            app.wait_for("text:Shutdown armed").unwrap();
        }))
        .expect_err("shutdown cleanup panic must fail when Headless drops");
        let msg = err
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| err.downcast_ref::<&str>().copied())
            .unwrap_or_default();
        assert!(
            msg.contains("deliberate unit shutdown panic"),
            "unexpected panic message: {msg}"
        );
    }

    #[test]
    fn two_apps_isolate_caught_panics_by_engine_thread() {
        let mut clean = Headless::start(EngineConfig::new(Root::of::<CleanHarness>())).unwrap();
        let mut panicking =
            Headless::start(EngineConfig::new(Root::of::<HandlerPanicHarness>())).unwrap();
        clean.wait_for("text:All good").unwrap();
        panicking.wait_for("text:Trigger panic").unwrap();
        panicking.press("text:Trigger panic").unwrap();

        let caught = panicking.into_panics();
        assert_eq!(caught.len(), 1, "expected one panic: {caught:?}");
        assert!(
            caught[0].contains("deliberate unit handler panic"),
            "unexpected panic message: {:?}",
            caught
        );
        // Dropping `clean` must succeed with zero panics recorded for its thread.
        drop(clean);
    }

    #[test]
    fn already_panicking_test_does_not_double_panic_on_drop() {
        let err = catch_unwind(AssertUnwindSafe(|| {
            let mut app =
                Headless::start(EngineConfig::new(Root::of::<HandlerPanicHarness>())).unwrap();
            app.wait_for("text:Trigger panic").unwrap();
            app.press("text:Trigger panic").unwrap();
            panic!("outer unit test failure");
        }))
        .expect_err("outer test panic should unwind without aborting");
        let msg = err
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| err.downcast_ref::<&str>().copied())
            .unwrap_or_default();
        assert!(
            msg.contains("outer unit test failure"),
            "expected outer panic to remain intact: {msg}"
        );
    }
}
