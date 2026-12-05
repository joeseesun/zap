//! Frame-rate matching for live TV (Android TV): feeds the portable policy
//! (`iptv_presentation::rate_match::Matcher`) what the app knows, and
//! carries out what it decides.
//!
//! In: whether it is enabled (offered on this device and switched on; a
//! stored `true` where the row is hidden does nothing), the display the
//! window is on and the host's answers to requests (`tv.device`,
//! `wiring::device`), the main player's source and its picture's height,
//! where it is shown and what is over it, the `pacing` windows of surface
//! 0's player (`Stream::pacing`), Back, and the answer to the trial prompt.
//!
//! Out: the `displayMode` request on `tv.device`, the notice before a
//! switch, the trial prompt ("Keep this picture mode?", an overlay of its
//! own: [`Overlay::KeepPictureMode`](crate::kit::overlay::Overlay)), a log
//! line per step for "Send logs", and the remembered modes in a file of
//! their own (`display_modes` in the data directory, never in the settings
//! or a backup), written only for a display that may keep them.

use std::time::Duration;

use iptv_player_mpv::{Connection, DisplayHdr, DisplayModeProps, MatchPreference, ModeState};
use iptv_presentation::rate_match::{
    Ack, Answer, Display, Hdr, Matcher, Memory, Mode, NOTICE_MS, Note, Pacing, Preference, Prompt,
    Scene, Source, TRIAL_MS,
};
use iptv_presentation::settings::screen::Offer;
use iptv_settings::{Target, keys};
use nsh_core::platform::Lifecycle;
use nsh_core::prelude::*;

use crate::kit::i18n::{tr, trf};
use crate::kit::overlay::Overlay;
use crate::{Playback, PlaybackUi, SharedUi, Ui, ViewMode};

/// The policy and what the views read of it: a handle of the main
/// window's playback (`PlaybackUi::rate_match`).
#[derive(Clone, Copy)]
pub(crate) struct RateMatch {
    /// The policy. Taken only inside [`update`], never across a signal
    /// write (which can run effects that update it again).
    matcher: Stored<Matcher>,
    /// The deadline a timer is set for, so each is set once.
    armed: Stored<Option<u64>>,
    /// The main window's owner: timers set from an effect outlive its next
    /// run.
    owner: Stored<Option<Owner>>,
    notice: Signal<bool>,
    prompt: Signal<Option<Prompt>>,
    /// The prompt's focus: 0 Revert, 1 Keep.
    focus: Signal<usize>,
    /// Bumped each second while the prompt counts down.
    second: Signal<u64>,
}

impl RateMatch {
    pub(crate) fn new() -> Self {
        Self {
            matcher: stored(Matcher::new()),
            armed: stored(None),
            owner: stored(None),
            notice: signal(false),
            prompt: signal(None),
            focus: signal(0),
            second: signal(0),
        }
    }
}

/// The file the remembered modes live in.
const FILE: &str = "display_modes";

/// Whether matching is enabled: offered on this device (an Android TV's
/// Advanced page) and switched on. A stored value elsewhere does nothing.
fn enabled(app: SharedUi) -> bool {
    let on = crate::wiring::settings_wiring::read(app).bool(keys::AFR, &Target::Global);
    on && crate::wiring::settings_offer::offer(crate::wiring::device::current(), keys::AFR.as_str())
        != Offer::Hidden
}

