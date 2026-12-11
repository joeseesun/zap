// [INPUT]: depends on `nsh_core::prelude`, `Kit`, `TouchHook`, `crate::host::{CaptionMode, UiMode}`, `crate::kit::layout`, `crate::kit::fonts::EDITORIAL_SANS`, `crate::kit::i18n::tr`, and `crate::theme`.
// [OUTPUT]: exports desktop settings primitives (`toggle_switch`, `inline_stepper`, `mode_segmented_control`) and top cards (`interaction_mode_card`, `subtitle_engine_card`).
// [POS]: pointer-first settings control primitives and cards under `crates/iptv-app/src/screens/settings_view`.
// [PROTOCOL]: Update this header on change, then check ../../../../../GEMINI.md

use nsh_core::prelude::*;

use super::{
    WHITE, accent_rgb, active_pill_bg, active_pill_border, active_pill_text, border_col,
    divider_col, green_rgb, ink_col, is_light, muted_col, panel_bg, resting_bg, subtle_bg,
};
use super::about_card::about_card;
use super::ai_models_card::ai_models_card;
use crate::host::{CaptionMode, UiMode};
use crate::kit::facts::{Kit, TouchHook};
use crate::kit::fonts::EDITORIAL_SANS;
use crate::kit::i18n::tr;
use crate::theme::{RADIUS_CARD, RADIUS_PILL, ZAP_CRIMSON, ZAP_CYAN};
use crate::tint;

pub(super) fn toggle_switch(
    touch: TouchHook,
    label: impl Fn() -> String + 'static,
    on: impl Fn() -> bool + Copy + 'static,
    disabled: impl Fn() -> bool + Copy + 'static,
    on_toggle: impl Fn() + 'static,
) -> impl IntoElement {
    view()
        .role(AccessibilityRole::Switch)
        .accessible(true)
        .label(label)
        .cursor(Cursor::Pointer)
        .w(px(42.0))
        .h(px(24.0))
        .rounded(px(12.0))
        .px(px(3.0))
        .flex_row()
        .items_center()
        .justify_start()
        .border(px(1.0))
        .border_color(move || {
            if on() {
                tint(green_rgb(), 0xCC)
            } else if is_light() {
                tint(0x000000, 0x22)
            } else {
                tint(WHITE, 0x26)
            }
        })
        .bg(move || {
            if on() {
                rgb(green_rgb())
            } else if is_light() {
                tint(0x000000, 0x18)
            } else {
                tint(WHITE, 0x16)
            }
        })
        .opacity(move || if disabled() { 0.45_f32 } else { 1.0 })
        .on_press(move || {
            if disabled() {
                return;
            }
            touch.notify();
            on_toggle();
        })
        .child(
            view()
                .w(px(18.0))
                .h(px(18.0))
                .rounded(px(9.0))
                .bg(rgb(WHITE))
                .ml(move || px(if on() { 16.0 } else { 0.0 })),
        )
}

pub(super) fn inline_stepper(
    touch: TouchHook,
    shown: impl Fn() -> String + 'static,
    can_dec: impl Fn() -> bool + Copy + 'static,
    can_inc: impl Fn() -> bool + Copy + 'static,
    on_dec: impl Fn() + 'static,
    on_inc: impl Fn() + 'static,
) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .rounded(px(9.0))
        .border(px(1.0))
        .border_color(border_col)
        .bg(resting_bg)
        .child(
            view()
                .role(AccessibilityRole::Button)
                .accessible(true)
                .label("-")
                .cursor(Cursor::Pointer)
                .w(px(28.0))
                .h(px(26.0))
                .items_center()
                .justify_center()
                .opacity(move || if can_dec() { 1.0_f32 } else { 0.35 })
                .hover(|s| s.bg(tint(0x888888, 0x18)))
                .on_press(move || {
                    if can_dec() {
                        touch.notify();
                        on_dec();
                    }
                })
                .child(
                    text("−")
                        .font_family(EDITORIAL_SANS)
                        .font_weight(FontWeight::BOLD)
                        .text_size(px(13.0))
                        .text_color(ink_col),
                ),
        )
        .child(
            view()
                .min_w(px(52.0))
                .px(px(6.0))
                .items_center()
                .justify_center()
                .child(
                    text(shown)
                        .font_family(EDITORIAL_SANS)
                        .text_size(px(12.0))
                        .text_color(ink_col),
                ),
        )
        .child(
            view()
                .role(AccessibilityRole::Button)
                .accessible(true)
                .label("+")
                .cursor(Cursor::Pointer)
                .w(px(28.0))
                .h(px(26.0))
                .items_center()
                .justify_center()
                .opacity(move || if can_inc() { 1.0_f32 } else { 0.35 })
                .hover(|s| s.bg(tint(0x888888, 0x18)))
                .on_press(move || {
                    if can_inc() {
                        touch.notify();
                        on_inc();
                    }
                })
                .child(
                    text("+")
                        .font_family(EDITORIAL_SANS)
                        .font_weight(FontWeight::BOLD)
                        .text_size(px(13.0))
                        .text_color(ink_col),
                ),
        )
}

