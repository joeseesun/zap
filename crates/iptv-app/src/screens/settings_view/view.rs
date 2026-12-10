//! Pure view for the settings screen: pages on the left, rows on the right,
//! focused row description below, and editors over it (`editors`).

use nsh_core::Checked;
use nsh_core::prelude::*;

use super::{DIM_ALPHA, PANEL_ALPHA, WHITE, editors};
use crate::host::CaptionMode;
use crate::kit::facts::{Kit, TouchHook};
use crate::kit::fonts::{EDITORIAL_SANS, LIST_ITEM, SANS, SECTION};
use crate::kit::i18n::{tr, trf};
use crate::kit::list_rows::{self, Mark, ROW, ROW_TWO};
use crate::kit::scale::Scale;
use crate::kit::settings_words as words;
use crate::kit::ui_kit::{self, HEADING_ROW};
use crate::stores::settings_screen::{
    PlaylistControl, RowId, SettingsRowKind, SettingsRowView, SettingsStore,
};
use crate::theme::{
    BRIGHT_TEXT, FOCUSED_TEXT, GLASS_TOP_ALPHA, LIST_TEXT, RADIO_GREEN, RADIUS_CARD, RADIUS_PILL,
    RESTING_ALPHA, SURFACE_BORDER_ALPHA, TEXT_DISABLED_ALPHA, TEXT_SECONDARY_ALPHA, ZAP_CYAN,
    ZAP_GOLD,
};
use crate::tint;

const PANEL_W: f32 = 860.0;
const PAGES_W: f32 = 230.0;
/// Help keeps four lines at the same app/system text scale as its label.
const FOOTER_H: f32 = 72.0;

pub(super) fn secondary() -> Rgba {
    ui_kit::secondary()
}