/// The display as the policy reads it.
fn display(display: &iptv_player_mpv::Display) -> Display {
    let mode = |m: &iptv_player_mpv::DisplayMode| Mode {
        id: m.id,
        width: m.width,
        height: m.height,
        hz: m.hz,
        hdr: m.hdr.as_ref().map(|types| {
            types
                .iter()
                .map(|t| match t {
                    DisplayHdr::DolbyVision => Hdr::DolbyVision,
                    DisplayHdr::Hdr10 => Hdr::Hdr10,
                    DisplayHdr::Hlg => Hdr::Hlg,
                    DisplayHdr::Hdr10Plus => Hdr::Hdr10Plus,
                })
                .collect()
        }),
    };
    Display {
        identity: display.identity.clone(),
        connection: match display.connection {
            Connection::Direct => iptv_presentation::rate_match::Connection::Direct,
            Connection::Indirect => iptv_presentation::rate_match::Connection::Indirect,
            Connection::Unknown => iptv_presentation::rate_match::Connection::Unknown,
        },
        active: mode(&display.active),
        modes: display.modes.iter().map(mode).collect(),
        preference: match display.preference {
            MatchPreference::Never => Preference::Never,
            MatchPreference::Seamless => Preference::Seamless,
            MatchPreference::Always => Preference::Always,
            MatchPreference::Unknown => Preference::Unknown,
            MatchPreference::Unsupported => Preference::Unsupported,
        },
    }
}

/// The main player's source (reactive): its token, its channel, whether
/// it is live TV (not catch-up, a recording or on-demand) and its
/// picture's height.
fn source(playback: PlaybackUi) -> Option<Source> {
    let stream = playback.player.main();
    if stream.source.with(Option::is_none) {
        return None;
    }
    let live = stream.live.get()
        && playback.playback.get() == Playback::Live
        && playback.player.recorded.with(Option::is_none)
        && playback.player.vod.with(Option::is_none);
    let token = stream.token.get();
    Some(Source {
        token,
        channel: stream.key.get().unwrap_or_else(|| format!("#{token}")),
        live,
        height: stream
            .size
            .get()
            .map(|(_, height)| height)
            .filter(|h| *h > 0),
    })
}

/// How long panels that ask for an answer stay, as the system's
/// accessibility settings recommend (as the exit confirmation does).
fn stretched(at_least: u64) -> u64 {
    let recommended = crate::wiring::device::recommended();
    at_least
        .max(recommended.controls_ms)
        .max(recommended.text_ms)
}

/// Changes the policy at the app's clock, then carries out what it decided.
fn update(app: SharedUi, rm: RateMatch, change: impl FnOnce(&mut Matcher, u64)) {
    let now = app.now_ms();
    let (notes, request, memory, lasting, notice, prompt) = rm.matcher.with(|m| {
        let before = m.memory().clone();
        change(m, now);
        let notes = m.take_notes();
        let memory = m.memory();
        (
            notes,
            m.request(),
            (*memory != before).then(|| memory.clone()),
            m.lasting(),
            m.notice(),
            m.prompt(),
        )
    });
    for note in &notes {
        log(note);
    }
    crate::wiring::device::request_display_mode(DisplayModeProps {
        mode_id: request.mode,
        request: request.serial,
    });
    if let Some(memory) = memory {
        store(&memory, lasting);
    }
    if notice != rm.notice.get_untracked() {
        rm.notice.set(notice);
    }
    let opened = prompt.is_some() && rm.prompt.with_untracked(Option::is_none);
    if prompt != rm.prompt.get_untracked() {
        rm.prompt.set(prompt);
    }
    if let Some(prompt) = prompt.filter(|_| opened) {
        rm.focus.set(0);
        announce_for_accessibility(tr("Keep this picture mode? Back reverts."));
        count_down(rm, prompt.ends_at);
    }
    arm(app, rm);
}

/// One line for "Send logs".
fn log(note: &Note) {
    match note {
        Note::Requested {
            mode,
            hz,
            near,
            trial,
        } => log::info!(
            "iptv rate match: request mode {mode} ({hz:.3} Hz) near={near} trial={trial}"
        ),
        Note::Rechecked { mode } => {
            log::info!("iptv rate match: mode {mode} not active yet, looking again")
        }
        Note::Confirmed { mode } => log::info!("iptv rate match: mode {mode} active"),
        Note::Kept { mode } => log::info!("iptv rate match: mode {mode} kept"),
        Note::Reverting { to, why } => {
            log::info!("iptv rate match: reverting to mode {to} ({why:?})")
        }
        Note::Released => log::info!("iptv rate match: released"),
        Note::Failed { why } => log::info!("iptv rate match: failed ({why:?})"),
        Note::Canceled => log::info!("iptv rate match: canceled for this channel"),
        Note::SelfCheck { outcome, measured } => {
            log::info!("iptv rate match: self-check {outcome:?} at {measured:.2} frames/s");
        }
        Note::Forgot => log::info!("iptv rate match: remembered modes forgotten"),
    }
}

