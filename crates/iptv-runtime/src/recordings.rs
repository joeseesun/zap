//! Directory-owned live transport and provider connection budgets.
pub mod host;
mod shared;
#[cfg(test)]
mod shared_tests;
#[cfg(test)]
mod tests;
use crate::{Error, Runtime, store_service::Services};
use iptv_core::playback::PlaySource;
use iptv_import::CancelToken;
use iptv_library::SourceId;
use iptv_net::playback::PlaybackPolicy;
use iptv_providers::{ContentId, model::SourceConfig};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::Duration,
};

// Captured before service/provider waits, checked again by the accepting writer.
// Private in-memory identities; neither keys nor credentials are logged/persisted.
#[derive(Clone, PartialEq, Eq)]
enum Account {
    Xtream(String, String),
    Stalker(Vec<String>, String),
    // M3U cannot establish account equivalence. Conservatively share a budget.
    Unknown,
}
fn account(config: &SourceConfig) -> Account {
    match config {
        SourceConfig::Xtream(c) => Account::Xtream(
            iptv_providers::xtream::normalize_server_url(&c.server_url)
                .unwrap_or_else(|_| c.server_url.clone()),
            c.username.expose().into(),
        ),
        SourceConfig::Stalker(c) => {
            let mut endpoints = iptv_providers::stalker::endpoint_candidates(&c.portal_url)
                .unwrap_or_else(|_| vec![c.portal_url.clone()]);
            endpoints.sort();
            Account::Stalker(endpoints, c.mac.expose().into())
        }
        SourceConfig::M3u(_) => Account::Unknown,
    }
}
#[derive(Clone)]
struct Lease {
    source: i64,
    account: Account,
    limit: u32,
    input: Option<Arc<shared::Incoming>>,
    pending: Option<u64>,
}
impl Lease {
    fn connection(&self) -> Option<u64> {
        self.input.as_ref().map(|input| input.id).or(self.pending)
    }
}
fn same_account(a: &Account, b: &Account) -> bool {
    match (a, b) {
        (Account::Unknown, _) | (_, Account::Unknown) => true,
        (Account::Stalker(a, mac_a), Account::Stalker(b, mac_b)) => {
            mac_a == mac_b && a.iter().any(|url| b.contains(url))
        }
        _ => a == b,
    }
}
#[derive(Default)]
struct Data {
    accounts: HashMap<i64, Account>,
    scopes: HashMap<i64, (String, SourceConfig)>,
    viewer_revision: HashMap<usize, u64>,
    source_incarnations: HashMap<i64, String>,
    limits: HashMap<i64, u32>,
    provider_limits: HashMap<i64, u32>,
    viewers: HashMap<usize, Lease>,
    /// Surfaces whose next `reserve_live_viewing` is a recovery open and must
    /// not reuse their own prior `LiveInput` (while keeping their lease intact
    /// until reservation so replacement admission counts the old sole input as
    /// superseded rather than an extra connection).
    force_fresh: std::collections::HashSet<usize>,
    external_viewer: Option<Lease>,
    cast_viewers: HashMap<u64, Lease>,
    inputs: HashMap<u64, shared::Registered>,
    suspended_viewers: HashMap<usize, Lease>,

    unshareable: shared::Unshareable,

