// [INPUT]: depends on `GuideStore`, `Kit`, `TouchHook`, `Scale`, `super::channel::{monogram_color, monogram_text, no_logo, signal_cover_svg}`, `crate::kit::fonts::EDITORIAL_SANS`, and `crate::theme`.
// [OUTPUT]: exports `top_bar` (content-attached sub-category pills + quiet Schedule toggle + quick Search/Settings) and `wall` (16:10 SVG broadcast-signal editorial cover cards, 4 columns, zero hover jitter).
// [POS]: Opus 5.5 x Antigravity redesigned default desktop/tablet browse surface inside `crates/iptv-app/src/guide/grid`.
// [PROTOCOL]: Update this header on change, then check ../../../../GEMINI.md

use iptv_presentation::browse::RailItem;
use nsh_core::prelude::*;

use crate::kit::facts::{Kit, TouchHook};
use crate::kit::fonts::EDITORIAL_SANS;
use crate::kit::i18n::tr;
use crate::kit::scale::Scale;
use crate::stores::guide::{GuideCommand, GuideStore};
use crate::theme::{
    BRIGHT_TEXT, CARD_H_16X10, FOCUSED_CELL, FOCUSED_TEXT, GAP_CARD, GLASS_BG_ALPHA,
    GLASS_TOP_ALPHA, PAD_PAGE, RADIO_GREEN, RADIUS_CARD, RADIUS_PILL, RECORDING,
    SURFACE_BORDER_ALPHA, TEXT_SECONDARY_ALPHA, TS_CARD_NAME, TS_CARD_TAG,
};
use crate::tint;

use super::BrowseMode;
use super::channel::{monogram_color, monogram_text, no_logo, signal_cover_svg};

const WHITE: u32 = 0xFFFFFF;
const COVER_H: f32 = 80.0;
const MAX_COLS: usize = 5;

fn zap_bolt_svg() -> nsh_core::element::ImageSrc {
    nsh_core::element::ImageSrc::svg_markup(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="#FACC15"><path d="M13 2L4.5 13.5h6.5L10 22l9.5-11.5H13V2z"/></svg>"##,
    )
}

fn search_icon_svg() -> nsh_core::element::ImageSrc {
    nsh_core::element::ImageSrc::svg_markup(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#EAEAEF" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="11" cy="11" r="7"/><path d="M20 20l-4.2-4.2"/></svg>"##,
    )
}

fn sliders_icon_svg() -> nsh_core::element::ImageSrc {
    nsh_core::element::ImageSrc::svg_markup(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#EAEAEF" stroke-width="2" stroke-linecap="round"><line x1="4" y1="7" x2="20" y2="7"/><circle cx="9" cy="7" r="2.2" fill="#07080B"/><line x1="4" y1="17" x2="20" y2="17"/><circle cx="15" cy="17" r="2.2" fill="#07080B"/></svg>"##,
    )
}

fn short_group_label(raw: &str) -> String {
    raw.split_once(" · ")
        .map_or(raw, |(_, rest)| rest)
        .trim()
        .to_owned()
}

fn is_hd_video_tag(group_tag: &str, name: &str) -> bool {
    group_tag.contains("HD")
        || name.contains("HD")
        || name.contains("1080")
        || name.contains("4K")
        || name.contains("TV")
        || name.contains("News")
        || name.contains("France 24")
        || name.contains("CGTN")
        || name.contains("CNA")
        || name.contains("BBC")
}

/// Content-attached category pill bar + minimalist Search / Settings / BrowseMode progressive controls.
pub(super) fn top_bar(
    store: GuideStore,
    kit: Kit,
    touch: TouchHook,
    browse_mode: Signal<BrowseMode>,
) -> impl IntoElement {
    let entries = computed(move || {
        (store.hooks().guide_data)();
        let visible = (store.hooks().visible_entries)();
        let catalog = (store.hooks().catalog)();
        (0..visible.len())
            .filter_map(|i| {
                let entry = visible.entry(i)?;
                let name = crate::kit::listing_labels::entry_name(entry, &*catalog);
                Some((i, entry, short_group_label(&name)))
            })
            .collect::<Vec<_>>()
    });
    let tap_rail_item = move |wanted: RailItem| {
        let items = (store.hooks().rail_items)();
        if let Some(idx) = items.iter().position(|&item| item == wanted) {
            (store.hooks().tap_rail)(idx);
        }
    };
    view()
        .test_id("zap-browse-toolbar")
        .flex_row()
        .items_center()
        .gap(px(12.0))
        .px(px(PAD_PAGE))
        .py(px(10.0))
        .bg(move || {
            crate::guide::panels::grid_fill(store, kit.with_theme(|t| t.background.window))
        })
        .child(
            view()
                .flex_row()
                .items_center()
                .flex_shrink_0()
                .gap(px(5.0))
                .px(px(10.0))
                .py(px(6.0))
                .rounded(px(RADIUS_PILL))
                .border(px(1.0))
                .border_color(tint(WHITE, GLASS_TOP_ALPHA))
                .bg(move || tint(kit.with_theme(|t| t.background.panel), GLASS_BG_ALPHA))
                .child(svg(zap_bolt_svg()).w(px(13.0)).h(px(13.0))),
        )
        .child(
            scroll()
                .horizontal()
                .scrollbar(false)
                .flex_1()
                .min_w(px(0.0))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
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
                                        .hover(|s| s.border_color(tint(WHITE, 0x40)))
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
                ),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .flex_shrink_0()
                .gap(px(6.0))
                .child(utility_pill(
                    kit,
                    touch,
                    search_icon_svg,
                    move || tr("Search"),
                    move || tap_rail_item(RailItem::Search),
                ))
                .child(utility_pill(
                    kit,
                    touch,
                    sliders_icon_svg,
                    move || tr("Settings"),
                    move || tap_rail_item(RailItem::Settings),
                ))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .p(px(2.0))
                        .rounded(px(RADIUS_PILL))
                        .border(px(1.0))
                        .border_color(tint(WHITE, GLASS_TOP_ALPHA))
                        .bg(move || tint(kit.with_theme(|t| t.background.panel), GLASS_BG_ALPHA))
                        .child(segment_pill(
                            touch,
                            move || tr("Cards"),
                            move || browse_mode.get() == BrowseMode::Cards,
                            move || browse_mode.set(BrowseMode::Cards),
                        ))
                        .child(segment_pill(
                            touch,
                            move || tr("Radio stage"),
                            move || browse_mode.get() == BrowseMode::RadioStage,
                            move || browse_mode.set(BrowseMode::RadioStage),
                        ))
                        .child(segment_pill(
                            touch,
                            move || tr("Schedule"),
                            move || browse_mode.get() == BrowseMode::Schedule,
                            move || browse_mode.set(BrowseMode::Schedule),
                        )),
                ),
        )
}

