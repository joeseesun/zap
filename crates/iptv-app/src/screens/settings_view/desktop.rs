// [INPUT]: depends on `SettingsStore`, `RowControl`, `SettingsRowKind`, `SettingsRowView`, `EditorAction`, `Kit`, `TouchHook`, `super::desktop_cards`, and `super::editors`.
// [OUTPUT]: exports `screen` — the macOS/Desktop pointer-first Settings workspace with sidebar navigation and native inline controls (Toggle, Segmented, Swatch Strip, Inline Stepper, Expandable Dropdown).
// [POS]: desktop interaction view under `crates/iptv-app/src/screens/settings_view`; paired with the 10-foot TV drawer in `view.rs`.
// [PROTOCOL]: Update this header on change, then check ../../../../../GEMINI.md

use nsh_core::prelude::*;

use super::desktop_cards::{inline_stepper, toggle_switch, top_section};
use super::{
    WHITE, accent_rgb, active_pill_bg, active_pill_text, border_col, dim_col, divider_col,
    editors, ink_col, is_light, muted_col, panel_bg, resting_bg, sidebar_bg, win_bg,
};
use crate::kit::facts::{Kit, TouchHook};
use crate::kit::fonts::EDITORIAL_SANS;
use crate::kit::i18n::{tr, trf};
use crate::kit::settings_words as words;
use crate::kit::ui_kit::icons::{self, Icon};
use crate::stores::settings_screen::{
    EditorAction, PlaylistControl, RowControl, RowId, SettingsRowKind, SettingsRowView,
    SettingsStore,
};
use crate::theme::ZAP_CYAN;
use crate::tint;

const SIDEBAR_W: f32 = 240.0;

fn pen_line_icon_svg(light: bool) -> nsh_core::element::ImageSrc {
    let stroke = if light { "#171717" } else { "#EAEAEF" };
    let markup = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="{stroke}" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 20h9"/><path d="M16.5 3.5a2.12 2.12 0 0 1 3 3L7 19l-4 1 1-4Z"/></svg>"##
    );
    nsh_core::element::ImageSrc::svg_markup(&markup)
}

fn desktop_sidebar(store: SettingsStore, _kit: Kit, touch: TouchHook) -> impl IntoElement {
    let state = computed(move || store.pages_view());
    let chosen = computed(move || state.with(|(_, idx, _)| *idx));
    view()
        .w(px(SIDEBAR_W))
        .flex_shrink_0()
        .px(px(14.0))
        .pb(px(16.0))
        .pt(px(if crate::host::MACOS && !cfg!(feature = "test-support") {
            46.0
        } else {
            16.0
        }))
        .gap(px(10.0))
        .border_r(px(1.0))
        .border_color(divider_col)
        .bg(sidebar_bg)
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(9.0))
                .px(px(4.0))
                .pb(px(4.0))
                .window_drag(true)
                .child(
                    image(move || crate::kit::content_image::zap_logo_src())
                        .w(px(26.0))
                        .h(px(26.0))
                        .object_fit(ResizeMode::Contain),
                )
                .child(
                    text(move || tr("Settings"))
                        .font_family(EDITORIAL_SANS)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(16.5))
                        .text_color(ink_col)
                        .flex_1(),
                )
                .child(
                    view()
                        .window_drag(false)
                        .role(AccessibilityRole::Button)
                        .accessible(true)
                        .label(move || tr("Close").to_owned())
                        .cursor(Cursor::Pointer)
                        .px(px(10.0))
                        .py(px(5.0))
                        .rounded(px(8.0))
                        .bg(resting_bg)
                        .hover(|s| s.bg(tint(0x888888, 0x22)))
                        .on_press(move || {
                            touch.notify();
                            store.close();
                        })
                        .child(
                            text(move || tr("Close"))
                                .font_family(EDITORIAL_SANS)
                                .text_size(px(11.5))
                                .text_color(muted_col),
                        ),
                ),
        )
        .child(
            view()
                .flex_1()
                .min_h(px(0.0))
                .child(
                    nsh_core::element::list(
                        move || state.with(|(pages, _, _)| pages.len()),
                        move |at| {
                            let page =
                                move || state.with(|(pages, _, _)| pages.get(at.index()).copied());
                            let active = move || chosen.get() == Some(at.index());
                            view()
                                .role(AccessibilityRole::Tab)
                                .accessible(true)
                                .label(move || page().map_or("", |p| words::page(p.key)))
                                .cursor(Cursor::Pointer)
                                .h(px(36.0))
                                .my(px(1.5))
                                .px(px(12.0))
                                .rounded(px(9.0))
                                .flex_row()
                                .items_center()
                                .border(px(1.0))
                                .border_color(move || {
                                    if active() {
                                        if is_light() {
                                            tint(0x000000, 0x16)
                                        } else {
                                            tint(WHITE, 0x1C)
                                        }
                                    } else {
                                        rgba(0)
                                    }
                                })
                                .bg(move || {
                                    if active() {
                                        if is_light() {
                                            rgb(WHITE)
                                        } else {
                                            tint(WHITE, 0x12)
                                        }
                                    } else {
                                        rgba(0)
                                    }
                                })
                                .hover(|s| s.bg(tint(0x888888, 0x14)))
                                .on_press(move || {
                                    touch.notify();
                                    store.tap_page(at.index());
                                })
                                .child(
                                    text(move || page().map_or("", |p| words::page(p.key)))
                                        .font_family(EDITORIAL_SANS)
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_size(px(13.0))
                                        .text_color(move || {
                                            if active() {
                                                ink_col()
                                            } else if page().is_some_and(|p| p.lit) {
                                                muted_col()
                                            } else {
                                                dim_col()
                                            }
                                        }),
                                )
                        },
                    )
                    .keys(move || {
                        state.with(|(pages, _, _)| pages.iter().map(|p| p.key).collect::<Vec<_>>())
                    })
                    .estimated_item_size(px(39.0))
                    .flex_1(),
                ),
        )
}

