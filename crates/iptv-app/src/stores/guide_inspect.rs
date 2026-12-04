//! Feature store for read-only guide coverage and candidate inspection.

use std::rc::Rc;

use iptv_epg::FeedId;
use iptv_import::CancelToken;
use iptv_library::{
    SourceId, guide_repair::Target as RepairTarget, inspection::Cursor, inspection::*,
};
use iptv_nav::Action;
use iptv_presentation::library::guide_inspect::{Mode, Reply, Row, Screen};
use nsh_core::prelude::*;

use crate::stores::ports::{BoxFuture, KeyboardPort, TaskPort};

/// Target of a staged guide probe requested by [`GuideInspectStore`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum InspectProbeTarget {
    Configured(FeedId),
    Supplied(String),
}

/// Narrow runtime/host port for guide coverage and candidate inspection.
pub(crate) trait GuideInspectPort {
    fn has_workers(&self) -> bool;
    fn now_unix(&self) -> i64;
    fn local_offset_minutes(&self, unix: i64) -> i32;
    fn epg_audit(
        &self,
        query: Query,
        window: TimeWindow,
        cancel: CancelToken,
    ) -> BoxFuture<InspectionResult<Page<Coverage>>>;
    fn epg_candidates(
        &self,
        subject: ChannelRef,
        query: Query,
        cancel: CancelToken,
    ) -> BoxFuture<InspectionResult<Page<Candidate>>>;
    fn query_programs(
        &self,
        query: Query,
        window: TimeWindow,
        subject: Option<ChannelRef>,
        cancel: CancelToken,
    ) -> BoxFuture<InspectionResult<Page<ProgramInfo>>>;
    fn probe_feed(
        &self,
        source: SourceId,
        target: InspectProbeTarget,
        cancel: CancelToken,
    ) -> BoxFuture<InspectionResult<ProbeSummary>>;
    fn probe_candidates(
        &self,
        evidence: ProbeEvidence,
        query: String,
        after: Option<Cursor>,
        limit: u32,
        cancel: CancelToken,
    ) -> BoxFuture<InspectionResult<Page<Candidate>>>;
    fn probe_schedule(
        &self,
        evidence: ProbeEvidence,
        candidate: CandidateRef,
        window: TimeWindow,
        cancel: CancelToken,
    ) -> BoxFuture<InspectionResult<Vec<CandidateProgram>>>;
}

/// Cross-feature hooks from [`GuideInspectStore`] into the batch guide repair
/// workflow.
#[derive(Clone)]
pub(crate) struct GuideInspectHooks {
    pub(crate) add_repair: Rc<dyn Fn(ChannelRef, RepairTarget, TimeWindow)>,
    pub(crate) reopen_repair: Rc<dyn Fn()>,
    pub(crate) open_repair_history: Rc<dyn Fn(SourceId, TimeWindow)>,
}

struct GuideInspectDeps {
    port: Rc<dyn GuideInspectPort>,
    tasks: Rc<dyn TaskPort>,
    keyboard: Rc<dyn KeyboardPort>,
    hooks: GuideInspectHooks,
}

/// Store for the guide coverage / candidate inspection screen.
#[derive(Clone, Copy)]
pub(crate) struct GuideInspectStore {
    owner: Owner,
    screen: Signal<Option<Screen>>,
    cancel: Stored<Option<CancelToken>>,
    deps: Stored<GuideInspectDeps>,
}

impl GuideInspectStore {
    pub(crate) fn new(
        port: impl GuideInspectPort + 'static,
        tasks: impl TaskPort + 'static,
        keyboard: impl KeyboardPort + 'static,
        hooks: GuideInspectHooks,
    ) -> Self {
        Self {
            owner: Owner::current(),
            screen: signal(None),
            cancel: stored(None),
            deps: stored(GuideInspectDeps {
                port: Rc::new(port),
                tasks: Rc::new(tasks),
                keyboard: Rc::new(keyboard),
                hooks,
            }),
        }
    }

    fn port(&self) -> Rc<dyn GuideInspectPort> {
        self.deps.with(|d| Rc::clone(&d.port))
    }

    fn tasks(&self) -> Rc<dyn TaskPort> {
        self.deps.with(|d| Rc::clone(&d.tasks))
    }

