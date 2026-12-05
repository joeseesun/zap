//! Playback's choices projected into a window's chooser.

use std::{cell::RefCell, collections::HashMap, rc::Rc};

use iptv_core::tracks::{Kind as Track, Tracks};
use iptv_presentation::chooser::Kind as ChooserKind;
use iptv_presentation::play_bar::Control;
use iptv_presentation::playback_picker::{TrackRow, track_labels, track_rows};
use iptv_presentation::player_options::{PictureSize, SLEEP_MINUTES};
use iptv_presentation::sound::{audio_delays, delay_label};
use nsh_core::element::desktop::WindowRef;
use nsh_core::prelude::*;

use crate::kit::i18n::{language, picture_label, tr, trf};
use crate::root::shared::SharedCommand;
use crate::stores::chooser::{
    PresentedEntries, PresentedFeed, PresentedHooks, PresentedInput, PresentedRow,
};
use crate::stores::media::MediaStore;
use crate::stores::player::{PicturePickerPort, PlaybackFacts};

use super::player::Stream;

#[derive(Clone, Copy)]
enum Kind {
    Track(Track),
    Sleep,
    Volume,
    AudioDelay,
    Picture,
    More,
}

impl Kind {
    fn key(self) -> &'static str {
        match self {
            Self::Track(_) => "playback-tracks",
            Self::Sleep => "playback-sleep",
            Self::Volume => "playback-volume",
            Self::AudioDelay => "playback-delay",
            Self::Picture => "playback-picture",
            Self::More => "playback-more",
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::Track(Track::Video) => tr("Video"),
            Self::Track(Track::Audio) => tr("Audio"),
            Self::Track(Track::Text) => tr("Subtitles"),
            Self::Sleep => tr("Sleep timer"),
            Self::Volume => tr("Volume"),
            Self::AudioDelay => tr("Audio delay"),
            Self::Picture => tr("Picture size"),
            Self::More => tr("More options"),
        }
    }

    fn from_control(control: Control) -> Option<Self> {
        Some(match control {
            Control::Tracks => Self::Track(Track::Text),
            Control::Volume => Self::Volume,
            Control::Picture => Self::Picture,
            Control::More => Self::More,
            _ => return None,
        })
    }
}

/// Whether reopening this control would open the currently shown chooser.
pub(crate) fn is_for(control: Control, shown: Option<ChooserKind>) -> bool {
    Kind::from_control(control)
        .is_some_and(|kind| shown == Some(ChooserKind::Presented(kind.key())))
}

/// Handles from this window's playback and the shared picture preferences.
#[derive(Clone)]
pub(crate) struct Picker {
    owner: Owner,
    stream: Stream,
    facts: PlaybackFacts,
    media: MediaStore,
    port: Rc<dyn PicturePickerPort>,
}

impl Picker {
    pub(crate) fn new(
        stream: Stream,
        facts: PlaybackFacts,
        media: MediaStore,
        port: Rc<dyn PicturePickerPort>,
    ) -> Self {
        Self {
            owner: Owner::current(),
            stream,
            facts,
            media,
            port,
        }
    }

    fn picture_identity(&self) -> Option<String> {
        let key = self.facts.stream_key()?;
        self.port.channel_identity_json(&key)
    }