fn desktop_row_item(
    store: SettingsStore,
    _kit: Kit,
    touch: TouchHook,
    row: SettingsRowView,
    expanded_dropdown: Signal<Option<RowId>>,
) -> impl IntoElement {
    if row.kind == SettingsRowKind::Heading {
        return view()
            .pt(px(14.0))
            .pb(px(6.0))
            .px(px(4.0))
            .child(
                text(row.title)
                    .font_family(EDITORIAL_SANS)
                    .font_weight(FontWeight::BOLD)
                    .text_size(px(12.0))
                    .text_color(muted_col),
            )
            .into_element();
    }

    let row_id = row.id;
    let lit = row.lit;
    let title = row.title;
    let subtitle = if !row.note.is_empty() && !row.description.is_empty() {
        format!("{} · {}", row.note, row.description)
    } else if !row.note.is_empty() {
        row.note
    } else {
        row.description
    };

    let dropdown_options: Option<(Vec<(String, Option<u32>)>, usize)> = match &row.control {
        RowControl::Choice { options, selected }
            if !(options.iter().all(|(_, sw)| sw.is_some())
                || (options.len() <= 4
                    && options.iter().all(|(lbl, _)| lbl.chars().count() <= 10))) =>
        {
            Some((options.clone(), *selected))
        }
        _ => None,
    };
    let has_dropdown = dropdown_options.is_some();

    let right_control: AnyElement = match row.kind {
        SettingsRowKind::Playlist { id, enabled } => view()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .child(toggle_switch(
                touch,
                {
                    let t = title.clone();
                    move || t.clone()
                },
                move || enabled,
                || false,
                move || {
                    if let Some(rid) = row_id {
                        store.tap_row(rid);
                    }
                },
            ))
            .child(
                view()
                    .test_id("settings-rename-playlist")
                    .role(AccessibilityRole::Button)
                    .accessible(true)
                    .label(move || tr("Rename").to_owned())
                    .cursor(Cursor::Pointer)
                    .w(px(30.0))
                    .h(px(30.0))
                    .rounded(px(8.0))
                    .items_center()
                    .justify_center()
                    .border(px(1.0))
                    .border_color(border_col)
                    .bg(resting_bg)
                    .hover(|s| s.border_color(tint(ZAP_CYAN, 0x99)))
                    .on_press(move || {
                        touch.notify();
                        store.tap_playlist_control(-id, PlaylistControl::Delete);
                    })
                    .child(image(move || pen_line_icon_svg(is_light())).w(px(14.0)).h(px(14.0))),
            )
            .child(
                view()
                    .role(AccessibilityRole::Button)
                    .accessible(true)
                    .label({
                        let t = title.clone();
                        move || trf("More options for {name}", &[("name", (&t).into())])
                    })
                    .cursor(Cursor::Pointer)
                    .w(px(30.0))
                    .h(px(30.0))
                    .rounded(px(8.0))
                    .items_center()
                    .justify_center()
                    .border(px(1.0))
                    .border_color(border_col)
                    .bg(resting_bg)
                    .hover(|s| s.border_color(tint(0x888888, 0x66)))
                    .on_press(move || {
                        touch.notify();
                        store.tap_playlist_control(id, PlaylistControl::More);
                    })
                    .child(
                        svg(icons::src(Icon::More))
                            .size(px(15.0))
                            .text_color(ink_col),
                    ),
            )
            .child(
                view()
                    .test_id("settings-delete-playlist")
                    .role(AccessibilityRole::Button)
                    .accessible(true)
                    .label(move || tr("Delete").to_owned())
                    .cursor(Cursor::Pointer)
                    .w(px(30.0))
                    .h(px(30.0))
                    .rounded(px(8.0))
                    .items_center()
                    .justify_center()
                    .border(px(1.0))
                    .border_color(border_col)
                    .bg(resting_bg)
                    .hover(|s| s.border_color(tint(0xEF4444, 0x88)))
                    .on_press(move || {
                        touch.notify();
                        store.tap_playlist_control(id, PlaylistControl::Delete);
                    })
                    .child(
                        svg(icons::src(Icon::Trash))
                            .size(px(14.0))
                            .text_color(muted_col),
                    ),
            )
            .into_element(),
        _ => match row.control {
            RowControl::Toggle { on } => toggle_switch(
                touch,
                {
                    let t = title.clone();
                    move || t.clone()
                },
                move || on,
                move || !lit,
                move || {
                    if let Some(rid) = row_id {
                        store.tap_row(rid);
                    }
                },
            )
            .into_element(),
            RowControl::Choice { options, selected } => {
                let all_swatches = !options.is_empty() && options.iter().all(|(_, sw)| sw.is_some());
                let short_segmented = !all_swatches
                    && options.len() <= 4
                    && options.iter().all(|(lbl, _)| lbl.chars().count() <= 10);

                if all_swatches {
                    let mut strip = view().flex_row().flex_wrap().items_center().gap(px(6.0));
                    for (idx, (lbl, sw)) in options.into_iter().enumerate() {
                        let is_sel = idx == selected;
                        let hex = sw.unwrap_or(ZAP_CYAN);
                        strip = strip.child(
                            view()
                                .role(AccessibilityRole::Button)
                                .accessible(true)
                                .label(lbl)
                                .cursor(Cursor::Pointer)
                                .w(px(24.0))
                                .h(px(24.0))
                                .rounded(px(12.0))
                                .items_center()
                                .justify_center()
                                .border(px(if is_sel { 2.0 } else { 1.0 }))
                                .border_color(move || {
                                    if is_sel {
                                        ink_col()
                                    } else {
                                        border_col()
                                    }
                                })
                                .bg(rgb(hex))
                                .on_press(move || {
                                    if let Some(rid) = row_id {
                                        touch.notify();
                                        store.tap_row(rid);
                                        store.editor_action(EditorAction::Pick(idx));
                                    }
                                }),
                        );
                    }
                    strip.into_element()
                } else if short_segmented {
                    let mut segs = view()
                        .flex_row()
                        .items_center()
                        .gap(px(2.0))
                        .p(px(2.0))
                        .rounded(px(9.0))
                        .border(px(1.0))
                        .border_color(border_col)
                        .bg(resting_bg);
                    for (idx, (lbl, _)) in options.into_iter().enumerate() {
                        let is_sel = idx == selected;
                        let lbl_copy = lbl.clone();
                        segs = segs.child(
                            view()
                                .role(AccessibilityRole::Button)
                                .accessible(true)
                                .label(lbl)
                                .cursor(Cursor::Pointer)
                                .px(px(10.0))
                                .py(px(5.0))
                                .rounded(px(7.0))
                                .bg(move || {
                                    if is_sel {
                                        active_pill_bg()
                                    } else {
                                        rgba(0)
                                    }
                                })
                                .hover(|s| s.bg(tint(0x888888, 0x16)))
                                .on_press(move || {
                                    if let Some(rid) = row_id {
                                        touch.notify();
                                        store.tap_row(rid);
                                        store.editor_action(EditorAction::Pick(idx));
                                    }
                                })
                                .child(
                                    text(lbl_copy)
                                        .font_family(EDITORIAL_SANS)
                                        .font_weight(if is_sel {
                                            FontWeight::BOLD
                                        } else {
                                            FontWeight::NORMAL
                                        })
                                        .text_size(px(11.5))
                                        .text_color(move || {
                                            if is_sel {
                                                active_pill_text()
                                            } else {
                                                muted_col()
                                            }
                                        }),
                                ),
                        );
                    }
                    segs.into_element()
                } else {
                    let current_label = options
                        .get(selected)
                        .map(|(l, _)| l.clone())
                        .unwrap_or_else(|| row.value.clone());
                    let is_open = move || row_id.is_some() && expanded_dropdown.get() == row_id;
                    view()
                        .role(AccessibilityRole::Button)
                        .accessible(true)
                        .label(current_label.clone())
                        .cursor(Cursor::Pointer)
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .px(px(12.0))
                        .py(px(6.0))
                        .rounded(px(9.0))
                        .border(px(1.0))
                        .border_color(move || {
                            if is_open() {
                                tint(accent_rgb(), 0xAA)
                            } else {
                                border_col()
                            }
                        })
                        .bg(resting_bg)
                        .hover(|s| s.border_color(tint(0x888888, 0x66)))
                        .on_press(move || {
                            touch.notify();
                            if expanded_dropdown.get_untracked() == row_id {
                                expanded_dropdown.set(None);
                            } else {
                                expanded_dropdown.set(row_id);
                            }
                        })
                        .child(
                            text(current_label)
                                .font_family(EDITORIAL_SANS)
                                .text_size(px(12.0))
                                .text_color(ink_col),
                        )
                        .child(
                            text(move || if is_open() { "▴" } else { "▾" })
                                .font_family(EDITORIAL_SANS)
                                .text_size(px(11.0))
                                .text_color(muted_col),
                        )
                        .into_element()
                }
            }
            RowControl::Number {
                shown,
                can_dec,
                can_inc,
            } => inline_stepper(
                touch,
                move || shown.clone(),
                move || lit && can_dec,
                move || lit && can_inc,
                move || {
                    if let Some(rid) = row_id {
                        store.tap_row(rid);
                        store.editor_action(EditorAction::Step(-1));
                        store.editor_action(EditorAction::Commit);
                    }
                },
                move || {
                    if let Some(rid) = row_id {
                        store.tap_row(rid);
                        store.editor_action(EditorAction::Step(1));
                        store.editor_action(EditorAction::Commit);
                    }
                },
            )
            .into_element(),
            RowControl::Action | RowControl::None => {
                let val_label = row.value.clone();
                view()
                    .role(AccessibilityRole::Button)
                    .accessible(true)
                    .label(title.clone())
                    .cursor(Cursor::Pointer)
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .px(px(12.0))
                    .py(px(6.0))
                    .rounded(px(9.0))
                    .border(px(1.0))
                    .border_color(border_col)
                    .bg(resting_bg)
                    .opacity(if lit { 1.0_f32 } else { 0.45 })
                    .hover(|s| s.border_color(tint(0x888888, 0x66)))
                    .on_press(move || {
                        if lit && let Some(rid) = row_id {
                            touch.notify();
                            store.tap_row(rid);
                        }
                    })
                    .child(when(
                        move || !val_label.is_empty(),
                        {
                            let v = row.value.clone();
                            move || {
                                text(v.clone())
                                    .font_family(EDITORIAL_SANS)
                                    .text_size(px(12.0))
                                    .text_color(move || rgb(accent_rgb()))
                            }
                        },
                    ))
                    .child(
                        text("›")
                            .font_family(EDITORIAL_SANS)
                            .font_weight(FontWeight::BOLD)
                            .text_size(px(14.0))
                            .text_color(muted_col),
                    )
                    .into_element()
            }
        },
    };

    view()
        .rounded(px(12.0))
        .border(px(1.0))
        .border_color(border_col)
        .bg(panel_bg)
        .px(px(16.0))
        .py(px(12.0))
        .gap(px(10.0))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(16.0))
                .child(
                    view()
                        .flex_1()
                        .min_w(px(0.0))
                        .gap(px(2.0))
                        .child(
                            text(title)
                                .font_family(EDITORIAL_SANS)
                                .font_weight(FontWeight::MEDIUM)
                                .text_size(px(13.5))
                                .text_color(move || if lit { ink_col() } else { dim_col() }),
                        )
                        .child(when(
                            {
                                let s = subtitle.clone();
                                move || !s.is_empty()
                            },
                            move || {
                                text(subtitle.clone())
                                    .font_family(EDITORIAL_SANS)
                                    .text_size(px(11.5))
                                    .number_of_lines(2)
                                    .text_color(muted_col)
                            },
                        )),
                )
                .child(right_control),
        )
        .child(when(
            move || has_dropdown && row_id.is_some() && expanded_dropdown.get() == row_id,
            move || {
                let mut tray = view()
                    .flex_row()
                    .flex_wrap()
                    .gap(px(6.0))
                    .pt(px(8.0))
                    .border_t(px(1.0))
                    .border_color(divider_col);
                if let Some((ref opts, sel)) = dropdown_options {
                    for (idx, (lbl, sw)) in opts.iter().enumerate() {
                        let is_sel = idx == sel;
                        let lbl_str = lbl.clone();
                        let sw_val = *sw;
                        tray = tray.child(
                            view()
                                .role(AccessibilityRole::Option)
                                .accessible(true)
                                .label(lbl_str.clone())
                                .cursor(Cursor::Pointer)
                                .flex_row()
                                .items_center()
                                .gap(px(6.0))
                                .px(px(11.0))
                                .py(px(6.0))
                                .rounded(px(8.0))
                                .border(px(1.0))
                                .border_color(move || {
                                    if is_sel {
                                        tint(accent_rgb(), 0xAA)
                                    } else {
                                        border_col()
                                    }
                                })
                                .bg(move || {
                                    if is_sel {
                                        active_pill_bg()
                                    } else {
                                        resting_bg()
                                    }
                                })
                                .hover(|s| s.border_color(tint(0x888888, 0x66)))
                                .on_press(move || {
                                    if let Some(rid) = row_id {
                                        touch.notify();
                                        expanded_dropdown.set(None);
                                        store.tap_row(rid);
                                        store.editor_action(EditorAction::Pick(idx));
                                    }
                                })
                                .child(when(
                                    move || sw_val.is_some(),
                                    move || {
                                        view()
                                            .w(px(12.0))
                                            .h(px(12.0))
                                            .rounded(px(6.0))
                                            .bg(rgb(sw_val.unwrap_or(WHITE)))
                                    },
                                ))
                                .child(
                                    text(lbl_str)
                                        .font_family(EDITORIAL_SANS)
                                        .font_weight(if is_sel {
                                            FontWeight::BOLD
                                        } else {
                                            FontWeight::NORMAL
                                        })
                                        .text_size(px(12.0))
                                        .text_color(move || {
                                            if is_sel {
                                                active_pill_text()
                                            } else {
                                                ink_col()
                                            }
                                        }),
                                ),
                        );
                    }
                }
                tray
            },
        ))
        .into_element()
}