/// Keeps the remembered modes for a display that may keep them; forgotten
/// ones (another setup, the setting turned off) leave no file behind.
fn store(memory: &Memory, lasting: bool) {
    let path = crate::wiring::data::data_dir().join(FILE);
    let result = if memory.is_empty() {
        match std::fs::remove_file(&path) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            other => other,
        }
    } else if let Some(text) = memory.encode().filter(|_| lasting) {
        std::fs::write(&path, text)
    } else {
        Ok(())
    };
    if let Err(error) = result {
        log::warn!("iptv rate match: modes not stored ({:?})", error.kind());
    }
}

fn load() -> Option<Memory> {
    let path = crate::wiring::data::data_dir().join(FILE);
    Memory::decode(&std::fs::read_to_string(path).ok()?)
}

/// One timer for the policy's next deadline. One that fires early sets
/// itself again; one whose deadline moved does nothing.
fn arm(app: SharedUi, rm: RateMatch) {
    let Some(at) = rm.matcher.with(|m| m.deadline()) else {
        return;
    };
    if rm.armed.get() == Some(at) {
        return;
    }
    rm.armed.replace(Some(at));
    let wait = at.saturating_sub(app.now_ms());
    run_owned(rm, move || {
        drop(set_timeout(Duration::from_millis(wait), move || {
            if rm.armed.get() != Some(at) {
                return;
            }
            rm.armed.replace(None);
            if app.now_ms() >= at {
                update(app, rm, |m, now| m.tick(now));
            } else {
                arm(app, rm);
            }
        }));
    });
}

/// Runs `set` under the main window's owner, so an effect's next run does
/// not cancel the timer it sets.
fn run_owned(rm: RateMatch, set: impl FnOnce()) {
    match rm.owner.get() {
        Some(owner) => owner.run(set),
        None => set(),
    }
}

/// Moves the countdown of the prompt that ends at `ends_at` on each second.
fn count_down(rm: RateMatch, ends_at: u64) {
    run_owned(rm, move || {
        drop(set_timeout(Duration::from_secs(1), move || {
            if rm
                .prompt
                .with_untracked(|p| p.is_some_and(|p| p.ends_at == ends_at))
            {
                rm.second.update(|s| *s += 1);
                count_down(rm, ends_at);
            }
        }));
    });
}

