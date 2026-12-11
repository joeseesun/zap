//! The first-run / add-playlist wizard screen.
//!
//! Pure view over [`WizardStore`] — holds no `Ui`, no runtime/settings
//! references, no `WindowSet`, and no sibling feature imports.

mod entry;

use iptv_presentation::wizard::{Field, Notice, PlaylistKind, Target, WizardEvent};
use nsh_core::prelude::*;

use crate::kit::facts::{Kit, TouchHook};
use crate::kit::fonts::EDITORIAL_SANS;
use crate::kit::i18n::tr;
use crate::kit::list_rows::Mark;
use crate::kit::scale::Scale;
use crate::kit::setup_view;
use crate::kit::ui_kit::icons::{self, Icon};
use crate::kit::ui_kit::{self, ERROR};
use crate::kit::wizard_words as words;
use crate::stores::wizard::{WizardScreen, WizardStore};
use crate::theme::{
    BRIGHT_TEXT, FOCUSED_CELL, FOCUSED_TEXT, GLASS_BG_ALPHA, GLASS_TOP_ALPHA, LIST_TEXT,
    RADIO_GREEN, RADIUS, RADIUS_PILL, RESTING_ALPHA, SURFACE_BORDER_ALPHA, TEXT_SECONDARY_ALPHA,
    ZAP_CYAN,
};
use crate::tint;

const WHITE: u32 = 0xFFFFFF;

fn welcome_ambient_svg() -> nsh_core::element::ImageSrc {
    let (c1, c2, c3) = if crate::host::app_icon_crimson() {
        ("#E53528", "#991B1B", "#FF564A")
    } else {
        ("#FF832B", "#D94808", "#FBBF24")
    };
    let markup = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1200 720" preserveAspectRatio="xMidYMid slice">
  <defs>
    <radialGradient id="wg1" cx="28%" cy="24%" r="58%">
      <stop offset="0%" stop-color="{c1}" stop-opacity="0.22"/>
      <stop offset="58%" stop-color="{c2}" stop-opacity="0.10"/>
      <stop offset="100%" stop-color="#0B0A0D" stop-opacity="0"/>
    </radialGradient>
    <radialGradient id="wg2" cx="76%" cy="72%" r="54%">
      <stop offset="0%" stop-color="{c3}" stop-opacity="0.14"/>
      <stop offset="100%" stop-color="#0B0A0D" stop-opacity="0"/>
    </radialGradient>
  </defs>
  <rect width="1200" height="720" fill="#0B0A0D"/>
  <rect width="1200" height="720" fill="url(#wg1)"/>
  <rect width="1200" height="720" fill="url(#wg2)"/>
</svg>"##
    );
    nsh_core::element::ImageSrc::svg_markup(&markup)
}

fn onboarding_tv_svg() -> nsh_core::element::ImageSrc {
    nsh_core::element::ImageSrc::svg_markup(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#F59E0B" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="5" width="18" height="12" rx="2.5"/><path d="M8 21h8M12 17v4"/></svg>"##,
    )
}

fn onboarding_cc_svg() -> nsh_core::element::ImageSrc {
    nsh_core::element::ImageSrc::svg_markup(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#38BDF8" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="2.5" y="4.5" width="19" height="15" rx="2.5"/><path d="M7 13h4M13 13h4M7 16h6"/></svg>"##,
    )
}

fn onboarding_source_svg() -> nsh_core::element::ImageSrc {
    nsh_core::element::ImageSrc::svg_markup(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#22C55E" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 3v12M7 10l5 5 5-5"/><path d="M4 19h16"/></svg>"##,
    )
}

fn onboarding_check_svg() -> nsh_core::element::ImageSrc {
    nsh_core::element::ImageSrc::svg_markup(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="#0B0A0D" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><path d="M3.2 8.4 6.4 11.4 12.8 4.8"/></svg>"##,
    )
}

fn onboarding_feature_chip(
    icon: fn() -> nsh_core::element::ImageSrc,
    label: impl Fn() -> &'static str + Copy + 'static,
) -> View {
    view()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .px(px(11.0))
        .py(px(6.0))
        .rounded(px(RADIUS_PILL))
        .border(px(1.0))
        .border_color(tint(WHITE, 0x1A))
        .bg(tint(WHITE, 0x0A))
        .child(image(icon).w(px(13.5)).h(px(13.5)).flex_shrink_0())
        .child(
            text(label)
                .font_family(EDITORIAL_SANS)
                .font_weight(FontWeight::MEDIUM)
                .text_size(px(12.0))
                .text_color(tint(WHITE, 0xCC)),
        )
}

