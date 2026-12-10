// [INPUT]: depends on `GuideStore`, `Kit`, `TouchHook`, `Scale`, `super::BrowseMode`, `super::channel::{monogram_color, monogram_text, no_logo, signal_cover_svg}`, `crate::kit::content_image::zap_logo_src`, `crate::kit::fonts::EDITORIAL_SANS`, and `crate::theme`.
// [OUTPUT]: exports `floating_dock` (OwnTV-inspired left floating vertical pill dock with Liquid Glass Zap Logo), `top_bar` (strictly media-separated category pills + OwnTV top-right Resume pill & Cyan Clock), `wall` (Video-ONLY 16:10 Signal-Cover card wall), and `is_radio_channel`.
// [POS]: OwnTV-inspired desktop/tablet browse surface inside `crates/iptv-app/src/guide/grid`.
// [PROTOCOL]: Update this header on change, then check ../../../../GEMINI.md

use iptv_presentation::browse::RailItem;
use iptv_presentation::lists::{ALL, FAVORITES, RECENT};
use nsh_core::prelude::*;

use crate::kit::facts::{Kit, TouchHook};
use crate::kit::fonts::EDITORIAL_SANS;
use crate::kit::i18n::tr;
use crate::kit::scale::Scale;
use crate::stores::guide::{GuideCommand, GuideStore};
use crate::theme::{
    BRIGHT_TEXT, CARD_H_16X10, FOCUSED_CELL, FOCUSED_TEXT, GAP_CARD, GLASS_BG_ALPHA,
    GLASS_TOP_ALPHA, PAD_PAGE, RADIO_GREEN, RADIUS_CARD, RADIUS_PILL, RECORDING,
    SURFACE_BORDER_ALPHA, TEXT_SECONDARY_ALPHA, TS_CARD_NAME, TS_CARD_TAG, ZAP_AZURE, ZAP_CYAN,
};
use crate::tint;

use super::BrowseMode;
use super::channel::{monogram_color, monogram_text, no_logo, signal_cover_svg};

const WHITE: u32 = 0xFFFFFF;
const COVER_H: f32 = 80.0;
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

fn search_icon_svg() -> nsh_core::element::ImageSrc {
    nsh_core::element::ImageSrc::svg_markup(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#EAEAEF" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="11" cy="11" r="7"/><path d="M20 20l-4.2-4.2"/></svg>"##,
    )
}

fn tv_icon_svg() -> nsh_core::element::ImageSrc {
    nsh_core::element::ImageSrc::svg_markup(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#FFFFFF" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="5" width="18" height="12" rx="2.5"/><path d="M8 21h8M12 17v4"/></svg>"##,
    )
}

fn radio_wave_icon_svg() -> nsh_core::element::ImageSrc {
    nsh_core::element::ImageSrc::svg_markup(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#FFFFFF" stroke-width="2" stroke-linecap="round"><path d="M4.9 19.1C1 15.2 1 8.8 4.9 4.9M19.1 4.9c3.9 3.9 3.9 10.3 0 14.2M8.4 15.6c-2-2-2-5.2 0-7.2M15.6 8.4c2 2 2 5.2 0 7.2"/><circle cx="12" cy="12" r="1.8" fill="#FFFFFF"/></svg>"##,
    )
}

fn schedule_icon_svg() -> nsh_core::element::ImageSrc {
    nsh_core::element::ImageSrc::svg_markup(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#EAEAEF" stroke-width="2" stroke-linecap="round"><rect x="3" y="4" width="18" height="16" rx="2.5"/><line x1="3" y1="10" x2="21" y2="10"/><line x1="9" y1="10" x2="9" y2="20"/></svg>"##,
    )
}

fn star_icon_svg() -> nsh_core::element::ImageSrc {
    nsh_core::element::ImageSrc::svg_markup(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#EAEAEF" stroke-width="2" stroke-linejoin="round"><polygon points="12 3 14.9 8.9 21.4 9.8 16.7 14.4 17.8 20.9 12 17.8 6.2 20.9 7.3 14.4 2.6 9.8 9.1 8.9 12 3"/></svg>"##,
    )
}