/// Starts the policy and feeds it. Mount once, with the main window.
pub(crate) fn bind(ui: Ui) {
    let (app, playback, rm) = (ui.app, ui.playback, ui.playback.rate_match);
    rm.matcher.replace(Matcher::new());
    rm.owner.replace(Some(ui.owner));
    if let Some(memory) = load() {
        rm.matcher.with(|m| m.restore(memory));
    }
    effect(move || {
        let (prompt, notice) = (stretched(TRIAL_MS), stretched(NOTICE_MS));
        rm.matcher.with(|m| {
            m.set_prompt_ms(prompt);
            m.set_notice_ms(notice);
        });
    });
    effect(move || {
        let on = enabled(app);
        untracked(|| update(app, rm, |m, now| m.set_enabled(on, now)));
    });
    effect(move || {
        let facts = crate::wiring::device::display().map(|d| display(&d));
        untracked(|| update(app, rm, |m, now| m.set_display(facts, now)));
    });
    effect(move || {
        let source = source(playback);
        untracked(|| update(app, rm, |m, now| m.set_source(source, now)));
    });
    // Where the main player is shown and what is over it.
    effect(move || {
        let mode = ui.chrome.mode.get();
        let top = ui.top_overlay();
        let panels = matches!(
            crate::root::panels::shown(ui.owner),
            iptv_presentation::panels::Shown::Card | iptv_presentation::panels::Shown::Controls
        );
        let scene = Scene {
            // The guide's preview is no full screen; the translucent guide
            // over full-screen video is, with the guide in focus.
            full_screen: mode != ViewMode::Guide && !crate::playback::pip::fills_app(playback),
            // A tile watched full screen is still multiview.
            multiview: crate::playback::multiview::session(playback),
            // The guide, a screen or popup, the play bar or the player's
            // cards have the keys; the banner and the info card do not.
            focused_overlay: mode == ViewMode::Overlay
                || top.is_some_and(|o| o != Overlay::KeepPictureMode)
                || panels
                || crate::playback::play_bar::shows(ui)
                || ui.chrome.exit_deadline.with(Option::is_some),
            foreground: lifecycle() != Lifecycle::Background,
        };
        untracked(|| update(app, rm, |m, now| m.set_scene(scene, now)));
    });
    effect(move || {
        let Some(report) = crate::wiring::device::mode_report() else {
            return;
        };
        let ack = match report.state {
            ModeState::Applied => Ack::Applied,
            ModeState::Pending => Ack::Pending,
            ModeState::Rejected => Ack::Rejected,
        };
        untracked(|| {
            update(app, rm, |m, now| {
                m.acknowledged(report.request, ack, report.active, now)
            })
        });
    });
}

/// Surface `surface`'s player reported a `pacing` window: each one the
/// main player accepts reaches the policy once, as the host sent it (the
/// policy checks the token again).
pub(crate) fn pacing(app: SharedUi, playback: PlaybackUi, window: &iptv_player_mpv::Pacing) {
    let pacing = Pacing {
        token: window.token,
        measured: window.measured,
        hdr: match window.hdr {
            iptv_player_mpv::Hdr::Sdr => Hdr::Sdr,
            iptv_player_mpv::Hdr::Hdr10 => Hdr::Hdr10,
            iptv_player_mpv::Hdr::Hlg => Hdr::Hlg,
            iptv_player_mpv::Hdr::DolbyVision => Hdr::DolbyVision,
            iptv_player_mpv::Hdr::Unknown => Hdr::Unknown,
        },
        speed: window.speed,
        clean: window.clean,
        rendered: window.rendered,
        presented: window.presented,
    };
    update(app, playback.rate_match, |m, now| m.pacing(pacing, now));
}

/// Back in full-screen playback with nothing open over it: cancels the
/// notice, or reverts a switch made less than 10 s ago. `true` when used.
pub(crate) fn back(app: SharedUi, playback: PlaybackUi) -> bool {
    let mut used = false;
    update(app, playback.rate_match, |m, now| used = m.back(now));
    used
}

/// The trial prompt is open (reactive).
pub(crate) fn prompt_open(playback: PlaybackUi) -> bool {
    playback.rate_match.prompt.with(Option::is_some)
}

/// A key while the prompt is the top overlay. Focus starts on Revert;
/// Keep takes a move and OK; Back reverts.
pub(crate) fn key(app: SharedUi, playback: PlaybackUi, action: iptv_nav::Action) {
    use iptv_nav::Action;
    let rm = playback.rate_match;
    match action {
        Action::MoveLeft | Action::MoveUp => rm.focus.set(0),
        Action::MoveRight | Action::MoveDown => rm.focus.set(1),
        Action::Select if rm.focus.get_untracked() == 1 => answer(app, rm, Answer::Keep),
        Action::Select | Action::Back => answer(app, rm, Answer::Revert),
        _ => {}
    }
}

/// Back with the prompt on top: Revert.
pub(crate) fn back_from_prompt(app: SharedUi, playback: PlaybackUi) {
    answer(app, playback.rate_match, Answer::Revert);
}

