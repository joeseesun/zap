//! Custom groups and filtered bulk membership feature store.
//!
//! Owns the private `Signal<Option<Open>>` and request epochs for custom groups,
//! talks to the runtime through [`CustomGroupsPort`], and exposes typed fact
//! projections and named commands (no localized prose, no `Ui`, no
//! `WindowStores`).

use std::rc::Rc;

use iptv_core::membership::Member;
use iptv_library::{ChannelScope, CustomGroup, CustomGroupId, SourceId};
use iptv_nav::Action;
use iptv_presentation::custom_groups::{Open, Page, Text};
use iptv_providers::ContentId;
use nsh_core::prelude::*;

use crate::stores::ports::{BoxFuture, KeyboardPort, TaskPort};

/// Narrow runtime-area port for custom groups and membership edits.
pub(crate) trait CustomGroupsPort {
    fn custom_groups(&self, source: SourceId) -> BoxFuture<Result<Vec<CustomGroup>, ()>>;
    fn members(&self, source: SourceId, scope: ChannelScope) -> BoxFuture<Result<Vec<Member>, ()>>;
    #[allow(clippy::type_complexity)]
    fn group_members(
        &self,
        source: SourceId,
        scope: ChannelScope,
    ) -> BoxFuture<Result<(Vec<CustomGroup>, Vec<Member>), ()>>;
    fn save_custom_group(
        &self,
        source: SourceId,
        rename: Option<CustomGroupId>,
        name: String,
    ) -> BoxFuture<Result<(), ()>>;
    fn remove_custom_members(
        &self,
        group: CustomGroupId,
        ids: Vec<ContentId>,
    ) -> BoxFuture<Result<(), ()>>;
    fn transfer_custom_members(
        &self,
        source: SourceId,
        from: Option<CustomGroupId>,
        to: CustomGroupId,
        ids: Vec<ContentId>,
        moving: bool,
    ) -> BoxFuture<Result<usize, ()>>;
    fn delete_custom_group(&self, group: CustomGroupId) -> BoxFuture<Result<(), ()>>;
    fn notify_organization_changed(&self, source: SourceId);
    fn needs_parental_for_source(&self, source: SourceId) -> bool;
    fn needs_parental_for_group(&self, source: SourceId, group: CustomGroupId) -> bool;
}

/// Cross-owner hooks wired by the composition root.
#[derive(Clone)]
#[allow(clippy::type_complexity)]
pub(crate) struct CustomGroupsHooks {
    pub(crate) protected_settings: Rc<dyn Fn(Box<dyn FnOnce()>)>,
    pub(crate) open_reorder: Rc<dyn Fn(SourceId, CustomGroupId)>,
}

impl Default for CustomGroupsHooks {
    fn default() -> Self {
        Self {
            protected_settings: Rc::new(|done| done()),
            open_reorder: Rc::new(|_, _| {}),
        }
    }
}

/// Typed status fact rendered by the page into localized copy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum CustomGroupsStatus {
    None,
    ReloadFailed,
    SaveFailed,
    EnterGroupName,
    GroupSaved,
    Moved(usize),
    Copied(usize),
}

/// Typed summary line fact over the lists.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum CustomGroupsSummary {
    Groups {
        count: usize,
    },
    Members {
        selected: usize,
        matching: usize,
        total: usize,
    },
    DeleteConfirm,
}

/// Typed control row fact.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ControlFact {
    NewGroup,
    BrowseAllChannels,
    Group { name: String, channels: u32 },
    EditMembers,
    RenameGroup,
    ReorderMembers,
    DeleteGroup,
    Back,
    Search { query: String },
    SelectFiltered,
    ClearSelection,
    CopySelected,
    MoveSelected,
    RemoveSelected,
    Cancel,
    DeleteConfirm,
}

/// Typed member row fact.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MemberRowFact {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) selected: bool,
    pub(crate) focused: bool,
}

