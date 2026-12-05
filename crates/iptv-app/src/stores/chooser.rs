//! Feature store for translucent choosers over full-screen video and the
//! leave confirmation chooser (`shell/chooser.rs`).

use std::rc::Rc;

use iptv_core::cast::{NetworkProtocol, Receiver};
use iptv_core::guide::Listing;
use iptv_core::tracks::{Kind as Track, Tracks};
use iptv_presentation::chooser::{Kind, More, Open as BaseOpen};
use iptv_presentation::i18n::Language;
use iptv_presentation::play_bar::Control;
use iptv_presentation::player_options::{Chooser, PictureSize, SLEEP_MINUTES};
use iptv_presentation::sound::{audio_delays, delay_label};
use iptv_presentation::tracks::entries_in;
use iptv_runtime::model::SourceId;
use nsh_core::element::desktop::WindowRef;
use nsh_core::prelude::*;

use crate::kit::i18n::{picture_label, tr, trf};
use crate::stores::ports::{BoxFuture, TaskPort};

pub(crate) type Open = BaseOpen<WindowRef>;

/// Stable key for virtual-list row recycling inside the chooser.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum RowKey {
    More(Control),
    Cast(String),
    Position(usize),
}

/// Snapshot of a single chooser row for pure view rendering.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ChooserRow {
    pub(crate) label: String,
    pub(crate) checked: bool,
    pub(crate) focused: bool,
    pub(crate) is_action: bool,
}

/// A recently watched channel row fetched from runtime/schedule.
#[derive(Clone, Debug)]
pub(crate) struct HistoryItem {
    pub(crate) channel: usize,
    pub(crate) name: String,
    pub(crate) listing: Option<Listing>,
    pub(crate) key: String,
}

/// Query against `CastStore` needed by [`ChooserStore`].
#[derive(Clone, Debug)]
pub(crate) enum CastQuery {
    IsBusy,
    DestinationSelected(String),
}

/// Action sent to `CastStore` from [`ChooserStore`].
#[derive(Clone, Debug)]
pub(crate) enum CastAction {
    PlayHere,
    Select(Receiver),
}

/// Narrow runtime and host port for [`ChooserStore`].
pub(crate) trait ChooserPort {
    fn active_cast_receiver(&self) -> Option<Receiver>;
    fn find_channel(&self, key: &str) -> Option<usize>;
    fn channel_identity_json(&self, key: &str) -> Option<String>;
    fn history_entries(
        &self,
        playing: Option<usize>,
        now_minute: i32,
    ) -> (Vec<HistoryItem>, Option<usize>);
    fn favorite_channel_of(&self, key: &str) -> Option<usize>;
    fn remove_missing_favorites(&self, keys: Vec<(SourceId, String)>) -> BoxFuture<()>;
    fn leave_app(&self);
    fn language(&self) -> &'static Language;
}

/// Reader for the current picture size of an optional channel identity.
pub(crate) type PictureSizeReader = Rc<dyn Fn(Option<&str>) -> PictureSize>;
/// Setter for a channel's picture size (`None` resets to global default).
pub(crate) type PictureSizeWriter = Rc<dyn Fn(Option<&str>, Option<PictureSize>)>;
type PendingMissingRemoval = (String, Vec<(SourceId, String)>);

/// Root-wired hooks for cross-owner state used by [`ChooserStore`].
#[derive(Clone)]
pub(crate) struct ChooserHooks {
    pub(crate) picture_size: PictureSizeReader,
    pub(crate) set_picture_size: PictureSizeWriter,
    pub(crate) stream_key: Rc<dyn Fn() -> Option<String>>,
    pub(crate) main_stream_key: Rc<dyn Fn() -> Option<String>>,
    pub(crate) tracks: Rc<dyn Fn() -> Tracks>,
    pub(crate) choose_track: Rc<dyn Fn(Track, String)>,
    pub(crate) sleep_minutes: Rc<dyn Fn() -> Option<u32>>,
    pub(crate) set_sleep: Rc<dyn Fn(Option<u32>)>,
    pub(crate) audio_delay_ms: Rc<dyn Fn() -> i32>,
    pub(crate) set_audio_delay_ms: Rc<dyn Fn(i32)>,
    pub(crate) audible_volume: Rc<dyn Fn() -> u8>,
    pub(crate) set_volume: Rc<dyn Fn(i32)>,
    pub(crate) playing_channel: Rc<dyn Fn() -> Option<usize>>,
    pub(crate) resume_after_cast: Rc<dyn Fn(usize)>,
    pub(crate) play_recent: Rc<dyn Fn(usize)>,
    pub(crate) guide_now: Rc<dyn Fn() -> i32>,
    pub(crate) channel_number: Rc<dyn Fn(usize) -> u32>,
    pub(crate) play_bar_label: Rc<dyn Fn(Control) -> &'static str>,
    pub(crate) play_bar_activate: Rc<dyn Fn(Control, Option<WindowRef>)>,
    pub(crate) play_bar_overflow: Rc<dyn Fn(f32) -> Vec<Control>>,
    pub(crate) cast_state: Rc<dyn Fn(CastQuery) -> bool>,
    pub(crate) cast_action: Rc<dyn Fn(CastAction)>,
    pub(crate) touch_zap: Rc<dyn Fn()>,
}