    fn entries(
        &self,
        kind: Kind,
        input: PresentedInput,
        previous: &RefCell<Option<Tracks>>,
    ) -> PresentedFeed {
        let owner = self.owner;
        if let Kind::Track(track_kind) = kind {
            let stream = self.stream;
            let tracks = match input {
                PresentedInput::Open => stream.tracks.get_untracked(),
                PresentedInput::Refresh(_) => stream.tracks.get(),
            };
            if previous.borrow().as_ref() == Some(&tracks) {
                return PresentedFeed::Keep;
            }
            previous.replace(Some(tracks.clone()));
            let picker = self.clone();
            return PresentedFeed::Rows(track_entries(track_kind, tracks, move |row| match row {
                TrackRow::Opens(other) => picker.open_kind(Kind::Track(other)),
                TrackRow::Sets(value) if !value.is_empty() => {
                    super::media::choose(stream, track_kind, value)
                }
                TrackRow::Sets(_) => {}
            }));
        }
        if !matches!(input, PresentedInput::Open) {
            return PresentedFeed::Keep;
        }
        let media = self.media;
        let entries = match kind {
            Kind::Picture => {
                let channel = self.picture_identity();
                let size =
                    crate::root::shared::picture_for_channel_untracked(owner, channel.as_deref());
                let picker = self.clone();
                picture_entries(size, move |size| {
                    let channel = picker.picture_identity();
                    match size {
                        Some(size) => crate::root::shared::apply(
                            owner,
                            SharedCommand::SetChannelPicture { channel, size },
                        ),
                        None => crate::root::shared::apply(
                            owner,
                            SharedCommand::ApplyPictureToAll { channel },
                        ),
                    }
                })
            }
            Kind::Sleep => sleep_entries(media.sleep_minutes_untracked(), move |minutes| {
                media.set_sleep(minutes)
            }),
            Kind::Volume => volume_entries(
                move || media.audible_volume(),
                move |level| media.set_volume(level),
            ),
            Kind::AudioDelay => {
                delay_entries(media.delay_ms_untracked(), move |ms| media.set_delay_ms(ms))
            }
            Kind::Track(_) | Kind::More => return PresentedFeed::Keep,
        };
        PresentedFeed::Rows(entries)
    }

    fn open_kind(&self, kind: Kind) {
        let previous = RefCell::new(None);
        let picker = self.clone();
        crate::wiring::navigation::open_presented_chooser(
            self.owner,
            kind.key(),
            hooks(kind, move |input| picker.entries(kind, input, &previous)),
        );
    }

    pub(crate) fn of(owner: Owner) -> Option<Self> {
        if !owner.is_live() {
            return None;
        }
        // An unfinished secondary window can still see the parent context.
        owner
            .run(use_context::<Self>)
            .filter(|picker| picker.owner == owner)
    }

    pub(crate) fn open(&self, control: Control) {
        if let Some(kind) = Kind::from_control(control)
            && !matches!(kind, Kind::More)
        {
            self.open_kind(kind);
        }
    }

    pub(crate) fn open_panel(&self, control: iptv_presentation::panels::Control) {
        use iptv_presentation::panels::Control;
        let kind = match control {
            Control::Scaling => Kind::Picture,
            Control::SleepTimer => Kind::Sleep,
            Control::VideoTracks => Kind::Track(Track::Video),
            Control::AudioTracks => Kind::Track(Track::Audio),
            Control::Captions => Kind::Track(Track::Text),
            Control::AudioOffset => Kind::AudioDelay,
            _ => return,
        };
        self.open_kind(kind);
    }
}

pub(crate) fn open_more(owner: Owner, controls: Vec<Control>, window: Option<WindowRef>) {
    let initial = controls.clone();
    let previous = RefCell::new(controls);
    let feed = hooks(Kind::More, move |input| {
        let controls = match input {
            PresentedInput::Open => initial.clone(),
            PresentedInput::Refresh(width) => {
                let Some(width) = width.get() else {
                    return PresentedFeed::Keep;
                };
                let controls = crate::root::play_bar::overflow(owner, width);
                if *previous.borrow() == controls {
                    return PresentedFeed::Keep;
                }
                previous.replace(controls.clone());
                controls
            }
        };
        if controls.is_empty() {
            return PresentedFeed::Close;
        }
        let window = window.clone();
        PresentedFeed::Rows(more_entries(
            controls,
            move |control| crate::root::play_bar::label(owner, control),
            move |control| crate::root::play_bar::activate(owner, control, window.clone()),
        ))
    });
    crate::wiring::navigation::open_presented_chooser(owner, Kind::More.key(), feed);
}

fn hooks(
    kind: Kind,
    entries: impl Fn(PresentedInput) -> PresentedFeed + 'static,
) -> PresentedHooks {
    PresentedHooks {
        entries: Rc::new(entries),
        initial_focus: Rc::new(|entries| entries.checked.unwrap_or(0)),
        title: Rc::new(move || kind.title()),
        pick: Rc::new(|token| token()),
    }
}

fn choice(
    key: String,
    label: impl Fn() -> String + 'static,
    token: impl Fn() + 'static,
) -> PresentedRow {
    PresentedRow {
        key,
        label: Rc::new(label),
        checked: None,
        is_action: false,
        touch_zap: false,
        token: Rc::new(token),
    }
}