/// Compact two-segment interaction mode switcher (`[ 电脑模式 | 电视模式 ]`).
fn mode_segmented_control(touch: TouchHook) -> impl IntoElement {
    let mode = crate::kit::layout::ui_mode;
    let seg = move |target: UiMode, label: fn() -> &'static str| {
        let active = move || mode() == target;
        view()
            .role(AccessibilityRole::Button)
            .accessible(true)
            .label(move || label().to_owned())
            .cursor(Cursor::Pointer)
            .px(px(12.0))
            .py(px(6.0))
            .rounded(px(8.0))
            .bg(move || {
                if active() {
                    active_pill_bg()
                } else {
                    rgba(0)
                }
            })
            .border(px(1.0))
            .border_color(move || {
                if active() {
                    active_pill_border()
                } else {
                    rgba(0)
                }
            })
            .hover(|s| s.bg(tint(0x888888, 0x16)))
            .on_press(move || {
                touch.notify();
                crate::kit::layout::set_ui_mode(target);
            })
            .child(
                text(label)
                    .font_family(EDITORIAL_SANS)
                    .font_weight(FontWeight::BOLD)
                    .text_size(px(12.0))
                    .text_color(move || {
                        if active() {
                            active_pill_text()
                        } else {
                            muted_col()
                        }
                    }),
            )
    };
    view()
        .test_id("ui-mode-switcher")
        .flex_row()
        .items_center()
        .gap(px(3.0))
        .p(px(3.0))
        .rounded(px(11.0))
        .border(px(1.0))
        .border_color(border_col)
        .bg(resting_bg)
        .child(seg(UiMode::Desktop, || tr("Desktop mode")))
        .child(seg(UiMode::Tv, || tr("TV mode")))
}

/// Interaction Mode card shown on the General page so users clearly understand both paradigms.
fn interaction_mode_card(_kit: Kit, touch: TouchHook) -> impl IntoElement {
    view()
        .test_id("settings-interaction-mode-card")
        .rounded(px(RADIUS_CARD))
        .border(px(1.0))
        .border_color(border_col)
        .bg(panel_bg)
        .px(px(18.0))
        .py(px(14.0))
        .flex_row()
        .items_center()
        .gap(px(16.0))
        .child(
            view()
                .flex_1()
                .gap(px(3.0))
                .child(
                    text(move || tr("Interaction mode"))
                        .font_family(EDITORIAL_SANS)
                        .font_weight(FontWeight::BOLD)
                        .text_size(px(14.0))
                        .text_color(ink_col),
                )
                .child(
                    text(move || {
                        if crate::kit::layout::ui_mode() == UiMode::Desktop {
                            tr("Pointer-first inline controls and instant channel search")
                        } else {
                            tr("10-foot remote D-pad focus, full EPG grid and side-rail search")
                        }
                    })
                    .font_family(EDITORIAL_SANS)
                    .text_size(px(12.0))
                    .text_color(muted_col),
                ),
        )
        .child(mode_segmented_control(touch))
}