pub(crate) fn title(kind: Kind) -> &'static str {
    match kind {
        Kind::Picture => tr("Picture size"),
        Kind::More => tr("More options"),
        Kind::Volume => tr("Volume"),
        Kind::Sleep => tr("Sleep timer"),
        Kind::Track(Track::Video) => tr("Video"),
        Kind::Track(Track::Audio) => tr("Audio"),
        Kind::Track(Track::Text) => tr("Subtitles"),
        Kind::AudioDelay => tr("Audio delay"),
        Kind::History => tr("Recently watched"),
        Kind::Cast => tr("Cast to TV"),
        Kind::AirPlay => tr("Cast to TV"),
        Kind::CastEnded => tr("Casting ended."),
        Kind::Leave => tr("Close Patina?"),
        Kind::RemoveMissing => tr("Remove missing favorites?"),
    }
}

fn row_keys_for(open: Option<&Open>, len: usize) -> Vec<RowKey> {
    match open.filter(|_| len != 0) {
        Some(open) if open.kind == Kind::Cast => {
            open.values.iter().cloned().map(RowKey::Cast).collect()
        }
        Some(Open {
            more: Some(more), ..
        }) => more.controls.iter().copied().map(RowKey::More).collect(),
        _ => (0..len).map(RowKey::Position).collect(),
    }
}

/// Feature store owning one window's chooser overlay state.
#[derive(Clone, Copy)]
pub(crate) struct ChooserStore {
    owner: Owner,
    open: Signal<Option<Open>>,
    remove_missing: Signal<Option<PendingMissingRemoval>>,
    port: Stored<Rc<dyn ChooserPort>>,
    tasks: Stored<Rc<dyn TaskPort>>,
    hooks: Stored<ChooserHooks>,
}

impl ChooserStore {
    pub(crate) fn new(
        port: impl ChooserPort + 'static,
        tasks: impl TaskPort + 'static,
        hooks: ChooserHooks,
    ) -> Self {
        Self {
            owner: Owner::current(),
            open: signal(None),
            remove_missing: signal(None),
            port: stored(Rc::new(port) as Rc<dyn ChooserPort>),
            tasks: stored(Rc::new(tasks) as Rc<dyn TaskPort>),
            hooks: stored(hooks),
        }
    }

    fn port(&self) -> Rc<dyn ChooserPort> {
        self.port.with(|p| Rc::clone(p))
    }

    fn tasks(&self) -> Rc<dyn TaskPort> {
        self.tasks.with(|t| Rc::clone(t))
    }

    fn hooks(&self) -> ChooserHooks {
        self.hooks.with(|h| h.clone())
    }

    fn picture_identity(&self) -> Option<String> {
        let key = (self.hooks().stream_key)()?;
        self.port().channel_identity_json(&key)
    }

    fn volume_index(&self) -> usize {
        (usize::from((self.hooks().audible_volume)()) + 5) / 10
    }