    stopped: bool,
    completed_run: u64,
    shutdown_phase: ShutdownPhase,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ShutdownPhase {
    #[default]
    Idle,
    Starting,

    RetiringUnusedInputs,

    RetiringUnusedInputsAtShutdown,
    RefreshAccounts,

    IdleWait,
    RetiringService,
    Completed,
    ServiceRetireFailed,
}

impl ShutdownPhase {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Starting => "starting",
            Self::RetiringUnusedInputs => "retiring-unused-inputs",
            Self::RetiringUnusedInputsAtShutdown => "retiring-unused-inputs-at-shutdown",
            Self::RefreshAccounts => "refresh-accounts",
            Self::IdleWait => "idle-wait",
            Self::RetiringService => "retiring-service",
            Self::Completed => "completed",
            Self::ServiceRetireFailed => "service-retire-failed",
        }
    }
}
impl Data {
    fn lease(&self, source: i64) -> Lease {
        Lease {
            source,
            account: self
                .accounts
                .get(&source)
                .cloned()
                .unwrap_or(Account::Unknown),
            limit: self
                .provider_limits
                .get(&source)
                .copied()
                .unwrap_or(u32::MAX),
            input: None,
            pending: None,
        }
    }
    fn capacity(&self, source: i64, replacing: Option<usize>) -> bool {
        self.capacity_with(source, replacing, None)
    }
    fn capacity_with(&self, source: i64, replacing: Option<usize>, input: Option<u64>) -> bool {
        self.capacity_for(&self.lease(source), replacing, input)
    }
    fn capacity_for(&self, wanted: &Lease, replacing: Option<usize>, input: Option<u64>) -> bool {
        self.capacity_count(wanted, replacing, input, true)
    }
    fn capacity_count(
        &self,
        wanted: &Lease,
        replacing: Option<usize>,
        input: Option<u64>,
        count_retiring: bool,
    ) -> bool {
        let source = wanted.source;
        let same = |lease: &Lease| same_account(&lease.account, &wanted.account);
        // A replacement may retire its sole old viewer owner before opening.
        // Other admissions still count that registry entry until closure joins.
        let superseded = replacing
            .and_then(|surface| {
                self.viewers
                    .get(&surface)
                    .or_else(|| self.suspended_viewers.get(&surface))
            })
            .and_then(Lease::connection)
            .filter(|id| {
                !self.viewers.iter().any(|(surface, lease)| {
                    Some(*surface) != replacing && lease.connection() == Some(*id)
                }) && !self.suspended_viewers.iter().any(|(surface, lease)| {
                    Some(*surface) != replacing && lease.connection() == Some(*id)
                })
            });
        // Existing leases retain their original account and limit when a playlist is edited.
        let leases = self
            .viewers
            .iter()
            .filter(|(surface, _)| Some(**surface) != replacing)
            .map(|(_, lease)| lease)
            .chain(self.external_viewer.iter())
            .chain(self.cast_viewers.values())
            .chain(
                self.inputs
                    .iter()
                    .filter(|(id, registered)| {
                        Some(**id) != superseded
                            && (count_retiring || (!registered.closing && self.retained(**id)))
                    })
                    .map(|(_, input)| &input.lease),
            )
            .chain(
                self.suspended_viewers
                    .iter()
                    .filter(|(surface, lease)| {
                        Some(**surface) != replacing && lease.input.is_some()
                    })
                    .map(|(_, lease)| lease),
            )
            .filter(|lease| same(lease));
        let mut inputs = vec![input];
        let mut limit = wanted
            .limit
            .min(self.limits.get(&source).copied().unwrap_or(1));
        let mut occupied = std::collections::HashSet::new();
        for lease in leases {
            occupied.insert(lease.source);
            inputs.push(lease.connection());
            limit = limit.min(lease.limit);
        }
        for (id, account) in &self.accounts {
            // Unknown M3U association matters while it owns a connection. An
            // idle playlist cannot establish an alias or lower another account's
            // allowance just by being present in the library.
            let known =
                !matches!(account, Account::Unknown) && !matches!(wanted.account, Account::Unknown);
            if same_account(account, &wanted.account)
                && (*id == source || occupied.contains(id) || known)
            {
                limit = limit
                    .min(self.lease(*id).limit)
                    .min(self.limits.get(id).copied().unwrap_or(1));
            }
        }
        iptv_core::live::upstream_count(inputs) <= limit as usize
    }
}
struct ContextEntry {
    pointer: usize,

    value: iptv_guide::playback::PlaybackContext,
}
#[derive(Default)]
struct Execution {
    generation: u64,
    started: bool,
    shutdown: CancelToken,
}
/// Cancellation and serialization for one viewing surface's preparation.
type SurfacePreparation = (CancelToken, Arc<tokio::sync::Mutex<()>>);

#[derive(Default)]
pub(crate) struct State {
    host: Mutex<Option<Arc<crate::store_service::Service>>>,
    data: Mutex<Data>,
    changed: Condvar,

    execution: Mutex<Execution>,
    contexts: Mutex<HashMap<i64, ContextEntry>>,
    inputs_changed: tokio::sync::Notify,

    // Connection IDs belong to this directory-owned registry, including retries.
    next_input: AtomicU64,
    next_preparation: AtomicU64,
    preparations: Mutex<HashMap<usize, SurfacePreparation>>,
    #[cfg(test)]
    preparation_arrivals: Mutex<HashMap<usize, tokio::sync::oneshot::Sender<()>>>,
    #[cfg(all(test, feature = "test-support"))]
    account_refresh: Mutex<Option<Arc<crate::testing::GateState>>>,
}
impl State {
    const STOP_LIMIT: Duration = Duration::from_secs(15);

