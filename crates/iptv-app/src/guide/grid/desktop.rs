//! Desktop live TV: navigation, searchable channels, and one persistent player.
use std::collections::BTreeSet;

use iptv_search::{ChannelIndex, ChannelSearchOptions};
use nsh_base::input;
use nsh_core::prelude::*;

use crate::kit::facts::{Kit, TouchHook};
use crate::kit::fonts::EDITORIAL_SANS;
use crate::kit::i18n::{tr, trf};
use crate::kit::layout;
use crate::stores::guide::{GuideCommand, GuideStore};
use crate::theme::{BRIGHT_TEXT, FOCUSED_CELL, FOCUSED_TEXT, RADIO_GREEN, ZAP_AZURE, ZAP_CYAN};
use crate::tint;

use super::{BrowseMode, cards};

pub(super) fn browse(
    store: GuideStore,
    kit: Kit,
    touch: TouchHook,
    mode: Signal<BrowseMode>,
    render_schedule: impl Fn() -> View + Copy + 'static,
) -> impl IntoElement {
    let query = signal(String::new());
    let field = element_ref();
    let editing = signal(false);
    effect(move || {
        mode.get();
        query.set(String::new());
    });
    effect(move || {
        let entry = store.list_entry();
        if entry != iptv_presentation::lists::ALL {
            query.set(String::new());
        }
    });
    let index = computed(move || {
        (store.hooks().guide_data)();
        let catalog = (store.hooks().catalog)();
        let mut index = ChannelIndex::from_schedule(&*catalog);
        let now = store.focus_now();
        for ch in 0..catalog.channel_count() {
            if catalog.channel_hidden(ch) {
                continue;
            }
            index.add_key(ch, &catalog.channel_number(ch).to_string());
            let program = catalog.program_at(ch, now);
            if let Some(listing) = catalog.listing(ch, program) {
                index.add_key(ch, &crate::kit::listing_labels::listing(Some(listing)));
            }
        }
        index
    });
    let channels = computed(move || {
        (store.hooks().guide_data)();
        let q = query.get();
        let catalog = (store.hooks().catalog)();
        let radio = mode.get() == BrowseMode::RadioStage;
        let visible = |ch: usize| {
            let group = catalog
                .channel_group_label(ch)
                .map(crate::kit::listing_labels::group)
                .unwrap_or_default();
            !catalog.channel_hidden(ch)
                && cards::is_radio_channel(&group, &catalog.channel_name(ch)) == radio
        };
        if q.trim().is_empty() {
            (0..store.list_len())
                .filter_map(|row| store.list_channel(row))
                .filter(|&ch| visible(ch))
                .collect::<Vec<_>>()
        } else {
            index
                .with(|index| {
                    index.search_channels(
                        &q,
                        &BTreeSet::new(),
                        ChannelSearchOptions {
                            favorites_first: false,
                            limit: catalog.channel_count(),
                        },
                    )
                })
                .into_iter()
                .map(|hit| hit.channel)
                .filter(|&ch| visible(ch))
                .collect()
        }
    });
    let tune = move |ch: usize| {
        (store.hooks().forgo_preview)();
        // Search spans categories. Adopt All before resolving the row by identity.
        if !(0..store.list_len()).any(|row| store.list_channel(row) == Some(ch)) {
            (store.hooks().activate_entry)(iptv_presentation::lists::ALL);
        }
        if let Some(row) = (0..store.list_len()).find(|&row| store.list_channel(row) == Some(ch)) {
            store.command(GuideCommand::Tap {
                row,
                minute: store.focus_now_untracked(),
                view: (store.hooks().list_view)(),
            });
            (store.hooks().tune_channel)(ch);
        }
    };
    view()
        .test_id("desktop-live-tv")
        .flex_1()
        .min_h(px(0.0))
        .flex_row()
        .pt_safe_area()
        .child(cards::floating_dock(store, kit, touch, mode, Some(field)))
        .child(
            view()
                .w(move || px(layout::desktop_columns(crate::kit::viewport::size().width.0).1))
                .flex_shrink_0()
                .min_h(px(0.0))
                .border_r(px(1.0))
                .border_color(tint(0xFFFFFF, 0x14))
                .bg(move || rgb(kit.with_theme(|t| t.background.panel)))
                .child(
                    view()
                        .px(px(14.0))
                        .pt(px(14.0))
                        .pb(px(10.0))
                        .gap(px(10.0))
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .child(
                                    text(move || {
                                        if mode.get() == BrowseMode::RadioStage {
                                            tr("Zap Radio")
                                        } else {
                                            tr("Live TV")
                                        }
                                    })
                                    .font_family(EDITORIAL_SANS)
                                    .font_weight(FontWeight::BOLD)
                                    .text_size(px(18.0))
                                    .text_color(rgb(BRIGHT_TEXT)),
                                )
                                .child(
                                    text(move || {
                                        let count = channels.with(Vec::len).to_string();
                                        trf("Channels · {count}", &[("count", (&count).into())])
                                    })
                                    .font_family(EDITORIAL_SANS)
                                    .text_size(px(11.5))
                                    .text_color(tint(0xFFFFFF, 0x7A)),
                                ),
                        )
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .gap(px(8.0))
                                .px(px(10.0))
                                .h(px(36.0))
                                .rounded(px(9.0))
                                .border(px(1.0))
                                .border_color(move || {
                                    tint(ZAP_CYAN, if editing.get() { 0xCC } else { 0x24 })
                                })
                                .bg(tint(0xFFFFFF, 0x07))
                                .child(image(cards::search_icon_svg()).w(px(15.0)).h(px(15.0)))
                                .child(
                                    input()
                                        .test_id("channel-search-field")
                                        .element_ref(&field)
                                        .flex_1()
                                        .min_w(px(0.0))
                                        .h_full()
                                        .font_family(EDITORIAL_SANS)
                                        .text_size(px(12.5))
                                        .text_color(rgb(BRIGHT_TEXT))
                                        .label(move || tr("Channel, number or program"))
                                        .placeholder(move || tr("Channel, number or program"))
                                        .value(move || query.get())
                                        .auto_capitalize(AutoCapitalize::None)
                                        .auto_correct(false)
                                        .return_key_type(ReturnKeyType::Search)
                                        .submit_behavior(SubmitBehavior::Submit)
                                        .on_focus(move || editing.set(true))
                                        .on_blur(move || editing.set(false))
                                        .on_change(move |value: &str| query.set(value.to_owned()))
                                        .on_submit(move |_: &str| {
                                            if let Some(ch) =
                                                channels.with(|rows| rows.first().copied())
                                            {
                                                tune(ch);
                                            }
                                        }),
                                )
                                .child(when(
                                    move || !query.with(String::is_empty),
                                    move || {
                                        view()
                                            .role(AccessibilityRole::Button)
                                            .accessible(true)
                                            .label(move || tr("Clear"))
                                            .cursor(Cursor::Pointer)
                                            .w(px(26.0))
                                            .h(px(26.0))
                                            .items_center()
                                            .justify_center()
                                            .on_press(move || {
                                                query.set(String::new());
                                                field.focus();
                                            })
                                            .child(
                                                text("×")
                                                    .text_size(px(16.0))
                                                    .text_color(tint(0xFFFFFF, 0xAA)),
                                            )
                                    },
                                )),
                        ),
                )
                .child(categories(store, touch, mode, query))
                .child(
                    list(
                        move || channels.with(Vec::len),
                        move |at| {
                            let channel =
                                move || channels.with(|rows| rows.get(at.index()).copied());
                            let name = move || {
                                channel()
                                    .map(|ch| (store.hooks().catalog)().channel_name(ch))
                                    .unwrap_or_default()
                            };
                            let group_raw = move || {
                                channel()
                                    .and_then(|ch| (store.hooks().catalog)().channel_group_label(ch))
                                    .map(crate::kit::listing_labels::group)
                                    .unwrap_or_default()
                            };
                            let logo = move || {
                                channel()
                                    .and_then(|ch| (store.hooks().catalog)().channel_logo(ch))
                                    .unwrap_or_else(super::channel::no_logo)
                            };
                            let has_logo = move || {
                                channel()
                                    .and_then(|ch| (store.hooks().catalog)().channel_logo(ch))
                                    .is_some_and(|u| !u.is_empty())
                            };
                            let lang_code = move || {
                                crate::kit::listing_labels::detect_channel_language(
                                    &group_raw(),
                                    &name(),
                                )
                            };
                            let lang_badge =
                                move || crate::kit::listing_labels::language_badge(lang_code());
                            let is_4k = move || name().contains("4K");
                            let playing = move || {
                                channel().is_some()
                                    && channel() == (store.hooks().playing_channel)()
                            };
                            view()
                                .test_id("desktop-channel-row")
                                .role(AccessibilityRole::Button)
                                .accessible(true)
                                .label(name)
                                .accessibility_state(move || AccessibilityState {
                                    selected: playing(),
                                    ..Default::default()
                                })
                                .cursor(Cursor::Pointer)
                                .h(px(58.0))
                                .mx(px(8.0))
                                .px(px(10.0))
                                .gap(px(10.0))
                                .flex_row()
                                .items_center()
                                .rounded(px(9.0))
                                .border(px(1.0))
                                .border_color(move || {
                                    if playing() {
                                        tint(ZAP_CYAN, 0x44)
                                    } else {
                                        rgba(0)
                                    }
                                })
                                .bg(move || {
                                    if playing() {
                                        tint(ZAP_CYAN, 0x1A)
                                    } else {
                                        rgba(0)
                                    }
                                })
                                .hover(|s| s.bg(tint(0xFFFFFF, 0x0B)))
                                .on_press(move || {
                                    touch.notify();
                                    if let Some(ch) = channel() {
                                        tune(ch);
                                    }
                                })
                                .child(
                                    view()
                                        .w(px(38.0))
                                        .h(px(38.0))
                                        .flex_shrink_0()
                                        .rounded(px(9.0))
                                        .border(px(1.0))
                                        .border_color(tint(0xFFFFFF, 0x16))
                                        .bg(move || {
                                            if has_logo() {
                                                tint(0x0B0E14, 0xCC)
                                            } else {
                                                tint(
                                                    super::channel::monogram_color(&name()),
                                                    0x30,
                                                )
                                            }
                                        })
                                        .items_center()
                                        .justify_center()
                                        .child(when(has_logo, move || {
                                            image(crate::kit::content_image::source(logo))
                                                .w(px(28.0))
                                                .h(px(28.0))
                                                .object_fit(ResizeMode::Contain)
                                        }))
                                        .child(when(
                                            move || !has_logo(),
                                            move || {
                                                text(move || {
                                                    super::channel::monogram_text(&name())
                                                })
                                                .font_family(EDITORIAL_SANS)
                                                .font_weight(FontWeight::BOLD)
                                                .text_size(px(12.5))
                                                .text_color(rgb(BRIGHT_TEXT))
                                            },
                                        )),
                                )
                                .child(
                                    view()
                                        .flex_1()
                                        .min_w(px(0.0))
                                        .gap(px(3.0))
                                        .child(
                                            text(name)
                                                .number_of_lines(1)
                                                .text_overflow(nsh_core::EllipsizeMode::Tail)
                                                .font_family(EDITORIAL_SANS)
                                                .font_weight(FontWeight::BOLD)
                                                .text_size(px(13.0))
                                                .text_color(move || {
                                                    rgb(if playing() {
                                                        ZAP_CYAN
                                                    } else {
                                                        BRIGHT_TEXT
                                                    })
                                                }),
                                        )
                                        .child(
                                            text(move || {
                                                if playing() {
                                                    return format!("● {}", tr("Now playing"));
                                                }
                                                let grp = cards::short_group_label(&group_raw());
                                                if !grp.is_empty() {
                                                    grp
                                                } else {
                                                    let Some(ch) = channel() else {
                                                        return String::new();
                                                    };
                                                    (store.hooks().catalog)()
                                                        .channel_number(ch)
                                                        .to_string()
                                                }
                                            })
                                            .number_of_lines(1)
                                            .text_overflow(nsh_core::EllipsizeMode::Tail)
                                            .font_family(EDITORIAL_SANS)
                                            .text_size(px(11.0))
                                            .text_color(move || {
                                                if playing() {
                                                    rgb(RADIO_GREEN)
                                                } else {
                                                    tint(0xFFFFFF, 0x76)
                                                }
                                            }),
                                        ),
                                )
                                .child(
                                    view()
                                        .flex_row()
                                        .items_center()
                                        .gap(px(4.0))
                                        .flex_shrink_0()
                                        .child(when(is_4k, move || {
                                            view()
                                                .px(px(5.0))
                                                .py(px(1.5))
                                                .rounded(px(4.0))
                                                .bg(tint(ZAP_AZURE, 0x38))
                                                .child(
                                                    text("4K")
                                                        .font_family(EDITORIAL_SANS)
                                                        .font_weight(FontWeight::BOLD)
                                                        .text_size(px(9.5))
                                                        .text_color(rgb(ZAP_CYAN)),
                                                )
                                        }))
                                        .child(
                                            view()
                                                .px(px(5.5))
                                                .py(px(1.5))
                                                .rounded(px(4.0))
                                                .border(px(1.0))
                                                .border_color(move || {
                                                    if lang_code() == "zh" {
                                                        tint(0xFFFFFF, 0x1A)
                                                    } else {
                                                        tint(ZAP_CYAN, 0x3D)
                                                    }
                                                })
                                                .bg(tint(0xFFFFFF, 0x08))
                                                .child(
                                                    text(lang_badge)
                                                        .font_family(EDITORIAL_SANS)
                                                        .font_weight(FontWeight::SEMIBOLD)
                                                        .text_size(px(9.5))
                                                        .text_color(move || {
                                                            if lang_code() == "zh" {
                                                                tint(0xFFFFFF, 0xA8)
                                                            } else {
                                                                rgb(ZAP_CYAN)
                                                            }
                                                        }),
                                                ),
                                        ),
                                )
                        },
                    )
                    .estimated_item_size(px(58.0))
                    .flex_1()
                    .min_h(px(0.0)),
                )
                .child(when(
                    move || channels.with(Vec::is_empty),
                    move || {
                        view()
                            .test_id("channel-search-empty")
                            .p(px(20.0))
                            .gap(px(10.0))
                            .child(
                                text(move || tr("Nothing found"))
                                    .font_family(EDITORIAL_SANS)
                                    .text_size(px(16.0))
                                    .text_color(rgb(BRIGHT_TEXT)),
                            )
                            .child(
                                text(move || tr("Edit the query or choose Clear"))
                                    .font_family(EDITORIAL_SANS)
                                    .text_size(px(12.0))
                                    .text_color(tint(0xFFFFFF, 0x80)),
                            )
                    },
                )),
        )
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .child(
                    when(
                        move || mode.get() != BrowseMode::RadioStage,
                        move || crate::guide::header::header(store, kit, touch),
                    )
                    .otherwise(move || super::radio_stage::stage(store, kit, touch)),
                )
                .child(when(
                    move || mode.get() == BrowseMode::Schedule,
                    move || {
                        view()
                            .absolute()
                            .left(px(0.0))
                            .right(px(0.0))
                            .bottom(px(0.0))
                            .top(move || {
                                px(layout::desktop_preview(
                                    crate::kit::viewport::size().width.0,
                                    crate::kit::viewport::size().height.0,
                                )
                                .3 + 48.0)
                            })
                            .bg(move || rgb(kit.with_theme(|t| t.background.window)))
                            .child(render_schedule())
                    },
                )),
        )
}