pub(crate) fn layer(
    store: WizardStore,
    kit: Kit,
    touch: TouchHook,
    covered: impl Fn() -> bool + Copy + 'static,
) -> impl IntoElement {
    let screen = computed(move || store.screen());
    let editing = computed(move || store.is_editing());
    when(
        move || screen.get().is_some(),
        move || {
            view()
                .absolute()
                .inset_0()
                .test_id("wizard-layer")
                .bg(move || rgb(kit.with_theme(|t| t.background.window)))
                .accessibility_elements_hidden(covered)
                .child(dynamic(move || {
                    let shown = screen.get();
                    // Built untracked: only a change of screen rebuilds it.
                    untracked(move || match shown {
                        Some(WizardScreen::Empty) => empty(store, kit, touch).into_element(),
                        Some(WizardScreen::ChooseType) => {
                            choose_type(store, kit, touch).into_element()
                        }
                        Some(WizardScreen::Form(kind)) => {
                            form(store, kit, touch, kind).into_element()
                        }
                        Some(WizardScreen::Processing) => {
                            processing(store, kit, touch).into_element()
                        }
                        Some(WizardScreen::Succeeded) => {
                            succeeded(store, kit, touch).into_element()
                        }
                        Some(WizardScreen::Failed) | None => {
                            failed(store, kit, touch).into_element()
                        }
                    })
                }))
                .child(when(
                    move || editing.get(),
                    move || entry::sheet(store, kit, touch),
                ))
        },
    )
}

fn focused(store: WizardStore, kit: Kit, target: Target) -> bool {
    kit.keys_shown() && store.focus() == Some(target)
}

/// A button for `target`, revealed when the keys focus it.
fn wizard_button(
    store: WizardStore,
    kit: Kit,
    touch: TouchHook,
    size: Scale,
    label: impl Fn() -> &'static str + Copy + 'static,
    scrolling: ui_kit::FocusScroll,
    target: Target,
) -> View {
    let has_focus = move || focused(store, kit, target);
    scrolling.control(
        ui_kit::button_kit(kit, touch, size, label, has_focus, move || {
            store.send(WizardEvent::Tap(target))
        }),
        has_focus,
    )
}

#[allow(clippy::too_many_arguments)]
fn choice(
    store: WizardStore,
    kit: Kit,
    touch: TouchHook,
    size: Scale,
    scrolling: ui_kit::FocusScroll,
    target: Target,
    title: impl Fn() -> &'static str + Copy + 'static,
    detail: impl Fn() -> &'static str + Copy + 'static,
    icon: Option<Icon>,
) -> View {
    let has_focus = move || focused(store, kit, target);
    let mark = move || Mark::of(has_focus(), false);
    let background = move || {
        if has_focus() {
            mark().bg()
        } else {
            rgb(kit.with_theme(|t| t.background.alt))
        }
    };
    scrolling.control(
        view()
            .role(AccessibilityRole::Button)
            .accessible(true)
            .label(move || title().to_owned())
            .hint(detail)
            .flex_row()
            .items_center()
            .gap(move || size.px(14.0))
            .p(move || size.px(16.0))
            .rounded(px(RADIUS + 4.0))
            .border(px(1.0))
            .border_color(move || {
                if has_focus() {
                    tint(WHITE, 0x00)
                } else {
                    tint(WHITE, SURFACE_BORDER_ALPHA)
                }
            })
            .bg(background)
            .on_press(move || {
                touch.notify();
                store.send(WizardEvent::Tap(target));
            })
            .children(icon.map(|icon| {
                view()
                    .w(move || size.px(40.0))
                    .h(move || size.px(40.0))
                    .rounded(px(20.0))
                    .items_center()
                    .justify_center()
                    .flex_shrink_0()
                    .bg(move || {
                        if has_focus() {
                            tint(0x0B0C10, 0x16)
                        } else {
                            tint(WHITE, RESTING_ALPHA)
                        }
                    })
                    .child(
                        svg(icons::src(icon))
                            .size(move || size.px(20.0))
                            .text_color(move || mark().text()),
                    )
            }))
            .child(
                view()
                    .flex_1()
                    .min_w(px(0.0))
                    .gap(move || size.px(4.0))
                    .child(
                        ui_kit::body(size, title)
                            .font_weight(FontWeight::BOLD)
                            .text_color(move || mark().text()),
                    )
                    .child(ui_kit::caption(size, detail).text_color(move || mark().secondary())),
            )
            .child(
                ui_kit::label(size, "›")
                    .accessible(false)
                    .text_color(move || mark().text()),
            ),
        has_focus,
    )
}

