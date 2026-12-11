// [INPUT]: depends on `GuideStore`, `Kit`, `TouchHook`, `Scale`, `super::BrowseMode`, `super::channel::{monogram_color, monogram_text, no_logo, signal_cover_svg}`, `crate::kit::content_image::zap_logo_src`, `crate::kit::fonts::EDITORIAL_SANS`, and `crate::theme`.
// [OUTPUT]: exports `floating_dock` (YouTube x iQIYI slim labeled left navigation sidebar with Zap Liquid Glass Logo), `top_bar` (YouTube-style category filter chips + clickable Pill Search Bar + Cyan Clock), `wall` (borderless 16:9 cinema poster gallery, Video-ONLY), and `is_radio_channel`.
// [POS]: YouTube x Netflix x iQIYI desktop/tablet browse surface inside `crates/iptv-app/src/guide/grid`.
// [PROTOCOL]: Update this header on change, then check ../../../../GEMINI.md

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use iptv_presentation::browse::RailItem;
use iptv_presentation::lists::{ALL, FAVORITES, RECENT};
use nsh_core::prelude::*;

use crate::host::AsrModelDownloadState;

use crate::kit::facts::{Kit, TouchHook};
use crate::kit::fonts::EDITORIAL_SANS;
use crate::kit::i18n::tr;
use crate::kit::scale::Scale;
use crate::kit::ui_kit::APP_NAME;
use crate::stores::guide::{GuideCommand, GuideStore};
use crate::theme::{
    BRIGHT_TEXT, FOCUSED_CELL, FOCUSED_TEXT, GAP_CARD, GLASS_BG_ALPHA, GLASS_TOP_ALPHA, PAD_PAGE,
    RADIO_GREEN, RADIUS_CARD, RADIUS_PILL, RECORDING, SURFACE_BORDER_ALPHA, TEXT_SECONDARY_ALPHA,
    TS_CARD_NAME, TS_CARD_TAG, ZAP_AZURE, ZAP_CYAN,
};
use crate::tint;

use super::BrowseMode;
use super::channel::{monogram_color, monogram_text, no_logo, signal_cover_svg};

const WHITE: u32 = 0xFFFFFF;
const THUMB_H: f32 = 114.0;
const CARD_UNIT_H: f32 = 166.0;
const MAX_COLS: usize = 5;

pub(super) fn short_group_label(raw: &str) -> String {
    raw.split_once(" · ")
        .map_or(raw, |(_, rest)| rest)
        .trim()
        .to_owned()
}

pub(super) fn is_radio_group_label(raw: &str) -> bool {
    raw.contains("电台")
        || raw.contains("Radio")
        || raw.contains("中文精选")
        || raw.contains("Focus")
        || raw.contains("Unwind")
        || raw.contains("Jazz")
        || raw.contains("Classical")
        || raw.contains("Energy")
        || raw.contains("World")
}

pub(super) fn is_radio_channel(group_raw: &str, name: &str) -> bool {
    if group_raw.contains("电视") {
        return false;
    }
    if is_radio_group_label(group_raw) {
        return true;
    }
    name.contains("FM")
        || name.contains("广播")
        || name.contains("之声")
        || name.contains("Radio")
        || name.contains("SomaFM")
        || name.contains("Jazz24")
        || name.contains("FIP")
        || name.contains("KEXP")
        || name.contains("France Musique")
        || name.contains("Classic FM")
        || name.contains("WNYC")
        || name.contains("NPR")
        || name.contains("NTS")
        || name.contains("Swiss")
        || name.contains("Venice Classic")
        || name.contains("Lofi")
}

pub(super) fn search_icon_svg() -> nsh_core::element::ImageSrc {
    let stroke = if crate::host::light_mode() {
        "#475569"
    } else {
        "#EAEAEF"
    };
    let markup = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="{stroke}" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="11" cy="11" r="7"/><path d="M20 20l-4.2-4.2"/></svg>"##
    );
    nsh_core::element::ImageSrc::svg_markup(&markup)
}

fn nav_stroke(light: bool, active: bool) -> &'static str {
    if light {
        if active { "#171717" } else { "#666666" }
    } else if active {
        "#FAFAFA"
    } else {
        "#A1A1AA"
    }
}

/// Bespoke geometric vector SVG brand wordmark (`Zap`) — architectural Swiss/Vercel letterforms
/// with razor-sharp diagonal cut echoing the icon's lightning/origami motif. Zero system font reliance.
fn zap_wordmark_svg(light: bool) -> nsh_core::element::ImageSrc {
    let ink = if light { "#111111" } else { "#F5F5F7" };
    let dot = if crate::kit::layout::app_icon_crimson() {
        if light { "#C81E1E" } else { "#E53528" }
    } else if light {
        "#D44D00"
    } else {
        "#FF832B"
    };
    let m = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 24" fill="none">
  <path d="M2 5.2 H15.8 L15.8 7.5 L6.1 17.6 H16.2 V20.2 H1.8 V17.9 L11.5 7.8 H2 Z" fill="{ink}"/>
  <path fill-rule="evenodd" clip-rule="evenodd" d="M27.6 9.4 C24.3 9.4 21.8 11.7 21.8 15.0 C21.8 18.2 24.2 20.5 27.4 20.5 C29.3 20.5 30.8 19.6 31.6 18.4 V20.2 H34.4 V9.7 H31.6 V11.5 C30.8 10.3 29.4 9.4 27.6 9.4 Z M28.1 12.0 C30.0 12.0 31.5 13.3 31.5 15.0 C31.5 16.7 30.0 18.0 28.1 18.0 C26.2 18.0 24.7 16.7 24.7 15.0 C24.7 13.3 26.2 12.0 28.1 12.0 Z" fill="{ink}"/>
  <path fill-rule="evenodd" clip-rule="evenodd" d="M38.8 9.7 H41.6 V11.5 C42.4 10.3 43.9 9.4 45.8 9.4 C49.1 9.4 51.5 11.7 51.5 15.0 C51.5 18.2 49.1 20.5 45.8 20.5 C44.0 20.5 42.5 19.7 41.7 18.5 V23.6 H38.8 Z M45.2 12.0 C43.3 12.0 41.8 13.3 41.8 15.0 C41.8 16.7 43.3 18.0 45.2 18.0 C47.1 18.0 48.6 16.7 48.6 15.0 C48.6 13.3 47.1 12.0 45.2 12.0 Z" fill="{ink}"/>
  <circle cx="56.5" cy="18.2" r="2.2" fill="{dot}"/>
</svg>"##
    );
    nsh_core::element::ImageSrc::svg_markup(&m)
}

