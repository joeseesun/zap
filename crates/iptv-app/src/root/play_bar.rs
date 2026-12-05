//! Root wiring and multi-store workflows for [`PlayBarStore`].

use std::rc::Rc;

use iptv_nav::{Action, RemoteKey};
use iptv_presentation::capabilities::{MultiviewOffer, RecordNow};
use iptv_presentation::channel_list::ListMode;
use iptv_presentation::menu::Origin;
use iptv_presentation::panels::QuickAction;
use iptv_presentation::play_bar::Control;
use iptv_presentation::play_bar::layout::{self as order, Arrangement as Layout, Input};
use nsh_core::element::desktop::WindowRef;
use nsh_core::platform::Idiom;
use nsh_core::prelude::*;
use nsh_core::time::Instant;

use crate::kit::i18n::tr;
use crate::playback::play_bar::{
    available, bar_margin, control_label, control_label_tr, desktop_controls, estimated_height,
    measures, panel_padding, pointer_available,
};
use crate::shell::ports::play_bar::LivePlayBarPort;
pub(crate) use crate::stores::play_bar::{
    BackDestination, PlayBarCommand, PlayBarHooks, PlayBarStore,
};
use crate::stores::window::WindowSet;
use crate::{Playback, ViewMode};

const DESKTOP: bool = crate::host::DESKTOP;

fn store(owner: Owner) -> Option<PlayBarStore> {
    owner.run(WindowSet::lookup).play_bar()
}

