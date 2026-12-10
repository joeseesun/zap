// [INPUT]: depends on `GuideStore`, `Kit`, `TouchHook`, `Scale`, `super::channel::{monogram_color, monogram_text}`, and `crate::theme`.
// [OUTPUT]: exports `top_bar` (category pills + quick search/settings + Cards/Schedule progressive toggle) and `wall` (Netflix x Spotify responsive channel cards).
// [POS]: default desktop/tablet browse presentation inside `crates/iptv-app/src/guide/grid`, keeping EPG timeline as a 1-click progressive view.
// [PROTOCOL]: Update this header on change, then check ../../../../GEMINI.md

use iptv_presentation::browse::RailItem;
use nsh_core::prelude::*;

use crate::kit::facts::{Kit, TouchHook};
use crate::kit::fonts::SANS;
use crate::kit::i18n::tr;
use crate::kit::scale::Scale;
use crate::stores::guide::{GuideCommand, GuideStore};
use crate::theme::{
    BRIGHT_TEXT, FOCUSED_CELL, FOCUSED_TEXT, RADIO_GREEN, RADIUS, RESTING_ALPHA,
    SURFACE_BORDER_ALPHA, TEXT_SECONDARY_ALPHA,
};
use crate::tint;

use super::channel::{monogram_color, monogram_text, no_logo};

const WHITE: u32 = 0xFFFFFF;
const CARD_H: f32 = 76.0;
const CARD_GAP: f32 = 12.0;
const MAX_COLS: usize = 4;

fn short_group_label(raw: &str) -> String {
    // Strip repetitive "Prefix · " prefix inside category pills for crisp scanning.
    raw.split_once(" · ").map_or(raw, |(_, rest)| rest).trim().to_owned()
}

/// Top category pill bar + 1-click Search / Settings / Cards-vs-Schedule toggle.
pub(super) fn top_bar(
    store: GuideStore,
    kit: Kit,
    touch: TouchHook,
    card_mode: Signal<bool>,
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
        .px(px(20.0))
        .py(px(10.0))
        .border_b(px(1.0))
        .border_color(tint(WHITE, SURFACE_BORDER_ALPHA))
        .bg(move || {
            crate::guide::panels::grid_fill(store, kit.with_theme(|t| t.background.window))
        })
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
                                        .px(px(14.0))
                                        .py(px(7.0))
                                        .rounded(px(999.0))
                                        .border(px(1.0))
                                        .border_color(move || {
                                            if active() {
                                                tint(WHITE, 0x00)
                                            } else {
                                                tint(WHITE, SURFACE_BORDER_ALPHA)
                                            }
                                        })
                                        .bg(move || {
                                            if active() {
                                                rgb(FOCUSED_CELL)
                                            } else {
                                                rgb(kit.with_theme(|t| t.background.panel))
                                            }
                                        })
                                        .on_press(move || {
                                            touch.notify();
                                            (store.hooks().tap_entry)(idx);
                                        })
                                        .child(
                                            text(label)
                                                .number_of_lines(1)
                                                .font_family(SANS)
                                                .font_weight(FontWeight::BOLD)
                                                .text_size(px(13.0))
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
                    move || tr("Search"),
                    move || tap_rail_item(RailItem::Search),
                ))
                .child(utility_pill(
                    kit,
                    touch,
                    move || tr("Settings"),
                    move || tap_rail_item(RailItem::Settings),
                ))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .p(px(2.0))
                        .rounded(px(999.0))
                        .border(px(1.0))
                        .border_color(tint(WHITE, SURFACE_BORDER_ALPHA))
                        .bg(move || rgb(kit.with_theme(|t| t.background.panel)))
                        .child(segment_pill(
                            touch,
                            move || tr("Cards"),
                            move || card_mode.get(),
                            move || card_mode.set(true),
                        ))
                        .child(segment_pill(
                            touch,
                            move || tr("Schedule"),
                            move || !card_mode.get(),
                            move || card_mode.set(false),
                        )),
                ),
        )
}