/// Cohesive reactive projection for the custom groups page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CustomGroupsView {
    pub(crate) on_members_page: bool,
    pub(crate) editing: Option<Text>,
    pub(crate) editing_text: String,
    pub(crate) status: CustomGroupsStatus,
    pub(crate) summary: CustomGroupsSummary,
    pub(crate) controls_len: usize,
    pub(crate) members_len: usize,
    pub(crate) focused_control: Option<usize>,
    pub(crate) focused_member_index: Option<usize>,
}

struct Deps {
    port: Rc<dyn CustomGroupsPort>,
    tasks: Rc<dyn TaskPort>,
    keyboard: Rc<dyn KeyboardPort>,
    hooks: CustomGroupsHooks,
}

/// Per-window custom groups feature store.
#[derive(Clone, Copy)]
pub(crate) struct CustomGroupsStore {
    owner: Owner,
    state: Signal<Option<Open>>,
    status: Signal<CustomGroupsStatus>,
    epoch: Stored<u64>,
    deps: Stored<Rc<Deps>>,
}

impl CustomGroupsStore {
    pub(crate) fn new(
        port: impl CustomGroupsPort + 'static,
        tasks: impl TaskPort + 'static,
        keyboard: impl KeyboardPort + 'static,
        hooks: CustomGroupsHooks,
    ) -> Self {
        Self {
            owner: Owner::current(),
            state: signal(None),
            status: signal(CustomGroupsStatus::None),
            epoch: stored(0),
            deps: stored(Rc::new(Deps {
                port: Rc::new(port),
                tasks: Rc::new(tasks),
                keyboard: Rc::new(keyboard),
                hooks,
            })),
        }
    }

    pub(crate) fn is_open(self) -> bool {
        self.owner.is_live() && self.state.with(Option::is_some)
    }

    pub(crate) fn open(self, source: SourceId) {
        self.open_with(source, None);
    }

    pub(crate) fn open_copy(self, source: SourceId, scope: ChannelScope) {
        self.open_with(source, Some(scope));
    }

    pub(crate) fn close(self) {
        if !self.owner.is_live() {
            return;
        }
        self.deps().keyboard.dismiss_keyboard();
        self.next_epoch();
        self.state.set(None);
        self.status.set(CustomGroupsStatus::None);
    }

    pub(crate) fn reload(self) {
        if !self.owner.is_live() {
            return;
        }
        let Some((source, scope)) = self.read(|s| (s.source, s.scope.clone())) else {
            return;
        };
        let deps = self.deps();
        self.request(deps.port.group_members(source, scope), |store, result| {
            if let Ok((groups, rows)) = result {
                store.update(|s| s.reload_members(groups, rows));
            } else {
                store.status.set(CustomGroupsStatus::ReloadFailed);
            }
        });
    }

    pub(crate) fn back(self) -> bool {
        if !self.owner.is_live() {
            return false;
        }
        self.next_epoch();
        let Some((editing, root)) = self.read(|s| (s.editing.is_some(), s.page == Page::Groups))
        else {
            return false;
        };
        if editing {
            self.cancel_text();
        } else if root {
            self.close();
        } else {
            self.update(Open::back_page);
        }
        true
    }

    pub(crate) fn key(self, action: Action) {
        if !self.owner.is_live() {
            return;
        }
        let Some((editing, control, focus)) =
            self.read(|s| (s.editing.is_some(), s.control, s.members.focus.clone()))
        else {
            return;
        };
        if action == Action::Back {
            self.back();
            return;
        }
        if editing {
            if action == Action::Select {
                self.commit_text();
            }
            return;
        }
        match action {
            Action::Select => {
                if let Some(index) = control {
                    self.act(index);
                } else if let Some(id) = focus {
                    self.update(|s| s.members.toggle(&id));
                }
            }
            Action::MoveUp | Action::MoveDown => {
                let by = if action == Action::MoveDown { 1 } else { -1 };
                let count = self.read(control_count).unwrap_or(0);
                self.update(|s| s.step(by, count));
            }
            _ => {}
        }
    }