    fn entries(&self, kind: Kind) -> (Vec<String>, Vec<String>, usize) {
        let port = self.port();
        let hooks = self.hooks();
        match kind {
            Kind::Picture => {
                let ch = self.picture_identity();
                let size = (hooks.picture_size)(ch.as_deref());
                let labels = PictureSize::ALL
                    .iter()
                    .map(|p| picture_label(*p).to_owned())
                    .chain([tr("Use for all channels").to_owned()])
                    .collect();
                let at = PictureSize::ALL.iter().position(|p| *p == size);
                (labels, Vec::new(), at.unwrap_or(0))
            }
            Kind::Sleep => {
                let labels = [tr("Off").to_owned()]
                    .into_iter()
                    .chain(SLEEP_MINUTES.iter().map(|m| {
                        trf(
                            "{count, plural, one {# minute} other {# minutes}}",
                            &[("count", (*m).into())],
                        )
                    }))
                    .collect();
                let at = (hooks.sleep_minutes)()
                    .and_then(|m| SLEEP_MINUTES.iter().position(|x| *x == m))
                    .map_or(0, |i| i + 1);
                (labels, Vec::new(), at)
            }
            Kind::Track(k) => {
                let t = (hooks.tracks)();
                let labels = entries_in(&t, k, port.language());
                let values = (0..labels.len())
                    .map(|i| t.pick(k, i).unwrap_or_default())
                    .collect();
                (labels, values, t.selected_entry(k))
            }
            Kind::AudioDelay => {
                let now = (hooks.audio_delay_ms)();
                let delays = audio_delays();
                let labels = delays
                    .iter()
                    .map(|d| delay_label(port.language(), *d))
                    .collect();
                let at = delays.iter().position(|d| *d >= now);
                (labels, Vec::new(), at.unwrap_or(delays.len() / 2))
            }
            Kind::History => {
                let now = (hooks.guide_now)();
                let playing = (hooks.playing_channel)();
                let (items, playing_row) = port.history_entries(playing, now);
                let lang = port.language();
                let labels = items
                    .iter()
                    .enumerate()
                    .map(|(row, item)| {
                        let marker = if playing_row == Some(row) {
                            "  ▶"
                        } else {
                            ""
                        };
                        let listing =
                            iptv_presentation::listings::listing_text(item.listing.clone(), lang);
                        format!(
                            "{}  {}{marker} · {listing}",
                            (hooks.channel_number)(item.channel),
                            item.name,
                        )
                    })
                    .collect();
                let keys = items.into_iter().map(|i| i.key).collect();
                (labels, keys, playing_row.unwrap_or(0))
            }
            Kind::RemoveMissing => (Vec::new(), Vec::new(), 0),
            Kind::Leave => (
                vec![tr("No").to_owned(), tr("Yes").to_owned()],
                Vec::new(),
                0,
            ),
            Kind::CastEnded => (
                vec![tr("Play here").to_owned(), tr("Close").to_owned()],
                (hooks.main_stream_key)().into_iter().collect(),
                0,
            ),
            Kind::AirPlay if untracked(|| (hooks.cast_state)(CastQuery::IsBusy)) => {
                (vec![tr("Cancel").to_owned()], Vec::new(), 0)
            }
            Kind::AirPlay => (
                vec![tr("This device").to_owned()],
                vec!["local".to_owned()],
                0,
            ),
            Kind::Cast | Kind::More => (Vec::new(), Vec::new(), 0),
            Kind::Volume => (
                (0..=10).map(|n| format!("{}%", n * 10)).collect(),
                Vec::new(),
                self.volume_index(),
            ),
        }
    }

    pub(crate) fn is_open(&self, leave: bool) -> bool {
        self.open
            .with(|c| c.as_ref().is_some_and(|c| (c.kind == Kind::Leave) == leave))
    }

    pub(crate) fn is_any_open(&self) -> bool {
        self.open.with(Option::is_some)
    }

    pub(crate) fn is_any_open_untracked(&self) -> bool {
        self.open.with_untracked(Option::is_some)
    }

    pub(crate) fn open_kind(&self) -> Option<Kind> {
        self.open.with(|c| c.as_ref().map(|c| c.kind))
    }

    pub(crate) fn open_kind_untracked(&self) -> Option<Kind> {
        self.open.with_untracked(|c| c.as_ref().map(|c| c.kind))
    }

    pub(crate) fn count(&self, leave: bool) -> usize {
        if self.is_open(leave) {
            self.open.with(|c| c.as_ref().map_or(0, |c| c.list.len))
        } else {
            0
        }
    }

    pub(crate) fn focus(&self, leave: bool) -> Option<usize> {
        self.is_open(leave)
            .then(|| self.open.with(|c| c.as_ref().map(|c| c.list.focus)))
            .flatten()
    }

    pub(crate) fn kind_for(&self, leave: bool) -> Option<Kind> {
        self.is_open(leave)
            .then(|| self.open.with(|c| c.as_ref().map(|c| c.kind)))
            .flatten()
    }