fn tv_icon_svg(light: bool, active: bool) -> nsh_core::element::ImageSrc {
    let s = nav_stroke(light, active);
    let m = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="{s}" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="5" width="18" height="12" rx="2.5"/><path d="M8 21h8M12 17v4"/></svg>"##
    );
    nsh_core::element::ImageSrc::svg_markup(&m)
}

fn radio_wave_icon_svg(light: bool, active: bool) -> nsh_core::element::ImageSrc {
    let s = nav_stroke(light, active);
    let m = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="{s}" stroke-width="2" stroke-linecap="round"><path d="M4.9 19.1C1 15.2 1 8.8 4.9 4.9M19.1 4.9c3.9 3.9 3.9 10.3 0 14.2M8.4 15.6c-2-2-2-5.2 0-7.2M15.6 8.4c2 2 2 5.2 0 7.2"/><circle cx="12" cy="12" r="1.8" fill="{s}"/></svg>"##
    );
    nsh_core::element::ImageSrc::svg_markup(&m)
}

fn compass_icon_svg(light: bool, active: bool) -> nsh_core::element::ImageSrc {
    let s = nav_stroke(light, active);
    let m = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="{s}" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="9"/><polygon points="16.24 7.76 14.12 14.12 7.76 16.24 9.88 9.88 16.24 7.76"/></svg>"##
    );
    nsh_core::element::ImageSrc::svg_markup(&m)
}

fn star_icon_svg(light: bool, active: bool) -> nsh_core::element::ImageSrc {
    let s = nav_stroke(light, active);
    let m = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="{s}" stroke-width="2" stroke-linejoin="round"><polygon points="12 3 14.9 8.9 21.4 9.8 16.7 14.4 17.8 20.9 12 17.8 6.2 20.9 7.3 14.4 2.6 9.8 9.1 8.9 12 3"/></svg>"##
    );
    nsh_core::element::ImageSrc::svg_markup(&m)
}

fn clock_icon_svg(light: bool, active: bool) -> nsh_core::element::ImageSrc {
    let s = nav_stroke(light, active);
    let m = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="{s}" stroke-width="2" stroke-linecap="round"><circle cx="12" cy="12" r="8.5"/><path d="M12 7.5V12l3 2"/></svg>"##
    );
    nsh_core::element::ImageSrc::svg_markup(&m)
}

fn sliders_icon_svg(light: bool, active: bool) -> nsh_core::element::ImageSrc {
    let s = nav_stroke(light, active);
    let fill = if light { "#E9EEF5" } else { "#07080B" };
    let m = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="{s}" stroke-width="2" stroke-linecap="round"><line x1="4" y1="7" x2="20" y2="7"/><circle cx="9" cy="7" r="2.2" fill="{fill}"/><line x1="4" y1="17" x2="20" y2="17"/><circle cx="15" cy="17" r="2.2" fill="{fill}"/></svg>"##
    );
    nsh_core::element::ImageSrc::svg_markup(&m)
}

fn theme_toggle_icon_svg(light: bool) -> nsh_core::element::ImageSrc {
    if light {
        // Moon icon -> switch to Dark
        nsh_core::element::ImageSrc::svg_markup(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#334155" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 3a6 6 0 0 0 9 9 9 9 0 1 1-9-9Z"/></svg>"##,
        )
    } else {
        // Sun icon -> switch to Light
        nsh_core::element::ImageSrc::svg_markup(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#EAEAEF" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="4"/><path d="M12 2v2M12 20v2M4.93 4.93l1.41 1.41M17.66 17.66l1.41 1.41M2 12h2M20 12h2M6.34 17.66l-1.41 1.41M19.07 4.93l-1.41 1.41"/></svg>"##,
        )
    }
}

fn plus_circle_icon_svg(light: bool) -> nsh_core::element::ImageSrc {
    let crimson = crate::kit::layout::app_icon_crimson();
    let s = match (light, crimson) {
        (true, true) => "#C81E1E",
        (true, false) => "#D44D00",
        (false, true) => "#FF564A",
        (false, false) => "#FF832B",
    };
    let m = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="{s}" stroke-width="2" stroke-linecap="round"><circle cx="12" cy="12" r="8.5"/><line x1="12" y1="8.2" x2="12" y2="15.8"/><line x1="8.2" y1="12" x2="15.8" y2="12"/></svg>"##
    );
    nsh_core::element::ImageSrc::svg_markup(&m)
}