fn empty(store: WizardStore, kit: Kit, touch: TouchHook) -> View {
    let size = Scale::new();
    let scrolling = ui_kit::FocusScroll::new();
    // Live: Android reports its document pickers after this is built.
    let can_restore = move || store.can_restore();
    let can_sync = move || store.can_sync();
    let can_radio = move || store.can_quick_radio();
    if !cfg!(feature = "test-support")
        && crate::host::DESKTOP
        && idiom() != nsh_core::platform::Idiom::Tv
    {
        let show_model_opt = !crate::host::is_asr_model_ready();
        let predownload_asr = signal(show_model_opt);
        let maybe_schedule_model = move || {
            if predownload_asr.get_untracked() && !crate::host::is_asr_model_ready() {
                crate::host::schedule_onboarding_asr_model_download();
            }
        };
        return view()
            .test_id("wizard-welcome")
            .flex_1()
            .overflow_hidden()
            .items_center()
            .justify_center()
            .child(
                svg(welcome_ambient_svg())
                    .absolute()
                    .inset_0()
                    .pointer_events(PointerEvents::None),
            )
            .child(
                view()
                    .w(px(660.0))
                    .max_w(percentage(0.90))
                    .items_center()
                    .gap(px(16.0))
                    .px(px(30.0))
                    .py(px(34.0))
                    .rounded(px(20.0))
                    .border(px(1.0))
                    .border_color(tint(WHITE, GLASS_TOP_ALPHA))
                    .bg(move || tint(kit.with_theme(|t| t.background.panel), GLASS_BG_ALPHA))
                    .child(
                        image(crate::kit::content_image::zap_logo_src())
                            .w(px(64.0))
                            .h(px(64.0))
                            .rounded(px(16.0))
                            .object_fit(ResizeMode::Contain),
                    )
                    .child(
                        text(move || tr("Global live TV & radio, understood in Chinese"))
                            .font_family(EDITORIAL_SANS)
                            .font_weight(FontWeight::BOLD)
                            .text_size(px(29.0))
                            .text_center()
                            .text_color(rgb(BRIGHT_TEXT)),
                    )
                    .child(
                        text(move || {
                            tr("100+ curated HD live TV & global radio stations, plus free offline bilingual captions.")
                        })
                        .font_family(EDITORIAL_SANS)
                        .text_size(px(14.5))
                        .text_center()
                        .text_color(tint(WHITE, TEXT_SECONDARY_ALPHA)),
                    )
                    .child(
                        view()
                            .flex_row()
                            .flex_wrap()
                            .items_center()
                            .justify_center()
                            .gap(px(8.0))
                            .pt(px(2.0))
                            .child(onboarding_feature_chip(onboarding_tv_svg, move || {
                                tr("Curated TV & Radio")
                            }))
                            .child(onboarding_feature_chip(onboarding_cc_svg, move || {
                                tr("Offline AI Captions")
                            }))
                            .child(onboarding_feature_chip(onboarding_source_svg, move || {
                                tr("M3U, Xtream & Sync")
                            })),
                    )
                    .child(when(
                        move || show_model_opt,
                        move || {
                            let checked = move || predownload_asr.get();
                            view()
                                .test_id("wizard-welcome-asr-toggle")
                                .role(AccessibilityRole::Switch)
                                .accessible(true)
                                .label(move || {
                                    tr("Pre-download offline caption model in background").to_owned()
                                })
                                .accessibility_state(move || AccessibilityState {
                                    checked: Some(if checked() {
                                        nsh_core::Checked::True
                                    } else {
                                        nsh_core::Checked::False
                                    }),
                                    ..Default::default()
                                })
                                .cursor(Cursor::Pointer)
                                .w_full()
                                .max_w(px(520.0))
                                .flex_row()
                                .items_center()
                                .gap(px(12.0))
                                .px(px(14.0))
                                .py(px(11.0))
                                .rounded(px(12.0))
                                .border(px(1.0))
                                .border_color(move || {
                                    if checked() {
                                        tint(ZAP_CYAN, 0x58)
                                    } else {
                                        tint(WHITE, 0x1E)
                                    }
                                })
                                .bg(move || {
                                    if checked() {
                                        tint(ZAP_CYAN, 0x14)
                                    } else {
                                        tint(WHITE, 0x07)
                                    }
                                })
                                .hover(|s| s.border_color(tint(ZAP_CYAN, 0x88)))
                                .on_press(move || {
                                    touch.notify();
                                    predownload_asr.set(!predownload_asr.get_untracked());
                                })
                                .child(
                                    view()
                                        .w(px(18.0))
                                        .h(px(18.0))
                                        .rounded(px(5.0))
                                        .border(px(1.2))
                                        .border_color(move || {
                                            if checked() {
                                                rgb(ZAP_CYAN)
                                            } else {
                                                tint(WHITE, 0x4C)
                                            }
                                        })
                                        .bg(move || {
                                            if checked() {
                                                rgb(ZAP_CYAN)
                                            } else {
                                                rgba(0)
                                            }
                                        })
                                        .items_center()
                                        .justify_center()
                                        .flex_shrink_0()
                                        .child(when(checked, move || {
                                            image(onboarding_check_svg)
                                                .w(px(12.0))
                                                .h(px(12.0))
                                        })),
                                )
                                .child(
                                    view()
                                        .flex_1()
                                        .min_w(px(0.0))
                                        .gap(px(2.0))
                                        .child(
                                            text(move || {
                                                tr("Pre-download offline caption model in background")
                                            })
                                            .font_family(EDITORIAL_SANS)
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_size(px(13.0))
                                            .text_color(rgb(BRIGHT_TEXT)),
                                        )
                                        .child(
                                            text(move || {
                                                tr("Cohere 2 Nano (503 MB) · 14 languages · Does not delay playback")
                                            })
                                            .font_family(EDITORIAL_SANS)
                                            .text_size(px(11.5))
                                            .text_color(tint(WHITE, TEXT_SECONDARY_ALPHA)),
                                        ),
                                )
                        },
                    ))
                    .child(
                        view()
                            .flex_row()
                            .flex_wrap()
                            .items_center()
                            .justify_center()
                            .gap(px(12.0))
                            .pt(px(4.0))
                            .child(when(can_radio, move || {
                                view()
                                    .test_id("wizard-welcome-radio")
                                    .role(AccessibilityRole::Button)
                                    .accessible(true)
                                    .label(move || tr("Watch now").to_owned())
                                    .cursor(Cursor::Pointer)
                                    .px(px(28.0))
                                    .py(px(13.0))
                                    .rounded(px(RADIUS_PILL))
                                    .border(px(1.0))
                                    .border_color(tint(WHITE, 0x00))
                                    .bg(rgb(FOCUSED_CELL))
                                    .hover(|s| s.bg(rgb(WHITE)))
                                    .on_press(move || {
                                        touch.notify();
                                        maybe_schedule_model();
                                        store.start_zap_radio();
                                    })
                                    .child(
                                        text(move || format!("▶  {}", tr("Watch now")))
                                            .font_family(EDITORIAL_SANS)
                                            .font_weight(FontWeight::BOLD)
                                            .text_size(px(15.0))
                                            .text_color(rgb(FOCUSED_TEXT)),
                                    )
                            }))
                            .child(
                                view()
                                    .test_id("wizard-welcome-add")
                                    .role(AccessibilityRole::Button)
                                    .accessible(true)
                                    .label(move || tr("Import my own playlist").to_owned())
                                    .cursor(Cursor::Pointer)
                                    .px(px(20.0))
                                    .py(px(13.0))
                                    .rounded(px(RADIUS_PILL))
                                    .border(px(1.0))
                                    .border_color(tint(WHITE, GLASS_TOP_ALPHA))
                                    .bg(tint(WHITE, RESTING_ALPHA))
                                    .hover(|s| s.border_color(tint(WHITE, 0x48)))
                                    .on_press(move || {
                                        touch.notify();
                                        maybe_schedule_model();
                                        store.send(WizardEvent::Tap(Target::AddPlaylist));
                                    })
                                    .child(
                                        text(move || tr("Import my own playlist"))
                                            .font_family(EDITORIAL_SANS)
                                            .font_weight(FontWeight::BOLD)
                                            .text_size(px(14.0))
                                            .text_color(rgb(BRIGHT_TEXT)),
                                    ),
                            ),
                    )
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .justify_center()
                            .gap(px(16.0))
                            .pt(px(2.0))
                            .child(when(can_sync, move || {
                                view()
                                    .test_id("wizard-welcome-sync")
                                    .role(AccessibilityRole::Button)
                                    .accessible(true)
                                    .label(move || tr("Import from another device").to_owned())
                                    .cursor(Cursor::Pointer)
                                    .px(px(12.0))
                                    .py(px(6.0))
                                    .rounded(px(RADIUS_PILL))
                                    .border(px(1.0))
                                    .border_color(tint(WHITE, 0x00))
                                    .hover(|s| s.border_color(tint(WHITE, GLASS_TOP_ALPHA)))
                                    .on_press(move || {
                                        touch.notify();
                                        maybe_schedule_model();
                                        store.send(WizardEvent::Tap(Target::SyncDevice));
                                    })
                                    .child(
                                        text(move || tr("Import from another device"))
                                            .font_family(EDITORIAL_SANS)
                                            .text_size(px(12.5))
                                            .text_color(tint(WHITE, TEXT_SECONDARY_ALPHA)),
                                    )
                            }))
                            .child(when(can_restore, move || {
                                view()
                                    .test_id("wizard-welcome-restore")
                                    .role(AccessibilityRole::Button)
                                    .accessible(true)
                                    .label(move || tr("Restore a backup").to_owned())
                                    .cursor(Cursor::Pointer)
                                    .px(px(12.0))
                                    .py(px(6.0))
                                    .rounded(px(RADIUS_PILL))
                                    .border(px(1.0))
                                    .border_color(tint(WHITE, 0x00))
                                    .hover(|s| s.border_color(tint(WHITE, GLASS_TOP_ALPHA)))
                                    .on_press(move || {
                                        touch.notify();
                                        store.send(WizardEvent::Tap(Target::RestoreBackup));
                                    })
                                    .child(
                                        text(move || tr("Restore a backup"))
                                            .font_family(EDITORIAL_SANS)
                                            .text_size(px(12.5))
                                            .text_color(tint(WHITE, TEXT_SECONDARY_ALPHA)),
                                    )
                            })),
                    ),
            );
    }
    let content = view()
        .gap(move || size.px(12.0))
        .child(when(can_radio, move || {
            view()
                .test_id("wizard-welcome-radio")
                .role(AccessibilityRole::Button)
                .accessible(true)
                .label(move || tr("Listen to Zap Radio").to_owned())
                .hint(move || {
                    tr("Instant Chinese & global live radio across 6 mood channels. No setup needed.")
                })
                .flex_row()
                .items_center()
                .gap(move || size.px(14.0))
                .p(move || size.px(16.0))
                .rounded(px(RADIUS + 4.0))
                .border(px(1.0))
                .border_color(tint(RADIO_GREEN, 0x66))
                .bg(move || {
                    rgb(crate::theme::blend(
                        kit.with_theme(|t| t.background.alt),
                        RADIO_GREEN,
                        0x1C,
                    ))
                })
                .on_press(move || {
                    touch.notify();
                    store.start_zap_radio();
                })
                .child(
                    view()
                        .w(move || size.px(40.0))
                        .h(move || size.px(40.0))
                        .rounded(px(20.0))
                        .items_center()
                        .justify_center()
                        .flex_shrink_0()
                        .bg(tint(RADIO_GREEN, 0x33))
                        .child(
                            svg(icons::src(Icon::Listen))
                                .size(move || size.px(20.0))
                                .text_color(rgb(RADIO_GREEN)),
                        ),
                )
                .child(
                    view()
                        .flex_1()
                        .min_w(px(0.0))
                        .gap(move || size.px(4.0))
                        .child(
                            ui_kit::body(size, || tr("Listen to Zap Radio"))
                                .font_weight(FontWeight::BOLD)
                                .text_color(rgb(LIST_TEXT)),
                        )
                        .child(
                            ui_kit::caption(size, || {
                                tr("Instant Chinese & global live radio across 6 mood channels. No setup needed.")
                            })
                            .text_color(tint(WHITE, crate::theme::TEXT_SECONDARY_ALPHA)),
                        ),
                )
                .child(
                    ui_kit::label(size, "›")
                        .accessible(false)
                        .text_color(rgb(RADIO_GREEN)),
                )
        }))
        .child(
            choice(
                store,
                kit,
                touch,
                size,
                scrolling,
                Target::AddPlaylist,
                || tr("Add a playlist"),
                || tr("Use a link, a file, or a provider login"),
                Some(Icon::ChannelList),
            )
            .test_id("wizard-welcome-add"),
        )
        .child(when(can_sync, move || {
            choice(
                store,
                kit,
                touch,
                size,
                scrolling,
                Target::SyncDevice,
                || tr("Import from another device"),
                || tr("Copy playlists, favorites and history over. No account needed."),
                Some(Icon::BackToApp),
            )
            .test_id("wizard-welcome-sync")
        }))
        .child(when(can_restore, move || {
            choice(
                store,
                kit,
                touch,
                size,
                scrolling,
                Target::RestoreBackup,
                || tr("Restore a backup"),
                || tr("Open a Zap backup file"),
                Some(Icon::BackToApp),
            )
            .test_id("wizard-welcome-restore")
        }));
    setup_view::frame_kit(
        kit,
        size,
        || tr("Library setup"),
        scrolling,
        setup_view::columns(
            size,
            setup_view::intro(
                size,
                || tr("Set up your library"),
                move || {
                    if can_restore() || can_sync() {
                        tr("Add a playlist from your TV provider, or bring your library over from another Zap installation.")
                    } else {
                        tr("Add a playlist from your TV provider.")
                    }
                },
            ),
            content,
        )
        .test_id("wizard-welcome"),
    )
}