/// Clean macOS-style Bilingual Subtitle Engine card (Toggle + Segmented Controls + Inline Stepper).
fn subtitle_engine_card(_kit: Kit, touch: TouchHook) -> impl IntoElement {
    let tick = signal(0u64);
    let bump = move || tick.set(tick.get_untracked().wrapping_add(1));
    let snap = move || {
        let _ = tick.get();
        crate::host::caption_snapshot()
    };
    let enabled = move || snap().enabled;
    let is_zh = move || snap().source_lang == "zh";
    let cur_mode = move || snap().mode;
    let cur_font = move || snap().font_scale;
    let sync_label = move || {
        let ms = snap().sync_offset_ms;
        if ms == 0 {
            "0.0s".to_owned()
        } else {
            format!("{:+.1}s", ms as f32 / 1000.0)
        }
    };
    let backend = move || {
        let _ = tick.get();
        crate::host::caption_backend_summary()
    };

    let mode_btn = move |target: CaptionMode, label: fn() -> &'static str| {
        let active = move || enabled() && cur_mode() == target;
        view()
            .role(AccessibilityRole::Button)
            .accessible(true)
            .label(move || label().to_owned())
            .cursor(Cursor::Pointer)
            .px(px(10.0))
            .py(px(5.0))
            .rounded(px(7.0))
            .bg(move || {
                if active() {
                    active_pill_bg()
                } else {
                    rgba(0)
                }
            })
            .hover(|s| s.bg(tint(0x888888, 0x16)))
            .on_press(move || {
                touch.notify();
                if !enabled() {
                    crate::host::set_captions_enabled(true);
                }
                crate::host::set_caption_mode(target);
                bump();
            })
            .child(
                text(label)
                    .font_family(EDITORIAL_SANS)
                    .font_weight(FontWeight::BOLD)
                    .text_size(px(11.5))
                    .text_color(move || {
                        if active() {
                            active_pill_text()
                        } else {
                            muted_col()
                        }
                    }),
            )
    };

    let size_btn = move |scale: u8, label: fn() -> &'static str| {
        let active = move || cur_font() == scale;
        view()
            .role(AccessibilityRole::Button)
            .accessible(true)
            .label(move || label().to_owned())
            .cursor(Cursor::Pointer)
            .px(px(10.0))
            .py(px(5.0))
            .rounded(px(7.0))
            .bg(move || {
                if active() {
                    active_pill_bg()
                } else {
                    rgba(0)
                }
            })
            .hover(|s| s.bg(tint(0x888888, 0x16)))
            .on_press(move || {
                touch.notify();
                crate::host::set_caption_font(scale);
                bump();
            })
            .child(
                text(label)
                    .font_family(EDITORIAL_SANS)
                    .font_weight(FontWeight::BOLD)
                    .text_size(px(11.5))
                    .text_color(move || {
                        if active() {
                            active_pill_text()
                        } else {
                            muted_col()
                        }
                    }),
            )
    };

    view()
        .test_id("settings-subtitle-engine-card")
        .rounded(px(RADIUS_CARD))
        .border(px(1.0))
        .border_color(border_col)
        .bg(panel_bg)
        .px(px(18.0))
        .py(px(14.0))
        .gap(px(12.0))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(10.0))
                .child(
                    view()
                        .w(px(8.0))
                        .h(px(8.0))
                        .rounded(px(4.0))
                        .bg(move || {
                            if enabled() {
                                rgb(green_rgb())
                            } else if is_light() {
                                tint(0x000000, 0x26)
                            } else {
                                tint(WHITE, 0x38)
                            }
                        }),
                )
                .child(
                    text(move || tr("Bilingual Subtitle Engine"))
                        .font_family(EDITORIAL_SANS)
                        .font_weight(FontWeight::BOLD)
                        .text_size(px(14.0))
                        .text_color(ink_col),
                )
                .child(
                    view()
                        .px(px(8.0))
                        .py(px(2.0))
                        .rounded(px(RADIUS_PILL))
                        .bg(resting_bg)
                        .child(
                            text(backend)
                                .font_family(EDITORIAL_SANS)
                                .text_size(px(11.0))
                                .text_color(muted_col),
                        ),
                )
                .child(view().flex_1())
                .child(toggle_switch(
                    touch,
                    move || tr("Bilingual captions").to_owned(),
                    enabled,
                    || false,
                    move || {
                        crate::host::toggle_captions();
                        bump();
                    },
                )),
        )
        .child(view().h(px(1.0)).bg(divider_col))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(14.0))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            text(move || tr("Caption mode"))
                                .font_family(EDITORIAL_SANS)
                                .text_size(px(12.0))
                                .text_color(muted_col),
                        )
                        .child(
                            when(is_zh, move || {
                                view()
                                    .px(px(10.0))
                                    .py(px(5.0))
                                    .rounded(px(8.0))
                                    .bg(resting_bg)
                                    .child(
                                        text(move || tr("Single language"))
                                            .font_family(EDITORIAL_SANS)
                                            .text_size(px(11.5))
                                            .text_color(ink_col),
                                    )
                            })
                            .otherwise(move || {
                                view()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(2.0))
                                    .p(px(2.0))
                                    .rounded(px(9.0))
                                    .border(px(1.0))
                                    .border_color(border_col)
                                    .bg(resting_bg)
                                    .child(mode_btn(CaptionMode::Bilingual, || tr("Bilingual")))
                                    .child(mode_btn(CaptionMode::ChineseOnly, || tr("Chinese only")))
                                    .child(mode_btn(CaptionMode::OriginalOnly, || tr("Original only")))
                            }),
                        ),
                )
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            text(move || tr("Subtitle size"))
                                .font_family(EDITORIAL_SANS)
                                .text_size(px(12.0))
                                .text_color(muted_col),
                        )
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .gap(px(2.0))
                                .p(px(2.0))
                                .rounded(px(9.0))
                                .border(px(1.0))
                                .border_color(border_col)
                                .bg(resting_bg)
                                .child(size_btn(0, || tr("Small")))
                                .child(size_btn(1, || tr("Medium")))
                                .child(size_btn(2, || tr("Large"))),
                        ),
                )
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            text(move || tr("Lip-sync offset"))
                                .font_family(EDITORIAL_SANS)
                                .text_size(px(12.0))
                                .text_color(muted_col),
                        )
                        .child(inline_stepper(
                            touch,
                            sync_label,
                            || true,
                            || true,
                            move || {
                                crate::host::nudge_caption_sync(-250);
                                bump();
                            },
                            move || {
                                crate::host::nudge_caption_sync(250);
                                bump();
                            },
                        )),
                ),
        )
}