fn select_entry_if_present(store: GuideStore, wanted: usize) {
    let visible = (store.hooks().visible_entries)();
    for idx in 0..visible.len() {
        if visible.entry(idx) == Some(wanted) {
            (store.hooks().tap_entry)(idx);
            return;
        }
    }
}

fn select_first_matching_group(store: GuideStore, want_radio: bool) {
    let visible = (store.hooks().visible_entries)();
    let catalog = (store.hooks().catalog)();
    for idx in 0..visible.len() {
        if let Some(entry) = visible.entry(idx) {
            if entry == ALL || entry == FAVORITES || entry == RECENT {
                continue;
            }
            let raw = crate::kit::listing_labels::entry_name(entry, &*catalog);
            if is_radio_group_label(&raw) == want_radio {
                (store.hooks().tap_entry)(idx);
                return;
            }
        }
    }
    select_entry_if_present(store, ALL);
}

/// Subtle, zero-jitter sidebar capsule shown only while the background Cohere ASR
/// model pre-download is running (or briefly for 4.5s once it completes).
fn asr_download_capsule(
    kit: Kit,
    touch: TouchHook,
    light_mode: Signal<bool>,
) -> impl IntoElement {
    if cfg!(feature = "test-support") {
        return view().into_element();
    }
    let dl_state = signal(crate::host::caption_snapshot().model_download);
    let just_ready = signal(false);
    let alive = Rc::new(Cell::new(true));
    let cleanup_alive = Rc::clone(&alive);
    cleanup(move || cleanup_alive.set(false));

    fn poll_asr(
        alive: Rc<Cell<bool>>,
        dl_state: Signal<AsrModelDownloadState>,
        just_ready: Signal<bool>,
    ) {
        let _task = set_timeout(Duration::from_millis(750), move || {
            if !alive.get() {
                return;
            }
            let was_downloading = dl_state.with_untracked(|s| {
                matches!(s, AsrModelDownloadState::Downloading { .. })
            });
            let next = crate::host::caption_snapshot().model_download;
            let now_ready = matches!(next, AsrModelDownloadState::Ready);
            if dl_state.with_untracked(|cur| *cur != next) {
                dl_state.set(next);
            }
            if was_downloading && now_ready {
                just_ready.set(true);
                let hide_alive = Rc::clone(&alive);
                let _hide = set_timeout(Duration::from_millis(4500), move || {
                    if hide_alive.get() {
                        just_ready.set(false);
                    }
                });
                return;
            }
            if crate::host::is_asr_model_download_active() {
                poll_asr(alive, dl_state, just_ready);
            }
        });
    }

    if crate::host::is_asr_model_download_active() {
        poll_asr(Rc::clone(&alive), dl_state, just_ready);
    }

    let pal = move || kit.with_theme(|t| t.desktop_palette(light_mode.get()));

    view()
        .child(when(
            move || {
                dl_state.with(|s| matches!(s, AsrModelDownloadState::Downloading { .. }))
            },
            move || {
                view()
                    .test_id("sidebar-asr-download-capsule")
                    .px(px(10.0))
                    .py(px(8.0))
                    .mb(px(4.0))
                    .rounded(px(9.0))
                    .border(px(1.0))
                    .border_color(move || {
                        let p = pal();
                        tint(p.accent_cyan, if p.light { 0x38 } else { 0x40 })
                    })
                    .bg(move || {
                        let p = pal();
                        tint(p.accent_cyan, if p.light { 0x10 } else { 0x14 })
                    })
                    .gap(px(6.0))
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                text(move || tr("Caption model"))
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .number_of_lines(1)
                                    .text_overflow(nsh_core::EllipsizeMode::Tail)
                                    .font_family(EDITORIAL_SANS)
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_size(px(11.0))
                                    .text_color(move || rgb(pal().text_primary)),
                            )
                            .child(
                                text(move || {
                                    dl_state.with(|s| match s {
                                        AsrModelDownloadState::Downloading { percent, .. } => {
                                            format!("{percent}%")
                                        }
                                        _ => String::new(),
                                    })
                                })
                                .font_family(EDITORIAL_SANS)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(10.5))
                                .text_color(move || rgb(pal().accent_cyan)),
                            )
                            .child(
                                view()
                                    .test_id("sidebar-asr-download-cancel")
                                    .role(AccessibilityRole::Button)
                                    .accessible(true)
                                    .label(move || tr("Cancel").to_owned())
                                    .cursor(Cursor::Pointer)
                                    .w(px(18.0))
                                    .h(px(18.0))
                                    .rounded(px(5.0))
                                    .items_center()
                                    .justify_center()
                                    .hover(|s| s.bg(tint(WHITE, 0x18)))
                                    .on_press(move || {
                                        touch.notify();
                                        crate::host::cancel_asr_model_download();
                                        dl_state.set(AsrModelDownloadState::NotInstalled);
                                    })
                                    .child(
                                        text("×")
                                            .font_family(EDITORIAL_SANS)
                                            .font_weight(FontWeight::BOLD)
                                            .text_size(px(12.0))
                                            .text_color(move || rgb(pal().text_secondary)),
                                    ),
                            ),
                    )
                    .child(
                        view()
                            .h(px(3.0))
                            .rounded(px(2.0))
                            .bg(move || {
                                let p = pal();
                                tint(p.border_rgb, if p.light { 0x36 } else { 0x26 })
                            })
                            .overflow_hidden()
                            .child(
                                view()
                                    .h(px(3.0))
                                    .w(move || {
                                        let pct = dl_state.with(|s| match s {
                                            AsrModelDownloadState::Downloading {
                                                percent, ..
                                            } => *percent,
                                            _ => 0,
                                        });
                                        percentage(f32::from(pct) / 100.0)
                                    })
                                    .bg(move || rgb(pal().accent_cyan)),
                            ),
                    )
            },
        ))
        .child(when(
            move || just_ready.get(),
            move || {
                view()
                    .test_id("sidebar-asr-ready-capsule")
                    .px(px(10.0))
                    .py(px(7.0))
                    .mb(px(4.0))
                    .rounded(px(9.0))
                    .border(px(1.0))
                    .border_color(tint(RADIO_GREEN, 0x48))
                    .bg(tint(RADIO_GREEN, 0x16))
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .child(
                        view()
                            .w(px(6.0))
                            .h(px(6.0))
                            .rounded(px(3.0))
                            .bg(rgb(RADIO_GREEN)),
                    )
                    .child(
                        text(move || tr("Offline captions ready"))
                            .flex_1()
                            .min_w(px(0.0))
                            .number_of_lines(1)
                            .text_overflow(nsh_core::EllipsizeMode::Tail)
                            .font_family(EDITORIAL_SANS)
                            .font_weight(FontWeight::MEDIUM)
                            .text_size(px(11.0))
                            .text_color(move || rgb(pal().text_primary)),
                    )
            },
        ))
        .into_element()
}