fn choose_type(store: WizardStore, kit: Kit, touch: TouchHook) -> View {
    let size = Scale::new();
    let scrolling = ui_kit::FocusScroll::new();
    let progressive = !cfg!(feature = "test-support") && crate::host::DESKTOP;
    let show_advanced = signal(!progressive);
    let kinds = store.kinds();
    let primary_kinds: Vec<PlaylistKind> = if progressive {
        kinds
            .iter()
            .copied()
            .filter(|k| matches!(k, PlaylistKind::M3uUrl | PlaylistKind::M3uFile))
            .collect()
    } else {
        kinds.clone()
    };
    let advanced_kinds: Vec<PlaylistKind> = if progressive {
        kinds
            .into_iter()
            .filter(|k| !matches!(k, PlaylistKind::M3uUrl | PlaylistKind::M3uFile))
            .collect()
    } else {
        Vec::new()
    };
    let has_advanced = !advanced_kinds.is_empty();
    let content = view()
        .gap(move || size.px(8.0))
        .children(primary_kinds.into_iter().map(|kind| {
            choice(
                store,
                kit,
                touch,
                size,
                scrolling,
                Target::Kind(kind),
                move || words::kind_title(kind),
                move || words::kind_detail(kind),
                None,
            )
            .accessibility_state(move || AccessibilityState {
                selected: store.kind() == Some(kind),
                ..AccessibilityState::default()
            })
        }))
        .child(when(
            move || has_advanced,
            move || {
                view()
                    .role(AccessibilityRole::Button)
                    .accessible(true)
                    .label(move || tr("More protocols").to_owned())
                    .py(px(6.0))
                    .px(px(4.0))
                    .self_start()
                    .on_press(move || {
                        touch.notify();
                        show_advanced.set(!show_advanced.get_untracked());
                    })
                    .child(
                        ui_kit::caption(size, move || {
                            format!(
                                "{} {}",
                                tr("More protocols"),
                                if show_advanced.get() { "▴" } else { "▾" }
                            )
                        })
                        .text_color(tint(WHITE, crate::theme::TEXT_SECONDARY_ALPHA)),
                    )
            },
        ))
        .child(when(
            move || has_advanced && show_advanced.get(),
            move || {
                view()
                    .gap(move || size.px(8.0))
                    .children(advanced_kinds.clone().into_iter().map(|kind| {
                        choice(
                            store,
                            kit,
                            touch,
                            size,
                            scrolling,
                            Target::Kind(kind),
                            move || words::kind_title(kind),
                            move || words::kind_detail(kind),
                            None,
                        )
                        .accessibility_state(move || AccessibilityState {
                            selected: store.kind() == Some(kind),
                            ..AccessibilityState::default()
                        })
                    }))
            },
        ))
        .child(
            wizard_button(
                store,
                kit,
                touch,
                size,
                || tr("Back"),
                scrolling,
                Target::Back,
            )
            .self_start()
            .test_id("wizard-source-back"),
        );
    setup_view::frame_kit(
        kit,
        size,
        || tr("Library setup"),
        scrolling,
        setup_view::columns(
            size,
            setup_view::intro(
                size,
                || tr("Source type"),
                || tr("What did your provider give you?"),
            ),
            content,
        )
        .test_id("wizard-source-picker"),
    )
}