    fn lock(&self) -> std::sync::MutexGuard<'_, Data> {
        self.data
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
    fn execution(&self) -> std::sync::MutexGuard<'_, Execution> {
        self.execution
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
    fn is_stopping(&self) -> bool {
        let execution = self.execution();
        execution.started && execution.shutdown.is_canceled() && !self.lock().stopped
    }
    pub(crate) fn set_shutdown_phase(&self, phase: ShutdownPhase) {
        self.lock().shutdown_phase = phase;
    }

    pub(crate) fn stop(&self) -> bool {
        self.stop_with_diagnostics().stopped
    }

    pub(crate) fn stop_with_diagnostics(&self) -> host::StopDiagnostics {
        self.stop_with_limit_diagnostics(Self::STOP_LIMIT)
    }

    fn request_shutdown(&self) -> Option<u64> {
        self.cancel_all_preparations();
        let execution = self.execution();
        if !execution.started {
            return None;
        }
        execution.shutdown.cancel();
        Some(execution.generation)
    }

    fn stop_with_limit_diagnostics(&self, limit: Duration) -> host::StopDiagnostics {
        self.wait_for_shutdown(self.request_shutdown().unwrap_or(0), limit)
    }

    fn wait_for_shutdown(&self, generation: u64, limit: Duration) -> host::StopDiagnostics {
        // A replacement may already be running when this waiter wakes. Wait
        // for the execution we canceled, rather than its successor's flag.
        match self
            .changed
            .wait_timeout_while(self.lock(), limit, |d| d.completed_run < generation)
        {
            Ok((data, _)) => host::StopDiagnostics {
                stopped: data.completed_run >= generation,
                canceled_generation: generation,
                completed_generation: data.completed_run,
                phase: data.shutdown_phase.as_str(),
            },
            Err(poisoned) => {
                let (data, _) = poisoned.into_inner();
                host::StopDiagnostics {
                    stopped: data.completed_run >= generation,
                    canceled_generation: generation,
                    completed_generation: data.completed_run,
                    phase: data.shutdown_phase.as_str(),
                }
            }
        }
    }
}

pub(crate) struct OwnerState {
    shared: Arc<State>,
    detached: std::cell::Cell<bool>,
}
impl OwnerState {
    pub(crate) fn new(shared: Arc<State>) -> Self {
        Self {
            shared,
            detached: std::cell::Cell::new(false),
        }
    }
    pub(crate) fn shared(&self) -> &std::sync::Arc<State> {
        &self.shared
    }
    pub(crate) fn is_detached(&self) -> bool {
        self.detached.get()
    }
    pub(crate) fn detach_ui(&self) {
        if !self.detached.replace(true) {
            self.shared.detach_ui();
        }
    }
}

// Android app sandboxes prohibit hard links. Linux's no-replace rename keeps
// finalization atomic without overwriting previously acknowledged media.
impl Runtime {
    /// The allowance the recording host learned for `source`'s provider.
    pub(crate) fn recorded_provider_limit(&self, source: SourceId) -> Option<u32> {
        self.recordings
            .shared()
            .lock()
            .provider_limits
            .get(&source.0)
            .copied()
    }

    /// The shown playlist's account reported the streams it allows at once
    /// (`limit`): admission counts with it from now on, not from the next
    /// periodic [`Runtime::sync_recording_contexts`].
    pub(crate) fn account_streams_reported(&self, limit: Option<u32>) {
        let (Some(source), Some(limit)) = (self.catalog.shown_source(), limit) else {
            return;
        };
        if self.recordings.is_detached() {
            return;
        }
        let settings = self.services().settings();
        let mut data = self.recordings.shared().lock();
        data.provider_limits.insert(source.0, limit);
        if data.limits.contains_key(&source.0) {
            data.limits
                .insert(source.0, connection_limit(&settings, Some(limit)));
        }
    }