fn sliders_icon_svg() -> nsh_core::element::ImageSrc {
    nsh_core::element::ImageSrc::svg_markup(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#EAEAEF" stroke-width="2" stroke-linecap="round"><line x1="4" y1="7" x2="20" y2="7"/><circle cx="9" cy="7" r="2.2" fill="#07080B"/><line x1="4" y1="17" x2="20" y2="17"/><circle cx="15" cy="17" r="2.2" fill="#07080B"/></svg>"##,
    )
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

/// OwnTV-inspired floating left vertical glass pill dock with Zap Liquid Glass Logo.
pub(super) fn floating_dock(
    store: GuideStore,
    kit: Kit,
    touch: TouchHook,
    browse_mode: Signal<BrowseMode>,
) -> impl IntoElement {
    let tap_rail_item = move |wanted: RailItem| {
        let items = (store.hooks().rail_items)();
        if let Some(idx) = items.iter().position(|&item| item == wanted) {
            (store.hooks().tap_rail)(idx);
        }
    };
    view()
        .test_id("zap-floating-dock")
        .w(px(74.0))
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .py(px(14.0))
        .child(
            view()
                .w(px(52.0))
                .py(px(10.0))
                .rounded(px(26.0))
                .border(px(1.0))
                .border_color(tint(WHITE, GLASS_TOP_ALPHA))
                .bg(move || tint(kit.with_theme(|t| t.background.panel), 0xE6))
                .items_center()
                .gap(px(8.0))
                // Top Brand Logo (Liquid Glass Zap Squircle)
                .child(
                    view()
                        .w(px(36.0))
                        .h(px(36.0))
                        .rounded(px(10.0))
                        .overflow_hidden()
                        .items_center()
                        .justify_center()
                        .cursor(Cursor::Pointer)
                        .on_press(move || {
                            touch.notify();
                            browse_mode.set(BrowseMode::LiveTv);
                            select_entry_if_present(store, ALL);
                        })
                        .child(
                            image(crate::kit::content_image::zap_logo_src())
                                .w(px(36.0))
                                .h(px(36.0))
                                .object_fit(ResizeMode::Contain),
                        ),
                )
                .child(view().w(px(22.0)).h(px(1.0)).bg(tint(WHITE, 0x1A)))
                // Search
                .child(dock_button(
                    touch,
                    search_icon_svg,
                    move || tr("Search"),
                    || false,
                    ZAP_AZURE,
                    move || tap_rail_item(RailItem::Search),
                ))
                // Live TV (Video ONLY)
                .child(dock_button(
                    touch,
                    tv_icon_svg,
                    move || tr("Live TV"),
                    move || browse_mode.get() == BrowseMode::LiveTv && store.list_entry() != FAVORITES,
                    ZAP_AZURE,
                    move || {
                        browse_mode.set(BrowseMode::LiveTv);
                        let cur = store.list_entry();
                        let catalog = (store.hooks().catalog)();
                        let raw = crate::kit::listing_labels::entry_name(cur, &*catalog);
                        if cur == FAVORITES || is_radio_group_label(&raw) {
                            select_entry_if_present(store, ALL);
                        }
                    },
                ))
                // Zap Radio (Audio ONLY + 24-Band FFT Spectrum Visualizer)
                .child(dock_button(
                    touch,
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
                // EPG Schedule
                .child(dock_button(
                    touch,
                    schedule_icon_svg,
                    move || tr("Schedule"),
                    move || browse_mode.get() == BrowseMode::Schedule,
                    ZAP_AZURE,
                    move || browse_mode.set(BrowseMode::Schedule),
                ))
                // Favorites
                .child(dock_button(
                    touch,
                    star_icon_svg,
                    move || tr("Favorites"),
                    move || store.list_entry() == FAVORITES,
                    ZAP_AZURE,
                    move || {
                        browse_mode.set(BrowseMode::LiveTv);
                        select_entry_if_present(store, FAVORITES);
                    },
                ))
                .child(view().w(px(22.0)).h(px(1.0)).bg(tint(WHITE, 0x1A)))
                // Settings
                .child(dock_button(
                    touch,
                    sliders_icon_svg,
                    move || tr("Settings"),
                    || false,
                    ZAP_AZURE,
                    move || tap_rail_item(RailItem::Settings),
                )),
        )
}

fn dock_button(
    touch: TouchHook,
    icon: fn() -> nsh_core::element::ImageSrc,
    label: impl Fn() -> &'static str + Copy + 'static,
    active: impl Fn() -> bool + Copy + 'static,
    active_hex: u32,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    view()
        .role(AccessibilityRole::Button)
        .accessible(true)
        .label(move || label().to_owned())
        .cursor(Cursor::Pointer)
        .w(px(38.0))
        .h(px(38.0))
        .rounded(px(19.0))
        .border(px(1.0))
        .border_color(move || {
            if active() {
                tint(ZAP_CYAN, 0x66)
            } else {
                tint(WHITE, 0x00)
            }
        })
        .bg(move || {
            if active() {
                rgb(active_hex)
            } else {
                tint(WHITE, 0x00)
            }
        })
        .hover(|s| s.border_color(tint(WHITE, 0x3A)))
        .items_center()
        .justify_center()
        .on_press(move || {
            touch.notify();
            on_press();
        })
        .child(svg(icon()).w(px(18.0)).h(px(18.0)))
}

/// Media-separated category pill bar + OwnTV top-right Now Playing pill & Cyan Clock.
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
                        if is_radio_grp {
                            return None;
                        }
                    }
                    BrowseMode::RadioStage => {
                        if entry != FAVORITES && !is_radio_grp {
                            return None;
                        }
                    }
                    BrowseMode::Schedule => {}
                }
                let display = if entry == ALL && mode == BrowseMode::LiveTv {
                    tr("Live TV").to_owned()
                } else {
                    short_group_label(&raw)
                };
                Some((i, entry, display))
            })
            .collect::<Vec<_>>()
    });
    let playing_name = move || {
        (store.hooks().guide_data)();
        (store.hooks().playing_channel)()
            .map(|ch| (store.hooks().catalog)().channel_name(ch))
            .unwrap_or_default()
    };
    let clock_str = move || crate::clock(store.focus_now());

    view()
        .test_id("zap-browse-toolbar")
        .flex_row()
        .items_center()
        .gap(px(12.0))
        .pr(px(PAD_PAGE))
        .pl(px(4.0))
        .py(px(10.0))
        .bg(move || {
            crate::guide::panels::grid_fill(store, kit.with_theme(|t| t.background.window))
        })
        .child(
            scroll()
                .horizontal()
                .scrollbar(false)
                .flex_1()
                .min_w(px(0.0))
                .child(dynamic(move || {
                    let list = entries.get();
                    view().flex_row().items_center().gap(px(8.0)).children(
                        list.into_iter().map(move |(idx, entry, label)| {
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
                                        tint(
                                            kit.with_theme(|t| t.background.panel),
                                            GLASS_BG_ALPHA,
                                        )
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
                                            rgb(if active() {
                                                FOCUSED_TEXT
                                            } else {
                                                BRIGHT_TEXT
                                            })
                                        }),
                                )
                        }),
                    )
                })),
        )
        // OwnTV Top-Right Floating Status: Resume Playing Pill + Crisp Liquid-Cyan Clock
        .child(
            view()
                .flex_row()
                .items_center()
                .flex_shrink_0()
                .gap(px(10.0))
                .child(when(
                    move || !playing_name().is_empty(),
                    move || {
                        view()
                            .role(AccessibilityRole::Button)
                            .accessible(true)
                            .label(playing_name)
                            .cursor(Cursor::Pointer)
                            .flex_row()
                            .items_center()
                            .gap(px(6.0))
                            .px(px(12.0))
                            .py(px(6.0))
                            .rounded(px(RADIUS_PILL))
                            .border(px(1.0))
                            .border_color(tint(ZAP_CYAN, 0x44))
                            .bg(move || {
                                tint(kit.with_theme(|t| t.background.panel), GLASS_BG_ALPHA)
                            })
                            .hover(|s| s.border_color(tint(ZAP_CYAN, 0x99)))
                            .on_press(move || {
                                touch.notify();
                                let hooks = store.hooks();
                                (hooks.enter_fullscreen)();
                                (hooks.show_playing_panel)();
                            })
                            .child(
                                view()
                                    .w(px(6.0))
                                    .h(px(6.0))
                                    .rounded(px(3.0))
                                    .bg(rgb(RADIO_GREEN)),
                            )
                            .child(
                                text(move || format!("▶  {}", playing_name()))
                                    .max_w(px(180.0))
                                    .number_of_lines(1)
                                    .text_overflow(nsh_core::EllipsizeMode::Tail)
                                    .font_family(EDITORIAL_SANS)
                                    .font_weight(FontWeight::BOLD)
                                    .text_size(px(12.0))
                                    .text_color(rgb(BRIGHT_TEXT)),
                            )
                    },
                ))
                .child(
                    text(clock_str)
                        .font_family(EDITORIAL_SANS)
                        .font_weight(FontWeight::BOLD)
                        .text_size(px(17.0))
                        .text_color(rgb(ZAP_CYAN)),
                ),
        )
}