fn shown_value(field: Field, value: &str) -> String {
    if value.is_empty() {
        return String::new();
    }
    match field {
        // The file field holds the app's copy; its name is what matters.
        Field::PlaylistFile => value.rsplit(['/', '\\']).next().unwrap_or(value).to_owned(),
        _ if field.is_secret() => "•".repeat(value.chars().count().clamp(4, 16)),
        _ => value.to_owned(),
    }
}

fn form_control(
    store: WizardStore,
    kit: Kit,
    touch: TouchHook,
    size: Scale,
    target: Target,
) -> View {
    let has_focus = move || focused(store, kit, target);
    view()
        .role(AccessibilityRole::Button)
        .accessible(true)
        .min_h(move || size.px(ui_kit::TOUCH))
        .px(move || size.px(12.0))
        .py(move || size.px(8.0))
        .rounded(px(RADIUS))
        .border_1()
        .border_color(move || ui_kit::field_border_on(kit, has_focus()))
        .bg(move || ui_kit::field_fill_on(kit, has_focus()))
        .justify_center()
        .on_press(move || {
            touch.notify();
            store.send(WizardEvent::Tap(target));
        })
}

fn source_type(
    store: WizardStore,
    kit: Kit,
    touch: TouchHook,
    size: Scale,
    scrolling: ui_kit::FocusScroll,
    kind: PlaylistKind,
) -> View {
    let target = Target::SourceType;
    view()
        .gap(move || size.px(4.0))
        .child(ui_kit::caption(size, || tr("Source type")))
        .child(
            scrolling.control(
                form_control(store, kit, touch, size, target)
                    .test_id("wizard-source-type")
                    .label(move || format!("{} · {}", tr("Source type"), words::kind_title(kind)))
                    .accessibility_state(AccessibilityState {
                        expanded: Some(false),
                        has_popup: true,
                        ..AccessibilityState::default()
                    })
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .gap(move || size.px(8.0))
                            .child(
                                ui_kit::body(size, move || words::kind_title(kind))
                                    .flex_1()
                                    .text_color(rgb(LIST_TEXT)),
                            )
                            .child(ui_kit::label(size, "⌄").accessible(false)),
                    ),
                move || focused(store, kit, target),
            ),
        )
}