/// Redesigned 3+2 macOS desktop navigation sidebar (Primary: TV / Radio / Discover;
/// Personal: Favorites / Recents; Footer: Settings + Light/Dark Toggle + Quick Add).
/// Extends behind the macOS traffic-light titlebar seamlessly with internal safe-area inset.
pub(super) fn floating_dock(
    store: GuideStore,
    kit: Kit,
    touch: TouchHook,
    browse_mode: Signal<BrowseMode>,
    light_mode: Signal<bool>,
) -> impl IntoElement {
    let tap_rail_item = move |wanted: RailItem| {
        let items = (store.hooks().rail_items)();
        if let Some(idx) = items.iter().position(|&item| item == wanted) {
            (store.hooks().tap_rail)(idx);
        }
    };
    let pal = move || kit.with_theme(|t| t.desktop_palette(light_mode.get()));
    let sidebar_backdrop = if crate::host::MACOS && !cfg!(feature = "test-support") {
        let mut bd = nsh_core::MacOsBackdrop::default();
        bd.material = nsh_core::MacOsBackdropMaterial::Sidebar;
        bd.blending = nsh_core::MacOsBackdropBlending::WithinWindow;
        bd.state = nsh_core::MacOsBackdropState::FollowsWindowActiveState;
        Some(bd)
    } else {
        None
    };
    view()
        .test_id("zap-floating-dock")
        .w(px(164.0))
        .flex_shrink_0()
        .macos_backdrop(sidebar_backdrop)
        .border_r(px(1.0))
        .border_color(move || {
            let p = pal();
            tint(p.border_rgb, p.border_alpha)
        })
        .bg(move || {
            let p = pal();
            if p.light {
                tint(p.sidebar, 0xEA)
            } else {
                tint(p.sidebar, 0xE6)
            }
        })
        .px(px(12.0))
        .pb(px(10.0))
        .gap(px(2.5))
        // Seamless macOS traffic-light drag space (compact so bottom tools never clip)
        .child(
            view()
                .h(px(if crate::host::MACOS && !cfg!(feature = "test-support") {
                    34.0
                } else {
                    10.0
                }))
                .window_drag(true),
        )
        // Brand Identity Row (sits gracefully directly below macOS traffic lights)
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(9.0))
                .px(px(8.0))
                .pt(px(2.0))
                .pb(px(8.0))
                .window_drag(true)
                .cursor(Cursor::Pointer)
                .on_press(move || {
                    touch.notify();
                    browse_mode.set(BrowseMode::LiveTv);
                    select_entry_if_present(store, ALL);
                })
                .child(
                    image(move || crate::kit::content_image::zap_logo_src())
                        .w(px(26.0))
                        .h(px(26.0))
                        .object_fit(ResizeMode::Contain),
                )
                .child(
                    svg(move || zap_wordmark_svg(light_mode.get()))
                        .w(px(50.0))
                        .h(px(19.0)),
                ),
        )
        // Primary Content Domains (3): Live TV · Zap Radio · Discover
        .child(nav_item(
            touch,
            light_mode,
            kit,
            tv_icon_svg,
            move || tr("Live TV"),
            move || {
                (browse_mode.get() == BrowseMode::LiveTv
                    || browse_mode.get() == BrowseMode::Schedule)
                    && store.list_entry() != FAVORITES
                    && store.list_entry() != RECENT
            },
            ZAP_AZURE,
            move || {
                browse_mode.set(BrowseMode::LiveTv);
                let cur = store.list_entry();
                let catalog = (store.hooks().catalog)();
                let raw = crate::kit::listing_labels::entry_name(cur, &*catalog);
                if cur == FAVORITES || cur == RECENT || is_radio_group_label(&raw) {
                    select_entry_if_present(store, ALL);
                }
            },
        ))
        .child(nav_item(
            touch,
            light_mode,
            kit,
            radio_wave_icon_svg,
            move || tr("Zap Radio"),
            move || browse_mode.get() == BrowseMode::RadioStage,
            RADIO_GREEN,
            move || {
                browse_mode.set(BrowseMode::RadioStage);
                let cur = store.list_entry();
                let catalog = (store.hooks().catalog)();
                let raw = crate::kit::listing_labels::entry_name(cur, &*catalog);
                if !is_radio_group_label(&raw) {
                    select_first_matching_group(store, true);
                }
            },
        ))
        .child(nav_item(
            touch,
            light_mode,
            kit,
            compass_icon_svg,
            move || tr("Discover"),
            move || browse_mode.get() == BrowseMode::Discover,
            ZAP_CYAN,
            move || browse_mode.set(BrowseMode::Discover),
        ))
        // Subtle divider separating Primary Domains from Personal Library (2)
        .child(
            view()
                .h(px(1.0))
                .mx(px(8.0))
                .my(px(6.0))
                .bg(move || {
                    let p = pal();
                    tint(p.border_rgb, p.border_alpha)
                }),
        )
        .child(nav_item(
            touch,
            light_mode,
            kit,
            star_icon_svg,
            move || tr("Favorites"),
            move || {
                browse_mode.get() != BrowseMode::Discover && store.list_entry() == FAVORITES
            },
            ZAP_AZURE,
            move || {
                browse_mode.set(BrowseMode::LiveTv);
                select_entry_if_present(store, FAVORITES);
            },
        ))
        .child(nav_item(
            touch,
            light_mode,
            kit,
            clock_icon_svg,
            move || tr("Recently watched"),
            move || browse_mode.get() != BrowseMode::Discover && store.list_entry() == RECENT,
            ZAP_AZURE,
            move || {
                browse_mode.set(BrowseMode::LiveTv);
                select_entry_if_present(store, RECENT);
            },
        ))
        .child(view().flex_1())
        .child(asr_download_capsule(kit, touch, light_mode))
        .child(view().h(px(1.0)).my(px(6.0)).bg(move || {
            let p = pal();
            tint(p.border_rgb, p.border_alpha)
        }))
        // Minimalist Footer Row: Settings + Theme Toggle (playlist import lives quietly inside the playlist dropdown & Settings)
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(4.0))
                .child(
                    view()
                        .role(AccessibilityRole::Tab)
                        .accessible(true)
                        .label(move || tr("Settings").to_owned())
                        .cursor(Cursor::Pointer)
                        .flex_1()
                        .min_w(px(0.0))
                        .h(px(34.0))
                        .px(px(10.0))
                        .rounded(px(9.0))
                        .flex_row()
                        .items_center()
                        .gap(px(10.0))
                        .bg(tint(WHITE, 0x00))
                        .hover(|s| s.bg(tint(0x888888, 0x16)))
                        .on_press(move || {
                            touch.notify();
                            tap_rail_item(RailItem::Settings);
                        })
                        .child(
                            svg(move || sliders_icon_svg(light_mode.get(), false))
                                .w(px(15.5))
                                .h(px(15.5))
                                .flex_shrink_0(),
                        )
                        .child(
                            text(move || tr("Settings"))
                                .flex_1()
                                .min_w(px(0.0))
                                .number_of_lines(1)
                                .text_overflow(nsh_core::EllipsizeMode::Tail)
                                .font_family(EDITORIAL_SANS)
                                .font_weight(FontWeight::MEDIUM)
                                .text_size(px(13.0))
                                .text_color(move || rgb(pal().text_secondary)),
                        ),
                )
                .child(
                    view()
                        .test_id("sidebar-theme-toggle")
                        .role(AccessibilityRole::Button)
                                .accessible(true)
                                .label(move || {
                                    if light_mode.get() {
                                        tr("Dark mode").to_owned()
                                    } else {
                                        tr("Light mode").to_owned()
                                    }
                                })
                                .cursor(Cursor::Pointer)
                                .w(px(32.0))
                                .h(px(32.0))
                                .flex_shrink_0()
                                .rounded(px(8.0))
                                .bg(tint(WHITE, 0x00))
                                .hover(|s| s.bg(tint(WHITE, 0x12)))
                                .items_center()
                                .justify_center()
                                .on_press(move || {
                                    touch.notify();
                                    let next = crate::kit::layout::set_light_mode(
                                        !light_mode.get_untracked(),
                                    );
                                    light_mode.set(next);
                                })
                        .child(
                            svg(move || theme_toggle_icon_svg(light_mode.get()))
                                .w(px(15.0))
                                .h(px(15.0)),
                        ),
                ),
        )
}

