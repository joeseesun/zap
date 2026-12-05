//! Feature store for the recordings library, active recording indicators,
//! and Record now / Stop / Delete workflows.

use std::rc::Rc;
use std::time::Duration;

use iptv_core::guide::Program;
use iptv_core::on_demand::Progress;
use iptv_core::playback::PlaySource;
use iptv_core::recording::{Job, JobId, Request, RetiredSchedule, Status};
use iptv_library::SourceId;
use iptv_nav::Action;
use iptv_presentation::capabilities::{RecordNow, RecordingsLibrary};
use iptv_presentation::menu::{MenuItem, Origin};
use iptv_presentation::recording::{ActionOutcome, Screen, request_refusal_message};
use nsh_core::prelude::*;

use crate::stores::ports::{BoxFuture, NoticePort, StoreNotice, TaskPort};

/// Typed action offered on a recording job row or action sheet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RecordingAction {
    Cancel,
    Stop,
    Play,
    Resume,
    PlayFromBeginning,
    StopPlayback,
    Delete,
}

/// The least Record now asks for. The program on now can end within seconds
/// (a channel without guide data shows hour slots, so at hh:59:59 its slot
/// ends at the next hour), and the recorder takes up a due job only on its
/// next pass, about a second later: a shorter window ended Missed with
/// nothing captured (#488).
const RECORD_NOW_MIN_SECS: i64 = 60;
/// What Record now captures when the program on now has ended or ends
/// within [`RECORD_NOW_MIN_SECS`].
const RECORD_NOW_FALLBACK_SECS: i64 = 3600;

/// Record now captures from `now` to the program's end, or for the fallback
/// hour when that end is less than a minute away.
fn record_now_window(request: &mut Request, now: i64) {
    request.start = now;
    if request.end < now + RECORD_NOW_MIN_SECS {
        request.end = now + RECORD_NOW_FALLBACK_SECS;
    }
}

/// The active job must belong to the selected occurrence. A scheduled job
/// matches its exact window. A started one matches when it began during the
/// occurrence and runs at least to its end: Record now in a program's last
/// minute records the fallback hour ([`record_now_window`]), and the menu must
/// still offer to stop it.
fn occurrence_job(request: &Request, jobs: Vec<Job>) -> Option<Job> {
    jobs.into_iter()
        .filter(|job| {
            job.source_current
                && job.status.active()
                && job.request.source == request.source
                && job.request.channel == request.channel
                && match job.status {
                    Status::Scheduled => {
                        job.request.start == request.start && job.request.end == request.end
                    }
                    _ => {
                        (request.start..request.end).contains(&job.request.start)
                            && job.request.end >= request.end
                    }
                }
        })
        .max_by_key(|job| job.status == Status::Recording)
}

/// Narrow runtime and host port for [`RecordingsStore`].
pub(crate) trait RecordingsPort {
    fn has_workers(&self) -> bool;
    fn is_android(&self) -> bool;
    fn is_ipad(&self) -> bool;
    fn performance_probe_enabled(&self) -> bool;
    fn record_now_capability(&self) -> RecordNow;
    fn recordings_library_policy(&self) -> RecordingsLibrary;
    fn start_recordings(&self);
    fn sync_recording_contexts(&self);
    fn recording_snapshot(&self) -> Vec<Job>;
    fn recording_jobs(&self) -> BoxFuture<Result<Vec<Job>, ()>>;
    fn recording_progress_points(&self) -> BoxFuture<Vec<(JobId, Progress)>>;
    fn recording_progress(&self, id: JobId) -> BoxFuture<Progress>;
    fn retired_recording_schedules(&self) -> BoxFuture<Vec<RetiredSchedule>>;
    fn announce_retired_recordings(&self) -> BoxFuture<bool>;
    fn dismiss_retired_recording_schedules(&self) -> BoxFuture<Result<(), ()>>;
    fn schedule_recording(&self, request: Request) -> BoxFuture<Result<(), Option<&'static str>>>;
    fn open_recording(&self, id: JobId) -> BoxFuture<Result<PlaySource, ()>>;
    fn delete_recording(&self, id: JobId) -> BoxFuture<Result<(), ()>>;
    fn stop_recording(&self, id: JobId) -> BoxFuture<Result<(), ()>>;
    fn request_notification_permission(&self) -> BoxFuture<()>;
    fn notify_start_notice(&self);
    fn notify_reason(&self, reason: &str);
    fn channel_owner(&self, channel: usize) -> Option<(SourceId, String)>;
    fn program_window(&self, start: i32, end: i32) -> (i64, i64);
    fn origin_is_live(&self, origin: Origin, now_minute: i32) -> bool;
    fn origin_request(&self, origin: Origin) -> Option<(Request, i64)>;
    fn wall_unix(&self) -> i64;
    fn local_offset_minutes(&self, unix: i64) -> i32;
}