fn subtitle_engine_card(kit: Kit, touch: TouchHook) -> impl IntoElement {
    let tick = signal(0u64);
    let enabled = move || {
        let _ = tick.get();
        crate::host::caption_snapshot().enabled
    };
    let mode_label = move || {
        let _ = tick.get();
        let snap = crate::host::caption_snapshot();
        if snap.source_lang == "zh" {
            tr("Single language")
        } else {
            match snap.mode {
                CaptionMode::Bilingual => tr("Bilingual"),
                CaptionMode::ChineseOnly => tr("Chinese only"),
                CaptionMode::OriginalOnly => tr("Original only"),
            }
        }
    };
    let font_label = move || {
        let _ = tick.get();
        match crate::host::caption_snapshot().font_scale {
            0 => "A-",
            2 => "A+",
            _ => "A",
        }
    };
    let sync_label = move || {
        let _ = tick.get();
        let ms = crate::host::caption_snapshot().sync_offset_ms;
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
    view()
        .test_id("settings-subtitle-engine-card")
        .rounded(px(RADIUS_CARD))
        .border(px(1.0))
        .border_color(tint(WHITE, GLASS_TOP_ALPHA))
        .bg(move || rgb(kit.with_theme(|t| t.background.alt)))
        .px(px(16.0))
        .py(px(12.0))
        .gap(px(10.0))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(10.0))
                .child(view().w(px(8.0)).h(px(8.0)).rounded(px(4.0)).bg(move || {
                    if enabled() {
                        rgb(RADIO_GREEN)
                    } else {
                        tint(WHITE, 0x44)
                    }
                }))
                .child(
                    text(move || tr("Bilingual Subtitle Engine"))
                        .font_family(EDITORIAL_SANS)
                        .font_weight(FontWeight::BOLD)
                        .text_size(px(14.5))
                        .text_color(rgb(BRIGHT_TEXT)),
                )
                .child(
                    view()
                        .px(px(8.0))
                        .py(px(2.0))
                        .rounded(px(RADIUS_PILL))
                        .bg(tint(WHITE, RESTING_ALPHA))
                        .child(
                            text(backend)
                                .font_family(EDITORIAL_SANS)
                                .text_size(px(11.0))
                                .text_color(tint(WHITE, TEXT_SECONDARY_ALPHA)),
                        ),
                )
                .child(view().flex_1())
                .child(
                    view()
                        .role(AccessibilityRole::Button)
                        .accessible(true)
                        .label(move || tr("Edit API config").to_owned())
                        .cursor(Cursor::Pointer)
                        .px(px(10.0))
                        .py(px(5.0))
                        .rounded(px(RADIUS_PILL))
                        .border(px(1.0))
                        .border_color(tint(WHITE, SURFACE_BORDER_ALPHA))
                        .bg(tint(WHITE, RESTING_ALPHA))
                        .hover(|s| s.border_color(tint(WHITE, 0x48)))
                        .on_press(move || {
                            touch.notify();
                            crate::host::open_caption_config();
                            tick.set(tick.get_untracked().wrapping_add(1));
                        })
                        .child(
                            text(move || tr("Edit API config"))
                                .font_family(EDITORIAL_SANS)
                                .text_size(px(11.5))
                                .text_color(tint(WHITE, TEXT_SECONDARY_ALPHA)),
                        ),
                ),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(8.0))
                .child(
                    view()
                        .role(AccessibilityRole::Button)
                        .accessible(true)
                        .label(move || tr("Bilingual captions").to_owned())
                        .cursor(Cursor::Pointer)
                        .px(px(12.0))
                        .py(px(6.0))
                        .rounded(px(RADIUS_PILL))
                        .border(px(1.0))
                        .border_color(move || {
                            if enabled() {
                                tint(ZAP_GOLD, 0xCC)
                            } else {
                                tint(WHITE, SURFACE_BORDER_ALPHA)
                            }
                        })
                        .bg(move || {
                            if enabled() {
                                rgb(ZAP_GOLD)
                            } else {
                                tint(WHITE, RESTING_ALPHA * 2)
                            }
                        })
                        .hover(|s| s.border_color(tint(WHITE, 0x48)))
                        .on_press(move || {
                            touch.notify();
                            crate::host::toggle_captions();
                            tick.set(tick.get_untracked().wrapping_add(1));
                        })
                        .child(
                            text(move || tr("Bilingual captions"))
                                .font_family(EDITORIAL_SANS)
                                .font_weight(FontWeight::BOLD)
                                .text_size(px(12.0))
                                .text_color(move || {
                                    rgb(if enabled() { FOCUSED_TEXT } else { BRIGHT_TEXT })
                                }),
                        ),
                )
                .child(
                    view()
                        .role(AccessibilityRole::Button)
                        .accessible(true)
                        .label(move || mode_label().to_owned())
                        .cursor(Cursor::Pointer)
                        .px(px(10.0))
                        .py(px(6.0))
                        .rounded(px(RADIUS_PILL))
                        .border(px(1.0))
                        .border_color(tint(WHITE, SURFACE_BORDER_ALPHA))
                        .bg(tint(WHITE, RESTING_ALPHA))
                        .hover(|s| s.border_color(tint(WHITE, 0x48)))
                        .on_press(move || {
                            touch.notify();
                            crate::host::cycle_caption_mode();
                            tick.set(tick.get_untracked().wrapping_add(1));
                        })
                        .child(
                            text(mode_label)
                                .font_family(EDITORIAL_SANS)
                                .text_size(px(12.0))
                                .text_color(rgb(BRIGHT_TEXT)),
                        ),
                )
                .child(
                    view()
                        .role(AccessibilityRole::Button)
                        .accessible(true)
                        .label(font_label)
                        .cursor(Cursor::Pointer)
                        .px(px(10.0))
                        .py(px(6.0))
                        .rounded(px(RADIUS_PILL))
                        .border(px(1.0))
                        .border_color(tint(WHITE, SURFACE_BORDER_ALPHA))
                        .bg(tint(WHITE, RESTING_ALPHA))
                        .hover(|s| s.border_color(tint(WHITE, 0x48)))
                        .on_press(move || {
                            touch.notify();
                            crate::host::cycle_caption_font();
                            tick.set(tick.get_untracked().wrapping_add(1));
                        })
                        .child(
                            text(font_label)
                                .font_family(EDITORIAL_SANS)
                                .font_weight(FontWeight::BOLD)
                                .text_size(px(12.0))
                                .text_color(rgb(BRIGHT_TEXT)),
                        ),
                )
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .rounded(px(RADIUS_PILL))
                        .border(px(1.0))
                        .border_color(tint(WHITE, SURFACE_BORDER_ALPHA))
                        .bg(tint(WHITE, RESTING_ALPHA))
                        .child(
                            view()
                                .role(AccessibilityRole::Button)
                                .accessible(true)
                                .label("-0.5s")
                                .cursor(Cursor::Pointer)
                                .px(px(8.0))
                                .py(px(5.0))
                                .on_press(move || {
                                    touch.notify();
                                    crate::host::nudge_caption_sync(-500);
                                    tick.set(tick.get_untracked().wrapping_add(1));
                                })
                                .child(
                                    text("−")
                                        .font_family(EDITORIAL_SANS)
                                        .font_weight(FontWeight::BOLD)
                                        .text_size(px(12.0))
                                        .text_color(rgb(BRIGHT_TEXT)),
                                ),
                        )
                        .child(
                            text(sync_label)
                                .font_family(EDITORIAL_SANS)
                                .text_size(px(11.5))
                                .text_color(tint(WHITE, TEXT_SECONDARY_ALPHA)),
                        )
                        .child(
                            view()
                                .role(AccessibilityRole::Button)
                                .accessible(true)
                                .label("+0.5s")
                                .cursor(Cursor::Pointer)
                                .px(px(8.0))
                                .py(px(5.0))
                                .on_press(move || {
                                    touch.notify();
                                    crate::host::nudge_caption_sync(500);
                                    tick.set(tick.get_untracked().wrapping_add(1));
                                })
                                .child(
                                    text("+")
                                        .font_family(EDITORIAL_SANS)
                                        .font_weight(FontWeight::BOLD)
                                        .text_size(px(12.0))
                                        .text_color(rgb(BRIGHT_TEXT)),
                                ),
                        ),
                )
                .child(view().flex_1())
                .child(
                    text(move || tr("Subtitle preview"))
                        .font_family(EDITORIAL_SANS)
                        .text_size(px(11.5))
                        .text_color(tint(WHITE, TEXT_SECONDARY_ALPHA)),
                ),
        )
}