fn utility_pill(
    kit: Kit,
    touch: TouchHook,
    icon: fn() -> nsh_core::element::ImageSrc,
    label: impl Fn() -> &'static str + Copy + 'static,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    view()
        .role(AccessibilityRole::Button)
        .accessible(true)
        .label(move || label().to_owned())
        .cursor(Cursor::Pointer)
        .flex_row()
        .items_center()
        .gap(px(5.0))
        .px(px(12.0))
        .py(px(6.0))
        .rounded(px(RADIUS_PILL))
        .border(px(1.0))
        .border_color(tint(WHITE, GLASS_TOP_ALPHA))
        .bg(move || tint(kit.with_theme(|t| t.background.panel), GLASS_BG_ALPHA))
        .hover(|s| s.border_color(tint(WHITE, 0x40)))
        .on_press(move || {
            touch.notify();
            on_press();
        })
        .child(svg(icon()).w(px(12.0)).h(px(12.0)))
        .child(
            text(label)
                .number_of_lines(1)
                .font_family(EDITORIAL_SANS)
                .text_size(px(12.0))
                .text_color(tint(WHITE, TEXT_SECONDARY_ALPHA)),
        )
}

fn segment_pill(
    touch: TouchHook,
    label: impl Fn() -> &'static str + Copy + 'static,
    selected: impl Fn() -> bool + Copy + 'static,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    view()
        .role(AccessibilityRole::Tab)
        .accessible(true)
        .label(move || label().to_owned())
        .cursor(Cursor::Pointer)
        .px(px(10.0))
        .py(px(4.0))
        .rounded(px(RADIUS_PILL))
        .bg(move || {
            if selected() {
                rgb(FOCUSED_CELL)
            } else {
                tint(WHITE, 0)
            }
        })
        .on_press(move || {
            touch.notify();
            on_press();
        })
        .child(
            text(label)
                .number_of_lines(1)
                .font_family(EDITORIAL_SANS)
                .font_weight(FontWeight::BOLD)
                .text_size(px(11.5))
                .text_color(move || {
                    if selected() {
                        rgb(FOCUSED_TEXT)
                    } else {
                        tint(WHITE, TEXT_SECONDARY_ALPHA)
                    }
                }),
        )
}

/// Opus 5.5 x Antigravity 16:10 Editorial Signal-Cover Card Wall (4 columns on 1280px, 2 full rows visible above fold).
pub(super) fn wall(store: GuideStore, kit: Kit, touch: TouchHook, size: Scale) -> impl IntoElement {
    let columns = signal(4usize);
    let count = computed(move || {
        (store.hooks().guide_data)();
        store.list_len()
    });
    let row_count = computed(move || {
        let cols = columns.get().max(1);
        count.get().div_ceil(cols)
    });
    view()
        .test_id("zap-channel-card-wall")
        .flex_1()
        .min_h(px(0.0))
        .px(px(PAD_PAGE))
        .pt(px(4.0))
        .on_layout(move |b: &Bounds<Points>| {
            let w = b.size.width.0;
            let cols = if w >= 1420.0 {
                5
            } else if w >= 980.0 {
                4
            } else if w >= 660.0 {
                3
            } else if w >= 420.0 {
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
                                    let idx = move || row.index() * columns.get() + col;
                                    when(
                                        move || idx() < count.get(),
                                        move || channel_card(store, kit, touch, size, idx),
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
    let group_tag = move || {
        (store.hooks().guide_data)();
        channel
            .get()
            .and_then(|ch| (store.hooks().catalog)().channel_group_label(ch))
            .map(|g| short_group_label(&crate::kit::listing_labels::group(g)))
            .unwrap_or_default()
    };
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
    let is_video = move || is_hd_video_tag(&group_tag(), &name());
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
        // Constant 1.5px border guarantees zero hover/selection layout jitter.
        .border(px(1.5))
        .border_color(move || {
            if playing() {
                rgb(kit.with_theme(|t| t.accent.light))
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
        .hover(|s| s.border_color(tint(WHITE, 0x48)))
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
        // Top 62.5%: Atmospheric SVG Broadcast-Signal Cover + Centered Emblem + Micro Badge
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
                        .w(px(52.0))
                        .h(px(40.0))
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
                // Top-right micro quality/status badge (HD / FM / ● LIVE)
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
                                rgb(if is_video() { RECORDING } else { RADIO_GREEN })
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
                                } else if is_video() {
                                    "HD"
                                } else {
                                    "FM"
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
                            rgb(if playing() {
                                kit.with_theme(|t| t.accent.light)
                            } else {
                                BRIGHT_TEXT
                            })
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