fn field_row(
    store: WizardStore,
    kit: Kit,
    touch: TouchHook,
    size: Scale,
    scrolling: ui_kit::FocusScroll,
    field: Field,
) -> View {
    let target = Target::Field(field);
    let state = move || store.field_state(field);
    let field_control = form_control(store, kit, touch, size, target)
        .test_id(match field {
            Field::PlaylistUrl => "wizard-field-PlaylistUrl",
            Field::PlaylistFile => "wizard-field-PlaylistFile",
            Field::EpgUrl => "wizard-field-EpgUrl",
            _ => "wizard-field",
        })
        .flex_1()
        .min_w(px(0.0))
        .label(move || {
            let (raw, error) = state();
            let label = words::label(field);
            let content = shown_value(field, &raw);
            let name = if content.is_empty() {
                label.to_owned()
            } else {
                format!("{label} · {content}")
            };
            if let Some(error) = error {
                format!("{name} · {}", words::field_error(error))
            } else {
                name
            }
        })
        .accessibility_state(move || AccessibilityState {
            invalid: state().1.is_some(),
            ..AccessibilityState::default()
        })
        .child(
            ui_kit::body(size, move || {
                let value = shown_value(field, &state().0);
                if value.is_empty() {
                    words::placeholder(field).to_owned()
                } else {
                    value
                }
            })
            .number_of_lines(move || if state().0.is_empty() { 0_u32 } else { 1 })
            .text_color(move || {
                if state().0.is_empty() {
                    ui_kit::secondary()
                } else {
                    rgb(LIST_TEXT)
                }
            }),
        );
    view()
        .gap(move || size.px(4.0))
        .child(ui_kit::caption(size, move || words::label(field)))
        .child(
            view()
                .flex_row()
                .gap(move || size.px(8.0))
                .child(scrolling.control(field_control, move || focused(store, kit, target)))
                .children((field == Field::PlaylistUrl).then(|| {
                    wizard_button(
                        store,
                        kit,
                        touch,
                        size,
                        || tr("Paste"),
                        scrolling,
                        Target::PastePlaylistLink,
                    )
                    .label(move || format!("{} · {}", tr("Paste"), words::label(field)))
                    .test_id("wizard-paste")
                    .flex_shrink_0()
                })),
        )
        .child(when(
            move || state().1.is_some(),
            move || {
                ui_kit::caption(size, move || state().1.map_or("", words::field_error))
                    .text_color(rgb(ERROR))
            },
        ))
}