fn track_entries(
    kind: Track,
    tracks: Tracks,
    pick: impl Fn(TrackRow) + Clone + 'static,
) -> PresentedEntries {
    let checked = tracks.selected_entry(kind);
    let rows = track_rows(&tracks, kind);
    let tracks = Rc::new(tracks);
    let mut occurrences = HashMap::new();
    let rows = rows
        .iter()
        .enumerate()
        .map(|(index, row)| {
            let key = match row {
                TrackRow::Sets(id) => {
                    let ordinal = occurrences.entry(id).or_insert(0);
                    let key = format!("track:{id}:{ordinal}");
                    *ordinal += 1;
                    key
                }
                TrackRow::Opens(kind) => format!("link:{kind:?}"),
            };
            let is_action = matches!(row, TrackRow::Opens(_));
            let pick = pick.clone();
            let tracks = Rc::clone(&tracks);
            let row = row.clone();
            let mut choice = choice(
                key,
                move || {
                    track_labels(&tracks, kind, language())
                        .into_iter()
                        .nth(index)
                        .unwrap_or_default()
                },
                move || pick(row.clone()),
            );
            choice.is_action = is_action;
            Rc::new(choice)
        })
        .collect();
    PresentedEntries {
        rows,
        checked: Some(checked),
    }
}

fn picture_entries(
    current: PictureSize,
    pick: impl Fn(Option<PictureSize>) + Clone + 'static,
) -> PresentedEntries {
    let checked = PictureSize::ALL
        .iter()
        .position(|size| *size == current)
        .unwrap_or(0);
    let rows = PictureSize::ALL
        .into_iter()
        .map(Some)
        .chain([None])
        .map(|size| {
            let pick = pick.clone();
            Rc::new(choice(
                size.map_or("all", PictureSize::key).to_owned(),
                move || {
                    size.map_or_else(|| tr("Use for all channels"), picture_label)
                        .to_owned()
                },
                move || pick(size),
            ))
        })
        .collect();
    PresentedEntries {
        rows,
        checked: Some(checked),
    }
}

fn sleep_entries(
    current: Option<u32>,
    pick: impl Fn(Option<u32>) + Clone + 'static,
) -> PresentedEntries {
    let checked = current
        .and_then(|minutes| SLEEP_MINUTES.iter().position(|option| *option == minutes))
        .map_or(0, |index| index + 1);
    let rows = [None]
        .into_iter()
        .chain(SLEEP_MINUTES.into_iter().map(Some))
        .map(|minutes| {
            let pick = pick.clone();
            Rc::new(choice(
                minutes.unwrap_or_default().to_string(),
                move || {
                    minutes.map_or_else(
                        || tr("Off").to_owned(),
                        |minutes| {
                            trf(
                                "{count, plural, one {# minute} other {# minutes}}",
                                &[("count", minutes.into())],
                            )
                        },
                    )
                },
                move || pick(minutes),
            ))
        })
        .collect();
    PresentedEntries {
        rows,
        checked: Some(checked),
    }
}

fn volume_entries(
    volume: impl Fn() -> u8 + Clone + 'static,
    pick: impl Fn(i32) + Clone + 'static,
) -> PresentedEntries {
    fn row(level: u8) -> usize {
        (usize::from(level) + 5) / 10
    }
    let checked = row(volume());
    let rows = (0..=10)
        .map(|index| {
            let volume = volume.clone();
            let pick = pick.clone();
            let level = index as i32 * 10;
            let mut choice = choice(
                index.to_string(),
                move || format!("{level}%"),
                move || pick(level),
            );
            choice.checked = Some(Rc::new(move || row(volume()) == index));
            Rc::new(choice)
        })
        .collect();
    PresentedEntries {
        rows,
        checked: Some(checked),
    }
}

fn delay_entries(current: i32, pick: impl Fn(i32) + Clone + 'static) -> PresentedEntries {
    let delays = audio_delays();
    let checked = delays
        .iter()
        .position(|ms| *ms >= current)
        .unwrap_or(delays.len() / 2);
    let rows = delays
        .into_iter()
        .map(|ms| {
            let pick = pick.clone();
            Rc::new(choice(
                ms.to_string(),
                move || delay_label(language(), ms),
                move || pick(ms),
            ))
        })
        .collect();
    PresentedEntries {
        rows,
        checked: Some(checked),
    }
}