#[allow(clippy::too_many_arguments)]
fn nav_item(
    touch: TouchHook,
    light_mode: Signal<bool>,
    kit: Kit,
    icon: fn(bool, bool) -> nsh_core::element::ImageSrc,
    label: impl Fn() -> &'static str + Copy + 'static,
    active: impl Fn() -> bool + Copy + 'static,
    accent: u32,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    let pal = move || kit.with_theme(|t| t.desktop_palette(light_mode.get()));
    view()
        .role(AccessibilityRole::Tab)
        .accessible(true)
        .label(move || label().to_owned())
        .cursor(Cursor::Pointer)
        .h(px(33.0))
        .px(px(10.0))
        .rounded(px(9.0))
        .flex_row()
        .items_center()
        .gap(px(10.0))
        .bg(move || {
            let p = pal();
            let _ = accent;
            if active() {
                if p.light {
                    tint(0x000000, 0x10)
                } else {
                    tint(0xFFFFFF, 0x16)
                }
            } else {
                tint(WHITE, 0x00)
            }
        })
        .hover(|s| s.bg(tint(0x888888, 0x14)))
        .on_press(move || {
            touch.notify();
            on_press();
        })
        .child(
            svg(move || icon(light_mode.get(), active()))
                .w(px(15.5))
                .h(px(15.5))
                .flex_shrink_0(),
        )
        .child(
            text(label)
                .flex_1()
                .min_w(px(0.0))
                .number_of_lines(1)
                .text_overflow(nsh_core::EllipsizeMode::Tail)
                .font_family(EDITORIAL_SANS)
                .font_weight(FontWeight::MEDIUM)
                .text_size(px(13.0))
                .text_color(move || {
                    let p = pal();
                    if active() {
                        rgb(p.text_primary)
                    } else {
                        rgb(p.text_secondary)
                    }
                }),
        )
}