/// Cross-feature hooks needed by [`RecordingsStore`].
#[derive(Clone)]
#[allow(clippy::type_complexity)]
pub(crate) struct RecordingsHooks {
    pub(crate) request_parental: Rc<dyn Fn(iptv_core::parental::Target, Box<dyn FnOnce()>)>,
    pub(crate) playing_recorded: Rc<dyn Fn() -> Option<(JobId, String)>>,
    pub(crate) playing_live_channel: Rc<dyn Fn() -> Option<usize>>,
    pub(crate) flush_on_demand: Rc<dyn Fn()>,
    pub(crate) play_recording: Rc<dyn Fn(Job, PlaySource, u64)>,
    pub(crate) stop_playback: Rc<dyn Fn()>,
    pub(crate) return_to_player: Rc<dyn Fn()>,
    pub(crate) focused_guide_origin: Rc<dyn Fn() -> Option<Origin>>,
    pub(crate) now_minute: Rc<dyn Fn() -> i32>,
    pub(crate) is_fullscreen: Rc<dyn Fn() -> bool>,
    pub(crate) close_description: Rc<dyn Fn()>,
}

struct RecordingsDeps {
    port: Rc<dyn RecordingsPort>,
    tasks: Rc<dyn TaskPort>,
    notices: Rc<dyn NoticePort>,
    hooks: RecordingsHooks,
}

/// Store for the recordings library screen and Record now actions.
#[derive(Clone, Copy)]
pub(crate) struct RecordingsStore {
    owner: Owner,
    screen: Signal<Screen>,
    open: Memo<bool>,
    deps: Stored<RecordingsDeps>,
}

impl RecordingsStore {
    pub(crate) fn new(
        port: impl RecordingsPort + 'static,
        tasks: impl TaskPort + 'static,
        notices: impl NoticePort + 'static,
        hooks: RecordingsHooks,
    ) -> Self {
        let screen = signal(Screen::default());
        let open = computed(move || screen.with(|s| s.open));
        Self {
            owner: Owner::current(),
            screen,
            open,
            deps: stored(RecordingsDeps {
                port: Rc::new(port),
                tasks: Rc::new(tasks),
                notices: Rc::new(notices),
                hooks,
            }),
        }
    }

    fn port(&self) -> Rc<dyn RecordingsPort> {
        self.deps.with(|d| Rc::clone(&d.port))
    }

    fn tasks(&self) -> Rc<dyn TaskPort> {
        self.deps.with(|d| Rc::clone(&d.tasks))
    }

    fn notices(&self) -> Rc<dyn NoticePort> {
        self.deps.with(|d| Rc::clone(&d.notices))
    }

    fn hooks(&self) -> RecordingsHooks {
        self.deps.with(|d| d.hooks.clone())
    }

    pub(crate) fn is_open(&self) -> bool {
        self.open.get()
    }

    pub(crate) fn library_offered(&self) -> bool {
        let port = self.port();
        port.has_workers()
            && port
                .recordings_library_policy()
                .shown(self.screen.with(|s| !s.jobs.is_empty()))
    }

    pub(crate) fn open(&self) {
        if !untracked(|| self.library_offered()) {
            return;
        }
        self.screen.update(Screen::open);
        self.reload();
    }

    pub(crate) fn close(&self) {
        self.screen.update(Screen::close);
    }

    pub(crate) fn back(&self) -> bool {
        self.screen.update(Screen::back);
        true
    }

    fn reload(&self) {
        if !self.owner.is_live() {
            return;
        }
        let mut generation = 0;
        self.screen.update(|s| generation = s.begin_reload());
        let store = *self;
        let port = self.port();
        self.tasks().spawn(Box::pin(async move {
            let result = port.recording_jobs().await;
            let points = port.recording_progress_points().await;
            let retired = port.retired_recording_schedules().await;
            if !store.owner.is_live() {
                return;
            }
            store.screen.update(|s| {
                s.finish_reload(
                    generation,
                    result.map_err(|()| "Recordings could not be loaded"),
                    points,
                    retired,
                );
            });
        }));
    }