fn form(store: WizardStore, kit: Kit, touch: TouchHook, kind: PlaylistKind) -> View {
    let state = move || store.form_state(kind);
    let banner = move || {
        let s = state();
        match (s.notice, s.failure) {
            (Some(Notice::ClipboardEmpty), _) => Some(tr("There is no text to paste.")),
            (None, Some(f)) => Some(words::failure(kind, f)),
            (None, None) => None,
        }
    };
    let expanded = move || state().optional_expanded;
    let size = Scale::new();
    let scrolling = ui_kit::FocusScroll::new();
    let options = Target::OptionalDetails;
    let submit = Target::Submit;
    let content = view()
        .gap(move || size.px(12.0))
        .child(source_type(store, kit, touch, size, scrolling, kind))
        .children(
            kind.fields()
                .iter()
                .copied()
                .filter(|field| field.is_required())
                .map(|field| field_row(store, kit, touch, size, scrolling, field)),
        )
        .child(
            scrolling.control(
                form_control(store, kit, touch, size, options)
                    .test_id("wizard-options")
                    .label(move || tr("Name and guide link (optional)").to_owned())
                    .accessibility_state(move || AccessibilityState {
                        expanded: Some(expanded()),
                        ..AccessibilityState::default()
                    })
                    .flex_row()
                    .items_center()
                    .justify_start()
                    .gap(move || size.px(8.0))
                    .child(
                        ui_kit::label(size, move || if expanded() { "⌄" } else { "›" })
                            .accessible(false),
                    )
                    .child(
                        ui_kit::body(size, || tr("Name and guide link (optional)"))
                            .text_color(rgb(LIST_TEXT)),
                    ),
                move || focused(store, kit, options),
            ),
        )
        .child(when(expanded, move || {
            view().gap(move || size.px(12.0)).children(
                kind.fields()
                    .iter()
                    .copied()
                    .filter(|field| !field.is_required())
                    .map(|field| field_row(store, kit, touch, size, scrolling, field)),
            )
        }))
        .child(when(
            move || banner().is_some(),
            move || ui_kit::caption(size, move || banner().unwrap_or("")).text_color(rgb(ERROR)),
        ))
        .child(when(
            move || state().has_http_url,
            move || {
                ui_kit::caption(
                    size,
                    tr("Not encrypted: HTTP can expose your login and viewing activity."),
                )
            },
        ))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap(move || size.px(10.0))
                .child(
                    scrolling.control(
                        setup_view::primary_kit(
                            kit,
                            touch,
                            size,
                            || tr("Add playlist"),
                            move || focused(store, kit, submit),
                            move || store.send(WizardEvent::Tap(submit)),
                        )
                        .test_id("wizard-submit"),
                        move || focused(store, kit, submit),
                    ),
                )
                .child(wizard_button(
                    store,
                    kit,
                    touch,
                    size,
                    || tr("Back"),
                    scrolling,
                    Target::Back,
                )),
        );
    setup_view::frame_kit(
        kit,
        size,
        || tr("Library setup"),
        scrolling,
        setup_view::columns(
            size,
            setup_view::intro(
                size,
                || tr("Add a playlist"),
                move || match kind {
                    PlaylistKind::M3uUrl => {
                        tr("Use the M3U or M3U8 link your TV provider gave you.")
                    }
                    _ => words::kind_detail(kind),
                },
            ),
            content,
        )
        .accessibility_elements_hidden(move || store.is_editing())
        .test_id("wizard-form"),
    )
}

