// [INPUT]: depends on `GuideStore`, `Kit`, `TouchHook`, `Scale`, `super::BrowseMode`, `super::channel::{monogram_color, monogram_text, no_logo, signal_cover_svg}`, `crate::kit::content_image::zap_logo_src`, `crate::kit::fonts::EDITORIAL_SANS`, and `crate::theme`.
// [OUTPUT]: exports `floating_dock` (YouTube x iQIYI slim labeled left navigation sidebar with Zap Liquid Glass Logo), `top_bar` (YouTube-style category filter chips + clickable Pill Search Bar + Cyan Clock), `wall` (borderless 16:9 cinema poster gallery, Video-ONLY), and `is_radio_channel`.
// [POS]: YouTube x Netflix x iQIYI desktop/tablet browse surface inside `crates/iptv-app/src/guide/grid`.
// [PROTOCOL]: Update this header on change, then check ../../../../GEMINI.md

use iptv_presentation::browse::RailItem;
use iptv_presentation::lists::{ALL, FAVORITES, RECENT};
use nsh_core::prelude::*;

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

fn clock_icon_svg() -> nsh_core::element::ImageSrc {
    nsh_core::element::ImageSrc::svg_markup(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#EAEAEF" stroke-width="2" stroke-linecap="round"><circle cx="12" cy="12" r="8.5"/><path d="M12 7.5V12l3 2"/></svg>"##,
    )
}

fn sliders_icon_svg() -> nsh_core::element::ImageSrc {
    nsh_core::element::ImageSrc::svg_markup(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#EAEAEF" stroke-width="2" stroke-linecap="round"><line x1="4" y1="7" x2="20" y2="7"/><circle cx="9" cy="7" r="2.2" fill="#07080B"/><line x1="4" y1="17" x2="20" y2="17"/><circle cx="15" cy="17" r="2.2" fill="#07080B"/></svg>"##,
    )
}

fn plus_circle_icon_svg() -> nsh_core::element::ImageSrc {
    nsh_core::element::ImageSrc::svg_markup(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#38BDF8" stroke-width="2" stroke-linecap="round"><circle cx="12" cy="12" r="8.5"/><line x1="12" y1="8.2" x2="12" y2="15.8"/><line x1="8.2" y1="12" x2="15.8" y2="12"/></svg>"##,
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

/// YouTube x iQIYI slim labeled left navigation sidebar (icon + unmistakable Chinese label,
/// zero guessing, zero hover jitter, Liquid Glass Zap Logo header).
pub(super) fn floating_dock(
    store: GuideStore,
    kit: Kit,
    touch: TouchHook,
    browse_mode: Signal<BrowseMode>,
    search_field: Option<ElementRef>,
) -> impl IntoElement {
    let tap_rail_item = move |wanted: RailItem| {
        let items = (store.hooks().rail_items)();
        if let Some(idx) = items.iter().position(|&item| item == wanted) {
            (store.hooks().tap_rail)(idx);
        }
    };
    view()
        .test_id("zap-floating-dock")
        .w(px(156.0))
        .flex_shrink_0()
        .border_r(px(1.0))
        .border_color(tint(WHITE, 0x10))
        .bg(move || tint(kit.with_theme(|t| t.background.panel), 0x7A))
        .px(px(12.0))
        .py(px(14.0))
        .gap(px(4.0))
        // Brand Identity Row
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(9.0))
                .px(px(8.0))
                .pb(px(10.0))
                .cursor(Cursor::Pointer)
                .on_press(move || {
                    touch.notify();
                    browse_mode.set(BrowseMode::LiveTv);
                    select_entry_if_present(store, ALL);
                })
                .child(
                    image(crate::kit::content_image::zap_logo_src())
                        .w(px(28.0))
                        .h(px(28.0))
                        .rounded(px(7.0))
                        .object_fit(ResizeMode::Contain),
                )
                .child(
                    text(APP_NAME)
                        .font_family(EDITORIAL_SANS)
                        .font_weight(FontWeight::BOLD)
                        .text_size(px(15.5))
                        .text_color(rgb(BRIGHT_TEXT)),
                ),
        )
        // Primary Navigation
        .child(nav_item(
            touch,
            tv_icon_svg,
            move || tr("Live TV"),
            move || {
                browse_mode.get() == BrowseMode::LiveTv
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
            star_icon_svg,
            move || tr("Favorites"),
            move || store.list_entry() == FAVORITES,
            ZAP_AZURE,
            move || {
                browse_mode.set(BrowseMode::LiveTv);
                select_entry_if_present(store, FAVORITES);
            },
        ))
        .child(nav_item(
            touch,
            clock_icon_svg,
            move || tr("Recently watched"),
            move || store.list_entry() == RECENT,
            ZAP_AZURE,
            move || {
                browse_mode.set(BrowseMode::LiveTv);
                select_entry_if_present(store, RECENT);
            },
        ))
        .child(nav_item(
            touch,
            schedule_icon_svg,
            move || tr("Schedule"),
            move || browse_mode.get() == BrowseMode::Schedule,
            ZAP_AZURE,
            move || browse_mode.set(BrowseMode::Schedule),
        ))
        .child(view().flex_1())
        .child(view().h(px(1.0)).my(px(6.0)).bg(tint(WHITE, 0x12)))
        .child(nav_item(
            touch,
            search_icon_svg,
            move || tr("Search"),
            || false,
            ZAP_AZURE,
            move || {
                if let Some(field) = search_field {
                    field.focus();
                } else {
                    tap_rail_item(RailItem::Search);
                }
            },
        ))
        .child(nav_item(
            touch,
            plus_circle_icon_svg,
            move || tr("Add source"),
            || false,
            ZAP_CYAN,
            move || tap_rail_item(RailItem::Settings),
        ))
        .child(nav_item(
            touch,
            sliders_icon_svg,
            move || tr("Settings"),
            || false,
            ZAP_AZURE,
            move || tap_rail_item(RailItem::Settings),
        ))
}

fn nav_item(
    touch: TouchHook,
    icon: fn() -> nsh_core::element::ImageSrc,
    label: impl Fn() -> &'static str + Copy + 'static,
    active: impl Fn() -> bool + Copy + 'static,
    accent: u32,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    view()
        .role(AccessibilityRole::Tab)
        .accessible(true)
        .label(move || label().to_owned())
        .cursor(Cursor::Pointer)
        .h(px(38.0))
        .px(px(10.0))
        .rounded(px(10.0))
        .flex_row()
        .items_center()
        .gap(px(10.0))
        .border(px(1.0))
        .border_color(move || {
            if active() {
                tint(accent, 0x48)
            } else {
                tint(WHITE, 0x00)
            }
        })
        .bg(move || {
            if active() {
                tint(accent, 0x26)
            } else {
                tint(WHITE, 0x00)
            }
        })
        .hover(|s| s.bg(tint(WHITE, 0x10)))
        .on_press(move || {
            touch.notify();
            on_press();
        })
        .child(svg(icon()).w(px(16.0)).h(px(16.0)).flex_shrink_0())
        .child(
            text(label)
                .flex_1()
                .min_w(px(0.0))
                .number_of_lines(1)
                .text_overflow(nsh_core::EllipsizeMode::Tail)
                .font_family(EDITORIAL_SANS)
                .font_weight(FontWeight::BOLD)
                .text_size(px(13.0))
                .text_color(move || {
                    if active() {
                        rgb(BRIGHT_TEXT)
                    } else {
                        tint(WHITE, TEXT_SECONDARY_ALPHA)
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
                    BrowseMode::Schedule => {}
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