/// Creates a window's [`PlayBarStore`].
pub(crate) fn build_play_bar_store(owner: Owner, epoch: Instant) -> PlayBarStore {
    let coord = PlayBarCoord(owner);
    owner.run(|| {
        PlayBarStore::new(
            LivePlayBarPort::new(epoch),
            PlayBarHooks {
                shows: Rc::new(move || shows(owner)),
                back_controls: Rc::new(move || {
                    owner
                        .run(WindowSet::lookup)
                        .chrome()
                        .is_some_and(|s| s.back_controls())
                }),
                keys_shown: Rc::new(move || crate::root::chrome::keys_shown(owner)),
                layer_accessibility_hidden: Rc::new(move || {
                    crate::wiring::navigation::overlay_open(owner, |overlay| {
                        !matches!(
                            overlay,
                            crate::kit::overlay::Overlay::Chooser
                                | crate::kit::overlay::Overlay::Description
                        )
                    })
                }),
                back_destination: Rc::new(move || {
                    if crate::playback::multiview::detour(owner) {
                        BackDestination::Multiview
                    } else if crate::root::player::try_player(owner)
                        .is_some_and(|p| p.recorded.with(Option::is_some))
                    {
                        BackDestination::Recordings
                    } else if let Some(kind) = crate::root::vod::returns_to(owner) {
                        if kind == iptv_core::vod::Kind::Movie {
                            BackDestination::Movies
                        } else {
                            BackDestination::Shows
                        }
                    } else {
                        BackDestination::Guide
                    }
                }),
                hide_panels: Rc::new(move || {
                    crate::root::panels::command(owner, crate::root::panels::PanelCommand::Hide)
                }),
                layout: Rc::new(move || coord.layout()),
                show_timeline: Rc::new(move || coord.show_timeline()),
                control_shown: Rc::new(move |c| coord.shown_control(c)),
                control_enabled: Rc::new(move |c| coord.enabled(c)),
                control_label: Rc::new(move |c| label(owner, c)),
                activate: Rc::new(move |c, w| activate(owner, c, w)),
                touch_zap_touched: Rc::new(move || crate::root::panels::touch_zap_touched(owner)),
                apple_airplay_picker: Rc::new(|| {
                    crate::wiring::runtime_owner::runtime()
                        .native_cast_view()
                        .is_some()
                }),
                airplay_overlay: Rc::new(move |size| {
                    crate::root::cast::airplay_overlay(owner, size)
                }),
                cast_is_busy: Rc::new(move || crate::root::cast::is_busy(owner)),
                cast_paused_intent: Rc::new(move || {
                    owner
                        .run(WindowSet::lookup)
                        .cast()
                        .and_then(|s| s.paused_intent())
                        .is_some()
                }),
                cast_paused: Rc::new(move || crate::root::cast::paused(owner)),
                cast_picker_open: Rc::new(move || {
                    owner
                        .run(WindowSet::lookup)
                        .cast()
                        .is_some_and(|s| s.picker_open())
                }),
                cast_airplay_beside_cast: Rc::new(move || {
                    owner
                        .run(WindowSet::lookup)
                        .cast()
                        .is_some_and(|s| s.airplay_beside_cast())
                }),
                cast_airplay_in_use: Rc::new(move || {
                    owner
                        .run(WindowSet::lookup)
                        .cast()
                        .is_some_and(|s| s.airplay_in_use())
                }),
                cast_is_remote: Rc::new(move || crate::root::cast::is_remote(owner)),
                chooser_is_more: Rc::new(move || {
                    crate::playback::picker::is_for(
                        Control::More,
                        owner
                            .run(WindowSet::lookup)
                            .chooser()
                            .and_then(|store| store.open_kind()),
                    )
                }),
                chooser_is_cast: Rc::new(move || {
                    owner
                        .run(WindowSet::lookup)
                        .chooser()
                        .and_then(|s| s.open_kind())
                        == Some(crate::wiring::navigation::ChooserKind::Cast)
                }),
                recording_active: Rc::new(move || {
                    owner
                        .run(WindowSet::lookup)
                        .recordings()
                        .is_some_and(|s| s.recording_active())
                }),
                multiview_disabled_reason: Rc::new(
                    move || match crate::playback::multiview::offer(owner) {
                        MultiviewOffer::Disabled(why) => Some(why),
                        _ => None,
                    },
                ),
                is_muted: Rc::new(move || crate::root::media::is_muted(owner)),
                volume_level: Rc::new(move || crate::root::media::volume_level(owner)),
                audible_volume: Rc::new(move || crate::root::media::audible_volume(owner)),
                set_volume: Rc::new(move |at| {
                    if let Some(s) = owner.run(WindowSet::lookup).media() {
                        s.set_volume(at);
                    }
                }),
                is_favorite: Rc::new(move || {
                    crate::root::player::playing(owner).is_some_and(|ch| {
                        owner
                            .run(WindowSet::lookup)
                            .shared()
                            .is_some_and(|s| s.favorites_contains(ch))
                    })
                }),
                play_again: Rc::new(move || coord.play_again()),
                on_demand_active: Rc::new(move || crate::playback::on_demand::active(owner)),
                on_demand_seekable: Rc::new(move || crate::playback::on_demand::seekable(owner)),
                on_demand_title: Rc::new(move || crate::playback::on_demand::title(owner)),
                playing_channel: Rc::new(move || crate::root::player::playing(owner)),
                pending_channel: Rc::new(move || {
                    crate::playback::browse_playback::pending_channel(owner)
                }),
                playback_kind: Rc::new(move || crate::root::player::playback(owner)),
                is_paused: Rc::new(move || crate::root::player::paused(owner)),
                video_size: Rc::new(move || {
                    crate::root::player::try_player(owner)
                        .and_then(|p| p.main().size.get().filter(|&(w, h)| w > 0 && h > 0))
                }),
                stream_fps: Rc::new(move || {
                    crate::root::player::try_player(owner)
                        .map_or(0.0, |p| p.main().format.with(|f| f.fps))
                }),
                seek_elapsed: Rc::new(move || crate::playback::seek::elapsed(owner)),
                seek_span: Rc::new(move || crate::playback::seek::span(owner)),
                seek_to: Rc::new(move |target, done| {
                    crate::playback::seek::to(owner, target, done)
                }),
                seek_timeline: Rc::new(move |forward| coord.seek_timeline(forward)),
                guide_data: Rc::new(move || crate::root::shared::guide_data(owner)),
                focus_now: Rc::new(move || crate::root::guide::focus_now(owner)),
                catalog: Rc::new(crate::wiring::runtime_owner::schedule),
                channel_number: Rc::new(move |ch| crate::guide::lists::number(owner, ch)),
                channel_name: Rc::new(crate::channel_name),
            },
        )
    })
}

pub(crate) fn shown(owner: Owner) -> bool {
    store(owner).is_some_and(PlayBarStore::shown)
}

pub(crate) fn holding_untracked(owner: Owner) -> bool {
    store(owner).is_some_and(PlayBarStore::holding_untracked)
}

