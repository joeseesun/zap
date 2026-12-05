//! Cast state observations for isolated integration scenarios.

use std::sync::{
    Mutex, OnceLock,
    atomic::{AtomicBool, Ordering},
};

/// Writes observable by an isolated cast handoff test.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CastHandoffWrite {
    PauseForLoad,
    StopLocal,
    RemoteKey,
    LookupChannel,
    RemoteChannel(Option<usize>),
    RemoteControls,
    RemoteActive,
    PlaybackPaused(bool),
    RestorePauseAfterFailure(bool),
    ClearPlaying,
    ReturnAfterFailure(usize),
    ReturnAfterControl(usize),
    QueuedReturn(usize),
}

struct CastObservations {
    busy: AtomicBool,
    handoff_writes: OnceLock<Mutex<Vec<CastHandoffWrite>>>,
}

static CAST_OBSERVATIONS: CastObservations = CastObservations {
    busy: AtomicBool::new(false),
    handoff_writes: OnceLock::new(),
};

/// Whether a cast handoff is in flight even while the play bar is hidden.
pub fn cast_busy() -> bool {
    CAST_OBSERVATIONS.busy.load(Ordering::Relaxed)
}

pub(crate) fn set_cast_busy(busy: bool) {
    CAST_OBSERVATIONS.busy.store(busy, Ordering::Relaxed);
}

/// Takes the recorded writes and opts this isolated test process in.
pub fn take_handoff_writes() -> Vec<CastHandoffWrite> {
    let mut writes = CAST_OBSERVATIONS
        .handoff_writes
        .get_or_init(Default::default)
        .lock()
        .unwrap();
    std::mem::take(&mut *writes)
}

pub(crate) fn record_handoff_write(write: CastHandoffWrite) {
    if let Some(writes) = CAST_OBSERVATIONS.handoff_writes.get() {
        writes.lock().unwrap().push(write);
    }
}