fn utility_pill(
    kit: Kit,
    touch: TouchHook,
    label: impl Fn() -> &'static str + Copy + 'static,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    view()
        .role(AccessibilityRole::Button)
        .accessible(true)
        .label(move || label().to_owned())
        .px(px(12.0))
        .py(px(6.0))
        .rounded(px(999.0))
        .border(px(1.0))
        .border_color(tint(WHITE, SURFACE_BORDER_ALPHA))
        .bg(move || rgb(kit.with_theme(|t| t.background.panel)))
        .on_press(move || {
            touch.notify();
            on_press();
        })
        .child(
            text(label)
                .number_of_lines(1)
                .font_family(SANS)
                .text_size(px(12.5))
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
        .px(px(10.0))
        .py(px(4.0))
        .rounded(px(999.0))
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
                .font_family(SANS)
                .font_weight(FontWeight::BOLD)
                .text_size(px(12.0))
                .text_color(move || {
                    if selected() {
                        rgb(FOCUSED_TEXT)
                    } else {
                        tint(WHITE, TEXT_SECONDARY_ALPHA)
                    }
                }),
        )
}

/// Netflix x Spotify responsive multi-column channel card wall.
pub(super) fn wall(store: GuideStore, kit: Kit, touch: TouchHook, size: Scale) -> impl IntoElement {
    let columns = signal(3usize);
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
        .px(px(20.0))
        .pt(px(14.0))
        .on_layout(move |b: &Bounds<Points>| {
            let w = b.size.width.0;
            let cols = if w >= 1220.0 {
                4
            } else if w >= 820.0 {
                3
            } else if w >= 520.0 {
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
                        .gap(px(CARD_GAP))
                        .pb(px(CARD_GAP))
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
            .estimated_item_size(move || px(CARD_H + CARD_GAP))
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
    view()
        .test_id("zap-channel-card")
        .role(AccessibilityRole::Button)
        .accessible(true)
        .label(name)
        .flex_1()
        .min_w(px(0.0))
        .h(px(CARD_H))
        .px(px(14.0))
        .flex_row()
        .items_center()
        .gap(px(14.0))
        .rounded(px(RADIUS + 2.0))
        // Constant 1.5px border width guarantees zero hover/selection layout jitter.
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
        .child(
            view()
                .w(px(48.0))
                .h(px(48.0))
                .flex_shrink_0()
                .rounded(px(10.0))
                .border(px(1.0))
                .border_color(tint(WHITE, SURFACE_BORDER_ALPHA))
                .bg(move || {
                    if has_logo() {
                        tint(WHITE, RESTING_ALPHA)
                    } else {
                        rgb(monogram_color(&name()))
                    }
                })
                .items_center()
                .justify_center()
                .overflow_hidden()
                .child(when(has_logo, move || {
                    image(crate::kit::content_image::source(logo))
                        .w(px(40.0))
                        .h(px(40.0))
                        .object_fit(ResizeMode::Contain)
                }))
                .child(when(
                    move || !has_logo(),
                    move || {
                        text(move || monogram_text(&name()))
                            .number_of_lines(1)
                            .font_family(SANS)
                            .font_weight(FontWeight::BOLD)
                            .text_size(px(15.0))
                            .text_color(rgb(BRIGHT_TEXT))
                    },
                )),
        )
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .gap(px(4.0))
                .child(
                    text(name)
                        .number_of_lines(1)
                        .text_overflow(nsh_core::EllipsizeMode::Tail)
                        .font_family(SANS)
                        .font_weight(FontWeight::BOLD)
                        .text_size(px(15.0))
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
                    .font_family(SANS)
                    .text_size(px(12.0))
                    .text_color(move || {
                        if playing() {
                            rgb(RADIO_GREEN)
                        } else {
                            tint(WHITE, TEXT_SECONDARY_ALPHA)
                        }
                    }),
                ),
        )
        .child(when(
            move || favorited() || playing(),
            move || {
                text(move || if playing() { "▶" } else { "★" })
                    .flex_shrink_0()
                    .font_family(SANS)
                    .text_size(px(13.0))
                    .text_color(move || {
                        rgb(if playing() {
                            RADIO_GREEN
                        } else {
                            kit.with_theme(|t| t.accent.light)
                        })
                    })
            },
        ))
}