pub(crate) fn hide(owner: Owner) {
    if let Some(s) = store(owner) {
        s.hide();
    }
}

#[derive(Clone, Copy)]
struct PlayBarCoord(Owner);

impl PlayBarCoord {
    fn command(self, cmd: PlayBarCommand) {
        if let Some(s) = store(self.0) {
            s.command(cmd);
        }
    }

    fn show(self, cmd: PlayBarCommand) {
        if crate::root::panels::shown_untracked(self.0) != iptv_presentation::panels::Shown::Hidden
        {
            crate::root::panels::command(self.0, crate::root::panels::PanelCommand::Hide);
        }
        self.command(cmd);
    }

    fn show_timeline(self) -> bool {
        matches!(
            crate::root::player::playback(self.0),
            Playback::CatchUp { .. }
        ) || crate::playback::on_demand::active(self.0)
    }

    fn focused(self, control: Control) -> bool {
        idiom() == Idiom::Tv
            && crate::root::chrome::keys_shown(self.0)
            && store(self.0).and_then(PlayBarStore::focus) == Some(control)
    }

    fn play_again(self) -> bool {
        crate::root::player::try_player(self.0).is_some_and(|player| {
            crate::playback::on_demand::active(self.0)
                && player.main().finished.get()
                && player.main().native_published()
        })
    }

    fn explains(self, control: Control) -> bool {
        control == Control::Multiview
            && !self.enabled(control)
            && matches!(
                crate::playback::multiview::offer(self.0),
                MultiviewOffer::Disabled(_)
            )
    }

    fn shown_control(self, control: Control) -> bool {
        self.enabled(control) || self.explains(control)
    }

    fn enabled(self, control: Control) -> bool {
        use iptv_core::cast::Command;
        let ui = self.0;
        match control {
            Control::PreviousChannel | Control::NextChannel => {
                pointer_available() && crate::root::panels::touch_zap_live(ui)
            }
            Control::Rewind | Control::Forward | Control::Timeline => {
                matches!(crate::root::player::playback(ui), Playback::CatchUp { .. })
                    || crate::playback::on_demand::seekable(ui)
            }
            Control::Record => {
                crate::root::panels::enabled(ui, iptv_presentation::panels::Control::Record)
            }
            Control::Favorite | Control::Details => crate::root::player::playing(ui).is_some(),
            Control::Tracks => {
                !crate::root::cast::is_remote(ui)
                    && crate::root::player::try_player(ui)
                        .is_some_and(|p| p.main().source.with(Option::is_some))
            }
            Control::Multiview => {
                !crate::root::cast::is_remote(ui)
                    && crate::playback::multiview::availability(ui).available()
            }
            Control::Cast => {
                ui.run(WindowSet::lookup)
                    .cast()
                    .is_some_and(|s| s.available())
                    && crate::wiring::runtime_owner::runtime().network_cast_available()
            }
            Control::AirPlay => ui
                .run(WindowSet::lookup)
                .cast()
                .is_some_and(|s| s.airplay_offered()),
            Control::Pip => {
                !crate::root::cast::is_remote(ui) && crate::playback::pip::can_enter(ui)
            }
            Control::NewWindow => {
                DESKTOP
                    && idiom() == Idiom::Desktop
                    && crate::playback::player_windows::can_open_window(ui)
            }
            Control::PlayPause => {
                let command = if crate::root::cast::paused(ui) {
                    Command::Play
                } else {
                    Command::Pause
                };
                ui.run(WindowSet::lookup)
                    .cast()
                    .is_none_or(|s| s.supports(command))
            }
            Control::Mute => {
                let command = Command::ToggleMute;
                ui.run(WindowSet::lookup)
                    .cast()
                    .is_none_or(|s| s.supports(command))
            }
            Control::Volume => {
                desktop_controls() && {
                    let command = Command::Volume(0);
                    ui.run(WindowSet::lookup)
                        .cast()
                        .is_none_or(|s| s.supports(command))
                }
            }
            Control::Fullscreen => desktop_controls(),
            Control::Listen => {
                crate::wiring::listen::choice(ui) && !crate::wiring::listen::heard(ui)
            }
            _ => true,
        }
    }

    fn layout(self) -> Layout {
        let width = store(self.0)
            .and_then(PlayBarStore::size)
            .map_or_else(|| crate::kit::viewport::size().width.0, |s| s.width.0);
        self.layout_for_width(width)
    }

