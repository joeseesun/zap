//! In-memory [`GuideInspectPort`] fake and unit tests for [`GuideInspectStore`].

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::task::{Context, Waker};

use iptv_import::CancelToken;
use iptv_library::{
    SourceId,
    inspection::{
        Candidate, CandidateProgram, CandidateRef, ChannelRef, Coverage, InspectionError,
        InspectionResult, Page, ProbeEvidence, ProbeSummary, ProgramInfo, Query, TimeWindow,
    },
};
use iptv_nav::Action;
use nsh_core::element::{Runtime, create_root};

use crate::stores::guide_inspect::{
    GuideInspectHooks, GuideInspectPort, GuideInspectStore, InspectProbeTarget,
};
use crate::stores::ports::{BoxFuture, KeyboardPort, TaskPort};

pub(crate) struct FakeGuideInspectState {
    pub(crate) has_workers: Cell<bool>,
    pub(crate) now_unix: Cell<i64>,
    pub(crate) calls: RefCell<Vec<String>>,
    pub(crate) audit_items: RefCell<Vec<Coverage>>,
    pub(crate) fail_audit: Cell<bool>,
    pub(crate) fail_candidates: Cell<bool>,
    pub(crate) fail_programs: Cell<bool>,
    pub(crate) fail_probe: Cell<bool>,
    pub(crate) history_opened: RefCell<Vec<SourceId>>,
    pub(crate) reopened_repair: Cell<usize>,
}

impl Default for FakeGuideInspectState {
    fn default() -> Self {
        Self {
            has_workers: Cell::new(true),
            now_unix: Cell::new(1_700_000_000),
            calls: RefCell::new(Vec::new()),
            audit_items: RefCell::new(Vec::new()),
            fail_audit: Cell::new(false),
            fail_candidates: Cell::new(false),
            fail_programs: Cell::new(false),
            fail_probe: Cell::new(true),
            history_opened: RefCell::new(Vec::new()),
            reopened_repair: Cell::new(0),
        }
    }
}

#[derive(Clone, Default)]
pub(crate) struct FakeGuideInspectPort {
    pub(crate) state: Rc<FakeGuideInspectState>,
}