    fn keyboard(&self) -> Rc<dyn KeyboardPort> {
        self.deps.with(|d| Rc::clone(&d.keyboard))
    }

    fn hooks(&self) -> GuideInspectHooks {
        self.deps.with(|d| d.hooks.clone())
    }

    fn state<R>(&self, f: impl FnOnce(&Screen) -> R) -> Option<R> {
        self.screen.with(|s| s.as_ref().map(f))
    }

    fn update(&self, f: impl FnOnce(&mut Screen)) {
        self.screen.update(|s| {
            if let Some(s) = s {
                f(s);
            }
        });
    }

    fn cancel_in_flight(&self) {
        self.cancel.with(|token| {
            if let Some(token) = token.take() {
                token.cancel();
            }
        });
    }

    fn begin(&self) -> Option<(Screen, u64, CancelToken)> {
        self.cancel_in_flight();
        let cancel = CancelToken::new();
        let mut request = None;
        self.update(|s| {
            let id = s.begin();
            request = Some((s.clone(), id, cancel.clone()));
        });
        self.cancel.with(|slot| *slot = Some(cancel));
        request
    }

    fn finish(&self, id: u64, result: InspectionResult<Reply>) {
        if !self.owner.is_live() {
            return;
        }
        self.update(|s| {
            s.finish(id, result);
        });
    }

    fn current(&self, id: u64, cancel: &CancelToken) -> bool {
        self.owner.is_live()
            && !cancel.is_canceled()
            && self.state(|s| s.request == id).unwrap_or(false)
    }

    pub(crate) fn open(&self, source: SourceId) {
        let from = self.port().now_unix();
        let screen = Screen::new(
            source,
            TimeWindow {
                from,
                to: from + 24 * 3600,
            },
        );
        // Staged probes need blocking workers.
        let screen = if self.port().has_workers() {
            screen
        } else {
            screen.without_probes()
        };
        self.screen.set(Some(screen));
        self.audit(false);
    }

    pub(crate) fn is_open(&self) -> bool {
        self.screen.with(Option::is_some)
    }

    pub(crate) fn close(&self) {
        self.cancel_in_flight();
        self.screen.set(None);
        self.keyboard().dismiss_keyboard();
    }

    pub(crate) fn back(&self) -> bool {
        if self.state(|s| s.typing).unwrap_or(false) {
            self.update(|s| s.typing = false);
            self.keyboard().dismiss_keyboard();
            return true;
        }
        self.cancel_in_flight();
        let mut keep = false;
        self.update(|s| keep = s.back());
        if !keep {
            self.close();
        }
        true
    }

    pub(crate) fn key(&self, action: Action) {
        match action {
            Action::MoveUp => self.update(|s| s.move_focus(-1)),
            Action::MoveDown => self.update(|s| s.move_focus(1)),
            Action::PageUp => self.update(|s| s.move_focus(-8)),
            Action::PageDown => self.update(|s| s.move_focus(8)),
            Action::Back | Action::ShowMenu => {
                self.back();
            }
            Action::Select => {
                if let Some(row) = self.state(|s| s.focus.clone()) {
                    self.activate(row);
                }
            }
            _ => {}
        }
    }

    pub(crate) fn set_pending_repairs(&self, count: usize) {
        self.update(|s| s.set_pending_repairs(count));
    }

    pub(crate) fn dismiss_typing(&self) {
        self.update(|s| s.typing = false);
        self.keyboard().dismiss_keyboard();
    }

    pub(crate) fn cancel_token(&self) -> Option<CancelToken> {
        self.cancel.with(|t| t.clone())
    }

    pub(crate) fn set_query(&self, value: &str) {
        self.update(|s| s.query = value.to_owned());
    }

    pub(crate) fn set_typing(&self, typing: bool) {
        self.update(|s| s.typing = typing);
    }

    pub(crate) fn submit_search(&self) {
        self.update(Screen::submit_search);
        self.keyboard().dismiss_keyboard();
        match self.state(|s| (s.mode, s.subject.clone())) {
            Some((Mode::Audit, _)) => self.audit(false),
            Some((Mode::Candidates, Some(subject))) => self.candidates(subject, false),
            Some((Mode::ProbeCandidates, _)) => self.staged_candidates(),
            _ => {}
        }
    }

    pub(crate) fn set_link(&self, value: &str) {
        self.update(|s| s.link = value.to_owned());
    }

