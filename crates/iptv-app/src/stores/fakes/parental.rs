//! Fake `ParentalPort` and store tests for [`ParentalStore`].

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

use iptv_core::parental::{Pin, Target};
use iptv_nav::{Action, RemoteKey};
use iptv_presentation::parental::Phase;
use iptv_runtime::parental::{CommittedCredential, Error, VerifiedGrant};
use nsh_core::element::{Runtime, create_root};

use crate::stores::parental::{
    ManageRowFact, ParentalHooks, ParentalPort, ParentalStore, PromptHeading,
};
use crate::stores::ports::{BoxFuture, KeyboardPort, NoticePort, StoreNotice, TaskPort};

#[derive(Default)]
pub(crate) struct FakeParentalState {
    pub(crate) has_pin: Cell<bool>,
    pub(crate) check_locked: Cell<bool>,
    pub(crate) fail_grant: Cell<bool>,
    pub(crate) fail_enable_protection: Cell<bool>,
    pub(crate) fail_refresh: Cell<bool>,
    pub(crate) fail_set_blocked: Cell<bool>,
    pub(crate) blocked: RefCell<Vec<Target>>,
    pub(crate) calls: RefCell<Vec<String>>,
    pub(crate) notices: RefCell<Vec<StoreNotice>>,
    pub(crate) aborts: Cell<usize>,
    pub(crate) policy_changes: Cell<usize>,
}

pub(crate) struct FakeParentalPort {
    pub(crate) state: Rc<FakeParentalState>,
}

impl ParentalPort for FakeParentalPort {
    fn has_pin(&self) -> bool {
        self.state.has_pin.get()
    }

    fn blocked_targets(&self) -> Vec<Target> {
        self.state.blocked.borrow().clone()
    }

    fn target_name(&self, target: &Target) -> Option<String> {
        Some(format!("Channel {}", target.id))
    }

    fn lock(&self) {
        self.state.calls.borrow_mut().push("lock".to_owned());
    }

    fn lock_settings(&self) {
        self.state
            .calls
            .borrow_mut()
            .push("lock_settings".to_owned());
    }

    fn grant(&self, _grant: VerifiedGrant) -> Result<(), Error> {
        self.state.calls.borrow_mut().push("grant".to_owned());
        if self.state.fail_grant.get() {
            Err(Error::Locked)
        } else {
            Ok(())
        }
    }

    fn enable_protection(&self, target: &Target) -> Result<(), ()> {
        self.state
            .calls
            .borrow_mut()
            .push(format!("enable_protection({})", target.id));
        if self.state.fail_enable_protection.get() {
            Err(())
        } else {
            Ok(())
        }
    }

    fn refresh(&self) -> BoxFuture<Result<(), Error>> {
        self.state.calls.borrow_mut().push("refresh".to_owned());
        let fail = self.state.fail_refresh.get();
        Box::pin(async move { if fail { Err(Error::Locked) } else { Ok(()) } })
    }

    fn check(&self, target: Target) -> BoxFuture<Result<(), Error>> {
        let locked = self.state.check_locked.get();
        self.state
            .calls
            .borrow_mut()
            .push(format!("check({})", target.id));
        Box::pin(async move { if locked { Err(Error::Locked) } else { Ok(()) } })
    }

    fn verify_pin(&self, _target: Target, _pin: Pin) -> BoxFuture<Result<VerifiedGrant, Error>> {
        self.state.calls.borrow_mut().push("verify_pin".to_owned());
        Box::pin(async { Err(Error::Locked) })
    }

    fn commit_change_pin(
        &self,
        _old: Option<Pin>,
        _new: Pin,
    ) -> BoxFuture<Result<CommittedCredential, Error>> {
        self.state
            .calls
            .borrow_mut()
            .push("commit_change_pin".to_owned());
        Box::pin(async { Err(Error::Locked) })
    }

    fn commit_recover_pin(
        &self,
        _code: zeroize::Zeroizing<String>,
        _new: Pin,
    ) -> BoxFuture<Result<CommittedCredential, Error>> {
        self.state
            .calls
            .borrow_mut()
            .push("commit_recover_pin".to_owned());
        Box::pin(async { Err(Error::Locked) })
    }

    fn set_blocked(&self, target: Target, blocked: bool) -> BoxFuture<Result<(), Error>> {
        self.state
            .calls
            .borrow_mut()
            .push(format!("set_blocked({}, {blocked})", target.id));
        if self.state.fail_set_blocked.get() {
            return Box::pin(async { Err(Error::Locked) });
        }
        if blocked {
            self.state.blocked.borrow_mut().push(target);
        } else {
            self.state.blocked.borrow_mut().retain(|t| t != &target);
        }
        Box::pin(async { Ok(()) })
    }
}

struct ReadyTasks;
impl TaskPort for ReadyTasks {
    fn spawn(&self, mut task: BoxFuture<()>) {
        assert!(matches!(
            task.as_mut().poll(&mut Context::from_waker(Waker::noop())),
            Poll::Ready(())
        ));
    }
}