    pub(crate) fn heading(&self) -> String {
        self.open.with(|c| {
            let Some(open) = c.as_ref() else {
                return String::new();
            };
            match open.kind {
                Kind::RemoveMissing => self
                    .remove_missing
                    .with(|rm| rm.as_ref().map(|(h, _)| h.clone()))
                    .unwrap_or_else(|| title(Kind::RemoveMissing).to_owned()),
                kind => title(kind).to_owned(),
            }
        })
    }

    pub(crate) fn row_keys(&self, leave: bool) -> Vec<RowKey> {
        let len = self.count(leave);
        self.open.with(|c| row_keys_for(c.as_ref(), len))
    }

    pub(crate) fn row(&self, index: usize) -> Option<ChooserRow> {
        let port = self.port();
        let hooks = self.hooks();
        self.open.with(|c| {
            let c = c.as_ref()?;
            let label = match c.kind {
                Kind::More => {
                    (hooks.play_bar_label)(*c.more.as_ref()?.controls.get(index)?).to_owned()
                }
                Kind::Cast | Kind::History | Kind::Volume | Kind::RemoveMissing => {
                    c.labels.get(index)?.clone()
                }
                Kind::Track(_) => c.track_labels_in(port.language()).get(index)?.clone(),
                _ => self.entries(c.kind).0.get(index)?.clone(),
            };
            let checked = match c.kind {
                Kind::Cast => c
                    .values
                    .get(index)
                    .is_some_and(|v| (hooks.cast_state)(CastQuery::DestinationSelected(v.clone()))),
                Kind::History
                | Kind::AirPlay
                | Kind::CastEnded
                | Kind::More
                | Kind::Leave
                | Kind::RemoveMissing => false,
                Kind::Volume => self.volume_index() == index,
                _ => c.list.selected == index,
            };
            let is_action = matches!(
                c.kind,
                Kind::Cast
                    | Kind::AirPlay
                    | Kind::CastEnded
                    | Kind::More
                    | Kind::Leave
                    | Kind::RemoveMissing
            ) || c.track_link(index).is_some();
            Some(ChooserRow {
                label,
                checked,
                focused: c.list.focus == index,
                is_action,
            })
        })
    }

    pub(crate) fn open(&self, kind: Kind) {
        let port = self.port();
        let hooks = self.hooks();
        if let Kind::Track(track_kind) = kind {
            let tracks = (hooks.tracks)();
            let open = Open::for_tracks(track_kind, tracks, port.language());
            if !open.labels.is_empty() {
                self.open.set(Some(open));
            }
            return;
        }
        let (labels, values, selected) = self.entries(kind);
        if labels.is_empty() {
            return;
        }
        self.open.set(Some(Open {
            kind,
            list: Chooser::new(labels.len(), selected),
            labels,
            values,
            tracks: None,
            receivers: Vec::new(),
            more: None,
        }));
    }

    pub(crate) fn open_more(&self, controls: Vec<Control>, window: Option<WindowRef>) {
        if controls.is_empty() {
            return;
        }
        self.open.set(Some(Open {
            kind: Kind::More,
            list: Chooser::new(controls.len(), 0),
            labels: Vec::new(),
            values: Vec::new(),
            tracks: None,
            receivers: Vec::new(),
            more: Some(More { controls, window }),
        }));
    }

    pub(crate) fn open_remove_missing(
        &self,
        heading: String,
        labels: Vec<String>,
        keys: Vec<(SourceId, String)>,
    ) {
        self.remove_missing.set(Some((heading, keys)));
        self.open.set(Some(Open {
            kind: Kind::RemoveMissing,
            list: Chooser::new(labels.len(), 0),
            labels,
            values: Vec::new(),
            tracks: None,
            receivers: Vec::new(),
            more: None,
        }));
    }