    pub(crate) fn inspect_link(&self) {
        self.update(|s| s.typing = false);
        let Some((screen, id, cancel)) = self.begin() else {
            return;
        };
        self.keyboard().dismiss_keyboard();
        let store = *self;
        let port = self.port();
        self.tasks().spawn(Box::pin(async move {
            let result = port
                .probe_feed(
                    screen.source,
                    InspectProbeTarget::Supplied(screen.link),
                    cancel.clone(),
                )
                .await;
            if !store.current(id, &cancel) {
                return;
            }
            match result {
                Ok(stage) => {
                    let page = port
                        .probe_candidates(
                            stage.evidence.clone(),
                            String::new(),
                            None,
                            50,
                            cancel.clone(),
                        )
                        .await;
                    if !store.current(id, &cancel) {
                        return;
                    }
                    store.finish(id, page.map(|page| Reply::StagedProbe { stage, page }));
                }
                Err(error) => store.finish(id, Err(error)),
            }
        }));
    }

    fn audit(&self, next: bool) {
        let Some((screen, id, cancel)) = self.begin() else {
            return;
        };
        let store = *self;
        let port = self.port();
        self.tasks().spawn(Box::pin(async move {
            let mut query = Query::source(screen.source);
            query.text = screen.query;
            if next {
                query.cursor = screen.next;
            }
            let result = port.epg_audit(query, screen.window, cancel.clone()).await;
            if !store.current(id, &cancel) {
                return;
            }
            store.finish(id, result.map(Reply::Audit));
        }));
    }

    fn candidates(&self, subject: ChannelRef, next: bool) {
        let Some((screen, id, cancel)) = self.begin() else {
            return;
        };
        let store = *self;
        let port = self.port();
        self.tasks().spawn(Box::pin(async move {
            let mut query = Query::source(screen.source);
            query.text = screen.query;
            if next {
                query.cursor = screen.next;
            }
            let result = port
                .epg_candidates(subject.clone(), query, cancel.clone())
                .await;
            if !store.current(id, &cancel) {
                return;
            }
            match result {
                Ok(page) => {
                    let mut query = Query::source(screen.source);
                    query.limit = 5;
                    let programs = port
                        .query_programs(query, screen.window, Some(subject.clone()), cancel.clone())
                        .await;
                    if !store.current(id, &cancel) {
                        return;
                    }
                    store.finish(
                        id,
                        Ok(Reply::Candidates {
                            subject,
                            page,
                            current: programs,
                        }),
                    );
                }
                Err(error) => store.finish(id, Err(error)),
            }
        }));
    }

    fn staged_candidates(&self) {
        if !self.state(|s| s.stage.is_some()).unwrap_or(false) {
            return;
        }
        let Some((screen, id, cancel)) = self.begin() else {
            return;
        };
        let Some(stage) = screen.stage else {
            return;
        };
        let store = *self;
        let port = self.port();
        self.tasks().spawn(Box::pin(async move {
            let after = screen.next;
            let result = port
                .probe_candidates(stage.evidence, screen.query, after, 50, cancel.clone())
                .await;
            if !store.current(id, &cancel) {
                return;
            }
            store.finish(id, result.map(Reply::ProbeCandidates));
        }));
    }

    fn samples(&self, candidate: CandidateRef) {
        let Some((screen, id, cancel)) = self.begin() else {
            return;
        };
        let store = *self;
        let port = self.port();
        self.tasks().spawn(Box::pin(async move {
            let stage = if let Some(stage) = screen.stage.filter(|s| {
                s.evidence.feed.unwrap_or(FeedId(0)) == candidate.feed
                    && s.evidence.incarnation == candidate.incarnation
            }) {
                Ok(stage)
            } else {
                port.probe_feed(
                    screen.source,
                    InspectProbeTarget::Configured(candidate.feed),
                    cancel.clone(),
                )
                .await
            };
            if !store.current(id, &cancel) {
                return;
            }
            let stage = match stage {
                Ok(stage) => stage,
                Err(error) => {
                    store.finish(id, Err(error));
                    return;
                }
            };
            let selected = candidate.clone();
            let result = port
                .probe_schedule(
                    stage.evidence.clone(),
                    candidate,
                    screen.window,
                    cancel.clone(),
                )
                .await;
            if !store.current(id, &cancel) {
                return;
            }
            store.finish(
                id,
                result.map(|programs| Reply::Samples {
                    stage,
                    previous_mode: screen.mode,
                    selected,
                    programs,
                }),
            );
        }));
    }