    fn layout_for_width(self, width: f32) -> Layout {
        use Control::*;
        let available = width - 2.0 * (bar_margin() + panel_padding());
        let offered: Vec<_> = order::GROUPS
            .iter()
            .flat_map(|group| group.iter().copied())
            .filter(|c| match c {
                Pip => crate::playback::pip::supported(self.0) && self.enabled(Pip),
                Record => self.enabled(Record),
                More => false,
                _ => self.shown_control(*c),
            })
            .collect();
        let input = match idiom() {
            Idiom::Tv => Input::Dpad,
            Idiom::Desktop => Input::Pointer,
            _ => Input::Touch,
        };
        let priority = order::ranking(
            input,
            crate::wiring::capabilities::record_now() == RecordNow::Secondary,
            crate::root::cast::is_remote(self.0),
        );
        order::arrange(&offered, &priority, measures(), available)
    }

    fn seek_timeline(self, forward: bool) {
        if self.enabled(Control::Timeline) {
            let step = crate::playback::seek::steps().timebar;
            crate::playback::seek::step(self.0, if forward { step } else { -step });
            self.command(PlayBarCommand::Used);
        }
    }

    fn program(self) -> (usize, iptv_core::guide::Program) {
        crate::root::shared::guide_data(self.0);
        let schedule = crate::wiring::runtime_owner::schedule();
        if crate::root::player::playback(self.0) == Playback::Live
            && let Some(channel) = crate::playback::browse_playback::pending_channel(self.0)
        {
            return (
                channel,
                schedule.program_at(channel, crate::root::guide::focus_now(self.0)),
            );
        }
        let channel = crate::root::player::playing(self.0).unwrap_or(0);
        let minute = match crate::root::player::playback(self.0) {
            Playback::Live => crate::root::guide::focus_now(self.0),
            Playback::CatchUp { start, .. } => start,
        };
        (channel, schedule.program_at(channel, minute))
    }

    fn details(self) {
        let (channel, p) = untracked(|| self.program());
        {
            let origin = Origin {
                channel,
                program_start: p.start,
            };
            if let Some(s) = self.0.run(WindowSet::lookup).recordings() {
                s.remember(origin);
            }
        };
        {
            let origin = Origin {
                channel,
                program_start: p.start,
            };
            if let Some(s) = self.0.run(WindowSet::lookup).menu() {
                s.open_description(origin);
            }
        };
    }
}

pub(crate) fn shows(owner: Owner) -> bool {
    crate::root::chrome::mode(owner) == ViewMode::Fullscreen
        && (idiom() == Idiom::Tv || !crate::root::chrome::keys_shown(owner))
        && shown(owner)
        && !crate::playback::multiview::is_open(owner)
        && available()
        && (crate::kit::viewport::size().height.0 - safe_area().top.0 - safe_area().bottom.0
            >= 400.0
            || !(crate::root::chooser::is_any_open(owner)
                || crate::root::menu::is_description_open(owner)))
}

pub(crate) fn bind(owner: Owner) {
    let coord = PlayBarCoord(owner);
    effect(move || {
        let away = crate::root::chrome::mode(owner) != ViewMode::Fullscreen
            || (idiom() != Idiom::Tv && crate::root::chrome::keys_shown(owner));
        if away && store(owner).is_some_and(PlayBarStore::shown_untracked) {
            hide(owner);
        }
    });
    effect(move || {
        let reader = crate::wiring::device::assistive();
        untracked(|| coord.command(PlayBarCommand::ScreenReader(reader)));
    });
    effect(move || {
        let idle = iptv_presentation::play_bar::HIDE_AFTER_MS
            .max(crate::wiring::device::recommended().controls_ms);
        untracked(|| coord.command(PlayBarCommand::SetIdleMs(idle)));
    });
    let popup = computed(move || {
        crate::root::chooser::is_any_open(owner)
            || crate::root::menu::is_description_open(owner)
            || owner
                .run(WindowSet::lookup)
                .cast()
                .is_some_and(|s| s.picker_open())
    });
    effect(move || {
        let open = popup.get();
        untracked(|| coord.command(PlayBarCommand::Hold(open)));
    });
}