/// YouTube x iQIYI Category Filter Chips + Clickable Pill Search Bar + Crisp Cyan Clock.
pub(super) fn top_bar(
    store: GuideStore,
    kit: Kit,
    touch: TouchHook,
    browse_mode: Signal<BrowseMode>,
) -> impl IntoElement {
    let entries = computed(move || {
        (store.hooks().guide_data)();
        let mode = browse_mode.get();
        let visible = (store.hooks().visible_entries)();
        let catalog = (store.hooks().catalog)();
        (0..visible.len())
            .filter_map(|i| {
                let entry = visible.entry(i)?;
                let raw = crate::kit::listing_labels::entry_name(entry, &*catalog);
                let is_radio_grp = is_radio_group_label(&raw);
                match mode {
                    BrowseMode::LiveTv => {
                        if entry == FAVORITES || entry == RECENT || is_radio_grp {
                            return None;
                        }
                    }
                    BrowseMode::RadioStage => {
                        if !is_radio_grp {
                            return None;
                        }
                    }
                    BrowseMode::Discover | BrowseMode::Schedule => {}
                }
                let display = if entry == ALL && mode == BrowseMode::LiveTv {
                    tr("All channels").to_owned()
                } else {
                    short_group_label(&raw)
                };
                Some((i, entry, display))
            })
            .collect::<Vec<_>>()
    });
    let tap_search = move || {
        let items = (store.hooks().rail_items)();
        if let Some(idx) = items.iter().position(|&item| item == RailItem::Search) {
            (store.hooks().tap_rail)(idx);
        }
    };
    let clock_str = move || crate::clock(store.focus_now());

    view()
        .test_id("zap-browse-toolbar")
        .flex_row()
        .items_center()
        .gap(px(14.0))
        .px(px(PAD_PAGE))
        .py(px(12.0))
        .bg(move || crate::guide::panels::grid_fill(store, kit.with_theme(|t| t.background.window)))
        // YouTube-style Category Chips
        .child(
            scroll()
                .horizontal()
                .scrollbar(false)
                .flex_1()
                .min_w(px(0.0))
                .child(dynamic(move || {
                    let list = entries.get();
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .children(list.into_iter().map(move |(idx, entry, label)| {
                            let active = move || store.list_entry() == entry;
                            view()
                                .role(AccessibilityRole::Tab)
                                .accessible(true)
                                .label(label.clone())
                                .cursor(Cursor::Pointer)
                                .px(px(14.0))
                                .py(px(6.5))
                                .rounded(px(RADIUS_PILL))
                                .border(px(1.0))
                                .border_color(move || {
                                    if active() {
                                        tint(WHITE, 0x00)
                                    } else {
                                        tint(WHITE, GLASS_TOP_ALPHA)
                                    }
                                })
                                .bg(move || {
                                    if active() {
                                        rgb(FOCUSED_CELL)
                                    } else {
                                        tint(kit.with_theme(|t| t.background.panel), GLASS_BG_ALPHA)
                                    }
                                })
                                .hover(|s| s.border_color(tint(WHITE, 0x44)))
                                .on_press(move || {
                                    touch.notify();
                                    (store.hooks().tap_entry)(idx);
                                })
                                .child(
                                    text(label)
                                        .number_of_lines(1)
                                        .font_family(EDITORIAL_SANS)
                                        .font_weight(FontWeight::BOLD)
                                        .text_size(px(12.5))
                                        .text_color(move || {
                                            rgb(if active() { FOCUSED_TEXT } else { BRIGHT_TEXT })
                                        }),
                                )
                        }))
                })),
        )
        // YouTube / iQIYI Pill Search Box + Cyan Digital Clock
        .child(
            view()
                .flex_row()
                .items_center()
                .flex_shrink_0()
                .gap(px(12.0))
                .child(
                    view()
                        .role(AccessibilityRole::Button)
                        .accessible(true)
                        .label(move || tr("Search").to_owned())
                        .cursor(Cursor::Pointer)
                        .w(px(210.0))
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .px(px(14.0))
                        .py(px(6.5))
                        .rounded(px(RADIUS_PILL))
                        .border(px(1.0))
                        .border_color(tint(WHITE, GLASS_TOP_ALPHA))
                        .bg(move || tint(kit.with_theme(|t| t.background.panel), GLASS_BG_ALPHA))
                        .hover(|s| s.border_color(tint(ZAP_CYAN, 0x77)))
                        .on_press(move || {
                            touch.notify();
                            tap_search();
                        })
                        .child(svg(search_icon_svg()).w(px(13.0)).h(px(13.0)))
                        .child(
                            text(move || tr("Channel, number or program"))
                                .flex_1()
                                .number_of_lines(1)
                                .text_overflow(nsh_core::EllipsizeMode::Tail)
                                .font_family(EDITORIAL_SANS)
                                .text_size(px(12.0))
                                .text_color(tint(WHITE, 0x88)),
                        ),
                )
                .child(
                    text(clock_str)
                        .font_family(EDITORIAL_SANS)
                        .font_weight(FontWeight::BOLD)
                        .text_size(px(16.0))
                        .text_color(rgb(ZAP_CYAN)),
                ),
        )
}