    pub(crate) fn activate(&self, row: Row) {
        if self.state(|s| s.busy).unwrap_or(true) && row != Row::Back {
            return;
        }
        self.update(|s| s.activate_row(row.clone()));
        if row != Row::Search {
            self.keyboard().dismiss_keyboard();
        }
        match row {
            Row::Channel(subject) => {
                self.update(|s| s.inspect_channel(subject.clone()));
                self.candidates(subject, false);
            }
            Row::Candidate(candidate) => self.samples(candidate),
            Row::ReuseInspected => {
                self.update(Screen::reuse_probe);
                self.staged_candidates();
            }
            Row::UseCandidate => {
                if let Some((Some(channel), Some(candidate), stage, window)) = self.state(|s| {
                    (
                        s.subject.clone(),
                        s.selected.clone(),
                        s.stage.clone(),
                        s.window,
                    )
                }) {
                    let target = stage.map_or_else(
                        || RepairTarget::Configured(candidate.clone()),
                        |stage| RepairTarget::Staged {
                            evidence: stage.evidence,
                            epg_channel: candidate.epg_channel.clone(),
                            addition: None,
                        },
                    );
                    (self.hooks().add_repair)(channel, target, window);
                }
            }
            Row::AutomaticRepair | Row::NoGuideRepair => {
                if let Some((Some(channel), window)) = self.state(|s| (s.subject.clone(), s.window))
                {
                    let target = if row == Row::AutomaticRepair {
                        RepairTarget::Automatic
                    } else {
                        RepairTarget::NoGuide
                    };
                    (self.hooks().add_repair)(channel, target, window);
                }
            }
            Row::ReviewRepair => (self.hooks().reopen_repair)(),
            Row::RepairHistory => {
                if let Some((source, window)) = self.state(|s| (s.source, s.window)) {
                    (self.hooks().open_repair_history)(source, window);
                }
            }
            Row::Search => self.update(|s| s.typing = true),
            Row::InspectLink => self.inspect_link(),
            Row::NewLink => self.update(Screen::new_link),
            Row::Back => {
                self.back();
            }
            Row::Next => match self.state(|s| (s.mode, s.subject.clone())) {
                Some((Mode::Audit, _)) => self.audit(true),
                Some((Mode::Candidates, Some(subject))) => self.candidates(subject, true),
                Some((Mode::ProbeCandidates, _)) => self.staged_candidates(),
                _ => {}
            },
        }
    }

    pub(crate) fn now_unix(&self) -> i64 {
        self.port().now_unix()
    }

    pub(crate) fn local_offset_minutes(&self, unix: i64) -> i32 {
        self.port().local_offset_minutes(unix)
    }

    pub(crate) fn focused_index(&self) -> Option<usize> {
        self.state(|s| s.rows().iter().position(|row| *row == s.focus))
            .flatten()
    }

    pub(crate) fn typing(&self) -> bool {
        self.state(|s| s.typing).unwrap_or(false)
    }