pub(crate) fn height(owner: Owner) -> f32 {
    if let Some(size) = store(owner).and_then(PlayBarStore::size) {
        return size.height.0;
    }
    estimated_height(PlayBarCoord(owner).show_timeline())
}

pub(crate) fn pointer_moved(owner: Owner) {
    if !pointer_available() {
        return;
    }
    PlayBarCoord(owner).show(PlayBarCommand::PointerMoved);
}

pub(crate) fn tapped(owner: Owner) {
    PlayBarCoord(owner).show(PlayBarCommand::Tapped);
}

pub(crate) fn remote(owner: Owner) {
    PlayBarCoord(owner).show(PlayBarCommand::Remote);
}

pub(crate) fn keep_until(owner: Owner, at: u64) {
    PlayBarCoord(owner).command(PlayBarCommand::KeepUntil(at));
}

pub(crate) fn release_hold(owner: Owner) {
    PlayBarCoord(owner).command(PlayBarCommand::ReleaseHold);
}

pub(crate) fn used(owner: Owner) {
    PlayBarCoord(owner).command(PlayBarCommand::Used);
}

pub(crate) fn hover(owner: Owner, over: bool) {
    PlayBarCoord(owner).command(PlayBarCommand::Hover(over));
}

pub(crate) fn captures(owner: Owner) -> bool {
    idiom() == Idiom::Tv && shows(owner)
}

pub(crate) fn overflow(owner: Owner, width: f32) -> Vec<Control> {
    PlayBarCoord(owner).layout_for_width(width).more
}

pub(crate) fn label(owner: Owner, c: Control) -> &'static str {
    match c {
        Control::Record
            if owner
                .run(WindowSet::lookup)
                .recordings()
                .is_some_and(|s| s.recording_active()) =>
        {
            tr("Stop recording")
        }
        Control::Multiview if crate::playback::multiview::detour(owner) => tr("Back to multiview"),
        Control::PlayPause if PlayBarCoord(owner).play_again() => tr("Play again"),
        _ => control_label_tr(c),
    }
}