fn more_entries(
    controls: Vec<Control>,
    label: impl Fn(Control) -> &'static str + Clone + 'static,
    pick: impl Fn(Control) + Clone + 'static,
) -> PresentedEntries {
    let rows = controls
        .into_iter()
        .map(|control| {
            let label = label.clone();
            let pick = pick.clone();
            let mut choice = choice(
                format!("{control:?}"),
                move || label(control).to_owned(),
                move || pick(control),
            );
            choice.is_action = true;
            choice.touch_zap = matches!(control, Control::PreviousChannel | Control::NextChannel);
            Rc::new(choice)
        })
        .collect();
    PresentedEntries {
        rows,
        checked: None,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use iptv_core::tracks::{AudioTrack, TextTrack};
    use nsh_core::element::{Runtime, create_root};

    use crate::stores::{
        chooser::{ChooserStore, RowKey},
        fakes::{NoTasks, chooser as fake},
    };

    use super::*;

    fn store() -> ChooserStore {
        ChooserStore::new(fake::FakeChooserPort::default(), NoTasks, fake::hooks())
    }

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
            let store = store();
            let zoom = PictureSize::ALL
                .iter()
                .position(|size| *size == PictureSize::Zoom)
                .unwrap();
            let delay = audio_delays()
                .iter()
                .position(|delay| *delay == 50)
                .unwrap();
            let open = |kind: Kind| {
                store.open_presented(
                    kind.key(),
                    hooks(kind, move |input| {
                        if !matches!(input, PresentedInput::Open) {
                            return PresentedFeed::Keep;
                        }
                        PresentedFeed::Rows(match kind {
                            Kind::Picture => picture_entries(PictureSize::Normal, move |size| {
                                chosen.set(Some(Choice::Picture(size)))
                            }),
                            Kind::Sleep => sleep_entries(None, move |minutes| {
                                chosen.set(Some(Choice::Sleep(minutes)))
                            }),
                            Kind::AudioDelay => {
                                delay_entries(0, move |ms| chosen.set(Some(Choice::Delay(ms))))
                            }
                            Kind::Volume => volume_entries(
                                move || volume.get(),
                                move |level| chosen.set(Some(Choice::Volume(level))),
                            ),
                            _ => unreachable!(),
                        })
                    }),
                )
            };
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
                open(kind);
                assert!(store.row(row).is_some(), "row {row}");
                store.pick(row);
                assert_eq!(chosen.get_untracked(), Some(expected));
            }
            open(Kind::Volume);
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
        let (owner, (store, recording, controls, chosen)) = create_root(|| {
            let recording = signal(false);
            let controls = signal(vec![Control::Record, Control::Multiview]);
            let chosen = signal(None);
            let store = store();
            store.bind_presented(signal(Some(100.0)));
            (store, recording, controls, chosen)
        });
        store.open_presented(
            Kind::More.key(),
            hooks(Kind::More, move |_| {
                PresentedFeed::Rows(more_entries(
                    controls.get(),
                    move |control| match control {
                        Control::Record if recording.get() => "Stop recording",
                        Control::Record => "Start recording",
                        Control::Multiview => "Multiview",
                        _ => unreachable!("unexpected control {control:?}"),
                    },
                    move |control| chosen.set(Some(control)),
                ))
            }),
        );
        let label = owner.run(|| computed(move || store.row(0).unwrap().label));
        assert_eq!(label.get(), "Start recording");
        recording.set(true);
        assert_eq!(label.get(), "Stop recording");
        assert_eq!(store.focus(false), Some(0));
        controls.set(vec![Control::Multiview, Control::Record]);
        assert_eq!(store.row_keys(false)[1], RowKey::Presented("Record".into()));
        assert_eq!(store.focus(false), Some(1));
        store.pick_focused();
        assert_eq!(chosen.get_untracked(), Some(Control::Record));
        owner.dispose();
    }

    #[test]
    fn more_channel_rows_use_zap_touch_before_dispatch() {
        let runtime = Runtime::default();
        let _entered = runtime.enter();
        let (owner, (store, observed)) = create_root(|| {
            let events = signal(Vec::new());
            let mut chooser_hooks = fake::hooks();
            chooser_hooks.touch_zap = Rc::new(move || events.update(|xs| xs.push("zap touch")));
            let store = ChooserStore::new(fake::FakeChooserPort::default(), NoTasks, chooser_hooks);
            store.open_presented(
                Kind::More.key(),
                hooks(Kind::More, move |_| {
                    PresentedFeed::Rows(more_entries(
                        vec![Control::NextChannel],
                        |_| "Next",
                        move |control| {
                            assert_eq!(control, Control::NextChannel);
                            events.update(|xs| xs.push("next channel"));
                        },
                    ))
                }),
            );
            let observed = Rc::new(RefCell::new(Vec::new()));
            effect({
                let observed = Rc::clone(&observed);
                move || {
                    observed
                        .borrow_mut()
                        .push((store.is_any_open(), events.get()))
                }
            });
            (store, observed)
        });
        observed.borrow_mut().clear();
        store.press_row(0, store.presented_pick(0), || {
            panic!("channel rows use zap touch")
        });
        assert_eq!(
            *observed.borrow(),
            [
                (true, vec!["zap touch"]),
                (false, vec!["zap touch", "next channel"]),
            ]
        );
        owner.dispose();
    }

    #[test]
    fn tracks_dispatch_the_presented_token_and_rematch_focus_on_player_update() {
        let runtime = Runtime::default();
        let _entered = runtime.enter();
        let (owner, (store, tracks, chosen, initial, reordered)) = create_root(|| {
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
            let store = store();
            store.bind_presented(signal(None));
            (store, tracks, chosen, initial, reordered)
        });
        let open = || {
            store.open_presented(
                Kind::Track(Track::Audio).key(),
                hooks(Kind::Track(Track::Audio), move |_| {
                    PresentedFeed::Rows(track_entries(Track::Audio, tracks.get(), move |row| {
                        chosen.set(Some(row))
                    }))
                }),
            )
        };

        open();
        store.move_focus(1);
        assert!(store.row(1).unwrap().label.contains("Second"));
        let rendered = store.presented_pick(1);
        tracks.set(reordered.clone());
        assert_eq!(store.focus(false), Some(0));
        assert!(store.row(0).unwrap().label.contains("Second"));
        assert!(store.row(1).unwrap().checked);
        // The old index now denotes a different track.
        store.press_row(1, rendered, || {});
        assert_eq!(chosen.get_untracked(), Some(TrackRow::Sets("b".into())));

        tracks.set(initial.clone());
        open();
        chosen.set(None);
        store.press_row(1, store.presented_pick(1), || tracks.set(reordered.clone()));
        assert_eq!(chosen.get_untracked(), Some(TrackRow::Sets("b".into())));

        tracks.set(initial);
        open();
        store.move_focus(1);
        tracks.set(reordered);
        chosen.set(None);
        store.pick_focused();
        assert_eq!(chosen.get_untracked(), Some(TrackRow::Sets("b".into())));

        open();
        let retired = store.presented_pick(0);
        store.close();
        open();
        chosen.set(None);
        store.press_row(0, retired, || {
            panic!("the retired row cannot receive a touch")
        });
        assert_eq!(chosen.get_untracked(), None);
        assert!(store.is_any_open());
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
        ];
        let titles = kinds
            .iter()
            .map(|kind| kind.title())
            .chain(
                [
                    ChooserKind::History,
                    ChooserKind::Leave,
                    ChooserKind::RemoveMissing,
                ]
                .map(crate::stores::chooser::title),
            )
            .collect::<BTreeSet<_>>();
        assert_eq!(titles.len(), kinds.len() + 3);
        assert_eq!(Kind::Track(Track::Text).title(), "Subtitles");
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
        let shown = live.clone();
        live.text = vec![TextTrack {
            id: "late-text-track".into(),
            label: "Late synthetic subtitles".into(),
            ..Default::default()
        }];
        live.selected_text = Some("late-text-track".into());
        for tag in ["es", "ja"] {
            let language = iptv_presentation::i18n::resolve(tag, None);
            let labels = track_labels(&shown, Track::Text, language);
            assert_eq!(
                labels[1],
                iptv_presentation::tracks::language_name_in("eng", language).unwrap()
            );
            assert_ne!(labels, track_labels(&live, Track::Text, language));
            let rows = track_rows(&shown, Track::Text);
            assert_eq!(rows[1], TrackRow::Sets("original-text-track".into()));
            assert_eq!(shown.selected_entry(Track::Text), 1);
            assert_eq!(rows.len(), labels.len());
        }
    }
}
