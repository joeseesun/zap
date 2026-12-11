//! Startup splash and the recovery screen for a store that failed to open.

use iptv_presentation::library_recovery::{
    Action as RecoveryAction, Cause as RecoveryCause, Effect, Recovery, Retry,
};
use nsh_core::prelude::Owner;

pub(crate) use crate::kit::ui_kit::APP_NAME;

/// Widest the splash's wordmark is drawn, in dp, on a phone, tablet or
/// desktop window of ordinary size: there it stays a mark in the middle of
/// the screen rather than filling it.
const SPLASH_MAX_WIDTH: f32 = 360.0;
/// Share of a narrow screen's width the wordmark takes (a phone, a small
/// window), where the cap above is not reached.
const SPLASH_WIDTH: f32 = 0.6;
/// Least share of the screen's width the wordmark takes, over the cap: a
/// large screen (1920 dp wide: 450 dp) draws it bigger, as its 360 dp would
/// look lost there. Below about 1540 dp this is under the cap and changes
/// nothing.
const SPLASH_MIN_WIDTH: f32 = 450.0 / 1920.0;
/// Share of a TV's width the wordmark takes (270 dp of an Android TV's
/// 960): seen from the couch the whole screen is in view, so a smaller
/// mark reads as large as the others. A share, so every TV resolution
/// draws it the same.
const SPLASH_TV_WIDTH: f32 = 270.0 / 960.0;

fn splash_aura_svg() -> nsh_core::element::ImageSrc {
    let (c1, c2, c3) = if crate::host::app_icon_crimson() {
        ("#E53528", "#991B1B", "#FF564A")
    } else {
        ("#FF832B", "#EA4A06", "#FBBF24")
    };
    let markup = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1200 720" preserveAspectRatio="xMidYMid slice">
  <defs>
    <radialGradient id="sp1" cx="50%" cy="44%" r="44%">
      <stop offset="0%" stop-color="{c1}" stop-opacity="0.24"/>
      <stop offset="48%" stop-color="{c2}" stop-opacity="0.10"/>
      <stop offset="100%" stop-color="#0B0A0D" stop-opacity="0"/>
    </radialGradient>
    <radialGradient id="sp2" cx="50%" cy="54%" r="62%">
      <stop offset="0%" stop-color="{c3}" stop-opacity="0.09"/>
      <stop offset="100%" stop-color="#0B0A0D" stop-opacity="0"/>
    </radialGradient>
  </defs>
  <rect width="1200" height="720" fill="#0B0A0D"/>
  <rect width="1200" height="720" fill="url(#sp1)"/>
  <rect width="1200" height="720" fill="url(#sp2)"/>
</svg>"##
    );
    nsh_core::element::ImageSrc::svg_markup(&markup)
}