/// Strictly Video-ONLY 16:10 Editorial Signal-Cover Card Wall (never mixes audio radio stations).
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
        .pr(px(PAD_PAGE))
        .pl(px(4.0))
        .pt(px(4.0))
        .on_layout(move |b: &Bounds<Points>| {
            let w = b.size.width.0;
            let cols = if w >= 1380.0 {
                5
            } else if w >= 940.0 {
                4
            } else if w >= 640.0 {
                3
            } else if w >= 400.0 {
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
                        .gap(px(GAP_CARD))
                        .pb(px(GAP_CARD))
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
                                            channel_card(
                                                store,
                                                kit,
                                                touch,
                                                size,
                                                move || real_row().unwrap_or(0),
                                            )
                                        },
                                    )
                                    .otherwise(|| view().flex_1())
                                },
                            )
                        }))
                },
            )
            .estimated_item_size(move || px(CARD_H_16X10 + GAP_CARD))
            .flex_1(),
        )
}

fn channel_card(
    store: GuideStore,
    kit: Kit,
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
    view()
        .test_id("zap-channel-card")
        .role(AccessibilityRole::Button)
        .accessible(true)
        .label(name)
        .cursor(Cursor::Pointer)
        .flex_1()
        .min_w(px(0.0))
        .h(px(CARD_H_16X10))
        .rounded(px(RADIUS_CARD))
        .overflow_hidden()
        .border(px(1.5))
        .border_color(move || {
            if playing() {
                rgb(ZAP_CYAN)
            } else {
                tint(WHITE, SURFACE_BORDER_ALPHA)
            }
        })
        .bg(move || {
            if playing() {
                rgb(kit.with_theme(|t| t.background.alt))
            } else {
                rgb(kit.with_theme(|t| t.background.panel))
            }
        })
        .hover(|s| s.border_color(tint(ZAP_CYAN, 0x88)))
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
        // Top 62.5%: Atmospheric SVG Broadcast-Signal Cover + Logo / Monogram + Badge
        .child(
            view()
                .h(px(COVER_H))
                .w_full()
                .overflow_hidden()
                .items_center()
                .justify_center()
                .child(
                    svg(move || signal_cover_svg(&name()))
                        .absolute()
                        .inset_0(),
                )
                .child(when(has_logo, move || {
                    image(crate::kit::content_image::source(logo))
                        .w(px(64.0))
                        .h(px(42.0))
                        .object_fit(ResizeMode::Contain)
                }))
                .child(when(
                    move || !has_logo(),
                    move || {
                        view()
                            .w(px(44.0))
                            .h(px(44.0))
                            .rounded(px(11.0))
                            .border(px(1.0))
                            .border_color(tint(WHITE, 0x30))
                            .bg(move || tint(monogram_color(&name()), 0xD8))
                            .items_center()
                            .justify_center()
                            .child(
                                text(move || monogram_text(&name()))
                                    .number_of_lines(1)
                                    .font_family(EDITORIAL_SANS)
                                    .font_weight(FontWeight::BOLD)
                                    .text_size(px(15.0))
                                    .text_color(rgb(BRIGHT_TEXT)),
                            )
                    },
                ))
                // Top-right micro quality badge (LIVE / 4K / HD / FM)
                .child(
                    view()
                        .absolute()
                        .top(px(8.0))
                        .right(px(8.0))
                        .px(px(6.0))
                        .py(px(2.0))
                        .rounded(px(5.0))
                        .bg(move || {
                            if playing() {
                                rgb(if is_audio() { RADIO_GREEN } else { RECORDING })
                            } else if is_4k() {
                                rgb(ZAP_AZURE)
                            } else {
                                tint(0x07080B, 0x99)
                            }
                        })
                        .border(px(1.0))
                        .border_color(tint(WHITE, 0x1A))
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
                            .text_size(px(9.5))
                            .text_color(rgb(BRIGHT_TEXT)),
                        ),
                )
                .child(when(favorited, move || {
                    text("★")
                        .absolute()
                        .top(px(7.0))
                        .left(px(9.0))
                        .font_family(EDITORIAL_SANS)
                        .text_size(px(12.0))
                        .text_color(rgb(crate::theme::ZAP_GOLD))
                })),
        )
        // Bottom 37.5%: Crisp Editorial Title + Calm Status
        .child(
            view()
                .flex_1()
                .px(px(12.0))
                .py(px(7.0))
                .justify_center()
                .gap(px(2.0))
                .child(
                    text(name)
                        .number_of_lines(1)
                        .text_overflow(nsh_core::EllipsizeMode::Tail)
                        .font_family(EDITORIAL_SANS)
                        .font_weight(FontWeight::BOLD)
                        .text_size(px(TS_CARD_NAME))
                        .text_color(move || {
                            rgb(if playing() { ZAP_CYAN } else { BRIGHT_TEXT })
                        }),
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