struct LogNotices(Rc<FakeParentalState>);
impl NoticePort for LogNotices {
    fn notify(&self, notice: StoreNotice) {
        self.0.notices.borrow_mut().push(notice);
    }
}

struct NoKeyboard;
impl KeyboardPort for NoKeyboard {
    fn dismiss_keyboard(&self) {}
}

#[test]
fn parental_request_unlock_prompt_digits_manage_and_abort() {
    let rt = Runtime::default();
    let _entered = rt.enter();
    let state = Rc::new(FakeParentalState::default());
    state.has_pin.set(true);
    let target = Target::live(1, "ch-locked");
    state.blocked.borrow_mut().push(target.clone());

    let (owner, store) = create_root(|| {
        let s1 = Rc::clone(&state);
        let s2 = Rc::clone(&state);
        ParentalStore::new(
            FakeParentalPort {
                state: Rc::clone(&state),
            },
            ReadyTasks,
            LogNotices(Rc::clone(&state)),
            NoKeyboard,
            ParentalHooks {
                on_abort: Some(Rc::new(move || s1.aborts.set(s1.aborts.get() + 1))),
                on_policy_changed: Some(Rc::new(move || {
                    s2.policy_changes.set(s2.policy_changes.get() + 1)
                })),
                on_settings_changed: None,
            },
        )
    });

    assert!(store.is_live());
    assert!(store.has_pin());
    assert!(!store.is_open());

    // 1. Unlocked check invokes callback immediately without opening modal.
    let granted = Rc::new(Cell::new(false));
    let g = Rc::clone(&granted);
    store.request(target.clone(), move || g.set(true));
    assert!(granted.get());
    assert!(!store.is_open());

    // 2. Locked check opens Unlock prompt; entering digits updates masked_input; abort closes.
    state.check_locked.set(true);
    store.request(target.clone(), || {});
    assert!(store.is_open());
    assert_eq!(store.phase(), Some(Phase::Unlock));
    assert_eq!(store.heading(), Some(PromptHeading::Unlock));
    store.remote(RemoteKey::Digit(1));
    store.remote(RemoteKey::Digit(2));
    assert_eq!(store.masked_input().chars().count(), 2);
    store.abort();
    assert!(!store.is_open());
    assert_eq!(state.aborts.get(), 1);

    // 3. Manage lists blocked target + LockNow; picking LockNow calls port::lock.
    state.check_locked.set(false);
    store.manage();
    assert!(store.is_open());
    assert!(store.managing());
    assert_eq!(store.heading(), Some(PromptHeading::BlockedContent));
    assert_eq!(store.manage_count(), 2);
    assert_eq!(
        store.manage_row(0),
        ManageRowFact::Unblock {
            name: Some("Channel ch-locked".to_owned())
        }
    );
    assert_eq!(store.manage_row(1), ManageRowFact::LockNow);
    store.manage_pick(1);
    assert!(state.calls.borrow().iter().any(|c| c == "lock"));
    store.key(Action::Back);
    assert!(!store.is_open());

    owner.dispose();
    assert!(!store.is_live());
}

#[test]
fn parental_wrong_pin_and_set_blocked_failures_keep_prompt_and_notify() {
    let rt = Runtime::default();
    let _entered = rt.enter();
    let state = Rc::new(FakeParentalState::default());
    state.has_pin.set(true);
    state.check_locked.set(true);
    state.fail_set_blocked.set(true);
    let target = Target::live(1, "ch-locked");

    let (owner, store) = create_root(|| {
        ParentalStore::new(
            FakeParentalPort {
                state: Rc::clone(&state),
            },
            ReadyTasks,
            LogNotices(Rc::clone(&state)),
            NoKeyboard,
            ParentalHooks::default(),
        )
    });

    // 1. Submitting a wrong 4-digit PIN calls verify_pin, keeps prompt open, and reports status.
    let granted = Rc::new(Cell::new(false));
    let g = Rc::clone(&granted);
    store.request(target.clone(), move || g.set(true));
    assert!(store.is_open());
    for d in [1, 2, 3, 4] {
        store.remote(RemoteKey::Digit(d));
    }
    store.submit();
    assert!(state.calls.borrow().iter().any(|c| c == "verify_pin"));
    assert!(!granted.get());
    assert!(store.is_open());
    assert!(store.status_fact().is_some());
    store.close();

    // 2. Failed set_blocked notifies error and does not add target to blocked list.
    state.check_locked.set(false);
    store.block(target.clone(), true);
    assert!(
        state
            .calls
            .borrow()
            .iter()
            .any(|c| c == "set_blocked(ch-locked, true)")
    );
    assert!(state.blocked.borrow().is_empty());
    assert!(!state.notices.borrow().is_empty());

    owner.dispose();
}