    pub(crate) fn act(self, index: usize) {
        if !self.owner.is_live() {
            return;
        }
        let Some(s) = self.read(Clone::clone) else {
            return;
        };
        let removing = match s.page {
            Page::Members if index == 5 => s.origin(),
            Page::Destination(true) if index > 0 => s.origin(),
            Page::Delete(g) if index > 0 => Some(g),
            _ => None,
        };
        let pinned_destination = match s.page {
            Page::Destination(true) if index > 0 => s
                .groups
                .iter()
                .filter(|g| Some(g.id) != s.origin())
                .nth(index - 1)
                .map(|g| g.id),
            _ => None,
        };
        let deps = self.deps();
        if let Some(group) = removing
            && deps.port.needs_parental_for_group(s.source, group)
        {
            if let Some(target_id) = pinned_destination {
                (deps.hooks.protected_settings)(Box::new(move || {
                    self.transfer_to_group(target_id, true);
                }));
            } else {
                (deps.hooks.protected_settings)(Box::new(move || self.act(index)));
            }
            return;
        }
        match s.page {
            Page::Groups => match index {
                0 => self.begin_text(Text::Create),
                1 => self.show_members(ChannelScope::All),
                _ => {
                    if let Some(g) = s.groups.get(index - 2) {
                        let id = g.id;
                        self.update(|s| s.show_page(Page::Detail(id), 0));
                    }
                }
            },
            Page::Detail(g) => match index {
                0 => self.show_members(ChannelScope::Custom(g)),
                1 => self.begin_text(Text::Rename(g)),
                2 => (deps.hooks.open_reorder)(s.source, g),
                3 => self.update(|s| s.show_page(Page::Delete(g), 0)),
                _ => {
                    self.back();
                }
            },
            Page::Members => match index {
                0 => self.begin_text(Text::Filter),
                1 => self.update(|s| s.members.select_filtered()),
                2 => self.update(|s| s.members.selected.clear()),
                3 | 4 if !s.members.selected.is_empty() => {
                    self.update(|s| s.show_page(Page::Destination(index == 4), 0));
                }
                5 if s.origin().is_some() => {
                    let ids: Vec<_> = s
                        .members
                        .selection()
                        .into_iter()
                        .map(ContentId::from_stored)
                        .collect();
                    let origin = s.origin().unwrap();
                    self.mutate(
                        s.source,
                        deps.port.remove_custom_members(origin, ids),
                        Self::report,
                    );
                }
                _ => {}
            },
            Page::Destination(moving) => {
                if index == 0 {
                    self.begin_text(Text::Create);
                    return;
                }
                let Some(target) = s
                    .groups
                    .iter()
                    .filter(|g| Some(g.id) != s.origin())
                    .nth(index - 1)
                else {
                    return;
                };
                self.transfer_to_group(target.id, moving);
            }
            Page::Delete(g) => {
                if index == 0 {
                    self.back();
                } else {
                    self.mutate(
                        s.source,
                        deps.port.delete_custom_group(g),
                        |store, result| {
                            if result.is_ok() {
                                store.update(|s| s.show_page(Page::Groups, 0));
                            }
                            store.report(result);
                        },
                    );
                }
            }
        }
    }

    pub(crate) fn toggle_member(self, id: &str) {
        if !self.owner.is_live() {
            return;
        }
        self.update(|s| s.toggle_member_row(id));
    }

    pub(crate) fn set_text(self, value: &str) {
        if !self.owner.is_live() {
            return;
        }
        self.update(|s| {
            if let Some(e) = s.editing.as_mut() {
                e.1 = value.into();
            }
        });
    }