/// YouTube x Apple TV+ x iQIYI Borderless 16:9 Cinema Poster Gallery (Video-ONLY).
pub(super) fn wall(store: GuideStore, kit: Kit, touch: TouchHook, size: Scale) -> impl IntoElement {
    let columns = signal(4usize);
    let video_rows = computed(move || {
        (store.hooks().guide_data)();
        let len = store.list_len();
        let entry = store.list_entry();
        let catalog = (store.hooks().catalog)();
        if entry == FAVORITES || entry == RECENT {
            return (0..len).collect::<Vec<_>>();
        }
        (0..len)
            .filter(|&row| {
                let Some(ch) = store.list_channel(row) else {
                    return false;
                };
                let name = catalog.channel_name(ch);
                let grp = catalog
                    .channel_group_label(ch)
                    .map(crate::kit::listing_labels::group)
                    .unwrap_or_default();
                !is_radio_channel(&grp, &name)
            })
            .collect::<Vec<_>>()
    });
    let row_count = computed(move || {
        let cols = columns.get().max(1);
        video_rows.with(|v| v.len().div_ceil(cols))
    });
    view()
        .test_id("zap-channel-card-wall")
        .flex_1()
        .min_h(px(0.0))
        .px(px(PAD_PAGE))
        .pt(px(2.0))
        .on_layout(move |b: &Bounds<Points>| {
            let w = b.size.width.0;
            let cols = if w >= 1340.0 {
                5
            } else if w >= 920.0 {
                4
            } else if w >= 620.0 {
                3
            } else if w >= 380.0 {
                2
            } else {
                1
            };
            if columns.get_untracked() != cols {
                columns.set(cols);
            }
        })
        .child(
            list(
                move || row_count.get(),
                move |row| {
                    view()
                        .flex_row()
                        .gap(px(GAP_CARD + 4.0))
                        .pb(px(GAP_CARD + 6.0))
                        .children((0..MAX_COLS).map(move |col| {
                            when(
                                move || col < columns.get(),
                                move || {
                                    let slot = move || row.index() * columns.get() + col;
                                    let real_row =
                                        move || video_rows.with(|v| v.get(slot()).copied());
                                    when(
                                        move || real_row().is_some(),
                                        move || {
                                            channel_poster(store, kit, touch, size, move || {
                                                real_row().unwrap_or(0)
                                            })
                                        },
                                    )
                                    .otherwise(|| view().flex_1())
                                },
                            )
                        }))
                },
            )
            .estimated_item_size(move || px(CARD_UNIT_H + GAP_CARD + 6.0))
            .flex_1(),
        )
}