/// Native macOS / Desktop pointer-first Settings screen (zero TV drawers, inline controls).
pub(super) fn screen(
    store: SettingsStore,
    kit: Kit,
    touch: TouchHook,
    rows: Memo<Vec<SettingsRowView>>,
    editing: Memo<bool>,
) -> impl IntoElement {
    let expanded_dropdown = signal(None::<RowId>);
    let page_key = computed(move || store.current_page_key());
    effect(move || {
        let _ = page_key.get();
        expanded_dropdown.set(None);
    });

    view()
        .test_id("settings-screen")
        .absolute()
        .inset_0()
        .flex_row()
        .bg(win_bg)
        .child(
            view()
                .test_id("settings-content")
                .accessibility_elements_hidden(move || editing.get())
                .flex_1()
                .flex_row()
                .child(desktop_sidebar(store, kit, touch))
                .child(
                    scroll()
                        .flex_1()
                        .min_w(px(0.0))
                        .pt_safe_area()
                        .child(
                            view()
                                .w_full()
                                .items_center()
                                .px(px(36.0))
                                .py(px(24.0))
                                .child(
                                    view()
                                        .w_full()
                                        .max_w(px(760.0))
                                        .gap(px(12.0))
                                        .child(top_section(kit, touch, page_key))
                                        .child(dynamic(move || {
                                            let items = rows.get();
                                            view()
                                                .gap(px(8.0))
                                                .pb(px(32.0))
                                                .children(items.into_iter().map(move |row| {
                                                    desktop_row_item(
                                                        store,
                                                        kit,
                                                        touch,
                                                        row,
                                                        expanded_dropdown,
                                                    )
                                                }))
                                                .into_element()
                                        })),
                                ),
                        ),
                ),
        )
        .child(when(
            move || editing.get(),
            move || editors::layer(store, kit, touch),
        ))
}