fn processing(store: WizardStore, kit: Kit, touch: TouchHook) -> View {
    let state = move || store.processing_state();
    let canceling = move || state().canceling;
    let progress = move || state().progress;
    let percent = move || progress().and_then(|p| p.percent());
    let kind = state().kind;
    let size = Scale::new();
    let scrolling = ui_kit::FocusScroll::new();
    let content = view()
        .gap(move || size.px(12.0))
        .child(
            ui_kit::body(size, move || {
                if canceling() {
                    tr("Canceling…").to_owned()
                } else {
                    words::stage(progress())
                }
            })
            .text_color(rgb(LIST_TEXT)),
        )
        .child(when(
            move || percent().is_some(),
            move || {
                view()
                    .h(px(4.0))
                    .rounded(px(2.0))
                    .bg(tint(WHITE, RESTING_ALPHA * 2))
                    .child(
                        view()
                            .h_full()
                            .rounded(px(2.0))
                            .w(move || percentage(f32::from(percent().unwrap_or(0)) / 100.0))
                            .bg(move || rgb(kit.with_theme(|t| t.accent.light))),
                    )
            },
        ))
        // OK does nothing here (no accidental cancel); Back or a tap cancels.
        .child(when(
            move || !canceling(),
            move || {
                wizard_button(
                    store,
                    kit,
                    touch,
                    size,
                    || tr("Cancel"),
                    scrolling,
                    Target::CancelImport,
                )
                .self_start()
            },
        ));
    setup_view::frame_kit(
        kit,
        size,
        || tr("Library setup"),
        scrolling,
        setup_view::columns(
            size,
            setup_view::intro(
                size,
                || tr("Adding the playlist"),
                move || words::kind_title(kind),
            ),
            content,
        ),
    )
}

fn succeeded(store: WizardStore, kit: Kit, touch: TouchHook) -> View {
    let counts = move || {
        store
            .succeeded_counts()
            .map(words::counts)
            .unwrap_or_default()
    };
    let size = Scale::new();
    let scrolling = ui_kit::FocusScroll::new();
    let done = Target::Done;
    setup_view::frame_kit(
        kit,
        size,
        || tr("Library setup"),
        scrolling,
        setup_view::columns(
            size,
            setup_view::intro(
                size,
                || tr("Playlist added"),
                || tr("The guide now shows its channels."),
            ),
            view()
                .gap(move || size.px(12.0))
                .child(ui_kit::body(size, counts).text_color(rgb(LIST_TEXT)))
                .child(
                    scrolling.control(
                        setup_view::primary_kit(
                            kit,
                            touch,
                            size,
                            || tr("Watch"),
                            move || focused(store, kit, done),
                            move || store.send(WizardEvent::Tap(done)),
                        )
                        .self_start(),
                        move || focused(store, kit, done),
                    ),
                ),
        ),
    )
}

fn failed(store: WizardStore, kit: Kit, touch: TouchHook) -> View {
    let message = move || {
        store
            .failed_state()
            .map_or("", |(kind, failure)| words::failure(kind, failure))
    };
    let size = Scale::new();
    let scrolling = ui_kit::FocusScroll::new();
    setup_view::frame_kit(
        kit,
        size,
        || tr("Library setup"),
        scrolling,
        setup_view::columns(
            size,
            setup_view::intro(size, || tr("This source cannot be used"), message),
            view().child(
                wizard_button(
                    store,
                    kit,
                    touch,
                    size,
                    || tr("Choose another type"),
                    scrolling,
                    Target::ChooseAnotherType,
                )
                .self_start(),
            ),
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secrets_and_file_paths_are_not_shown_in_full() {
        assert_eq!(shown_value(Field::Password, ""), "");
        assert_eq!(shown_value(Field::Username, ""), "");
        assert_eq!(shown_value(Field::Password, "ab"), "••••");
        assert_eq!(shown_value(Field::Mac, "00:1A:79:00:00:01"), "•".repeat(16));
        assert_eq!(
            shown_value(Field::PlaylistFile, "/data/files/playlists/1/list.m3u"),
            "list.m3u"
        );
        assert_eq!(
            shown_value(Field::Server, "http://panel.example.test"),
            "http://panel.example.test"
        );
    }
}