impl GuideInspectPort for FakeGuideInspectPort {
    fn has_workers(&self) -> bool {
        self.state.has_workers.get()
    }
    fn now_unix(&self) -> i64 {
        self.state.now_unix.get()
    }
    fn local_offset_minutes(&self, _unix: i64) -> i32 {
        0
    }
    fn epg_audit(
        &self,
        query: Query,
        _window: TimeWindow,
        _cancel: CancelToken,
    ) -> BoxFuture<InspectionResult<Page<Coverage>>> {
        self.state
            .calls
            .borrow_mut()
            .push(format!("epg_audit(q={:?})", query.text));
        if self.state.fail_audit.get() {
            return Box::pin(async { Err(InspectionError::Storage) });
        }
        let items = self.state.audit_items.borrow().clone();
        Box::pin(async move { Ok(Page { items, next: None }) })
    }
    fn epg_candidates(
        &self,
        _subject: ChannelRef,
        _query: Query,
        _cancel: CancelToken,
    ) -> BoxFuture<InspectionResult<Page<Candidate>>> {
        self.state
            .calls
            .borrow_mut()
            .push("epg_candidates".to_owned());
        if self.state.fail_candidates.get() {
            return Box::pin(async { Err(InspectionError::Storage) });
        }
        Box::pin(async {
            Ok(Page {
                items: vec![],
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
        self.state
            .calls
            .borrow_mut()
            .push("query_programs".to_owned());
        if self.state.fail_programs.get() {
            return Box::pin(async { Err(InspectionError::Storage) });
        }
        Box::pin(async {
            Ok(Page {
                items: vec![],
                next: None,
            })
        })
    }
    fn probe_feed(
        &self,
        source: SourceId,
        target: InspectProbeTarget,
        _cancel: CancelToken,
    ) -> BoxFuture<InspectionResult<ProbeSummary>> {
        self.state
            .calls
            .borrow_mut()
            .push(format!("probe_feed({}, {target:?})", source.0));
        Box::pin(async { Err(InspectionError::Storage) })
    }
    fn probe_candidates(
        &self,
        _evidence: ProbeEvidence,
        _query: String,
        _after: Option<iptv_library::inspection::Cursor>,
        _limit: u32,
        _cancel: CancelToken,
    ) -> BoxFuture<InspectionResult<Page<Candidate>>> {
        self.state
            .calls
            .borrow_mut()
            .push("probe_candidates".to_owned());
        if self.state.fail_probe.get() {
            return Box::pin(async { Err(InspectionError::Storage) });
        }
        Box::pin(async {
            Ok(Page {
                items: vec![],
                next: None,
            })
        })
    }
    fn probe_schedule(
        &self,
        _evidence: ProbeEvidence,
        _candidate: CandidateRef,
        _window: TimeWindow,
        _cancel: CancelToken,
    ) -> BoxFuture<InspectionResult<Vec<CandidateProgram>>> {
        self.state
            .calls
            .borrow_mut()
            .push("probe_schedule".to_owned());
        if self.state.fail_probe.get() {
            return Box::pin(async { Err(InspectionError::Storage) });
        }
        Box::pin(async { Ok(vec![]) })
    }
}

struct ReadyTasks;
impl TaskPort for ReadyTasks {
    fn spawn(&self, mut task: BoxFuture<()>) {
        assert!(
            task.as_mut()
                .poll(&mut Context::from_waker(Waker::noop()))
                .is_ready()
        );
    }
}

struct NoKeyboard;
impl KeyboardPort for NoKeyboard {
    fn dismiss_keyboard(&self) {}
}

#[test]
fn guide_inspect_open_search_pending_repairs_and_close() {
    let rt = Runtime::default();
    let _entered = rt.enter();
    let state = Rc::new(FakeGuideInspectState::default());
    let (owner, store) = create_root(|| {
        let s1 = Rc::clone(&state);
        let s2 = Rc::clone(&state);
        GuideInspectStore::new(
            FakeGuideInspectPort {
                state: Rc::clone(&state),
            },
            ReadyTasks,
            NoKeyboard,
            GuideInspectHooks {
                add_repair: Rc::new(|_, _, _| {}),
                reopen_repair: Rc::new(move || {
                    s1.reopened_repair.set(s1.reopened_repair.get() + 1)
                }),
                open_repair_history: Rc::new(move |src, _| {
                    s2.history_opened.borrow_mut().push(src)
                }),
            },
        )
    });

    assert!(!store.is_open());
    store.open(SourceId(1));
    assert!(store.is_open());
    assert_eq!(store.now_unix(), 1_700_000_000);
    assert_eq!(store.local_offset_minutes(0), 0);
    assert!(store.cancel_token().is_some());
    assert!(
        state
            .calls
            .borrow()
            .iter()
            .any(|c| c.starts_with("epg_audit"))
    );

    // Typing & search submit dispatches another epg_audit call.
    store.set_typing(true);
    assert!(store.typing());
    store.set_query("Sports");
    store.submit_search();
    assert!(!store.typing());
    assert!(state.calls.borrow().iter().any(|c| c.contains("Sports")));

    // Pending repair count and key navigation.
    store.set_pending_repairs(2);
    store.key(Action::MoveDown);
    assert!(store.read_screen(|_| true).is_some());

    // Back closes inspection screen.
    assert!(store.back());
    assert!(!store.is_open());

    owner.dispose();
}

#[test]
fn guide_inspect_audit_failure_surfaces_error_and_stays_open() {
    let rt = Runtime::default();
    let _entered = rt.enter();
    let state = Rc::new(FakeGuideInspectState::default());
    state.fail_audit.set(true);
    let (owner, store) = create_root(|| {
        GuideInspectStore::new(
            FakeGuideInspectPort {
                state: Rc::clone(&state),
            },
            ReadyTasks,
            NoKeyboard,
            GuideInspectHooks {
                add_repair: Rc::new(|_, _, _| {}),
                open_repair_history: Rc::new(|_, _| {}),
                reopen_repair: Rc::new(|| {}),
            },
        )
    });

    store.open(SourceId(1));
    assert!(store.is_open());
    assert!(
        state
            .calls
            .borrow()
            .iter()
            .any(|c| c.starts_with("epg_audit"))
    );
    assert_eq!(
        store.read_screen(|s| s.error.is_some() && !s.busy),
        Some(true),
        "audit failure must surface an error and clear busy"
    );
    assert!(store.back());
    assert!(!store.is_open());

    owner.dispose();
}