/// The settings screen.
pub(crate) fn layer(
    store: SettingsStore,
    kit: Kit,
    touch: TouchHook,
    covered: impl Fn() -> bool + 'static,
) -> impl IntoElement {
    let size = Scale::new();
    view()
        .test_id("settings-layer")
        .accessibility_elements_hidden(covered)
        .absolute()
        .inset_0()
        .pointer_events(PointerEvents::BoxNone)
        .child(when(
            move || store.is_open(),
            move || screen(store, kit, touch, size),
        ))
}

fn screen(store: SettingsStore, kit: Kit, touch: TouchHook, size: Scale) -> impl IntoElement {
    let rows = computed(move || store.rows_view());
    let editing = computed(move || store.editor_kind().is_some());
    let shown = computed(move || store.shown_pages());
    effect(move || {
        shown.with(|_| ());
        untracked(|| store.refresh_screen());
    });
    if !cfg!(feature = "test-support")
        && crate::host::DESKTOP
        && idiom() != nsh_core::platform::Idiom::Tv
    {
        // Full-window standalone Settings page (macOS / Desktop native settings workspace).
        return view()
            .test_id("settings-screen")
            .absolute()
            .inset_0()
            .flex_row()
            .bg(move || rgb(kit.with_theme(|t| t.background.window)))
            .child(
                view()
                    .test_id("settings-content")
                    .accessibility_elements_hidden(move || editing.get())
                    .flex_1()
                    .flex_row()
                    // Left Standalone Settings Sidebar
                    .child(
                        view()
                            .w(px(252.0))
                            .flex_shrink_0()
                            .pt_safe_area()
                            .px(px(16.0))
                            .py(px(18.0))
                            .gap(px(12.0))
                            .border_r(px(1.0))
                            .border_color(tint(WHITE, GLASS_TOP_ALPHA))
                            .bg(move || rgb(kit.with_theme(|t| t.background.panel)))
                            .child(
                                view()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(10.0))
                                    .px(px(6.0))
                                    .child(
                                        image(crate::kit::content_image::zap_logo_src())
                                            .w(px(30.0))
                                            .h(px(30.0))
                                            .rounded(px(8.0))
                                            .object_fit(ResizeMode::Contain),
                                    )
                                    .child(
                                        text(move || tr("Settings"))
                                            .font_family(EDITORIAL_SANS)
                                            .font_weight(FontWeight::BOLD)
                                            .text_size(px(19.0))
                                            .text_color(rgb(BRIGHT_TEXT)),
                                    ),
                            )
                            .child(
                                view()
                                    .role(AccessibilityRole::Button)
                                    .accessible(true)
                                    .label(move || tr("Close").to_owned())
                                    .cursor(Cursor::Pointer)
                                    .px(px(12.0))
                                    .py(px(8.0))
                                    .rounded(px(10.0))
                                    .border(px(1.0))
                                    .border_color(tint(WHITE, GLASS_TOP_ALPHA))
                                    .bg(tint(WHITE, RESTING_ALPHA))
                                    .hover(|s| s.border_color(tint(ZAP_CYAN, 0x88)))
                                    .on_press(move || {
                                        touch.notify();
                                        store.close();
                                    })
                                    .child(
                                        text(move || format!("←  {}", tr("Close")))
                                            .font_family(EDITORIAL_SANS)
                                            .font_weight(FontWeight::BOLD)
                                            .text_size(px(13.0))
                                            .text_color(rgb(BRIGHT_TEXT)),
                                    ),
                            )
                            .child(
                                view()
                                    .test_id("settings-quick-add-source")
                                    .role(AccessibilityRole::Button)
                                    .accessible(true)
                                    .label(move || tr("Add playlist").to_owned())
                                    .cursor(Cursor::Pointer)
                                    .px(px(12.0))
                                    .py(px(9.0))
                                    .rounded(px(10.0))
                                    .border(px(1.0))
                                    .border_color(tint(ZAP_CYAN, 0x66))
                                    .bg(tint(ZAP_CYAN, 0x20))
                                    .hover(|s| s.border_color(tint(ZAP_CYAN, 0xCC)))
                                    .on_press(move || {
                                        touch.notify();
                                        store.tap_row(RowId::Key("playlists.add"));
                                    })
                                    .child(
                                        text(move || format!("+  {}", tr("Add playlist")))
                                            .font_family(EDITORIAL_SANS)
                                            .font_weight(FontWeight::BOLD)
                                            .text_size(px(13.0))
                                            .text_color(rgb(ZAP_CYAN)),
                                    ),
                            )
                            .child(view().flex_1().child(pages(store, kit, touch, size))),
                    )
                    // Right Full-Height Centered Content Workspace
                    .child(
                        view()
                            .flex_1()
                            .min_w(px(0.0))
                            .pt_safe_area()
                            .items_center()
                            .px(px(36.0))
                            .py(px(22.0))
                            .child(
                                view()
                                    .w_full()
                                    .max_w(px(860.0))
                                    .flex_1()
                                    .min_h(px(0.0))
                                    .gap(px(14.0))
                                    .child(
                                        view()
                                            .flex_row()
                                            .items_center()
                                            .gap(px(12.0))
                                            .child(
                                                text(move || {
                                                    store
                                                        .current_page_key()
                                                        .map_or_else(|| tr("Settings"), words::page)
                                                })
                                                .font_family(EDITORIAL_SANS)
                                                .font_weight(FontWeight::BOLD)
                                                .text_size(px(24.0))
                                                .text_color(rgb(BRIGHT_TEXT)),
                                            )
                                            .child(view().flex_1())
                                            .child(
                                                text(move || store.hint(kit.keys_shown()))
                                                    .font_family(EDITORIAL_SANS)
                                                    .text_size(px(12.0))
                                                    .text_color(tint(WHITE, TEXT_SECONDARY_ALPHA)),
                                            ),
                                    )
                                    .child(subtitle_engine_card(kit, touch))
                                    .child(
                                        view()
                                            .flex_1()
                                            .min_h(px(0.0))
                                            .rounded(px(RADIUS_CARD))
                                            .border(px(1.0))
                                            .border_color(tint(WHITE, GLASS_TOP_ALPHA))
                                            .bg(move || rgb(kit.with_theme(|t| t.background.panel)))
                                            .p(px(10.0))
                                            .child(rows_list(store, kit, touch, rows, size)),
                                    )
                                    .child(footer(store, size)),
                            ),
                    ),
            )
            .child(when(
                move || editing.get(),
                move || editors::layer(store, kit, touch),
            ))
            .into_element();
    }
    view()
        .test_id("settings-screen")
        .absolute()
        .inset_0()
        .flex_row()
        .child(
            view()
                .flex_1()
                .accessibility_elements_hidden(move || editing.get())
                .bg(tint(0x000000, 0x90))
                .on_press(move || {
                    touch.notify();
                    store.close();
                }),
        )
        .child(
            view()
                .test_id("settings-content")
                .accessibility_elements_hidden(move || editing.get())
                .w(move || size.px(PANEL_W))
                .max_w(percentage(0.92))
                .pt_safe_area()
                .px(move || size.px(20.0))
                .py(move || size.px(16.0))
                .gap(move || size.px(10.0))
                .border_l(px(1.0))
                .border_color(tint(WHITE, GLASS_TOP_ALPHA))
                .bg(move || rgb(kit.with_theme(|t| t.background.panel)))
                .child(header(store, kit, touch, size))
                .child(
                    view()
                        .flex_1()
                        .flex_row()
                        .gap(move || size.px(14.0))
                        .child(pages(store, kit, touch, size))
                        .child(rows_list(store, kit, touch, rows, size)),
                )
                .child(footer(store, size)),
        )
        .child(when(
            move || editing.get(),
            move || editors::layer(store, kit, touch),
        ))
        .into_element()
}