    pub fn start_recordings(&self) {
        self.start_recording_host();
    }
    /// Synchronize imported sessions/limits without sharing UI-owned Rc state.
    pub fn sync_recording_contexts(&self) {
        if self.recordings.is_detached() {
            return;
        }
        if let Some(host) = self
            .recordings
            .shared()
            .host
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .as_ref()
        {
            *host
                .accept()
                .shared_settings()
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner) =
                Some(self.services().settings());
        }
        let mut data = self.recordings.shared().lock();
        if let (Some(source), Some(limit)) =
            (self.catalog.shown_source(), self.catalog.account_streams())
        {
            data.provider_limits.insert(source.0, limit);
        }
        for (source, limit) in self.catalog.provider_limits().borrow().iter() {
            if let Some(limit) = limit {
                data.provider_limits.insert(source.0, *limit);
            }
        }
        let mut contexts = self
            .recordings
            .shared()
            .contexts
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut keep = |source: SourceId, schedule: &iptv_guide::EpgSchedule| {
            let Some(context) = schedule.shared_playback() else {
                return;
            };
            let Some(_config) = crate::library::source_details(self, source).map(|s| s.config)
            else {
                return;
            };
            let pointer = std::rc::Rc::as_ptr(&context) as usize;
            if let Some(entry) = contexts
                .get_mut(&source.0)
                .filter(|entry| entry.pointer == pointer)
            {
                // Reauthentication updates the shared session, but cannot relabel an
                // old context with credentials edited after that import.
                entry.value = (*context).clone();
            } else {
                contexts.insert(
                    source.0,
                    ContextEntry {
                        pointer,

                        value: (*context).clone(),
                    },
                );
            }
        };
        for (source, schedule) in self.catalog.schedule_parts().borrow().iter() {
            keep(*source, schedule);
        }
        if let Some(single) = self.catalog.single_schedule().borrow().as_ref() {
            keep(single.source, &single.schedule);
            if let Some(limit) = single.limit {
                data.provider_limits.insert(single.source.0, limit);
            }
        }
    }
    /// The external player replaces the primary viewer and keeps its own
    /// account claim even when Android suspends its native surfaces.
    pub fn reserve_external_viewing(&self, source: SourceId) -> Option<Box<dyn Send>> {
        if self.recordings.is_detached() {
            return None;
        }
        struct ExternalViewer(Arc<State>);
        impl Drop for ExternalViewer {
            fn drop(&mut self) {
                self.0.lock().external_viewer.take();
            }
        }
        let mut data = self.recordings.shared().lock();
        if data.external_viewer.is_some() || !data.capacity(source.0, Some(0)) {
            return None;
        }
        data.external_viewer = Some(data.lease(source.0));
        Some(Box::new(ExternalViewer(self.recordings.shared().clone())))
    }

    /// Reserves a Cast session's upstream slot while replacing the main viewer.
    /// The HLS relay opens its input after the local transport has retired.
    pub fn reserve_cast_viewing(&self, source: SourceId) -> Option<Box<dyn Send>> {
        if self.recordings.is_detached() {
            return None;
        }
        struct Claim(Arc<State>, u64);
        impl Drop for Claim {
            fn drop(&mut self) {
                self.0.lock().cast_viewers.remove(&self.1);
            }
        }
        let mut data = self.recordings.shared().lock();
        if !data.capacity(source.0, Some(0)) {
            return None;
        }
        let id = self
            .recordings
            .shared()
            .next_input
            .fetch_add(1, Ordering::Relaxed);
        let lease = data.lease(source.0);
        data.cast_viewers.insert(id, lease);
        Some(Box::new(Claim(self.recordings.shared().clone(), id)))
    }

    /// Called before changing a viewing surface, including multiview. A retry of
    /// an existing surface retains its reservation; PiP adds no reservation.
    pub fn reserve_viewing(&self, surface: usize, source: SourceId) -> bool {
        if self.recordings.is_detached() {
            return false;
        }
        let mut data = self.recordings.shared().lock();
        if (data.external_viewer.is_some() || !data.cast_viewers.is_empty())
            && !data.capacity(source.0, Some(surface))
        {
            return false;
        }
        self.recordings.shared().cancel_preparation(surface);
        let lease = data.lease(source.0);
        data.suspended_viewers.remove(&surface);
        *data.viewer_revision.entry(surface).or_default() += 1;
        data.viewers.insert(surface, lease);
        drop(data);
        self.retire_previous_viewing(surface);
        true
    }
    pub fn release_viewing(&self, surface: usize) {
        self.recordings.shared().cancel_preparation(surface);
        if self.recordings.is_detached() {
            return;
        }
        let mut data = self.recordings.shared().lock();
        *data.viewer_revision.entry(surface).or_default() += 1;
        data.force_fresh.remove(&surface);
        data.viewers.remove(&surface);
        data.suspended_viewers.remove(&surface);
        drop(data);
        self.retire_previous_viewing(surface);
    }
    /// Marks `surface`'s next live reservation as a recovery open: it will not
    /// reuse its own prior input, while keeping its viewer lease in place until
    /// `reserve_live_viewing` so replacement admission excludes its retiring
    /// sole input from account capacity.
    pub fn begin_viewing_recovery(&self, surface: usize) {
        self.recordings.shared().cancel_preparation(surface);
        if self.recordings.is_detached() {
            return;
        }
        let mut data = self.recordings.shared().lock();
        data.force_fresh.insert(surface);
    }
}