    pub(crate) fn commit_text(self) {
        if !self.owner.is_live() {
            return;
        }
        let Some(s) = self.read(Clone::clone) else {
            return;
        };
        let Some((kind, value)) = s.editing else {
            return;
        };
        if kind == Text::Filter {
            self.update(|s| s.members.filter(value));
            self.cancel_text();
            return;
        }
        let name = value.trim();
        if name.is_empty() {
            self.status.set(CustomGroupsStatus::EnterGroupName);
            return;
        }
        let name = name.to_owned();
        let rename = match kind {
            Text::Rename(group) => Some(group),
            _ => None,
        };
        let deps = self.deps();
        self.mutate(
            s.source,
            deps.port.save_custom_group(s.source, rename, name),
            |store, result| {
                if result.is_ok() {
                    store.cancel_text();
                    store.status.set(CustomGroupsStatus::GroupSaved);
                }
                store.report(result);
            },
        );
    }

    pub(crate) fn cancel_text(self) {
        if !self.owner.is_live() {
            return;
        }
        self.update(|s| s.editing = None);
        self.deps().keyboard.dismiss_keyboard();
    }

    pub(crate) fn view(self) -> Option<CustomGroupsView> {
        if !self.owner.is_live() {
            return None;
        }
        let status = self.status.get();
        self.state.with(|open| {
            let s = open.as_ref()?;
            let summary = match s.page {
                Page::Members | Page::Destination(_) => CustomGroupsSummary::Members {
                    selected: s.members.selected.len(),
                    matching: s.members.visible_len(),
                    total: s.members.rows().len(),
                },
                Page::Delete(_) => CustomGroupsSummary::DeleteConfirm,
                _ => CustomGroupsSummary::Groups {
                    count: s.groups.len(),
                },
            };
            let focused_member_index = s
                .members
                .visible()
                .iter()
                .position(|r| Some(&r.id) == s.members.focus.as_ref());
            Some(CustomGroupsView {
                on_members_page: s.page == Page::Members,
                editing: s.editing.as_ref().map(|e| e.0.clone()),
                editing_text: s.editing.as_ref().map(|e| e.1.clone()).unwrap_or_default(),
                status,
                summary,
                controls_len: control_count(s),
                members_len: s.members.visible_len(),
                focused_control: s.control,
                focused_member_index,
            })
        })
    }

    pub(crate) fn focused_control(self) -> Option<usize> {
        if !self.owner.is_live() {
            return None;
        }
        self.state
            .with(|open| open.as_ref().and_then(|s| s.control))
    }

    pub(crate) fn control_at(self, index: usize) -> Option<ControlFact> {
        if !self.owner.is_live() {
            return None;
        }
        self.state
            .with(|open| open.as_ref().and_then(|s| control_fact(s, index)))
    }

    pub(crate) fn member_at(self, index: usize) -> Option<MemberRowFact> {
        if !self.owner.is_live() {
            return None;
        }
        self.state.with(|open| {
            let s = open.as_ref()?;
            let row = s.members.visible_at(index)?;
            Some(MemberRowFact {
                id: row.id.clone(),
                name: row.name.clone(),
                selected: s.members.selected.contains(&row.id),
                focused: s.control.is_none() && s.members.focus.as_ref() == Some(&row.id),
            })
        })
    }

    fn deps(self) -> Rc<Deps> {
        self.deps.with(|d| Rc::clone(d))
    }

    fn next_epoch(self) -> u64 {
        self.epoch.with(|e| {
            *e += 1;
            *e
        })
    }

    fn current_epoch(self) -> u64 {
        self.epoch.with(|e| *e)
    }

    fn is_current(self, generation: u64) -> bool {
        self.owner.is_live()
            && self.current_epoch() == generation
            && self.state.with_untracked(Option::is_some)
    }

    fn read<R>(self, f: impl FnOnce(&Open) -> R) -> Option<R> {
        self.state.with_untracked(|open| open.as_ref().map(f))
    }

    fn update(self, f: impl FnOnce(&mut Open)) {
        self.state.update(|open| {
            if let Some(s) = open.as_mut() {
                f(s);
            }
        });
    }