fn header(store: SettingsStore, kit: Kit, touch: TouchHook, size: Scale) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap(move || size.px(16.0))
        .child(ui_kit::title(size, move || tr("Settings")))
        .child(
            ui_kit::caption(size, move || store.hint(kit.keys_shown()))
                .flex_1()
                .number_of_lines(1),
        )
        .child(when(
            move || kit.back_controls(),
            move || {
                ui_kit::button_kit(
                    kit,
                    touch,
                    size,
                    move || tr("Close"),
                    || false,
                    move || store.close(),
                )
            },
        ))
}

fn pages(store: SettingsStore, kit: Kit, touch: TouchHook, size: Scale) -> impl IntoElement {
    let list = element_ref();
    let state = computed(move || store.pages_view());
    let chosen = computed(move || state.with(|(_, idx, _)| *idx));
    effect(move || {
        if let Some(i) = chosen.get() {
            list.scroll_to_index(i as u32, percentage(0.5), px(0.0), false);
        }
    });
    let entry = move |at: Position| {
        let page = move || state.with(|(pages, _, _)| pages.get(at.index()).copied());
        let is_chosen = move || chosen.get() == Some(at.index());
        let focused = move || {
            kit.keys_shown() && is_chosen() && state.with(|(_, _, pane_focused)| *pane_focused)
        };
        let mark = move || Mark::of(focused(), is_chosen());
        list_rows::row(size, ROW, mark)
            .role(AccessibilityRole::Tab)
            .accessible(true)
            .label(move || page().map_or("", |p| words::page(p.key)))
            .accessibility_state(move || AccessibilityState {
                selected: is_chosen(),
                ..Default::default()
            })
            .on_press(move || {
                touch.notify();
                store.tap_page(at.index());
            })
            .child(
                list_rows::name(size, move || page().map_or("", |p| words::page(p.key)))
                    .text_color(move || match mark() {
                        Mark::Focused => Mark::Focused.text(),
                        Mark::Current => rgb(kit.with_theme(|t| t.accent.light)),
                        Mark::Plain if page().is_some_and(|p| p.lit) => rgb(LIST_TEXT),
                        Mark::Plain => tint(WHITE, DIM_ALPHA),
                    }),
            )
    };
    nsh_core::element::list(move || state.with(|(pages, _, _)| pages.len()), entry)
        .keys(move || state.with(|(pages, _, _)| pages.iter().map(|p| p.key).collect::<Vec<_>>()))
        .estimated_item_size(list_rows::pitch(size, ROW))
        .element_ref(&list)
        .w(move || size.px(PAGES_W))
}