/// Startup splash:
/// - `first_run_intro == true`: Rockshot-inspired 3-phase animated launch reveal
///   (aura + logo scale-in -> gentle lift with title/tagline & language strip -> fade-out).
/// - `first_run_intro == false`: instant static logo veil for fast daily launches (no forced hold).
/// - `test-support`: original SVG wordmark for deterministic snapshot tests.
pub(crate) fn splash(first_run_intro: bool) -> impl nsh_core::prelude::IntoElement {
    use iptv_core::capabilities::FormFactor;
    use nsh_core::platform::Idiom;
    use nsh_core::prelude::*;
    use std::time::Duration;

    if cfg!(feature = "test-support") {
        let tv = move || {
            idiom() == Idiom::Tv || crate::wiring::device::host().form_factor == FormFactor::Tv
        };
        let wordmark = || {
            svg(crate::host::splash_artwork())
                .accessible(true)
                .label(APP_NAME)
                .aspect_ratio(512.0 / 280.0)
        };
        return view()
            .test_id("startup-splash")
            .absolute()
            .inset_0()
            .items_center()
            .justify_center()
            .bg(crate::tint(
                crate::theme::Theme::default().background.window,
                0xff,
            ))
            .child(dynamic(move || {
                if tv() {
                    wordmark().w(percentage(SPLASH_TV_WIDTH)).into_element()
                } else {
                    wordmark()
                        .w(percentage(SPLASH_WIDTH))
                        .max_w(px(SPLASH_MAX_WIDTH))
                        .min_w(percentage(SPLASH_MIN_WIDTH))
                        .into_element()
                }
            }))
            .into_element();
    }

    if !first_run_intro {
        let bg_color = if crate::host::light_mode() {
            rgb(0xF7F6F3)
        } else {
            rgb(0x0B0A0D)
        };
        return view()
            .test_id("startup-splash")
            .absolute()
            .inset_0()
            .items_center()
            .justify_center()
            .bg(bg_color)
            .child(
                image(crate::kit::content_image::zap_logo_128_src())
                    .accessible(true)
                    .label(APP_NAME)
                    .w(px(84.0))
                    .h(px(84.0))
                    .object_fit(ResizeMode::Contain),
            )
            .into_element();
    }

    // 0 = idle, 1 = logo visible, 2 = logo lifted + title/tagline visible, 3 = fading out
    let phase = signal(0u8);
    let _t1 = set_timeout(Duration::from_millis(60), move || phase.set(1));
    let _t2 = set_timeout(Duration::from_millis(340), move || phase.set(2));
    let _t3 = set_timeout(Duration::from_millis(980), move || phase.set(3));

    view()
        .test_id("startup-splash")
        .absolute()
        .inset_0()
        .items_center()
        .justify_center()
        .bg(rgb(0x0B0A0D))
        .transition_opacity()
        .duration(280.0)
        .opacity(move || if phase.get() >= 3 { 0.0_f32 } else { 1.0_f32 })
        .child(
            svg(splash_aura_svg())
                .absolute()
                .inset_0()
                .pointer_events(PointerEvents::None),
        )
        .child(
            view()
                .items_center()
                .gap(px(18.0))
                .transition_transform()
                .duration(420.0)
                .translate_y(move || px(if phase.get() >= 2 { -18.0 } else { 0.0 }))
                .child(
                    view()
                        .w(px(108.0))
                        .h(px(108.0))
                        .items_center()
                        .justify_center()
                        .transition_all()
                        .duration(420.0)
                        .scale(move || if phase.get() >= 1 { 1.0_f32 } else { 0.76_f32 })
                        .opacity(move || if phase.get() >= 1 { 1.0_f32 } else { 0.0_f32 })
                        .child(
                            image(crate::kit::content_image::zap_logo_128_src())
                                .accessible(true)
                                .label(APP_NAME)
                                .w(px(104.0))
                                .h(px(104.0))
                                .object_fit(ResizeMode::Contain),
                        ),
                )
                .child(
                    view()
                        .items_center()
                        .gap(px(8.0))
                        .transition_all()
                        .duration(380.0)
                        .translate_y(move || px(if phase.get() >= 2 { 0.0 } else { 12.0 }))
                        .opacity(move || if phase.get() >= 2 { 1.0_f32 } else { 0.0_f32 })
                        .child(
                            text(APP_NAME)
                                .font_family(crate::kit::fonts::EDITORIAL_SANS)
                                .font_weight(FontWeight::BOLD)
                                .text_size(px(28.0))
                                .text_color(rgb(crate::theme::LIST_TEXT)),
                        )
                        .child(
                            text(move || {
                                crate::kit::i18n::tr(
                                    "Global live TV & radio, understood in Chinese",
                                )
                            })
                            .font_family(crate::kit::fonts::EDITORIAL_SANS)
                            .text_size(px(14.5))
                            .text_color(crate::tint(0xFFFFFF, crate::theme::TEXT_SECONDARY_ALPHA)),
                        ),
                ),
        )
        .child(
            view()
                .absolute()
                .left(px(24.0))
                .right(px(24.0))
                .bottom(px(28.0))
                .items_center()
                .transition_opacity()
                .duration(420.0)
                .opacity(move || if phase.get() >= 2 { 0.65_f32 } else { 0.0_f32 })
                .child(
                    text("简体中文 · 繁體中文 · English · 日本語 · 한국어 · Français · Español")
                        .font_family(crate::kit::fonts::EDITORIAL_SANS)
                        .text_size(px(12.0))
                        .text_color(crate::tint(0xFFFFFF, 0x88)),
                ),
        )
        .into_element()
}