    fn announce_retired_once(&self) {
        let port = self.port();
        let notices = self.notices();
        self.tasks().spawn(Box::pin(async move {
            if port.announce_retired_recordings().await {
                notices.notify(StoreNotice::ScheduledRecordingRemoved);
            }
        }));
    }

    pub(crate) fn on_startup_recovered(&self) {
        self.port().start_recordings();
        self.announce_retired_once();
    }

    pub(crate) fn bind(&self) {
        let port = self.port();
        port.start_recordings();
        self.announce_retired_once();
        let store = *self;
        effect(move || {
            if store.open.get() {
                return;
            }
            untracked(|| {
                if store.screen.with(|s| s.retired.is_empty()) {
                    return;
                }
                store.screen.update(Screen::dismiss_retired);
                let port = store.port();
                store.tasks().spawn(Box::pin(async move {
                    if port.dismiss_retired_recording_schedules().await.is_err() {
                        log::warn!("iptv recordings: keeping the retired schedule list");
                    }
                }));
            });
        });
        if port.performance_probe_enabled() {
            return;
        }
        self.tasks().spawn(Box::pin(async move {
            loop {
                timer(Duration::from_secs(1)).await;
                if !store.owner.is_live() {
                    return;
                }
                port.sync_recording_contexts();
                store.reload();
            }
        }));
    }

    pub(crate) fn available(&self, channel: usize) -> bool {
        let port = self.port();
        port.has_workers() && port.channel_owner(channel).is_some()
    }