    fn transfer_to_group(self, target: CustomGroupId, moving: bool) {
        if !self.owner.is_live() {
            return;
        }
        let Some(s) = self.read(Clone::clone) else {
            return;
        };
        if s.page != Page::Destination(moving)
            || Some(target) == s.origin()
            || !s.groups.iter().any(|g| g.id == target)
        {
            return;
        }
        let deps = self.deps();
        if moving
            && let Some(origin) = s.origin()
            && deps.port.needs_parental_for_group(s.source, origin)
        {
            (deps.hooks.protected_settings)(Box::new(move || {
                self.transfer_to_group(target, moving);
            }));
            return;
        }
        let ids: Vec<_> = s
            .members
            .selection()
            .into_iter()
            .map(ContentId::from_stored)
            .collect();
        self.mutate(
            s.source,
            deps.port
                .transfer_custom_members(s.source, s.origin(), target, ids, moving),
            move |store, result| match result {
                Ok(count) => {
                    store.update(|s| s.finish_transfer(String::new()));
                    store.status.set(if moving {
                        CustomGroupsStatus::Moved(count)
                    } else {
                        CustomGroupsStatus::Copied(count)
                    });
                    store.report(Ok(()));
                }
                Err(()) => store.report(Err(())),
            },
        );
    }

    fn begin_text(self, kind: Text) {
        self.status.set(CustomGroupsStatus::None);
        self.update(|s| s.begin_text(kind));
    }

    fn open_with(self, source: SourceId, members: Option<ChannelScope>) {
        if !self.owner.is_live() {
            return;
        }
        let deps = self.deps();
        if deps.port.needs_parental_for_source(source) {
            (deps.hooks.protected_settings)(Box::new(move || self.open_with(source, members)));
            return;
        }
        self.next_epoch();
        self.status.set(CustomGroupsStatus::None);
        self.state.set(Some(Open::new(source)));
        self.request(
            deps.port.custom_groups(source),
            move |store, result| match result {
                Ok(groups) => {
                    store.update(|s| s.reload_groups(groups));
                    if let Some(scope) = members {
                        store.show_members(scope);
                    }
                }
                Err(()) => store.close(),
            },
        );
    }

    fn show_members(self, scope: ChannelScope) {
        self.next_epoch();
        let Some(source) = self.read(|s| s.source) else {
            return;
        };
        let deps = self.deps();
        let loaded_scope = scope.clone();
        self.request(
            deps.port.members(source, loaded_scope),
            move |store, result| match result {
                Ok(rows) => {
                    store.status.set(CustomGroupsStatus::None);
                    store.update(|s| s.enter_members(scope, rows));
                }
                Err(()) => store.report(Err(())),
            },
        );
    }

    fn report(self, result: Result<(), ()>) {
        match result {
            Ok(()) => self.reload(),
            Err(()) => self.status.set(CustomGroupsStatus::SaveFailed),
        }
    }

    fn request<R: 'static>(
        self,
        operation: BoxFuture<Result<R, ()>>,
        done: impl FnOnce(Self, Result<R, ()>) + 'static,
    ) {
        let generation = self.current_epoch();
        let tasks = Rc::clone(&self.deps().tasks);
        tasks.spawn(Box::pin(async move {
            let result = operation.await;
            if self.is_current(generation) {
                done(self, result);
            }
        }));
    }

    fn mutate<R: 'static>(
        self,
        source: SourceId,
        operation: BoxFuture<Result<R, ()>>,
        done: impl FnOnce(Self, Result<R, ()>) + 'static,
    ) {
        let generation = self.current_epoch();
        let deps = self.deps();
        let port = Rc::clone(&deps.port);
        let tasks = Rc::clone(&deps.tasks);
        tasks.spawn(Box::pin(async move {
            let result = operation.await;
            // A committed edit affects the guide even if its editor was closed.
            if result.is_ok() {
                port.notify_organization_changed(source);
            }
            if self.is_current(generation) {
                done(self, result);
            }
        }));
    }
}

fn control_count(s: &Open) -> usize {
    match s.page {
        Page::Groups => 2 + s.groups.len(),
        Page::Detail(_) => 5,
        Page::Members => {
            if s.origin().is_some() {
                6
            } else {
                4
            }
        }
        Page::Destination(_) => 1 + s.groups.iter().filter(|g| Some(g.id) != s.origin()).count(),
        Page::Delete(_) => 2,
    }
}