    pub(crate) fn show_receivers(&self, mut receivers: Vec<Receiver>) {
        if let Some(current) = self.port().active_cast_receiver()
            && !receivers.iter().any(|r| r.id == current.id)
        {
            receivers.push(current);
        }
        let mut labels = vec![tr("This device").to_owned()];
        let mut values = vec!["local".to_owned()];
        let mixed = receivers
            .iter()
            .any(|receiver| receiver.protocol == NetworkProtocol::AirPlay);
        labels.extend(receivers.iter().map(|receiver| match receiver.protocol {
            NetworkProtocol::AirPlay => {
                trf("{name} · AirPlay", &[("name", (&receiver.name).into())])
            }
            NetworkProtocol::GoogleCast if mixed => {
                trf("{name} · Chromecast", &[("name", (&receiver.name).into())])
            }
            NetworkProtocol::GoogleCast => receiver.name.clone(),
        }));
        values.extend(receivers.iter().map(|r| r.id.clone()));
        let list = self.open.with_untracked(|open| {
            if let Some(open) = open.as_ref().filter(|open| open.kind == Kind::Cast) {
                let mut list = open.list.clone();
                list.replace_actions(&open.values, &values);
                list
            } else {
                Chooser::new(labels.len(), 0)
            }
        });
        self.open.set(Some(Open {
            kind: Kind::Cast,
            list,
            labels,
            values,
            tracks: None,
            receivers,
            more: None,
        }));
    }

    pub(crate) fn close(&self) {
        let hooks = self.hooks();
        if untracked(|| (hooks.cast_state)(CastQuery::IsBusy))
            && self
                .open
                .with_untracked(|open| open.as_ref().is_some_and(|open| open.kind == Kind::AirPlay))
        {
            (hooks.cast_action)(CastAction::PlayHere);
        }
        self.open.set(None);
        self.remove_missing.set(None);
    }

    pub(crate) fn close_silent(&self) {
        self.open.set(None);
        self.remove_missing.set(None);
    }

    pub(crate) fn close_if_cast_or_airplay(&self) {
        if self.open.with_untracked(|open| {
            open.as_ref()
                .is_some_and(|open| matches!(open.kind, Kind::AirPlay | Kind::Cast))
        }) {
            self.close();
        }
    }

    pub(crate) fn close_if_cast_or_ended(&self) {
        if self.open.with_untracked(|open| {
            open.as_ref().is_some_and(|open| {
                matches!(open.kind, Kind::Cast | Kind::AirPlay | Kind::CastEnded)
            })
        }) {
            self.close();
        }
    }

    pub(crate) fn move_focus(&self, step: isize) {
        self.open
            .update(|c| c.iter_mut().for_each(|c| c.list.move_focus(step)));
    }

    pub(crate) fn focus_leave(&self, yes: bool) {
        self.open.update(|open| {
            if let Some(open) = open.as_mut().filter(|open| open.kind == Kind::Leave) {
                open.list.focus = usize::from(yes);
            }
        });
    }

    pub(crate) fn pick_focused(&self) {
        if let Some(i) = self
            .open
            .with_untracked(|c| c.as_ref().map(|c| c.list.focus))
        {
            self.pick(i);
        }
    }

    pub(crate) fn press_row(&self, index: usize, notify_touch: impl FnOnce()) {
        let channel_zap = self.open.with_untracked(|c| {
            c.as_ref()
                .filter(|c| c.kind == Kind::More)
                .and_then(|c| c.more.as_ref()?.controls.get(index).copied())
                .is_some_and(|control| {
                    matches!(control, Control::PreviousChannel | Control::NextChannel)
                })
        });
        if channel_zap {
            (self.hooks().touch_zap)();
        } else {
            notify_touch();
        }
        let store = *self;
        self.owner.run(move || store.pick(index));
    }