async fn refresh_accounts(
    services: &Services,
    state: &State,
) -> Result<(), crate::model::StoreError> {
    #[cfg(all(test, feature = "test-support"))]
    let pause = state.account_refresh.lock().unwrap().take();
    let sources = services
        .read(move |store| {
            #[cfg(all(test, feature = "test-support"))]
            if let Some(pause) = pause {
                pause.pause();
            }
            store
                .sources()?
                .into_iter()
                .map(|source| {
                    let Some(stored) = store.source(source.id)? else {
                        return Ok(None);
                    };
                    let incarnation = store.source_incarnation(source.id)?;
                    Ok(Some((stored, incarnation)))
                })
                .collect::<iptv_store_sqlite::Result<Vec<_>>>()
        })
        .await?;
    let settings = services.settings();
    let mut data = state.lock();
    let previous_accounts = std::mem::take(&mut data.accounts);
    let previous_incarnations = std::mem::take(&mut data.source_incarnations);
    data.limits.clear();
    data.scopes.clear();
    for (source, incarnation) in sources.into_iter().flatten() {
        let account = account(&source.source.config);
        if previous_incarnations
            .get(&source.id.0)
            .is_some_and(|old| old != &incarnation)
            || previous_accounts
                .get(&source.id.0)
                .is_some_and(|old| old != &account)
        {
            data.provider_limits.remove(&source.id.0);
        }
        let limit = connection_limit(&settings, data.provider_limits.get(&source.id.0).copied());
        data.scopes.insert(
            source.id.0,
            (incarnation.clone(), source.source.config.clone()),
        );
        data.accounts.insert(source.id.0, account);
        data.source_incarnations.insert(source.id.0, incarnation);
        data.limits.insert(source.id.0, limit);
    }
    let current = data
        .accounts
        .keys()
        .copied()
        .collect::<std::collections::HashSet<_>>();
    data.provider_limits
        .retain(|source, _| current.contains(source));
    Ok(())
}

/// The streams at once a playlist allows (#482): the number chosen in
/// Settings, or with Automatic the allowance its provider reports, else
/// [`DEFAULT_STREAMS`].
pub(crate) fn connection_limit(settings: &iptv_settings::Settings, observed: Option<u32>) -> u32 {
    let chosen = settings.int(
        iptv_settings::keys::PLAYLISTS_MAX_CONNECTIONS,
        &iptv_settings::Target::Global,
    );
    if chosen > 0 {
        return chosen.clamp(1, 20) as u32;
    }
    observed
        .filter(|limit| *limit > 0)
        .unwrap_or(DEFAULT_STREAMS)
}

/// Automatic's streams at once for a provider that reports none (an M3U
/// playlist, a portal): multiview's second tile, or a second window.
pub(crate) const DEFAULT_STREAMS: u32 = 2;

async fn run(services: Services, state: Arc<State>, shutdown: CancelToken) {
    loop {
        state.set_shutdown_phase(ShutdownPhase::RetiringUnusedInputs);
        state.retire_unused().await;
        if !services.is_current() || shutdown.is_canceled() {
            {
                let mut data = state.lock();
                data.viewers.clear();
                data.suspended_viewers.clear();
                data.external_viewer = None;
                data.cast_viewers.clear();
            }
            state.set_shutdown_phase(ShutdownPhase::RetiringUnusedInputsAtShutdown);
            state.retire_unused().await;
            break;
        }
        state.set_shutdown_phase(ShutdownPhase::RefreshAccounts);
        tokio::select! {
            biased;
            _ = shutdown.canceled() => continue,
            result = refresh_accounts(&services, &state) => {
                if let Err(error) = result {
                    log::warn!("iptv live: account refresh failed: {error}");
                }
            }
        }
        state.set_shutdown_phase(ShutdownPhase::IdleWait);
        tokio::select! {
            _ = shutdown.canceled() => {},
            _ = tokio::time::sleep(Duration::from_secs(1)) => {},
        }
    }
}