fn control_fact(s: &Open, index: usize) -> Option<ControlFact> {
    match s.page {
        Page::Groups => match index {
            0 => Some(ControlFact::NewGroup),
            1 => Some(ControlFact::BrowseAllChannels),
            _ => s.groups.get(index - 2).map(|g| ControlFact::Group {
                name: g.name.clone(),
                channels: g.channel_count,
            }),
        },
        Page::Detail(_) => match index {
            0 => Some(ControlFact::EditMembers),
            1 => Some(ControlFact::RenameGroup),
            2 => Some(ControlFact::ReorderMembers),
            3 => Some(ControlFact::DeleteGroup),
            4 => Some(ControlFact::Back),
            _ => None,
        },
        Page::Members => match index {
            0 => Some(ControlFact::Search {
                query: s.members.query().to_owned(),
            }),
            1 => Some(ControlFact::SelectFiltered),
            2 => Some(ControlFact::ClearSelection),
            3 => Some(ControlFact::CopySelected),
            4 if s.origin().is_some() => Some(ControlFact::MoveSelected),
            5 if s.origin().is_some() => Some(ControlFact::RemoveSelected),
            _ => None,
        },
        Page::Destination(_) => {
            if index == 0 {
                Some(ControlFact::NewGroup)
            } else {
                s.groups
                    .iter()
                    .filter(|g| Some(g.id) != s.origin())
                    .nth(index - 1)
                    .map(|g| ControlFact::Group {
                        name: g.name.clone(),
                        channels: g.channel_count,
                    })
            }
        }
        Page::Delete(_) => match index {
            0 => Some(ControlFact::Cancel),
            1 => Some(ControlFact::DeleteConfirm),
            _ => None,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nsh_core::element::{Runtime, create_root};
    use std::cell::{Cell, RefCell};
    use std::task::{Context, Waker};

    #[derive(Default)]
    struct FakeState {
        groups: Vec<CustomGroup>,
        changed_sources: Vec<SourceId>,
        needs_parental: bool,
        dismissed_keyboard: usize,
        reorder_calls: Vec<(SourceId, CustomGroupId)>,
        saved_names: Vec<(Option<CustomGroupId>, String)>,
    }

    struct FakePort(Rc<RefCell<FakeState>>);

    impl CustomGroupsPort for FakePort {
        fn custom_groups(&self, _source: SourceId) -> BoxFuture<Result<Vec<CustomGroup>, ()>> {
            let groups = self.0.borrow().groups.clone();
            Box::pin(async move { Ok(groups) })
        }
        fn members(
            &self,
            _source: SourceId,
            _scope: ChannelScope,
        ) -> BoxFuture<Result<Vec<Member>, ()>> {
            Box::pin(async { Ok(Vec::new()) })
        }
        #[allow(clippy::type_complexity)]
        fn group_members(
            &self,
            _source: SourceId,
            _scope: ChannelScope,
        ) -> BoxFuture<Result<(Vec<CustomGroup>, Vec<Member>), ()>> {
            let groups = self.0.borrow().groups.clone();
            Box::pin(async move { Ok((groups, Vec::new())) })
        }
        fn save_custom_group(
            &self,
            _source: SourceId,
            rename: Option<CustomGroupId>,
            name: String,
        ) -> BoxFuture<Result<(), ()>> {
            self.0.borrow_mut().saved_names.push((rename, name));
            Box::pin(async { Ok(()) })
        }
        fn remove_custom_members(
            &self,
            _group: CustomGroupId,
            _ids: Vec<ContentId>,
        ) -> BoxFuture<Result<(), ()>> {
            Box::pin(async { Ok(()) })
        }
        fn transfer_custom_members(
            &self,
            _source: SourceId,
            _from: Option<CustomGroupId>,
            _to: CustomGroupId,
            ids: Vec<ContentId>,
            _moving: bool,
        ) -> BoxFuture<Result<usize, ()>> {
            Box::pin(async move { Ok(ids.len()) })
        }
        fn delete_custom_group(&self, _group: CustomGroupId) -> BoxFuture<Result<(), ()>> {
            Box::pin(async { Ok(()) })
        }
        fn notify_organization_changed(&self, source: SourceId) {
            self.0.borrow_mut().changed_sources.push(source);
        }
        fn needs_parental_for_source(&self, _source: SourceId) -> bool {
            self.0.borrow().needs_parental
        }
        fn needs_parental_for_group(&self, _source: SourceId, _group: CustomGroupId) -> bool {
            self.0.borrow().needs_parental
        }
    }

    struct ImmediateTasks;
    impl TaskPort for ImmediateTasks {
        fn spawn(&self, mut fut: BoxFuture<()>) {
            let waker = Waker::noop();
            let mut cx = Context::from_waker(waker);
            let _ = fut.as_mut().poll(&mut cx);
        }
    }

    struct FakeKeyboard(Rc<RefCell<FakeState>>);
    impl KeyboardPort for FakeKeyboard {
        fn dismiss_keyboard(&self) {
            self.0.borrow_mut().dismissed_keyboard += 1;
        }
    }

    fn sample_group(id: i64, name: &str) -> CustomGroup {
        CustomGroup {
            id: CustomGroupId(id),
            source_id: SourceId(1),
            name: name.into(),
            channel_count: 3,
        }
    }

    #[test]
    fn open_save_and_reorder_emit_typed_facts_and_notify_organization() {
        let rt = Runtime::default();
        let _entered = rt.enter();
        {
            let state = Rc::new(RefCell::new(FakeState {
                groups: vec![sample_group(1, "Sports"), sample_group(2, "News")],
                ..Default::default()
            }));
            let parental_prompted = Rc::new(Cell::new(false));
            let s_reorder = Rc::clone(&state);
            let p_flag = Rc::clone(&parental_prompted);
            let hooks = CustomGroupsHooks {
                protected_settings: Rc::new(move |done| {
                    p_flag.set(true);
                    done();
                }),
                open_reorder: Rc::new(move |src, grp| {
                    s_reorder.borrow_mut().reorder_calls.push((src, grp));
                }),
            };
            let (root, ()) = create_root(|| {
                let store = CustomGroupsStore::new(
                    FakePort(Rc::clone(&state)),
                    ImmediateTasks,
                    FakeKeyboard(Rc::clone(&state)),
                    hooks,
                );
                store.open(SourceId(1));
                assert!(store.is_open());
                let v = store.view().unwrap();
                assert_eq!(v.summary, CustomGroupsSummary::Groups { count: 2 });
                assert_eq!(v.controls_len, 4);
                assert_eq!(
                    store.control_at(2),
                    Some(ControlFact::Group {
                        name: "Sports".into(),
                        channels: 3
                    })
                );

                // Create new group: empty name sets EnterGroupName, non-empty saves and notifies.
                store.act(0);
                store.commit_text();
                assert_eq!(
                    store.view().unwrap().status,
                    CustomGroupsStatus::EnterGroupName
                );
                store.set_text("Favorites+");
                store.commit_text();
                assert_eq!(store.view().unwrap().status, CustomGroupsStatus::GroupSaved);
                assert_eq!(
                    state.borrow().saved_names,
                    vec![(None, "Favorites+".into())]
                );
                assert_eq!(state.borrow().changed_sources, vec![SourceId(1)]);

                // Opening another text sheet clears the previous status message.
                store.act(0);
                assert_eq!(store.view().unwrap().status, CustomGroupsStatus::None);
                store.cancel_text();

                // Enter group detail and trigger reorder callback.
                store.act(2);
                store.act(2);
                assert_eq!(
                    state.borrow().reorder_calls,
                    vec![(SourceId(1), CustomGroupId(1))]
                );
                assert!(!parental_prompted.get());
            });
            root.dispose();
        }
    }
}