    pub(crate) fn badge(&self, channel: usize, program: Program) -> &'static str {
        if self.screen.with(|s| s.jobs.is_empty()) {
            return "";
        }
        let port = self.port();
        let Some((source, key)) = port.channel_owner(channel) else {
            return "";
        };
        let (start, end) = port.program_window(program.start, program.end);
        let recording = self.screen.with(|s| {
            s.jobs.iter().any(|j| {
                j.status == Status::Recording
                    && j.bytes > 0
                    && j.source_current
                    && j.request.source == source.0
                    && j.request.channel == key
                    && j.request.start < end
                    && j.request.end > start
            })
        });
        if recording { "● " } else { "" }
    }

    pub(crate) fn details_can_record(&self, origin: Origin, now_minute: i32) -> bool {
        self.port().record_now_capability() == RecordNow::Direct
            && self.available(origin.channel)
            && self.port().origin_is_live(origin, now_minute)
    }

    pub(crate) fn record_details(&self, origin: Origin) {
        let now = (self.hooks().now_minute)();
        if !self.details_can_record(origin, now) {
            return;
        }
        (self.hooks().close_description)();
        self.start_origin(origin, true);
    }

    fn playing_channel(&self) -> Option<(i64, String)> {
        let channel = (self.hooks().playing_live_channel)()?;
        self.port()
            .channel_owner(channel)
            .map(|(source, key)| (source.0, key))
    }

    pub(crate) fn recording_active(&self) -> bool {
        let Some((source, channel)) = self.playing_channel() else {
            return false;
        };
        let now = self.port().wall_unix();
        self.screen.with(|s| {
            s.starting
                .as_ref()
                .is_some_and(|r| r.source == source && r.channel == channel)
                || s.active_on(source, &channel, now).is_some()
        })
    }

    pub(crate) fn current(&self) {
        if !untracked(|| self.port().record_now_capability()).offered() {
            return;
        }
        if (self.hooks().is_fullscreen)() {
            self.toggle_current();
            return;
        }
        let Some(origin) = (self.hooks().focused_guide_origin)() else {
            self.open();
            return;
        };
        let now = (self.hooks().now_minute)();
        if !(self.available(origin.channel) && self.port().origin_is_live(origin, now)) {
            self.notices()
                .notify(StoreNotice::OnlyProgramOnNowCanRecord);
            return;
        }
        self.remember(origin);
        self.start_origin(origin, true);
    }

    pub(crate) fn toggle_current(&self) {
        if self
            .screen
            .with_untracked(|s| s.busy || s.starting.is_some())
        {
            return;
        }
        let Some((source, channel)) = self.playing_channel() else {
            return;
        };
        let now = self.port().wall_unix();
        let job = self
            .screen
            .with_untracked(|s| s.active_on(source, &channel, now).cloned());
        if let Some(job) = job {
            self.execute(job, false, RecordingAction::Stop);
        } else {
            self.record_now();
        }
    }

    fn record_now(&self) {
        let Some(channel) = untracked(|| (self.hooks().playing_live_channel)()) else {
            return;
        };
        self.start_origin(
            Origin {
                channel,
                program_start: (self.hooks().now_minute)(),
            },
            false,
        );
    }

    pub(crate) fn record_origin(&self, origin: Origin) {
        self.start_origin(origin, true);
    }

    fn start_origin(&self, origin: Origin, remembered: bool) {
        let port = self.port();
        if self.screen.with_untracked(|s| s.busy)
            || !untracked(|| port.record_now_capability()).offered()
        {
            return;
        }
        let context = remembered
            .then(|| {
                self.screen.with_untracked(|s| {
                    s.context
                        .as_ref()
                        .filter(|(saved, _)| *saved == origin)
                        .map(|(_, request)| request.clone())
                })
            })
            .flatten();
        let Some(mut request) = context.or_else(|| port.origin_request(origin).map(|(r, _)| r))
        else {
            self.notices().notify(StoreNotice::ChooseAvailableChannel);
            return;
        };
        let now = port.wall_unix();
        if port.recording_snapshot().iter().any(|job| {
            job.source_current
                && job.status.active()
                && job.request.source == request.source
                && job.request.channel == request.channel
                && job.request.start <= now
                && job.request.end > now
        }) {
            self.notices().notify(StoreNotice::RecordingStarted);
            return;
        }
        record_now_window(&mut request, now);
        let target = iptv_core::parental::Target::live(request.source, request.channel.clone());
        let store = *self;
        (self.hooks().request_parental)(
            target,
            Box::new(move || {
                if store.owner.is_live() {
                    store.start(request);
                }
            }),
        );
    }

    fn channel_action(&self, origin: Origin) -> Option<(MenuItem, Option<Job>)> {
        if !self.available(origin.channel) {
            return None;
        }
        let port = self.port();
        let (mut request, program_start) = port.origin_request(origin)?;
        request.start = program_start;
        if let Some(job) = occurrence_job(&request, port.recording_snapshot()) {
            let item = if job.status == Status::Recording {
                MenuItem::StopRecording
            } else {
                MenuItem::CancelRecording
            };
            return Some((item, Some(job)));
        }
        let now = (self.hooks().now_minute)();
        (port.origin_is_live(origin, now) && port.record_now_capability().offered())
            .then_some((MenuItem::RecordNow, None))
    }

    pub(crate) fn channel_menu_action(&self, origin: Origin) -> Option<MenuItem> {
        self.channel_action(origin).map(|(item, _)| item)
    }

    pub(crate) fn perform_channel_action(&self, origin: Origin, item: MenuItem) -> bool {
        let Some((current, job)) = self.channel_action(origin) else {
            return false;
        };
        if current != item {
            return false;
        }
        match (current, job) {
            (MenuItem::StopRecording, Some(job)) => {
                self.execute(job, false, RecordingAction::Stop);
            }
            (MenuItem::CancelRecording, Some(job)) => {
                self.execute(job, false, RecordingAction::Cancel);
            }
            (MenuItem::RecordNow, _) => self.start_origin(origin, false),
            _ => return false,
        }
        true
    }

    pub(crate) fn remember(&self, origin: Origin) {
        let request = self.port().origin_request(origin).map(|(r, _)| r);
        self.screen.update(|s| s.remember_context(origin, request));
    }

    fn start(&self, mut request: Request) {
        let port = self.port();
        let now = port.wall_unix();
        request.start = request.start.max(now);
        if let Err(refusal) = request.validate(now) {
            let message = request_refusal_message(refusal);
            port.notify_reason(message);
            self.screen.update(|s| s.show_error(message));
            return;
        }
        self.screen.update(|s| s.begin_start(request.clone()));
        let store = *self;
        let tasks = self.tasks();
        self.tasks().spawn(Box::pin(async move {
            let result = port.schedule_recording(request).await;
            match &result {
                Ok(()) => {
                    port.notify_start_notice();
                    if port.is_android() {
                        tasks.spawn(port.request_notification_permission());
                    }
                }
                Err(reason) => {
                    port.notify_reason(reason.unwrap_or("Recording action failed"));
                }
            }
            let jobs = if result.is_ok() {
                port.recording_jobs().await.ok()
            } else {
                None
            };
            let error = result.err().map(|reason| {
                reason
                    .filter(|r| iptv_presentation::i18n::is_cataloged(r))
                    .unwrap_or("Recording action failed")
            });
            if !store.owner.is_live() {
                return;
            }
            store.screen.update(|s| s.finish_start(jobs, error));
            store.reload();
        }));
    }

    pub(crate) fn select_job(&self, id: JobId) {
        if self.screen.with_untracked(|s| s.busy) {
            return;
        }
        self.screen.update(|s| s.select_job(id));
    }

    pub(crate) fn return_to_player(&self) {
        if self.screen.with_untracked(|s| s.busy) {
            return;
        }
        self.close();
        (self.hooks().return_to_player)();
    }

    pub(crate) fn activate_job(&self, id: JobId) {
        if self.screen.with_untracked(|s| s.busy) {
            return;
        }
        let job = self
            .screen
            .with_untracked(|s| s.jobs.iter().find(|j| j.id == id).cloned());
        let Some(job) = job else { return };
        if (self.hooks().playing_recorded)().is_some_and(|(playing_id, _)| playing_id == id) {
            self.return_to_player();
        } else if matches!(job.status, Status::Completed | Status::Partial) && job.bytes > 0 {
            self.screen.update(|s| s.focus_for_action(id));
            self.perform(0);
        } else {
            self.select_job(id);
        }
    }

    pub(crate) fn row_action(&self, id: JobId, action: RecordingAction) {
        if self.screen.with_untracked(|s| s.busy) {
            return;
        }
        let job = self
            .screen
            .with_untracked(|s| s.jobs.iter().find(|j| j.id == id).cloned());
        if let Some(job) = job {
            self.screen.update(|s| s.focus_for_action(id));
            self.execute(job, false, action);
        }
    }

    pub(crate) fn request_delete(&self, id: JobId) {
        if self.screen.with_untracked(|s| s.busy) {
            return;
        }
        self.screen.update(|s| s.request_delete(id));
    }

    pub(crate) fn confirm_delete(&self) {
        let job = self.screen.with_untracked(|s| {
            if s.busy || !s.confirm_delete {
                None
            } else {
                s.focused().cloned()
            }
        });
        if let Some(job) = job {
            self.execute(job, true, RecordingAction::Delete);
        }
    }

    pub(crate) fn actions_for(&self, job: &Job) -> Vec<RecordingAction> {
        match job.status {
            Status::Scheduled => vec![RecordingAction::Cancel],
            Status::Recording => vec![RecordingAction::Stop],
            Status::Completed | Status::Partial if job.bytes > 0 => {
                let playing = (self.hooks().playing_recorded)()
                    .is_some_and(|(playing_id, _)| playing_id == job.id);
                vec![
                    if playing {
                        RecordingAction::StopPlayback
                    } else if self.screen.with(|s| {
                        s.progress
                            .iter()
                            .any(|(id, p)| *id == job.id && p.resume_ms() > 0)
                    }) {
                        RecordingAction::Resume
                    } else {
                        RecordingAction::Play
                    },
                    RecordingAction::PlayFromBeginning,
                    RecordingAction::Delete,
                ]
            }
            _ => vec![RecordingAction::Delete],
        }
    }

    pub(crate) fn perform(&self, index: usize) {
        let (job, confirm) = self
            .screen
            .with_untracked(|s| (s.focused().cloned(), s.confirm_delete));
        let Some(job) = job else {
            return;
        };
        let Some(action) = self.actions_for(&job).get(index).copied() else {
            return;
        };
        if matches!(
            action,
            RecordingAction::Play | RecordingAction::Resume | RecordingAction::PlayFromBeginning
        ) {
            let target =
                iptv_core::parental::Target::live(job.request.source, job.request.channel.clone());
            let store = *self;
            (self.hooks().request_parental)(
                target,
                Box::new(move || {
                    if store.owner.is_live() {
                        store.execute(job, confirm, action);
                    }
                }),
            );
        } else {
            self.execute(job, confirm, action);
        }
    }

    fn execute(&self, job: Job, confirm: bool, action: RecordingAction) {
        let hooks = self.hooks();
        if action == RecordingAction::StopPlayback {
            (hooks.stop_playback)();
            return;
        }
        if action == RecordingAction::Delete && !confirm {
            self.request_delete(job.id);
            return;
        }
        if self.screen.with_untracked(|s| s.busy) {
            return;
        }
        self.screen.update(Screen::begin_action);
        let plays = matches!(
            action,
            RecordingAction::Play | RecordingAction::Resume | RecordingAction::PlayFromBeginning
        );
        if plays {
            (hooks.flush_on_demand)();
        }
        let store = *self;
        let port = self.port();
        let notices = self.notices();
        self.tasks().spawn(Box::pin(async move {
            let result = if plays {
                let progress = port.recording_progress(job.id).await;
                match port.open_recording(job.id).await {
                    Ok(source) => {
                        if !store.owner.is_live() {
                            return;
                        }
                        let resume_ms = if action == RecordingAction::PlayFromBeginning {
                            0
                        } else {
                            progress.resume_ms()
                        };
                        (hooks.play_recording)(job.clone(), source, resume_ms);
                        Ok(())
                    }
                    Err(()) => Err(()),
                }
            } else if action == RecordingAction::Delete {
                if !store.owner.is_live() {
                    return;
                }
                if untracked(|| (hooks.playing_recorded)())
                    .is_some_and(|(playing_id, _)| playing_id == job.id)
                {
                    (hooks.stop_playback)();
                }
                port.delete_recording(job.id).await
            } else {
                port.stop_recording(job.id).await
            };
            let jobs = if result.is_ok() {
                port.recording_jobs().await.ok()
            } else {
                None
            };
            let outcome = match result {
                Ok(()) if plays => ActionOutcome::Playing,
                Ok(()) => ActionOutcome::Changed,
                Err(()) if action == RecordingAction::Delete => {
                    ActionOutcome::Failed("Recording could not be deleted")
                }
                Err(()) => ActionOutcome::Failed(
                    "Recording action failed; check whether its file is available",
                ),
            };
            if !store.owner.is_live() {
                return;
            }
            let mut failure_notice = false;
            store
                .screen
                .update(|s| failure_notice = s.finish_action(jobs, outcome));
            if failure_notice {
                notices.notify(StoreNotice::RecordingActionFailed);
            }
            store.reload();
        }));
    }

    pub(crate) fn key(&self, action: Action) {
        if action == Action::Back {
            self.back();
            return;
        }
        if self.screen.with_untracked(|s| s.busy) {
            return;
        }
        if self.screen.with_untracked(|s| s.confirm_delete) {
            match action {
                Action::MoveLeft | Action::MoveRight | Action::MoveUp | Action::MoveDown => {
                    self.screen.update(Screen::toggle_delete_choice);
                }
                Action::Select => {
                    if self.screen.with_untracked(|s| s.delete_selected) {
                        self.confirm_delete();
                    } else {
                        self.back();
                    }
                }
                _ => {}
            }
            return;
        }
        if self.screen.with_untracked(|s| s.actions) {
            let length = self
                .screen
                .with_untracked(|s| s.focused().map(|j| self.actions_for(j).len()).unwrap_or(0));
            match action {
                Action::MoveUp => self.screen.update(Screen::previous_action),
                Action::MoveDown => self.screen.update(|s| s.next_action(length)),
                Action::Select => self.perform(self.screen.with_untracked(|s| s.action)),
                _ => {}
            }
        } else {
            match action {
                Action::MoveUp => self.screen.update(|s| s.move_focus(-1)),
                Action::MoveDown => self.screen.update(|s| s.move_focus(1)),
                Action::ShowMenu => {
                    if let Some(id) = self.screen.with_untracked(|s| s.focus) {
                        self.select_job(id);
                    }
                }
                Action::Select => {
                    if let Some(id) = self.screen.with_untracked(|s| s.focus) {
                        self.activate_job(id);
                    }
                }
                _ => {}
            }
        }
    }

    pub(crate) fn read_screen<R>(&self, f: impl FnOnce(&Screen) -> R) -> R {
        self.screen.with(f)
    }

    pub(crate) fn invalidate_context(&self, shifted: impl Fn(usize) -> bool) {
        self.screen.update(|s| s.invalidate_context(shifted));
    }

    pub(crate) fn playing_recorded(&self) -> Option<(JobId, String)> {
        (self.hooks().playing_recorded)()
    }

    pub(crate) fn is_ipad(&self) -> bool {
        self.port().is_ipad()
    }

    pub(crate) fn wall_unix(&self) -> i64 {
        self.port().wall_unix()
    }

    pub(crate) fn local_offset_minutes(&self, unix: i64) -> i32 {
        self.port().local_offset_minutes(unix)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::task::{Context, Poll, Waker};

    #[test]
    fn record_now_never_asks_for_a_window_the_recorder_cannot_claim() {
        let program = |end| Request {
            source: 1,
            channel: "generated-channel".into(),
            channel_name: "Generated channel".into(),
            title: "Generated program".into(),
            start: 1_800_000_000,
            end,
        };
        let now = 1_800_003_599;
        let mut request = program(1_800_003_600);
        record_now_window(&mut request, now);
        assert_eq!((request.start, request.end), (now, now + 3600));
        let mut request = program(now - 5);
        record_now_window(&mut request, now);
        assert_eq!(request.end, now + 3600);
        let mut request = program(now + 60);
        record_now_window(&mut request, now);
        assert_eq!((request.start, request.end), (now, now + 60));
    }

    #[test]
    fn channel_recording_matches_the_airing_and_owning_playlist() {
        let request = Request {
            source: 1,
            channel: "generated-channel".into(),
            channel_name: "Generated channel".into(),
            title: "Generated program".into(),
            start: 1_800_000_000,
            end: 1_800_003_600,
        };
        let job = Job {
            id: JobId(7),
            source_current: true,
            series_start: None,
            request: request.clone(),
            status: Status::Scheduled,
            bytes: 0,
            message: String::new(),
        };
        let mut next = job.clone();
        next.id = JobId(8);
        next.request.start += 3600;
        next.request.end += 3600;
        let mut other_playlist = job.clone();
        other_playlist.id = JobId(9);
        other_playlist.request.source = 2;
        assert_eq!(
            occurrence_job(&request, vec![next.clone(), other_playlist, job.clone()])
                .map(|job| job.id),
            Some(JobId(7)),
        );
        assert_eq!(occurrence_job(&request, vec![next]), None);
        let mut started = job.clone();
        started.status = Status::Recording;
        started.request.start += 1200;
        assert_eq!(
            occurrence_job(&request, vec![started.clone()]).map(|job| job.id),
            Some(JobId(7))
        );
        let mut extended = started.clone();
        extended.request.start = request.end - 30;
        extended.request.end = extended.request.start + 3600;
        assert_eq!(
            occurrence_job(&request, vec![extended.clone()]).map(|job| job.id),
            Some(JobId(7))
        );
        let following = Request {
            start: request.end,
            end: request.end + 3600,
            ..request.clone()
        };
        assert_eq!(occurrence_job(&following, vec![extended]), None);
        let mut shorter = started;
        shorter.request.end = request.end - 60;
        assert_eq!(occurrence_job(&request, vec![shorter]), None);
        let mut scheduled_longer = job;
        scheduled_longer.request.end += 60;
        assert_eq!(occurrence_job(&request, vec![scheduled_longer]), None);
    }

    #[derive(Default)]
    struct FakeState {
        jobs: RefCell<Vec<Job>>,
        deleted: RefCell<Vec<JobId>>,
        notices: RefCell<Vec<StoreNotice>>,
        tasks: RefCell<Vec<BoxFuture<()>>>,
        stopped_playback: Cell<usize>,
    }

    impl FakeState {
        fn drain(&self) {
            let waker = Waker::noop();
            let mut cx = Context::from_waker(waker);
            loop {
                let Some(mut fut) = self.tasks.borrow_mut().pop() else {
                    break;
                };
                assert!(matches!(fut.as_mut().poll(&mut cx), Poll::Ready(())));
            }
        }
    }

    struct FakePort(Rc<FakeState>);

    impl RecordingsPort for FakePort {
        fn has_workers(&self) -> bool {
            true
        }
        fn is_android(&self) -> bool {
            false
        }
        fn is_ipad(&self) -> bool {
            false
        }
        fn performance_probe_enabled(&self) -> bool {
            true
        }
        fn record_now_capability(&self) -> RecordNow {
            RecordNow::Direct
        }
        fn recordings_library_policy(&self) -> RecordingsLibrary {
            RecordingsLibrary::Shown
        }
        fn start_recordings(&self) {}
        fn sync_recording_contexts(&self) {}
        fn recording_snapshot(&self) -> Vec<Job> {
            self.0.jobs.borrow().clone()
        }
        fn recording_jobs(&self) -> BoxFuture<Result<Vec<Job>, ()>> {
            let jobs = self.0.jobs.borrow().clone();
            Box::pin(async move { Ok(jobs) })
        }
        fn recording_progress_points(&self) -> BoxFuture<Vec<(JobId, Progress)>> {
            Box::pin(async { Vec::new() })
        }
        fn recording_progress(&self, _id: JobId) -> BoxFuture<Progress> {
            Box::pin(async { Progress::default() })
        }
        fn retired_recording_schedules(&self) -> BoxFuture<Vec<RetiredSchedule>> {
            Box::pin(async { Vec::new() })
        }
        fn announce_retired_recordings(&self) -> BoxFuture<bool> {
            Box::pin(async { false })
        }
        fn dismiss_retired_recording_schedules(&self) -> BoxFuture<Result<(), ()>> {
            Box::pin(async { Ok(()) })
        }
        fn schedule_recording(
            &self,
            _request: Request,
        ) -> BoxFuture<Result<(), Option<&'static str>>> {
            Box::pin(async { Ok(()) })
        }
        fn open_recording(&self, _id: JobId) -> BoxFuture<Result<PlaySource, ()>> {
            Box::pin(async { Err(()) })
        }
        fn delete_recording(&self, id: JobId) -> BoxFuture<Result<(), ()>> {
            self.0.deleted.borrow_mut().push(id);
            self.0.jobs.borrow_mut().retain(|j| j.id != id);
            Box::pin(async { Ok(()) })
        }
        fn stop_recording(&self, _id: JobId) -> BoxFuture<Result<(), ()>> {
            Box::pin(async { Ok(()) })
        }
        fn request_notification_permission(&self) -> BoxFuture<()> {
            Box::pin(async {})
        }
        fn notify_start_notice(&self) {}
        fn notify_reason(&self, _reason: &str) {}
        fn channel_owner(&self, _channel: usize) -> Option<(SourceId, String)> {
            Some((SourceId(1), "ch-1".into()))
        }
        fn program_window(&self, start: i32, end: i32) -> (i64, i64) {
            (start as i64 * 60, end as i64 * 60)
        }
        fn origin_is_live(&self, _origin: Origin, _now_minute: i32) -> bool {
            true
        }
        fn origin_request(&self, _origin: Origin) -> Option<(Request, i64)> {
            None
        }
        fn wall_unix(&self) -> i64 {
            1_800_000_000
        }
        fn local_offset_minutes(&self, _unix: i64) -> i32 {
            0
        }
    }

    impl TaskPort for FakePort {
        fn spawn(&self, task: BoxFuture<()>) {
            self.0.tasks.borrow_mut().push(task);
        }
    }

    impl NoticePort for FakePort {
        fn notify(&self, notice: StoreNotice) {
            self.0.notices.borrow_mut().push(notice);
        }
    }

    #[test]
    fn open_reload_and_confirm_delete_updates_store_state() {
        let rt = nsh_core::element::Runtime::default();
        let _entered = rt.enter();
        let (_root, ()) = nsh_core::element::create_root(|| {
            let state = Rc::new(FakeState::default());
            state.jobs.borrow_mut().push(Job {
                id: JobId(1),
                source_current: true,
                series_start: None,
                request: Request {
                    source: 1,
                    channel: "ch-1".into(),
                    channel_name: "Channel 1".into(),
                    title: "Show".into(),
                    start: 1_800_000_000,
                    end: 1_800_003_600,
                },
                status: Status::Completed,
                bytes: 2048,
                message: String::new(),
            });
            let s_stop = Rc::clone(&state);
            let store = RecordingsStore::new(
                FakePort(Rc::clone(&state)),
                FakePort(Rc::clone(&state)),
                FakePort(Rc::clone(&state)),
                RecordingsHooks {
                    request_parental: Rc::new(|_, done| done()),
                    playing_recorded: Rc::new(|| None),
                    playing_live_channel: Rc::new(|| None),
                    flush_on_demand: Rc::new(|| {}),
                    play_recording: Rc::new(|_, _, _| {}),
                    stop_playback: Rc::new(move || {
                        s_stop
                            .stopped_playback
                            .set(s_stop.stopped_playback.get() + 1);
                    }),
                    return_to_player: Rc::new(|| {}),
                    focused_guide_origin: Rc::new(|| None),
                    now_minute: Rc::new(|| 0),
                    is_fullscreen: Rc::new(|| false),
                    close_description: Rc::new(|| {}),
                },
            );
            store.open();
            assert!(store.is_open());
            state.drain();
            assert_eq!(store.read_screen(|s| s.jobs.len()), 1);

            store.request_delete(JobId(1));
            assert!(store.read_screen(|s| s.confirm_delete));
            store.confirm_delete();
            state.drain();
            assert_eq!(*state.deleted.borrow(), vec![JobId(1)]);
            assert!(store.read_screen(|s| s.jobs.is_empty()));
        });
    }
}