    pub(crate) fn pick(&self, index: usize) {
        let Some(open) = self.open.get_untracked() else {
            return;
        };
        let remove_keys = self
            .remove_missing
            .get_untracked()
            .map(|(_, keys)| keys)
            .unwrap_or_default();
        let hooks = self.hooks();
        let port = self.port();
        let value = open.values.get(index).cloned().unwrap_or_default();
        if open.kind == Kind::Cast
            && value == "local"
            && untracked(|| (hooks.cast_state)(CastQuery::IsBusy))
        {
            (hooks.cast_action)(CastAction::PlayHere);
            return;
        }
        self.close();
        match open.kind {
            Kind::Picture => {
                let ch = self.picture_identity();
                (hooks.set_picture_size)(ch.as_deref(), PictureSize::ALL.get(index).copied());
            }
            Kind::Sleep => {
                let minutes = index
                    .checked_sub(1)
                    .and_then(|i| SLEEP_MINUTES.get(i).copied());
                (hooks.set_sleep)(minutes);
            }
            Kind::Track(_) if let Some(other) = open.track_link(index) => {
                self.open(Kind::Track(other));
            }
            Kind::Track(k) if !value.is_empty() => (hooks.choose_track)(k, value),
            Kind::Track(_) => {}
            Kind::AudioDelay => {
                if let Some(ms) = audio_delays().get(index) {
                    (hooks.set_audio_delay_ms)(*ms);
                }
            }
            Kind::Volume => {
                if index <= 10 {
                    (hooks.set_volume)(index as i32 * 10);
                }
            }
            Kind::More => {
                if let Some(more) = open.more
                    && let Some(&control) = more.controls.get(index)
                {
                    (hooks.play_bar_activate)(control, more.window);
                }
            }
            Kind::Cast => {
                if value == "local" {
                    (hooks.cast_action)(CastAction::PlayHere);
                    return;
                }
                if let Some(receiver) = open
                    .receivers
                    .into_iter()
                    .find(|receiver| receiver.id == value)
                {
                    (hooks.cast_action)(CastAction::Select(receiver));
                }
            }
            Kind::AirPlay => {
                if !untracked(|| (hooks.cast_state)(CastQuery::IsBusy)) {
                    (hooks.cast_action)(CastAction::PlayHere);
                }
            }
            Kind::CastEnded => {
                if index == 0
                    && (hooks.playing_channel)().is_none()
                    && let Some(channel) = port.find_channel(&value)
                {
                    (hooks.resume_after_cast)(channel);
                }
            }
            Kind::History => {
                if let Some(channel) = port.favorite_channel_of(&value) {
                    (hooks.play_recent)(channel);
                }
            }
            Kind::Leave => {
                if index == 1 {
                    port.leave_app();
                }
            }
            Kind::RemoveMissing => {
                if index == 1 && !remove_keys.is_empty() {
                    let task = port.remove_missing_favorites(remove_keys);
                    self.tasks().spawn(task);
                }
            }
        }
    }

    pub(crate) fn sync_tracks(&self, live: Tracks) {
        let is_track = self.open.with(|chooser| {
            chooser
                .as_ref()
                .is_some_and(|c| matches!(c.kind, Kind::Track(_)))
        });
        if !is_track {
            return;
        }
        let stale = self.open.with_untracked(|chooser| {
            chooser
                .as_ref()
                .is_some_and(|c| c.tracks.as_ref() != Some(&live))
        });
        if stale {
            let lang = self.port().language();
            self.open.update(|chooser| {
                if let Some(open) = chooser {
                    open.retrack(live, lang);
                }
            });
        }
    }