    pub(crate) fn read_screen<R>(&self, f: impl FnOnce(&Screen) -> R) -> Option<R> {
        self.state(f)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::task::{Context, Poll, Waker};

    use nsh_core::element::create_root;

    use super::*;

    #[derive(Default)]
    struct FakeState {
        has_workers: Cell<bool>,
        now: Cell<i64>,
        audit_calls: Cell<usize>,
        keyboard_dismissed: Cell<usize>,
        reopen_repairs: Cell<usize>,
        history_opens: Cell<usize>,
        tasks: RefCell<Vec<BoxFuture<()>>>,
    }

    impl FakeState {
        fn new() -> Rc<Self> {
            let s = Rc::new(Self::default());
            s.has_workers.set(true);
            s.now.set(1_800_000_000);
            s
        }

        fn drain(&self) {
            let waker = Waker::noop();
            let mut cx = Context::from_waker(waker);
            while let Some(mut fut) = self.tasks.borrow_mut().pop() {
                assert!(matches!(fut.as_mut().poll(&mut cx), Poll::Ready(())));
            }
        }
    }

    struct FakePort(Rc<FakeState>);

    impl GuideInspectPort for FakePort {
        fn has_workers(&self) -> bool {
            self.0.has_workers.get()
        }
        fn now_unix(&self) -> i64 {
            self.0.now.get()
        }
        fn local_offset_minutes(&self, _unix: i64) -> i32 {
            0
        }
        fn epg_audit(
            &self,
            _query: Query,
            _window: TimeWindow,
            _cancel: CancelToken,
        ) -> BoxFuture<InspectionResult<Page<Coverage>>> {
            self.0.audit_calls.set(self.0.audit_calls.get() + 1);
            Box::pin(async {
                Ok(Page {
                    items: Vec::new(),
                    next: None,
                })
            })
        }
        fn epg_candidates(
            &self,
            _subject: ChannelRef,
            _query: Query,
            _cancel: CancelToken,
        ) -> BoxFuture<InspectionResult<Page<Candidate>>> {
            Box::pin(async {
                Ok(Page {
                    items: Vec::new(),
                    next: None,
                })
            })
        }
        fn query_programs(
            &self,
            _query: Query,
            _window: TimeWindow,
            _subject: Option<ChannelRef>,
            _cancel: CancelToken,
        ) -> BoxFuture<InspectionResult<Page<ProgramInfo>>> {
            Box::pin(async {
                Ok(Page {
                    items: Vec::new(),
                    next: None,
                })
            })
        }
        fn probe_feed(
            &self,
            _source: SourceId,
            _target: InspectProbeTarget,
            _cancel: CancelToken,
        ) -> BoxFuture<InspectionResult<ProbeSummary>> {
            Box::pin(async { Err(InspectionError::InvalidFeed) })
        }
        fn probe_candidates(
            &self,
            _evidence: ProbeEvidence,
            _query: String,
            _after: Option<Cursor>,
            _limit: u32,
            _cancel: CancelToken,
        ) -> BoxFuture<InspectionResult<Page<Candidate>>> {
            Box::pin(async { Err(InspectionError::InvalidFeed) })
        }
        fn probe_schedule(
            &self,
            _evidence: ProbeEvidence,
            _candidate: CandidateRef,
            _window: TimeWindow,
            _cancel: CancelToken,
        ) -> BoxFuture<InspectionResult<Vec<CandidateProgram>>> {
            Box::pin(async { Err(InspectionError::InvalidFeed) })
        }
    }

    impl TaskPort for FakePort {
        fn spawn(&self, task: BoxFuture<()>) {
            self.0.tasks.borrow_mut().push(task);
        }
    }

    impl KeyboardPort for FakePort {
        fn dismiss_keyboard(&self) {
            self.0
                .keyboard_dismissed
                .set(self.0.keyboard_dismissed.get() + 1);
        }
    }

    fn in_root(f: impl FnOnce()) {
        let rt = nsh_core::element::Runtime::default();
        let _entered = rt.enter();
        let (_root, ()) = create_root(f);
    }

    #[test]
    fn open_audits_and_back_dismisses_typing_before_closing() {
        in_root(|| {
            let state = FakeState::new();
            let s1 = Rc::clone(&state);
            let s2 = Rc::clone(&state);
            let store = GuideInspectStore::new(
                FakePort(Rc::clone(&state)),
                FakePort(Rc::clone(&state)),
                FakePort(Rc::clone(&state)),
                GuideInspectHooks {
                    add_repair: Rc::new(|_, _, _| {}),
                    reopen_repair: Rc::new(move || {
                        s1.reopen_repairs.set(s1.reopen_repairs.get() + 1);
                    }),
                    open_repair_history: Rc::new(move |_, _| {
                        s2.history_opens.set(s2.history_opens.get() + 1);
                    }),
                },
            );
            store.open(SourceId(1));
            assert!(store.is_open());
            state.drain();
            assert_eq!(state.audit_calls.get(), 1);
            assert!(!store.read_screen(|s| s.busy).expect("open"));

            store.activate(Row::Search);
            assert!(store.typing());
            assert!(store.back());
            assert!(!store.typing());
            assert!(store.is_open());

            store.activate(Row::RepairHistory);
            assert_eq!(state.history_opens.get(), 1);

            assert!(store.back());
            assert!(!store.is_open());
        });
    }
}