/// The viewer's answer to the prompt on screen: bound to its request, so
/// it answers nothing once another prompt replaced it.
fn answer(app: SharedUi, rm: RateMatch, answer: Answer) {
    answer_to(
        app,
        rm,
        rm.prompt.with_untracked(|p| p.map(|p| p.serial)),
        answer,
    );
}

/// `answer` to the prompt of request `serial` (`None`: no prompt).
fn answer_to(app: SharedUi, rm: RateMatch, serial: Option<u64>, answer: Answer) {
    let Some(serial) = serial else {
        return;
    };
    update(app, rm, |m, now| m.answer(serial, answer, now));
}

/// The notice before a switch, and the trial prompt over everything on the
/// video but the question before leaving.
pub(crate) fn layer(ui: Ui) -> impl IntoElement {
    use crate::kit::scale::Scale;
    use crate::kit::ui_kit;
    let (app, rm) = (ui.app, ui.playback.rate_match);
    let notice = move || {
        rm.notice.get().then(|| {
            tr("The picture goes black briefly to match the frame rate. Back cancels.").to_owned()
        })
    };
    let size = Scale::new();
    // A screen reader's focus follows the prompt's: on Revert when it
    // opens, then on the button a move picks (the keys move the app's own
    // focus, which a screen reader does not see by itself).
    let buttons = [element_ref(), element_ref()];
    effect(move || {
        let open = rm.prompt.with(Option::is_some);
        let focus = rm.focus.get();
        if open && let Some(&button) = buttons.get(focus) {
            // After the frame that mounts the prompt: an unmounted button
            // takes no focus.
            drop(request_animation_frame(move |_| {
                button.set_accessibility_focus()
            }));
        }
    });
    let seconds = move || {
        rm.second.get();
        let ends = rm.prompt.with(|p| p.map_or(0, |p| p.ends_at));
        ends.saturating_sub(app.now_ms()).div_ceil(1000)
    };
    let mode = move || {
        rm.prompt.with(|p| {
            p.map_or_else(String::new, |p| {
                let hz = iptv_presentation::i18n::decimal(crate::kit::i18n::language(), p.hz, 3);
                trf(
                    "{lines}p, {hz} Hz. Going back in {seconds} s.",
                    &[
                        ("lines", p.lines.into()),
                        ("hz", (&hz).into()),
                        ("seconds", seconds().into()),
                    ],
                )
            })
        })
    };
    view()
        .absolute()
        .inset_0()
        .pointer_events(PointerEvents::BoxNone)
        .child(crate::kit::toast::line("rate-match-notice", notice))
        .child(when(
            move || rm.prompt.with(Option::is_some),
            move || {
                // The buttons answer the prompt they were made for: a
                // press arriving after it was replaced answers nothing.
                let serial = rm.prompt.with_untracked(|p| p.map(|p| p.serial));
                // Modal: a tap beside the card reaches nothing under it.
                view()
                    .absolute()
                    .inset_0()
                    .items_center()
                    .justify_center()
                    .child(
                        ui_kit::card(ui, size, 560.0)
                            .test_id("keep-picture-mode")
                            .child(ui_kit::question(size, tr("Keep this picture mode?")))
                            .child(ui_kit::body(size, mode))
                            .child(
                                view()
                                    .flex_row()
                                    .gap(move || size.px(12.0))
                                    .child(
                                        ui_kit::button(
                                            ui,
                                            size,
                                            tr("Revert"),
                                            move || rm.focus.get() == 0,
                                            move || answer_to(app, rm, serial, Answer::Revert),
                                        )
                                        .element_ref(&buttons[0]),
                                    )
                                    .child(
                                        ui_kit::button(
                                            ui,
                                            size,
                                            tr("Keep mode"),
                                            move || rm.focus.get() == 1,
                                            move || answer_to(app, rm, serial, Answer::Keep),
                                        )
                                        .element_ref(&buttons[1]),
                                    ),
                            ),
                    )
            },
        ))
}
