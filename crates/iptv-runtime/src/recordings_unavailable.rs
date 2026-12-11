//! Recording, in a runtime built without the `native` feature: unavailable.
//!
//! Capture, the recording host and the loopback playback relay are native
//! (`recordings.rs`, which needs `iptv-net` and workers). A browser host
//! keeps the same API: every recording command answers that recording is
//! unavailable, and viewing uses the identity transport (the host's player
//! fetches the stream itself), so a surface needs no relay and no shared input.
use crate::{Error, Runtime};
use iptv_core::playback::PlaySource;
use iptv_core::recording::{Job, JobId, Request};
use iptv_library::SourceId;
use std::path::{Path, PathBuf};

/// The recording state of one owner: nothing to hold without capture.
#[derive(Default)]
pub(crate) struct State;

pub(crate) struct OwnerState {
    detached: std::cell::Cell<bool>,
}
impl OwnerState {
    pub(crate) fn new(_: std::sync::Arc<State>) -> Self {
        Self {
            detached: std::cell::Cell::new(false),
        }
    }
    fn is_detached(&self) -> bool {
        self.detached.get()
    }
    pub(crate) fn detach_ui(&self) {
        self.detached.set(true);
    }
}

pub mod host {
    use super::*;

    pub(crate) fn activate_storage(
        ports: &crate::Ports,
    ) -> Result<(), crate::backup::StartupError> {
        crate::backup::startup(ports)
    }

    pub(crate) fn acquire(_: &crate::Ports) -> std::sync::Arc<State> {
        std::sync::Arc::default()
    }

    #[cfg(feature = "test-support")]
    pub(crate) fn original_player_source(_: &Path, _: &str) -> Option<PlaySource> {
        None
    }

    pub(crate) fn with_stopped_background_host<R>(
        directory: &Path,
        run: impl FnOnce() -> R,
    ) -> Option<R> {
        stop_background_host(directory).then(run)
    }

    /// Diagnostic outcome of stopping a background recording host.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct StopDiagnostics {
        /// Whether the canceled generation completed shutdown before the timeout.
        pub stopped: bool,
        /// The execution generation canceled by stop (`0` if never started).
        pub canceled_generation: u64,
        /// The highest execution generation marked completed.
        pub completed_generation: u64,
        /// The last recorded shutdown phase of the recording host.
        pub phase: &'static str,
    }

    /// Nothing runs, so nothing has to stop.
    pub fn stop_background_host(_: &Path) -> bool {
        true
    }

    /// Nothing runs, so nothing has to stop.
    pub fn stop_background_host_with_diagnostics(_: &Path) -> StopDiagnostics {
        StopDiagnostics {
            stopped: true,
            canceled_generation: 0,
            completed_generation: 0,
            phase: "unavailable",
        }
    }

    pub fn suspend_viewing(_: &Path) {}

    pub fn resume_viewing(_: &Path) -> bool {
        true
    }

    impl Runtime {
        pub fn shutdown_recording_host(&self) -> bool {
            true
        }
    }
}

impl Runtime {
    /// No recording host here learns a provider's allowance.
    pub(crate) fn recorded_provider_limit(&self, _source: SourceId) -> Option<u32> {
        None
    }
    /// This platform has no recorder to stop.
    pub fn request_recording_host_shutdown(&self) {}

    pub fn start_recordings(&self) {}
    pub fn sync_recording_contexts(&self) {}
    pub(crate) fn account_streams_reported(&self, _limit: Option<u32>) {}
    /// No recording competes for the account's connections.
    pub fn reserve_cast_viewing(&self, _source: SourceId) -> Option<Box<dyn Send>> {
        None
    }
    pub fn reserve_external_viewing(&self, _source: SourceId) -> Option<Box<dyn Send>> {
        None
    }
    pub fn reserve_viewing(&self, _surface: usize, _source: SourceId) -> bool {
        !self.recordings.is_detached()
    }
    pub fn release_viewing(&self, _surface: usize) {}
    pub fn begin_viewing_recovery(&self, _surface: usize) {}
    /// No shared input outlives a viewer.
    pub fn retire_viewing_inputs(
        &self,
        _surface: usize,
    ) -> impl std::future::Future<Output = ()> + use<> {
        std::future::ready(())
    }
    pub fn reserve_live_viewing(&self, surface: usize, source: SourceId, _channel: &str) -> bool {
        self.reserve_viewing(surface, source)
    }
    /// The streams at once `source` allows: Settings' number, or with
    /// Automatic its provider's reported allowance, else 2 (#482).
    pub fn streams_at_once(&self, source: SourceId) -> u32 {
        let chosen = self.settings().int(
            iptv_settings::keys::PLAYLISTS_MAX_CONNECTIONS,
            &iptv_settings::Target::Global,
        );
        let reported = self.reported_streams(source).filter(|n| *n > 0);
        if chosen > 0 {
            // A provider's lower allowance still holds under a number.
            let chosen = chosen.clamp(1, 20) as u32;
            reported.map_or(chosen, |reported| reported.min(chosen))
        } else {
            reported.unwrap_or(2)
        }
    }
    pub(crate) fn stream_limit_changed(self: &std::rc::Rc<Self>) {}
    /// Nothing here counts streams: the player's own connection decides.
    pub fn live_viewing_fits(
        &self,
        _replacing: Option<usize>,
        _source: SourceId,
        _channel: &str,
    ) -> bool {
        !self.recordings.is_detached()
    }
    /// No worker-owned connections here can be closing.
    pub fn live_viewing_capacity(
        &self,
        replacing: Option<usize>,
        source: SourceId,
        channel: &str,
    ) -> crate::model::LiveViewingCapacity {
        if self.live_viewing_fits(replacing, source, channel) {
            crate::model::LiveViewingCapacity::Available
        } else {
            crate::model::LiveViewingCapacity::Full
        }
    }

    /// No worker-owned connection needs a retirement wait.
    pub fn wait_for_live_viewing_capacity(
        &self,
        _replacing: Option<usize>,
        _source: SourceId,
        _channel: String,
    ) -> impl std::future::Future<Output = ()> + use<> {
        std::future::ready(())
    }

    /// The player opens the source itself; nothing on this side owns it.
    pub fn owns_viewing_source(&self, _surface: usize, _source: &PlaySource) -> bool {
        false
    }
    /// The identity transport: the host's player fetches `stream` itself.
    pub fn prepare_live_source(
        &self,
        _surface: usize,
        _source: SourceId,
        _channel: String,
        stream: PlaySource,
        _authority: iptv_guide::playback::ResolutionAuthority,
    ) -> impl std::future::Future<Output = Result<PlaySource, Error>> + use<> {
        std::future::ready(Ok(stream))
    }
    /// The identity transport, as [`Runtime::prepare_live_source`].
    pub fn prepare_independent_source(
        &self,
        _surface: usize,
        _provider: Option<(SourceId, String)>,
        source: PlaySource,
        _authority: Option<iptv_guide::playback::ResolutionAuthority>,
    ) -> impl std::future::Future<Output = Result<PlaySource, Error>> + use<> {
        std::future::ready(Ok(source))
    }
    pub fn take_viewing_error_code(&self, _surface: usize) -> Option<&'static str> {
        None
    }
}