fn theme_segmented_control(touch: TouchHook) -> impl IntoElement {
    let seg = move |target_light: bool, label: fn() -> &'static str| {
        let active = move || crate::kit::layout::light_mode() == target_light;
        view()
            .role(AccessibilityRole::Button)
            .accessible(true)
            .label(move || label().to_owned())
            .cursor(Cursor::Pointer)
            .px(px(11.0))
            .py(px(5.0))
            .rounded(px(7.0))
            .border(px(1.0))
            .border_color(move || {
                if active() {
                    active_pill_border()
                } else {
                    rgba(0)
                }
            })
            .bg(move || {
                if active() {
                    active_pill_bg()
                } else {
                    rgba(0)
                }
            })
            .hover(|s| s.bg(tint(0x888888, 0x16)))
            .on_press(move || {
                touch.notify();
                let _ = crate::kit::layout::set_light_mode(target_light);
            })
            .child(
                text(label)
                    .font_family(EDITORIAL_SANS)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(11.5))
                    .text_color(move || {
                        if active() {
                            active_pill_text()
                        } else {
                            muted_col()
                        }
                    }),
            )
    };
    view()
        .test_id("settings-theme-switcher")
        .flex_row()
        .items_center()
        .gap(px(3.0))
        .p(px(2.5))
        .rounded(px(9.0))
        .border(px(1.0))
        .border_color(border_col)
        .bg(resting_bg)
        .child(seg(false, || tr("Dark mode")))
        .child(seg(true, || tr("Light mode")))
}