fn rows_list(
    store: SettingsStore,
    kit: Kit,
    touch: TouchHook,
    rows: Memo<Vec<SettingsRowView>>,
    size: Scale,
) -> impl IntoElement {
    let list = element_ref();
    let focused_row = computed(move || store.focused_row());
    let focused_control = computed(move || focused_row.get().and_then(|(_, control)| control));
    let focused_index = computed(move || {
        focused_row
            .get()
            .and_then(|(id, _)| rows.with(|r| r.iter().position(|row| row.id == Some(id))))
    });
    effect(move || {
        if let Some(i) = focused_index.get()
            && kit.keys_shown()
        {
            list.scroll_to_index(i as u32, percentage(0.5), px(0.0), false);
        }
    });
    let page = computed(move || store.current_page_key());
    effect(move || {
        page.get();
        list.scroll_to_index(0, percentage(0.0), px(0.0), false);
    });
    nsh_core::element::list(
        move || rows.with(Vec::len),
        move |at| {
            row_view(
                store,
                kit,
                touch,
                rows,
                at,
                focused_index,
                focused_control,
                size,
            )
        },
    )
    .estimated_item_size(list_rows::pitch(size, ROW))
    .element_ref(&list)
    .flex_1()
}

#[allow(clippy::too_many_arguments)]
fn row_view(
    store: SettingsStore,
    kit: Kit,
    touch: TouchHook,
    rows: Memo<Vec<SettingsRowView>>,
    at: Position,
    focused_index: Memo<Option<usize>>,
    focused_control: Memo<Option<PlaylistControl>>,
    size: Scale,
) -> impl IntoElement {
    let row = move || rows.with(|rows| rows.get(at.index()).cloned());
    let heading = move || row().is_some_and(|r| r.kind == SettingsRowKind::Heading);
    let lit = move || row().is_some_and(|r| r.lit);
    let focused = move || kit.keys_shown() && focused_index.get() == Some(at.index());
    let playlist = move || match row().map(|r| r.kind) {
        Some(SettingsRowKind::Playlist { id, enabled }) => Some((id, enabled)),
        _ => None,
    };
    let mark = move || {
        Mark::of(
            focused()
                && matches!(
                    focused_control.get(),
                    None | Some(PlaylistControl::Visibility)
                ),
            false,
        )
    };
    let open_actions = move || {
        touch.notify();
        if let Some(id) = row().and_then(|r| r.id) {
            store.hold_row(id);
        }
    };
    let title = move || row().map_or_else(String::new, |r| r.title);
    let note = move || row().map_or_else(String::new, |r| r.note);
    let value = move || row().map_or_else(String::new, |r| r.value);
    let swatch = move || row().and_then(|r| r.swatch);
    let pitch = move || match row() {
        Some(r) if r.kind == SettingsRowKind::Heading => HEADING_ROW,
        Some(r) if r.note.is_empty() => ROW,
        None => ROW,
        _ => ROW_TWO,
    };
    let content = list_rows::row_with(size, pitch, mark)
        .flex_1()
        .role(move || match row().map(|r| r.kind) {
            Some(SettingsRowKind::Heading) => AccessibilityRole::Header,
            Some(SettingsRowKind::Playlist { .. }) => AccessibilityRole::Checkbox,
            Some(SettingsRowKind::Switch { .. }) => AccessibilityRole::Switch,
            _ => AccessibilityRole::Button,
        })
        .accessible(true)
        .label(move || {
            [title(), value(), note()]
                .into_iter()
                .filter(|part| !part.is_empty())
                .collect::<Vec<_>>()
                .join(" · ")
        })
        .accessibility_state(move || {
            let checked = |on: bool| Some(if on { Checked::True } else { Checked::False });
            match row() {
                None => AccessibilityState::default(),
                Some(r) => match r.kind {
                    SettingsRowKind::Heading => AccessibilityState::default(),
                    SettingsRowKind::Playlist { enabled, .. } => AccessibilityState {
                        checked: checked(enabled),
                        ..Default::default()
                    },
                    SettingsRowKind::Switch { on } => AccessibilityState {
                        disabled: !r.lit,
                        checked: checked(on),
                        ..Default::default()
                    },
                    SettingsRowKind::Button => AccessibilityState {
                        disabled: !r.lit,
                        ..Default::default()
                    },
                },
            }
        })
        .flex_row()
        .items_center()
        .justify_start()
        .gap(move || size.px(12.0))
        .on_press(move || {
            touch.notify();
            if let Some(id) = row().and_then(|r| r.id) {
                store.tap_row(id);
            }
        })
        .on_long_press(open_actions)
        .on_context_menu(move |_: &nsh_core::ContextMenuEvent| open_actions())
        .child(ui_kit::playlist_checkbox_kit(
            kit,
            size,
            move || playlist().is_some(),
            move || playlist().is_some_and(|(_, enabled)| enabled),
            mark,
        ))
        .child(
            view()
                .flex_1()
                .child(
                    list_rows::name(size, title)
                        .pt(move || size.px(if heading() { 8.0 } else { 0.0 }))
                        .text_size(move || {
                            size.text_px(if heading() { SECTION } else { LIST_ITEM })
                        })
                        .text_color(move || match (heading(), mark(), lit()) {
                            (true, _, _) => secondary(),
                            (false, Mark::Focused, true) => Mark::Focused.text(),
                            (false, Mark::Focused, false) => Mark::Focused.disabled(),
                            (false, _, true) => rgb(LIST_TEXT),
                            (false, _, false) => tint(WHITE, DIM_ALPHA),
                        }),
                )
                .child(when(
                    move || !note().is_empty(),
                    move || ui_kit::detail(size, note).text_color(move || mark().secondary()),
                )),
        )
        .child(
            view()
                .w(move || size.px(16.0))
                .h(move || size.px(16.0))
                .rounded(px(3.0))
                .border(px(1.0))
                .border_color(move || mark().text())
                .bg(move || swatch().map_or(tint(WHITE, 0), rgb))
                .opacity(move || if swatch().is_some() { 1.0_f32 } else { 0.0 }),
        )
        .child(
            list_rows::second(size, value, SANS).text_color(move || match (mark(), lit()) {
                (Mark::Focused, true) => Mark::Focused.text(),
                (_, true) => rgb(kit.with_theme(|t| t.accent.light)),
                (Mark::Focused, false) => Mark::Focused.disabled(),
                (_, false) => tint(WHITE, TEXT_DISABLED_ALPHA),
            }),
        );
    view().flex_row().items_center().child(content).child(when(
        move || playlist().is_some(),
        move || {
            let side = move || size.whole(32.0);
            let inset = move || px((ui_kit::TOUCH - side()) / 2.0);
            let button = move |control, icon, label: fn(&str) -> String| {
                let focused = move || focused() && focused_control.get() == Some(control);
                ui_kit::round_button(
                    side,
                    move || {
                        if focused() {
                            Mark::Focused.bg()
                        } else {
                            tint(kit.with_theme(|t| t.background.panel), PANEL_ALPHA)
                        }
                    },
                    move || {
                        if focused() {
                            Mark::Focused.text()
                        } else {
                            rgb(WHITE)
                        }
                    },
                    icon,
                    move || label(&title()),
                    move || {
                        touch.notify();
                        if let Some((id, _)) = playlist() {
                            store.tap_playlist_control(id, control);
                        }
                    },
                )
                .accessibility_state(move || AccessibilityState {
                    selected: focused(),
                    ..Default::default()
                })
                .mx(inset)
            };
            view()
                .flex_row()
                .items_center()
                .child(button(
                    PlaylistControl::More,
                    ui_kit::icons::Icon::More,
                    |name| trf("More options for {name}", &[("name", name.into())]),
                ))
                .child(
                    button(
                        PlaylistControl::Delete,
                        ui_kit::icons::Icon::Trash,
                        |name| trf("Delete “{name}”", &[("name", name.into())]),
                    )
                    .test_id("settings-delete-playlist"),
                )
        },
    ))
}

fn footer(store: SettingsStore, size: Scale) -> impl IntoElement {
    ui_kit::body(size, move || store.footer_text())
        .test_id("settings-help")
        .h(move || px(size.of(FOOTER_H) * store.text_factor().max(1.0)))
        .flex_shrink_0()
        .px(move || size.px(4.0))
        .number_of_lines(4)
}