    pub(crate) fn sync_more(&self, width: f32) {
        let is_more = self
            .open
            .with(|chooser| chooser.as_ref().is_some_and(|c| c.kind == Kind::More));
        if !is_more {
            return;
        }
        let controls = (self.hooks().play_bar_overflow)(width);
        if controls.is_empty() {
            self.close();
        } else if self.open.with_untracked(|chooser| {
            chooser
                .as_ref()
                .and_then(|c| c.more.as_ref())
                .is_some_and(|more| more.controls != controls)
        }) {
            self.open.update(|chooser| {
                if let Some(open) = chooser
                    && let Some(more) = &mut open.more
                {
                    open.list.replace_actions(&more.controls, &controls);
                    more.controls = controls;
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::stores::fakes::{NoTasks, chooser as fake};
    use iptv_core::tracks::{AudioTrack, TextTrack};
    use nsh_core::element::{Runtime, create_root};

    #[test]
    fn picture_sleep_delay_and_volume_pass_the_chosen_value() {
        #[derive(Clone, Debug, PartialEq, Eq)]
        enum Choice {
            Picture(Option<PictureSize>),
            Sleep(Option<u32>),
            Delay(i32),
            Volume(i32),
        }

        let runtime = Runtime::default();
        let _entered = runtime.enter();
        let (owner, ()) = create_root(|| {
            let chosen = signal(None);
            let volume = signal(50);
            let mut hooks = fake::hooks();
            hooks.set_picture_size =
                Rc::new(move |_, size| chosen.set(Some(Choice::Picture(size))));
            hooks.set_sleep = Rc::new(move |minutes| chosen.set(Some(Choice::Sleep(minutes))));
            hooks.set_audio_delay_ms = Rc::new(move |ms| chosen.set(Some(Choice::Delay(ms))));
            hooks.audible_volume = Rc::new(move || volume.get());
            hooks.set_volume = Rc::new(move |level| chosen.set(Some(Choice::Volume(level))));
            let store = ChooserStore::new(fake::FakeChooserPort::default(), NoTasks, hooks);

            let zoom = PictureSize::ALL
                .iter()
                .position(|size| *size == PictureSize::Zoom)
                .unwrap();
            let delay = audio_delays()
                .iter()
                .position(|delay| *delay == 50)
                .unwrap();
            for (kind, row, expected) in [
                (
                    Kind::Picture,
                    zoom,
                    Choice::Picture(Some(PictureSize::Zoom)),
                ),
                (Kind::Picture, PictureSize::ALL.len(), Choice::Picture(None)),
                (Kind::Sleep, 2, Choice::Sleep(Some(30))),
                (Kind::Sleep, 0, Choice::Sleep(None)),
                (Kind::AudioDelay, delay, Choice::Delay(50)),
                (Kind::Volume, 7, Choice::Volume(70)),
            ] {
                store.open(kind);
                assert!(store.row(row).is_some(), "{kind:?} row {row}");
                store.pick(row);
                assert_eq!(chosen.get_untracked(), Some(expected));
            }

            store.open(Kind::Volume);
            let checked = computed(move || store.row(8).unwrap().checked);
            assert!(!checked.get());
            assert_eq!(store.focus(false), Some(5));
            volume.set(80);
            assert!(checked.get());
            assert_eq!(store.focus(false), Some(5));
        });
        owner.dispose();
    }

    #[test]
    fn more_tracks_its_label_and_keeps_the_focused_control_when_rows_move() {
        let runtime = Runtime::default();
        let _entered = runtime.enter();
        let (owner, ()) = create_root(|| {
            let recording = signal(false);
            let controls = signal(vec![Control::Record, Control::Multiview]);
            let chosen = signal(None);
            let mut hooks = fake::hooks();
            hooks.play_bar_label = Rc::new(move |control| match control {
                Control::Record if recording.get() => "Stop recording",
                Control::Record => "Start recording",
                Control::Multiview => "Multiview",
                _ => unreachable!("unexpected control {control:?}"),
            });
            hooks.play_bar_overflow = Rc::new(move |_| controls.get());
            hooks.play_bar_activate = Rc::new(move |control, _| chosen.set(Some(control)));
            let store = ChooserStore::new(fake::FakeChooserPort::default(), NoTasks, hooks);
            store.open_more(controls.get_untracked(), None);

            let label = computed(move || store.row(0).unwrap().label);
            assert_eq!(label.get(), "Start recording");
            recording.set(true);
            assert_eq!(label.get(), "Stop recording");
            assert_eq!(store.focus(false), Some(0));

            controls.set(vec![Control::Multiview, Control::Record]);
            store.sync_more(100.0);
            assert_eq!(store.row_keys(false)[1], RowKey::More(Control::Record));
            assert_eq!(store.focus(false), Some(1));
            store.pick_focused();
            assert_eq!(chosen.get_untracked(), Some(Control::Record));
        });
        owner.dispose();
    }

    #[test]
    fn more_channel_rows_use_zap_touch_before_dispatch() {
        let runtime = Runtime::default();
        let _entered = runtime.enter();
        let (owner, ()) = create_root(|| {
            let events = signal(Vec::new());
            let mut hooks = fake::hooks();
            hooks.touch_zap = Rc::new(move || events.update(|xs| xs.push("zap touch")));
            hooks.play_bar_activate = Rc::new(move |control, _| {
                assert_eq!(control, Control::NextChannel);
                events.update(|xs| xs.push("next channel"));
            });
            let store = ChooserStore::new(fake::FakeChooserPort::default(), NoTasks, hooks);
            store.open_more(vec![Control::NextChannel], None);
            store.press_row(0, move || events.update(|xs| xs.push("ordinary touch")));
            assert_eq!(events.get_untracked(), ["zap touch", "next channel"]);
            assert!(!store.is_any_open());
        });
        owner.dispose();
    }

    #[test]
    fn tracks_dispatch_the_presented_token_and_rematch_focus_on_player_update() {
        let runtime = Runtime::default();
        let _entered = runtime.enter();
        let (owner, ()) = create_root(|| {
            let track = |id: &str, label: &str| AudioTrack {
                id: id.to_owned(),
                label: label.to_owned(),
                ..Default::default()
            };
            let initial = Tracks {
                audio: vec![track("a", "First"), track("b", "Second")],
                selected_audio: Some("a".to_owned()),
                ..Default::default()
            };
            let mut reordered = initial.clone();
            reordered.audio.swap(0, 1);
            let tracks = signal(initial.clone());
            let chosen = signal(None);
            let mut hooks = fake::hooks();
            hooks.tracks = Rc::new(move || tracks.get_untracked());
            hooks.choose_track = Rc::new(move |kind, id| chosen.set(Some((kind, id))));
            let store = ChooserStore::new(fake::FakeChooserPort::default(), NoTasks, hooks);

            store.open(Kind::Track(Track::Audio));
            store.move_focus(1);
            assert!(store.row(1).unwrap().label.contains("Second"));
            tracks.set(reordered.clone());
            store.pick_focused();
            assert_eq!(chosen.get_untracked(), Some((Track::Audio, "b".to_owned())));

            tracks.set(initial);
            store.open(Kind::Track(Track::Audio));
            store.move_focus(1);
            tracks.set(reordered.clone());
            store.sync_tracks(reordered);
            assert_eq!(store.focus(false), Some(0));
            assert!(store.row(0).unwrap().label.contains("Second"));
            assert!(store.row(1).unwrap().checked);
            chosen.set(None);
            store.pick_focused();
            assert_eq!(chosen.get_untracked(), Some((Track::Audio, "b".to_owned())));
        });
        owner.dispose();
    }

    #[test]
    fn every_chooser_and_picture_size_has_its_own_name() {
        let kinds = [
            Kind::Picture,
            Kind::More,
            Kind::Volume,
            Kind::Sleep,
            Kind::Track(Track::Video),
            Kind::Track(Track::Audio),
            Kind::Track(Track::Text),
            Kind::AudioDelay,
            Kind::History,
            Kind::Leave,
            Kind::RemoveMissing,
        ];
        let titles: BTreeSet<_> = kinds.iter().map(|k| title(*k)).collect();
        assert_eq!(titles.len(), kinds.len());
        assert_eq!(title(Kind::Track(Track::Text)), "Subtitles");
        let sizes: BTreeSet<_> = PictureSize::ALL.iter().map(|p| picture_label(*p)).collect();
        assert_eq!(sizes.len(), PictureSize::ALL.len());
    }

    #[test]
    fn live_track_changes_and_locale_switches_keep_open_labels_and_values_aligned() {
        let mut live = Tracks {
            text: vec![TextTrack {
                id: "original-text-track".into(),
                language: "eng".into(),
                ..Default::default()
            }],
            selected_text: Some("original-text-track".into()),
            ..Default::default()
        };
        let open = Open::for_tracks(Track::Text, live.clone(), crate::kit::i18n::language());
        live.text = vec![TextTrack {
            id: "late-text-track".into(),
            label: "Late synthetic subtitles".into(),
            ..Default::default()
        }];
        live.selected_text = Some("late-text-track".into());
        for tag in ["es", "ja"] {
            let language = iptv_presentation::i18n::resolve(tag, None);
            let labels = open.track_labels_in(language);
            assert_eq!(
                labels[1],
                iptv_presentation::tracks::language_name_in("eng", language).unwrap()
            );
            assert_ne!(labels, entries_in(&live, Track::Text, language));
            assert_eq!(open.values[1], "original-text-track");
            assert_eq!(open.list.selected, 1);
            assert_eq!(open.list.len, labels.len());
        }
    }

    #[test]
    fn inserting_a_discovered_route_preserves_the_existing_actions() {
        let cast_rows = |values: &[&str]| Open {
            kind: Kind::Cast,
            labels: Vec::new(),
            values: values.iter().map(|id| (*id).to_owned()).collect(),
            tracks: None,
            receivers: Vec::new(),
            more: None,
            list: Chooser::new(values.len(), 0),
        };
        let before = cast_rows(&["local", "generated:known", "generated:other"]);
        let after = cast_rows(&[
            "local",
            "generated:new",
            "generated:known",
            "generated:other",
        ]);
        let before_keys = row_keys_for(Some(&before), before.list.len);
        let after_keys = row_keys_for(Some(&after), after.list.len);
        assert_eq!(
            before_keys,
            [
                after_keys[0].clone(),
                after_keys[2].clone(),
                after_keys[3].clone()
            ]
        );
        assert_ne!(before_keys[1], after_keys[1]);
        assert!(row_keys_for(Some(&after), 0).is_empty());
    }
}