/// App Icon & Brand Style selector (Ember Bolt default vs Crimson Origami alternate) +
/// Crowdsourced anonymous stream health sharing toggle.
fn brand_and_telemetry_card(_kit: Kit, touch: TouchHook) -> impl IntoElement {
    let tel_on = signal(crate::host::telemetry_enabled());
    let cache_hours = signal(crate::host::discover_cache_hours());

    let icon_choice = move |is_crimson: bool, label: fn() -> &'static str| {
        let active = move || crate::kit::layout::app_icon_crimson() == is_crimson;
        let accent = move || {
            if is_light() {
                if is_crimson { 0xD92D20 } else { 0xD44D00 }
            } else if is_crimson {
                ZAP_CRIMSON
            } else {
                ZAP_CYAN
            }
        };
        view()
            .role(AccessibilityRole::Button)
            .accessible(true)
            .label(move || label().to_owned())
            .accessibility_state(move || AccessibilityState {
                selected: active(),
                ..Default::default()
            })
            .cursor(Cursor::Pointer)
            .flex_row()
            .items_center()
            .gap(px(9.0))
            .px(px(12.0))
            .py(px(8.0))
            .rounded(px(11.0))
            .border(px(2.0))
            .border_color(move || {
                if active() {
                    rgb(accent())
                } else {
                    border_col()
                }
            })
            .bg(move || {
                if active() {
                    if is_light() {
                        rgb(WHITE)
                    } else {
                        tint(accent(), 0x2A)
                    }
                } else {
                    subtle_bg()
                }
            })
            .opacity(move || if active() { 1.0_f32 } else { 0.78_f32 })
            .hover(|s| s.opacity(1.0).bg(tint(0x888888, 0x16)))
            .on_press(move || {
                touch.notify();
                let _ = crate::kit::layout::set_app_icon_crimson(is_crimson);
            })
            .child(
                image(if is_crimson {
                    crate::kit::content_image::zap_logo_crimson_src()
                } else {
                    crate::kit::content_image::zap_logo_ember_src()
                })
                .w(px(30.0))
                .h(px(30.0))
                .object_fit(ResizeMode::Contain),
            )
            .child(
                text(label)
                    .font_family(EDITORIAL_SANS)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(12.5))
                    .text_color(move || {
                        if active() {
                            ink_col()
                        } else {
                            muted_col()
                        }
                    }),
            )
            // Fixed-slot checkmark badge (zero layout shift on switch!)
            .child(
                view()
                    .w(px(18.0))
                    .h(px(18.0))
                    .rounded(px(9.0))
                    .items_center()
                    .justify_center()
                    .bg(move || rgb(accent()))
                    .opacity(move || if active() { 1.0_f32 } else { 0.0_f32 })
                    .child(
                        text("✓")
                            .font_family(EDITORIAL_SANS)
                            .font_weight(FontWeight::BOLD)
                            .text_size(px(11.0))
                            .text_color(rgb(WHITE)),
                    ),
            )
    };

    view()
        .test_id("settings-brand-telemetry-card")
        .rounded(px(RADIUS_CARD))
        .border(px(1.0))
        .border_color(border_col)
        .bg(panel_bg)
        .px(px(18.0))
        .py(px(14.0))
        .gap(px(14.0))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(14.0))
                .child(
                    view()
                        .flex_1()
                        .gap(px(2.0))
                        .child(
                            text(move || tr("App icon & accent"))
                                .font_family(EDITORIAL_SANS)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(14.0))
                                .text_color(ink_col),
                        )
                        .child(
                            text(move || {
                                tr("Switches both the Dock icon and interface accent palette")
                            })
                            .font_family(EDITORIAL_SANS)
                            .text_size(px(11.5))
                            .text_color(muted_col),
                        ),
                )
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(icon_choice(false, || tr("Ember Bolt")))
                        .child(icon_choice(true, || tr("Crimson Origami"))),
                ),
        )
        .child(view().h(px(1.0)).bg(divider_col))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(14.0))
                .child(
                    view()
                        .flex_1()
                        .gap(px(2.0))
                        .child(
                            text(move || tr("Anonymous stream health sharing"))
                                .font_family(EDITORIAL_SANS)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(14.0))
                                .text_color(ink_col),
                        )
                        .child(
                            text(move || {
                                tr("Shares hashed reachability stats only — no URLs, accounts, or device IDs")
                            })
                            .font_family(EDITORIAL_SANS)
                            .text_size(px(11.5))
                            .text_color(muted_col),
                        ),
                )
                .child(toggle_switch(
                    touch,
                    move || tr("Anonymous stream health sharing").to_owned(),
                    move || tel_on.get(),
                    || false,
                    move || {
                        let next = crate::host::set_telemetry_enabled(!tel_on.get_untracked());
                        tel_on.set(next);
                    },
                )),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(12.0))
                .pt(px(10.0))
                .border_t(px(1.0))
                .border_color(divider_col)
                .child(
                    view()
                        .flex_1()
                        .min_w(px(0.0))
                        .gap(px(2.0))
                        .child(
                            text(move || tr("Discover directory cache"))
                                .font_family(EDITORIAL_SANS)
                                .font_weight(FontWeight::MEDIUM)
                                .text_size(px(13.0))
                                .text_color(ink_col),
                        )
                        .child(
                            text(move || {
                                tr("Caches global TV & radio directories locally before refreshing")
                            })
                            .font_family(EDITORIAL_SANS)
                            .text_size(px(11.5))
                            .text_color(muted_col),
                        ),
                )
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(4.0))
                        .p(px(3.0))
                        .rounded(px(9.0))
                        .border(px(1.0))
                        .border_color(border_col)
                        .bg(resting_bg)
                        .children(
                            [(6u32, "6h"), (24, "24h"), (72, "3d"), (168, "7d")].map(
                                move |(hrs, label)| {
                                    let active = move || cache_hours.get() == hrs;
                                    view()
                                        .role(AccessibilityRole::Button)
                                        .accessible(true)
                                        .label(label)
                                        .cursor(Cursor::Pointer)
                                        .h(px(26.0))
                                        .px(px(9.0))
                                        .rounded(px(6.5))
                                        .items_center()
                                        .justify_center()
                                        .bg(move || {
                                            if active() {
                                                active_pill_bg()
                                            } else {
                                                rgba(0)
                                            }
                                        })
                                        .hover(|s| s.bg(tint(0x888888, 0x16)))
                                        .on_press(move || {
                                            touch.notify();
                                            let applied = crate::host::set_discover_cache_hours(hrs);
                                            cache_hours.set(applied);
                                        })
                                        .child(
                                            text(label)
                                                .font_family(EDITORIAL_SANS)
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_size(px(11.0))
                                                .text_color(move || {
                                                    if active() {
                                                        active_pill_text()
                                                    } else {
                                                        muted_col()
                                                    }
                                                }),
                                        )
                                },
                            ),
                        ),
                ),
        )
}