#[derive(Clone, PartialEq, Eq)]
pub(super) enum Cause {
    Corrupt,
    KeyUnavailable(&'static str),
    LinuxLibraryKey {
        message: &'static str,
        offer_file_key: bool,
    },
    Newer {
        found: u32,
        supported: u32,
    },
    RestartRequired(&'static str),
    Other(&'static str),
}

impl Cause {
    fn recovery_cause(&self) -> RecoveryCause {
        match self {
            Self::Corrupt => RecoveryCause::Corrupt,
            Self::KeyUnavailable(_) | Self::LinuxLibraryKey { .. } => RecoveryCause::KeyUnavailable,
            Self::Newer { .. } => RecoveryCause::NewerSchema,
            Self::RestartRequired(_) => RecoveryCause::RestartRequired,
            Self::Other(_) => RecoveryCause::Other,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Notice {
    Message(&'static str),
    Rejection(iptv_runtime::backup::error::Rejection),
}

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct StoreFailure {
    pub(super) path: Option<std::path::PathBuf>,
    pub(super) suppress_path_in_details: bool,
    pub(super) cause: Cause,
    pub(super) controls: Recovery,
    pub(super) notice: Option<Notice>,
}

fn can_restore_backup() -> bool {
    crate::host::HAS_WORKERS && crate::root::backup::pickers().open
}

pub(crate) fn set_restore_available(owner: Owner, available: bool) {
    if let Some(mut failure) = crate::root::chrome::store_startup_failure_untracked(owner) {
        failure.controls.set_restore_available(available);
        crate::root::chrome::apply(
            owner,
            crate::root::chrome::ChromeCommand::SetStoreStartupFailure(Some(failure)),
        );
    }
}

pub(crate) fn store_failed(
    ui: nsh_core::prelude::Owner,
    path: Option<std::path::PathBuf>,
    error: iptv_runtime::Error,
) {
    store_failed_in(ui, path, false, error);
}

fn store_failed_in(
    owner: Owner,
    path: Option<std::path::PathBuf>,
    suppress_path_in_details: bool,
    error: iptv_runtime::Error,
) {
    let diagnostic = || {
        error
            .unavailable_reason()
            .filter(|reason| iptv_presentation::i18n::is_cataloged(reason))
            .unwrap_or_else(|| crate::kit::i18n::key("The saved library could not be opened"))
    };
    let (cause, retryable) = if let Some((found, supported)) = error.newer_schema() {
        (Cause::Newer { found, supported }, false)
    } else if crate::host::HAS_WORKERS && path.is_some() && error.is_corrupt_database() {
        log::warn!("iptv storage initialization failed: {error:?}");
        (Cause::Corrupt, false)
    } else if error.reopen_reason().is_some() {
        log::warn!("iptv storage initialization failed: {error:?}");
        (Cause::RestartRequired(diagnostic()), false)
    } else if let Some((message, offer_file_key)) = error
        .unavailable_reason()
        .and_then(crate::host::library_key::recovery)
    {
        log::warn!("iptv storage initialization failed: {error:?}");
        (
            Cause::LinuxLibraryKey {
                message,
                offer_file_key,
            },
            true,
        )
    } else if error.is_credential_unavailable() {
        log::warn!("iptv storage initialization failed: {error:?}");
        let reason = error
            .unavailable_reason()
            .filter(|reason| iptv_presentation::i18n::is_cataloged(reason))
            .unwrap_or_else(|| {
                crate::kit::i18n::key(
                    "The saved library could not be unlocked with the key from the credential store.",
                )
            });
        (
            Cause::KeyUnavailable(reason),
            error.retryable_open() || error.is_not_database(),
        )
    } else {
        log::warn!("iptv storage initialization failed: {error:?}");
        (Cause::Other(diagnostic()), error.retryable_open())
    };
    let recovery_cause = cause.recovery_cause();
    let restore_available = can_restore_backup();
    let previous = crate::root::chrome::store_startup_failure_untracked(owner);
    let retrying = previous
        .as_ref()
        .map(|previous| previous.controls)
        .filter(|controls| {
            controls.cause() == recovery_cause && controls.retry() == Retry::Checking
        });
    let mut controls = if let Some(mut controls) = retrying {
        controls.failed(if retryable {
            Retry::Failed
        } else {
            Retry::Unavailable
        });
        controls
    } else {
        Recovery::for_cause(
            recovery_cause,
            if retryable {
                Retry::Ready
            } else {
                Retry::Unavailable
            },
        )
    };
    controls.set_restore_available(restore_available);
    controls.set_file_key_available(matches!(
        cause,
        Cause::LinuxLibraryKey {
            offer_file_key: true,
            ..
        }
    ));
    let suppress_path_in_details = suppress_path_in_details || matches!(cause, Cause::Corrupt);
    crate::root::chrome::apply(
        owner,
        crate::root::chrome::ChromeCommand::SetStoreStartupFailure(Some(StoreFailure {
            path,
            suppress_path_in_details,
            cause,
            controls,
            notice: None,
        })),
    );
}

fn change_controls(owner: Owner, f: impl FnOnce(&mut Recovery) -> bool) -> bool {
    let Some(mut failure) = crate::root::chrome::store_startup_failure_untracked(owner) else {
        return false;
    };
    let changed = f(&mut failure.controls);
    crate::root::chrome::apply(
        owner,
        crate::root::chrome::ChromeCommand::SetStoreStartupFailure(Some(failure)),
    );
    changed
}

fn change_effect(owner: Owner, f: impl FnOnce(&mut Recovery) -> Effect) -> Effect {
    let Some(mut failure) = crate::root::chrome::store_startup_failure_untracked(owner) else {
        return Effect::None;
    };
    let effect = f(&mut failure.controls);
    if effect != Effect::None || failure.controls.confirming_start_fresh().is_some() {
        failure.notice = None;
    }
    crate::root::chrome::apply(
        owner,
        crate::root::chrome::ChromeCommand::SetStoreStartupFailure(Some(failure)),
    );
    effect
}

fn finish_work(owner: Owner, notice: Option<Notice>) {
    let Some(mut failure) = crate::root::chrome::store_startup_failure_untracked(owner) else {
        return;
    };
    failure.controls.finish_work();
    failure.notice = notice;
    crate::root::chrome::apply(
        owner,
        crate::root::chrome::ChromeCommand::SetStoreStartupFailure(Some(failure)),
    );
}

fn controls(owner: Owner) -> Option<Recovery> {
    crate::root::chrome::store_startup_failure(owner).map(|failure| failure.controls)
}

fn handle_recovery_store_error(
    ui_owner: Owner,
    owner: &std::rc::Rc<iptv_runtime::Runtime>,
    error: iptv_runtime::Error,
) {
    owner.start_recordings();
    let (path, suppress_path) = crate::root::chrome::store_startup_failure_untracked(ui_owner)
        .map_or((None, false), |failure| {
            (
                failure.path.clone(),
                failure.suppress_path_in_details || matches!(failure.cause, Cause::Corrupt),
            )
        });
    if error.is_credential_unavailable()
        || error.newer_schema().is_some()
        || error.reopen_reason().is_some()
    {
        store_failed_in(ui_owner, path, suppress_path, error);
    } else if error.is_library_not_corrupt() {
        store_failed_in(ui_owner, path, suppress_path, error);
        iptv_runtime::data::retry_startup(owner);
    } else {
        log::warn!("iptv recovery: library recovery failed: {error}");
        finish_work(
            ui_owner,
            Some(Notice::Message(crate::kit::i18n::key(
                "Could not move the damaged library aside",
            ))),
        );
    }
}

pub(crate) fn activate_action(owner: Owner, action: RecoveryAction) {
    let effect = change_effect(owner, |controls| controls.activate(action));
    run_effect(owner, effect);
}

pub(crate) fn cancel_fresh(owner: Owner) {
    change_controls(owner, Recovery::cancel_start_fresh);
}

pub(crate) fn confirm_fresh(owner: Owner) {
    let effect = change_effect(owner, Recovery::confirm_start_fresh);
    run_effect(owner, effect);
}

fn run_effect(ui_owner: Owner, effect: Effect) {
    match effect {
        Effect::None => {}
        Effect::Retry | Effect::UseFileKey => {
            let owner = crate::wiring::runtime_owner::runtime();
            let retry = iptv_runtime::data::retry_startup;
            if effect == Effect::Retry {
                retry(&owner);
                return;
            }
            crate::wiring::tasks::spawn_in_app(async move {
                let directory = owner.data_dir().to_owned();
                match crate::host::library_key::enable(directory.clone()).await {
                    Ok(()) => retry(&owner),
                    Err(error) => {
                        store_failed(ui_owner, Some(directory.join("iptv.sqlite")), error)
                    }
                }
            });
        }
        Effect::StartFresh => {
            crate::wiring::tasks::spawn_in_app(async move {
                let owner = crate::wiring::runtime_owner::runtime();
                match owner.recover_corrupt_start_fresh().await {
                    Ok(_) => iptv_runtime::data::retry_startup(&owner),
                    Err(error) => handle_recovery_store_error(ui_owner, &owner, error),
                }
            });
        }
        Effect::RestoreBackup => {
            crate::wiring::tasks::spawn_in_app(async move {
                let owner = crate::wiring::runtime_owner::runtime();
                let root = owner.data_dir().to_owned();
                let label = crate::kit::i18n::tr("Zap backup");
                let file =
                    match crate::host::backup_documents::select_import(root.clone(), label).await {
                        Ok(Some(file)) => file,
                        Ok(None) => {
                            finish_work(ui_owner, None);
                            return;
                        }
                        Err(error) => {
                            let reason = iptv_runtime::backup::report("choosing a backup", error);
                            finish_work(ui_owner, Some(Notice::Message(reason)));
                            return;
                        }
                    };
                let path = file.path.clone();
                // The restore renames the data directory, which Windows refuses
                // while the desktop log inside it is open.
                let diagnostics = crate::host::diagnostics::suspend_storage();
                let restored = owner
                    .recover_corrupt_restore_backup(path, diagnostics)
                    .await;
                drop(file);
                match restored {
                    Ok(_) => {
                        crate::wiring::settings_wiring::refresh(ui_owner);
                        iptv_runtime::data::retry_startup(&owner);
                    }
                    Err(iptv_runtime::backup::RecoveryRestoreError::Store(error)) => {
                        handle_recovery_store_error(ui_owner, &owner, error);
                    }
                    Err(iptv_runtime::backup::RecoveryRestoreError::Backup(error)) => {
                        owner.start_recordings();
                        let reason =
                            iptv_runtime::backup::report("restoring backup in recovery", error);
                        let notice = match error.rejection() {
                            Some(rejection) => Notice::Rejection(rejection),
                            None => Notice::Message(reason),
                        };
                        finish_work(ui_owner, Some(notice));
                    }
                }
            });
        }
    }
}

pub(crate) fn store_failure_back(owner: Owner) -> bool {
    change_controls(owner, Recovery::back)
}

/// Recovery is a root screen once confirmations and details have been closed.
pub(crate) fn store_failure_back_leaves(owner: Owner) -> bool {
    controls(owner).is_some_and(Recovery::is_root)
}

pub(crate) fn store_failure_key(ui: nsh_core::prelude::Owner, action: iptv_nav::Action) {
    use iptv_nav::Action;
    let delta = match action {
        Action::MoveUp | Action::MoveLeft => -1,
        Action::MoveDown | Action::MoveRight => 1,
        Action::Select => {
            let effect = change_effect(ui, Recovery::select_focused);
            run_effect(ui, effect);
            return;
        }
        Action::Back => {
            let _ = store_failure_back(ui) || crate::shell::back::ask_before_leaving(ui);
            return;
        }
        _ => return,
    };
    if !change_controls(ui, |controls| controls.step(delta)) {
        let distance = crate::kit::scale::now() * 96.0;
        let scroll = crate::root::chrome::store_failure_scroll(ui);
        match action {
            Action::MoveUp => scroll.scroll_by(-distance),
            Action::MoveDown => scroll.scroll_by(distance),
            _ => {}
        }
    }
}