fn channel_poster(
    store: GuideStore,
    _kit: Kit,
    touch: TouchHook,
    _size: Scale,
    index: impl Fn() -> usize + Copy + 'static,
) -> impl IntoElement {
    let channel = computed(move || {
        (store.hooks().guide_data)();
        store.list_channel(index())
    });
    let playing =
        move || channel.get().is_some() && (store.hooks().playing_channel)() == channel.get();
    let favorited = move || {
        channel
            .get()
            .is_some_and(|ch| (store.hooks().favorites_contains)(ch))
    };
    let name = move || {
        (store.hooks().guide_data)();
        channel
            .get()
            .map(|ch| (store.hooks().catalog)().channel_name(ch))
            .unwrap_or_default()
    };
    let group_raw = move || {
        (store.hooks().guide_data)();
        channel
            .get()
            .and_then(|ch| (store.hooks().catalog)().channel_group_label(ch))
            .map(crate::kit::listing_labels::group)
            .unwrap_or_default()
    };
    let group_tag = move || short_group_label(&group_raw());
    let has_logo = move || {
        (store.hooks().guide_data)();
        channel
            .get()
            .and_then(|ch| (store.hooks().catalog)().channel_logo(ch))
            .is_some_and(|url| !url.is_empty())
    };
    let logo = move || {
        (store.hooks().guide_data)();
        channel
            .get()
            .and_then(|ch| (store.hooks().catalog)().channel_logo(ch))
            .unwrap_or_else(no_logo)
    };
    let is_4k = move || name().contains("4K");
    let is_audio = move || is_radio_channel(&group_raw(), &name());
    let lang_code = move || crate::kit::listing_labels::detect_channel_language(&group_raw(), &name());
    let lang_pill = move || crate::kit::listing_labels::language_badge(lang_code());

    // Borderless YouTube / Apple TV+ / iQIYI poster unit (clean 16:9 cover + open typography below)
    view()
        .test_id("zap-channel-card")
        .role(AccessibilityRole::Button)
        .accessible(true)
        .label(name)
        .cursor(Cursor::Pointer)
        .flex_1()
        .min_w(px(0.0))
        .gap(px(8.0))
        .on_press(move || {
            touch.notify();
            if playing() {
                let hooks = store.hooks();
                (hooks.enter_fullscreen)();
                (hooks.show_playing_panel)();
                return;
            }
            (store.hooks().forgo_preview)();
            let list_view = (store.hooks().list_view)();
            let now = store.focus_now_untracked();
            store.command(GuideCommand::Tap {
                row: index(),
                minute: now,
                view: list_view,
            });
            (store.hooks().watch_focused)();
        })
        .on_context_menu(move |_: &nsh_core::ContextMenuEvent| {
            if let Some(ch) = channel.get() {
                (store.hooks().forgo_preview)();
                touch.notify();
                (store.hooks().open_menu_at)(ch);
            }
        })
        // 16:9 Rounded Cinema Poster Thumbnail
        .child(
            view()
                .h(px(THUMB_H))
                .w_full()
                .rounded(px(RADIUS_CARD - 2.0))
                .overflow_hidden()
                // Constant 1.5px rim guarantees zero hover jitter.
                .border(px(1.5))
                .border_color(move || {
                    if playing() {
                        rgb(ZAP_CYAN)
                    } else {
                        tint(WHITE, SURFACE_BORDER_ALPHA)
                    }
                })
                .hover(|s| s.border_color(tint(ZAP_CYAN, 0xB8)))
                .items_center()
                .justify_center()
                .child(
                    svg(move || signal_cover_svg(&group_raw(), &name()))
                        .absolute()
                        .inset_0(),
                )
                .child(when(has_logo, move || {
                    image(crate::kit::content_image::source(logo))
                        .w(px(82.0))
                        .h(px(50.0))
                        .object_fit(ResizeMode::Contain)
                }))
                .child(when(
                    move || !has_logo(),
                    move || {
                        view()
                            .w(px(52.0))
                            .h(px(52.0))
                            .rounded(px(14.0))
                            .border(px(1.0))
                            .border_color(tint(WHITE, 0x34))
                            .bg(move || tint(monogram_color(&name()), 0xCC))
                            .items_center()
                            .justify_center()
                            .child(
                                text(move || monogram_text(&name()))
                                    .number_of_lines(1)
                                    .font_family(EDITORIAL_SANS)
                                    .font_weight(FontWeight::BOLD)
                                    .text_size(px(17.0))
                                    .text_color(rgb(BRIGHT_TEXT)),
                            )
                    },
                ))
                // Top-right crisp language pill (中文 / EN / JA / KO / FR / ES / DE / IT)
                .child(
                    view()
                        .absolute()
                        .top(px(8.0))
                        .right(px(8.0))
                        .px(px(6.0))
                        .py(px(2.0))
                        .rounded(px(5.0))
                        .border(px(1.0))
                        .border_color(move || {
                            if lang_code() == "zh" {
                                tint(WHITE, 0x24)
                            } else {
                                tint(ZAP_CYAN, 0x4A)
                            }
                        })
                        .bg(tint(0x07080B, 0xB8))
                        .child(
                            text(lang_pill)
                                .font_family(EDITORIAL_SANS)
                                .font_weight(FontWeight::BOLD)
                                .text_size(px(9.5))
                                .text_color(move || {
                                    if lang_code() == "zh" {
                                        tint(WHITE, 0xCC)
                                    } else {
                                        rgb(ZAP_CYAN)
                                    }
                                }),
                        ),
                )
                // Bottom-right crisp YouTube-style quality / LIVE badge
                .child(
                    view()
                        .absolute()
                        .bottom(px(8.0))
                        .right(px(8.0))
                        .px(px(6.5))
                        .py(px(2.5))
                        .rounded(px(5.0))
                        .bg(move || {
                            if playing() {
                                rgb(if is_audio() { RADIO_GREEN } else { RECORDING })
                            } else if is_4k() {
                                rgb(ZAP_AZURE)
                            } else {
                                tint(0x07080B, 0xBA)
                            }
                        })
                        .child(
                            text(move || {
                                if playing() {
                                    tr("LIVE")
                                } else if is_audio() {
                                    "FM"
                                } else if is_4k() {
                                    "4K"
                                } else {
                                    "HD"
                                }
                            })
                            .font_family(EDITORIAL_SANS)
                            .font_weight(FontWeight::BOLD)
                            .text_size(px(10.0))
                            .text_color(rgb(BRIGHT_TEXT)),
                        ),
                )
                .child(when(favorited, move || {
                    text("★")
                        .absolute()
                        .top(px(8.0))
                        .left(px(10.0))
                        .font_family(EDITORIAL_SANS)
                        .text_size(px(13.0))
                        .text_color(rgb(crate::theme::ZAP_GOLD))
                })),
        )
        // Clean Borderless Editorial Typography Below Thumbnail
        .child(
            view()
                .px(px(2.0))
                .gap(px(2.5))
                .child(
                    text(name)
                        .number_of_lines(1)
                        .text_overflow(nsh_core::EllipsizeMode::Tail)
                        .font_family(EDITORIAL_SANS)
                        .font_weight(FontWeight::BOLD)
                        .text_size(px(TS_CARD_NAME))
                        .text_color(move || rgb(if playing() { ZAP_CYAN } else { BRIGHT_TEXT })),
                )
                .child(
                    text(move || {
                        if playing() {
                            format!("● {}", tr("Now playing"))
                        } else {
                            group_tag()
                        }
                    })
                    .number_of_lines(1)
                    .text_overflow(nsh_core::EllipsizeMode::Tail)
                    .font_family(EDITORIAL_SANS)
                    .text_size(px(TS_CARD_TAG))
                    .text_color(move || {
                        if playing() {
                            rgb(RADIO_GREEN)
                        } else {
                            tint(WHITE, TEXT_SECONDARY_ALPHA)
                        }
                    }),
                ),
        )
}