/// Page header (title + Theme + Desktop/TV segmented switches) plus contextual cards.
pub(super) fn top_section(
    kit: Kit,
    touch: TouchHook,
    page_key: Memo<Option<&'static str>>,
) -> impl IntoElement {
    let _ = accent_rgb;
    view()
        .gap(px(12.0))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(10.0))
                .pb(px(4.0))
                .child(
                    text(move || {
                        page_key
                            .get()
                            .map_or_else(|| tr("Settings"), crate::kit::settings_words::page)
                    })
                    .font_family(EDITORIAL_SANS)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(22.0))
                    .text_color(ink_col),
                )
                .child(view().flex_1())
                .child(theme_segmented_control(touch))
                .child(mode_segmented_control(touch)),
        )
        .child(when(
            move || matches!(page_key.get(), Some("general" | "appearance")),
            move || brand_and_telemetry_card(kit, touch),
        ))
        .child(when(
            move || page_key.get() == Some("general"),
            move || interaction_mode_card(kit, touch),
        ))
        .child(when(
            move || matches!(page_key.get(), Some("general" | "playback")),
            move || subtitle_engine_card(kit, touch),
        ))
        .child(when(
            move || matches!(page_key.get(), Some("general" | "playback")),
            move || ai_models_card(kit, touch),
        ))
        .child(when(
            move || page_key.get() == Some("about"),
            move || about_card(kit, touch),
        ))
}