pub(crate) fn activate(owner: Owner, control: Control, target_window: Option<WindowRef>) {
    let coord = PlayBarCoord(owner);
    coord.command(PlayBarCommand::Used);
    if !coord.enabled(control) {
        if coord.explains(control)
            && let Some(reason) =
                untracked(|| crate::playback::multiview::availability(owner)).reason()
        {
            crate::kit::toast::notify(crate::wiring::capabilities::reason(reason));
        }
        return;
    }
    log::info!("iptv play bar: {}", control_label(control));
    use crate::wiring::navigation::close_chooser;
    if matches!(
        control,
        Control::More
            | Control::Tracks
            | Control::Details
            | Control::Picture
            | Control::Channels
            | Control::Pip
            | Control::Multiview
            | Control::Guide
            | Control::Search
            | Control::Volume
    ) {
        if owner
            .run(WindowSet::lookup)
            .menu()
            .is_some_and(|s| s.is_description_open_untracked())
        {
            crate::wiring::navigation::close_menu(owner);
            if control == Control::Details {
                return;
            }
        }
        if let Some(kind) = owner
            .run(WindowSet::lookup)
            .chooser()
            .and_then(|s| s.open_kind_untracked())
        {
            close_chooser(owner);
            if matches!(control, Control::More | Control::Picture | Control::Tracks)
                && crate::playback::picker::is_for(control, Some(kind))
            {
                return;
            }
        }
    }
    match control {
        Control::Mute => crate::root::media::toggle_mute(owner),
        Control::More => crate::playback::picker::open_more(
            owner,
            coord
                .layout()
                .more
                .into_iter()
                .filter(|c| coord.shown_control(*c))
                .collect(),
            target_window,
        ),
        Control::Listen => crate::wiring::listen::listen(owner),
        Control::PreviousChannel => crate::root::panels::touch_zap_zap(
            owner,
            iptv_presentation::touch_zap::Direction::Previous,
        ),
        Control::NextChannel => {
            crate::root::panels::touch_zap_zap(owner, iptv_presentation::touch_zap::Direction::Next)
        }
        Control::Rewind | Control::Forward => {
            let steps = crate::playback::seek::steps();
            crate::playback::seek::step(
                owner,
                if control == Control::Forward {
                    steps.forward
                } else {
                    -steps.rewind
                },
            );
        }
        Control::PlayPause => crate::playback::player::toggle_pause(owner),
        Control::Record => {
            if let Some(s) = owner.run(WindowSet::lookup).recordings() {
                s.toggle_current();
            }
        }
        Control::Favorite => {
            if let Some(ch) = crate::root::player::playing_untracked(owner) {
                crate::guide::favorites::toggle(owner, ch);
            }
        }
        Control::Tracks | Control::Volume | Control::Picture => {
            if let Some(picker) = crate::playback::picker::Picker::of(owner) {
                picker.open(control);
            }
        }
        Control::Details => coord.details(),
        Control::Channels => {
            crate::root::channels_list::open(owner, ListMode::Overlay);
            hide(owner);
        }
        Control::Multiview => {
            hide(owner);
            crate::playback::multiview::open(owner);
        }
        Control::Cast => {
            if let Some(s) = owner.run(WindowSet::lookup).cast() {
                s.open();
            }
        }
        Control::AirPlay => {
            if crate::wiring::runtime_owner::runtime()
                .native_cast_view()
                .is_none()
            {
                if let Some(s) = owner.run(WindowSet::lookup).cast() {
                    s.select_airplay();
                };
            } else {
                if let Some(s) = owner.run(WindowSet::lookup).cast() {
                    s.bump_airplay_menu();
                };
            }
        }
        Control::Pip => {
            hide(owner);
            crate::playback::pip::enter(owner);
        }
        Control::NewWindow => crate::playback::player_windows::open_window(owner),
        Control::Guide => crate::playback::player_keys::press_quick(owner, QuickAction::Guide),
        Control::Search => crate::root::search::open(owner),
        Control::Fullscreen => {
            let Some(window) = target_window else {
                return;
            };
            let full = window
                .state()
                .is_some_and(|s| s.mode == nsh_core::desktop::WindowMode::FullScreen);
            window.set_mode(if full {
                nsh_core::desktop::WindowMode::Normal
            } else {
                nsh_core::desktop::WindowMode::FullScreen
            });
        }
        Control::Timeline => {
            if crate::playback::seek::pending(owner) {
                crate::playback::seek::commit_now(owner);
            }
            coord.command(PlayBarCommand::FocusControl(Control::PlayPause));
        }
    }
    coord.command(PlayBarCommand::Used);
}

pub(crate) fn key(owner: Owner, key: RemoteKey, action: Action, repeat: bool) -> bool {
    if !captures(owner) {
        return false;
    }
    let coord = PlayBarCoord(owner);
    let direction = match key {
        RemoteKey::Left => Some(Action::MoveLeft),
        RemoteKey::Right => Some(Action::MoveRight),
        RemoteKey::Up => Some(Action::MoveUp),
        RemoteKey::Down => Some(Action::MoveDown),
        _ => None,
    };
    let action = direction.unwrap_or(action);
    if repeat
        && matches!(
            action,
            Action::Select | Action::ShowPanels | Action::ShowControls
        )
    {
        coord.command(PlayBarCommand::Used);
        return true;
    }
    match action {
        Action::MoveLeft | Action::MoveRight => {
            let forward = action == Action::MoveRight;
            if coord.focused(Control::Timeline) && coord.enabled(Control::Timeline) {
                coord.seek_timeline(forward);
            } else {
                let enabled = coord
                    .layout()
                    .row
                    .into_iter()
                    .filter(|c| coord.shown_control(*c))
                    .collect::<Vec<_>>();
                coord.command(PlayBarCommand::MoveFocus {
                    delta: if forward { 1 } else { -1 },
                    enabled,
                });
            }
        }
        Action::MoveDown => {
            if coord.enabled(Control::Timeline) {
                coord.command(PlayBarCommand::FocusControl(Control::Timeline));
            } else {
                coord.command(PlayBarCommand::Used);
            }
        }
        Action::MoveUp => {
            coord.command(PlayBarCommand::FocusControl(Control::PlayPause));
        }
        Action::Select | Action::ShowPanels => {
            if let Some(control) = store(owner).and_then(PlayBarStore::focus_untracked) {
                activate(owner, control, None);
            }
        }
        Action::ShowControls if key == RemoteKey::Menu => hide(owner),
        Action::ShowControls => remote(owner),
        _ => return false,
    }
    true
}