fn categories(
    store: GuideStore,
    touch: TouchHook,
    mode: Signal<BrowseMode>,
    query: Signal<String>,
) -> impl IntoElement {
    view()
        .pb(px(10.0))
        .border_b(px(1.0))
        .border_color(tint(0xFFFFFF, 0x0E))
        .flex_shrink_0()
        .child(
            scroll()
                .horizontal()
                .child(dynamic(move || {
                    (store.hooks().guide_data)();
                    let entries = (store.hooks().visible_entries)();
                    let catalog = (store.hooks().catalog)();
                    view()
                        .flex_row()
                        .items_center()
                        .px(px(14.0))
                        .gap(px(6.0))
                        .children((0..entries.len()).filter_map(move |at| {
                            let entry = entries.entry(at)?;
                            let label = crate::kit::listing_labels::entry_name(entry, &*catalog);
                            if entry == iptv_presentation::lists::FAVORITES
                                || entry == iptv_presentation::lists::RECENT
                                || (entry != iptv_presentation::lists::ALL
                                    && cards::is_radio_group_label(&label)
                                        != (mode.get() == BrowseMode::RadioStage))
                            {
                                return None;
                            }
                            let selected = move || store.list_entry() == entry;
                            Some(
                                view()
                                    .role(AccessibilityRole::Tab)
                                    .accessible(true)
                                    .accessibility_state(move || AccessibilityState {
                                        selected: selected(),
                                        ..Default::default()
                                    })
                                    .cursor(Cursor::Pointer)
                                    .h(px(28.0))
                                    .px(px(11.0))
                                    .rounded(px(999.0))
                                    .border(px(1.0))
                                    .border_color(move || {
                                        if selected() {
                                            rgb(FOCUSED_CELL)
                                        } else {
                                            tint(0xFFFFFF, 0x16)
                                        }
                                    })
                                    .justify_center()
                                    .bg(move || {
                                        if selected() {
                                            rgb(FOCUSED_CELL)
                                        } else {
                                            tint(0xFFFFFF, 0x08)
                                        }
                                    })
                                    .hover(|s| s.border_color(tint(ZAP_CYAN, 0x88)))
                                    .on_press(move || {
                                        touch.notify();
                                        query.set(String::new());
                                        (store.hooks().activate_entry)(entry);
                                    })
                                    .child(
                                        text(cards::short_group_label(&label))
                                            .number_of_lines(1)
                                            .font_family(EDITORIAL_SANS)
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_size(px(11.5))
                                            .text_color(move || {
                                                rgb(if selected() {
                                                    FOCUSED_TEXT
                                                } else {
                                                    BRIGHT_TEXT
                                                })
                                            }),
                                    ),
                            )
                        }))
                })),
        )
}
