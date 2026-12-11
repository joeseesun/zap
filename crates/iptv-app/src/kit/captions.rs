// [INPUT]: depends on `nsh_core::prelude`, `crate::host::{caption_snapshot, CaptionMode, CaptionSnapshot, CaptionStatus}`, `crate::kit::content_image::zap_logo_src`, `crate::kit::fonts::EDITORIAL_SANS`, `crate::kit::i18n::tr`, and `crate::theme`.
// [OUTPUT]: shared draggable bilingual captions, preparation/error status, style menu, and fullscreen radio visualizer.
// [POS]: shared live caption & audio-visualizer overlays for guide and fullscreen playback.
// [PROTOCOL]: Update this header on change, then check ../../../../GEMINI.md

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use nsh_core::prelude::*;

use crate::host::{AsrModelDownloadState, CaptionMode, CaptionSnapshot, CaptionStatus};
use crate::kit::audio_shader::{
    AudioUniforms, AudioVizMode, ambient_stage_shader, compile_radio_shader, step_audio_uniforms,
};
use crate::kit::fonts::EDITORIAL_SANS;
use crate::kit::i18n::{tr, trf};
use crate::theme::{
    BRIGHT_TEXT, FOCUSED_CELL, FOCUSED_TEXT, RADIO_GREEN, RECORDING, ZAP_CYAN, ZAP_GOLD,
};
use crate::tint;

const CAPTION_POLL: Duration = Duration::from_millis(65);

/// Shared by the windowed preview and full-screen video; position is a percentage of picture height.
/// `menu` controls the unified caption settings popover (toggled from the bottom play bar so no
/// permanent floating CC icon ever lingers over pure fullscreen video).
pub(crate) fn subtitle_text(
    snap: Signal<CaptionSnapshot>,
    menu: Signal<bool>,
    height: impl Fn() -> f32 + Copy + 'static,
    bottom: impl Fn() -> f32 + Copy + 'static,
) -> impl IntoElement {
    let position = signal(snap.with_untracked(|s| s.position));
    let drag = stored(None::<(f32, u8)>);
    let refresh = move || snap.set(crate::host::caption_snapshot());
    effect(move || {
        let saved = snap.with(|s| s.position);
        if drag.with(|v| v.is_none()) {
            position.set(saved);
        }
    });
    let cue = move || snap.with(|s| !s.source.is_empty() || !s.target.is_empty());
    let font = move || {
        height().mul_add(0.056, 0.0).clamp(16.0, 48.0)
            * snap.with(|s| match s.font_scale {
                0 => 0.85,
                2 => 1.25,
                _ => 1.0,
            })
    };
    view()
        .absolute()
        .inset_0()
        .pointer_events(PointerEvents::BoxNone)
        .child(when(
            move || cue(),
            move || {
                view()
                    .test_id("live-captions-overlay")
                    .absolute()
                    .left(px(28.0))
                    .right(px(28.0))
                    .bottom(move || px(bottom().max(height() * f32::from(position.get()) / 100.0)))
                    .items_center()
                    .pointer_events(PointerEvents::BoxNone)
                    .child(
                        view()
                            .max_w(percentage(0.94))
                            .px(px(16.0))
                            .py(px(8.0))
                            .rounded(px(6.0))
                            .bg(tint(0x000000, 0x99))
                            .gap(px(4.0))
                            .items_center()
                            .cursor(Cursor::Move)
                            .label(move || tr("Drag subtitles to reposition"))
                            .on_press(|_: &PressEvent| {})
                            .on_touch(move |event: &nsh_core::TouchEvent| {
                                let Some(point) = event.points.iter().find(|p| p.changed) else {
                                    return;
                                };
                                match event.phase {
                                    nsh_core::TouchPhase::Start => drag.with(|v| {
                                        *v = Some((point.page.y.0, position.get_untracked()))
                                    }),
                                    nsh_core::TouchPhase::Move => {
                                        if let Some((y, start)) = drag.with(|v| *v) {
                                            position.set(
                                                (f32::from(start)
                                                    + (y - point.page.y.0) * 100.0
                                                        / height().max(1.0))
                                                .clamp(0.0, 65.0)
                                                    as u8,
                                            );
                                        }
                                    }
                                    nsh_core::TouchPhase::End => {
                                        drag.with(|v| *v = None);
                                        crate::host::set_caption_position(position.get_untracked());
                                        refresh();
                                    }
                                    nsh_core::TouchPhase::Cancel => {
                                        drag.with(|v| *v = None);
                                        refresh();
                                    }
                                }
                            })
                            .child(when(
                                move || {
                                    snap.with(|s| {
                                        s.mode == CaptionMode::Bilingual
                                            && s.source_lang != "zh"
                                            && !s.source.is_empty()
                                            && !s.target.is_empty()
                                            && s.source != s.target
                                    })
                                },
                                move || {
                                    text(move || snap.with(|s| s.source.clone()))
                                        .font_family(EDITORIAL_SANS)
                                        .text_size(move || px(font() * 0.74))
                                        .text_color(tint(0xFFFFFF, 0xE0))
                                        .text_center()
                                        .number_of_lines(2)
                                },
                            ))
                            .child(
                                text(move || {
                                    snap.with(|s| {
                                        if s.mode == CaptionMode::OriginalOnly
                                            || s.target.is_empty()
                                        {
                                            s.source.clone()
                                        } else {
                                            s.target.clone()
                                        }
                                    })
                                })
                                .font_family(EDITORIAL_SANS)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(move || px(font()))
                                .text_color(rgb(BRIGHT_TEXT))
                                .text_center()
                                .number_of_lines(2),
                            ),
                    )
            },
        ))
        .child(when(
            move || {
                !cue()
                    && snap.with(|s| {
                        s.enabled
                            && matches!(s.status, CaptionStatus::Starting | CaptionStatus::Error(_))
                    })
            },
            move || {
                view()
                    .test_id("caption-activity")
                    .absolute()
                    .left(px(18.0))
                    .top(px(18.0))
                    .rounded(px(8.0))
                    .px(px(12.0))
                    .py(px(7.0))
                    .border(px(1.0))
                    .border_color(tint(0xFFFFFF, 0x1A))
                    .bg(tint(0x0B0E14, 0xC8))
                    .pointer_events(PointerEvents::None)
                    .child(
                        text(move || {
                            snap.with(|s| match &s.status {
                                CaptionStatus::Error(error) => {
                                    format!("{} · {error}", tr("Captions unavailable"))
                                }
                                _ => tr("Generating bilingual captions…").to_owned(),
                            })
                        })
                        .font_family(EDITORIAL_SANS)
                        .text_size(px(12.0))
                        .text_color(tint(0xFFFFFF, 0xD8)),
                    )
            },
        ))
        // Unified Caption Settings Popover (only shown when explicitly opened from the play bar;
        // zero permanent floating CC icon burned into the video corner!).
        .child(when(
            move || menu.get(),
            move || {
                let is_enabled = move || snap.with(|s| s.enabled);
                let is_chinese = move || snap.with(|s| s.source_lang == "zh");
                let cur_mode = move || snap.with(|s| s.mode);
                let cur_font = move || snap.with(|s| s.font_scale);
                view()
                    .test_id("caption-style-menu")
                    .absolute()
                    .left(px(14.0))
                    .bottom(move || px((bottom() + 8.0).max(58.0)))
                    .w(px(312.0))
                    .p(px(14.0))
                    .rounded(px(14.0))
                    .border(px(1.0))
                    .border_color(tint(0xFFFFFF, 0x22))
                    .bg(tint(0x0E121A, 0xF5))
                    .gap(px(12.0))
                            // Row 1: Header + Live Status Dot + Status Pill
                            .child(
                                view()
                                    .flex_row()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(8.0))
                                    .child(
                                        view()
                                            .flex_row()
                                            .items_center()
                                            .gap(px(8.0))
                                            .child(
                                                view()
                                                    .w(px(8.0))
                                                    .h(px(8.0))
                                                    .rounded(px(4.0))
                                                    .bg(move || {
                                                        snap.with(|s| {
                                                            if !s.enabled {
                                                                tint(0xFFFFFF, 0x38)
                                                            } else {
                                                                match s.status {
                                                                    CaptionStatus::Live
                                                                    | CaptionStatus::Listening => {
                                                                        rgb(RADIO_GREEN)
                                                                    }
                                                                    CaptionStatus::Starting => {
                                                                        rgb(ZAP_GOLD)
                                                                    }
                                                                    CaptionStatus::Error(_) => {
                                                                        rgb(RECORDING)
                                                                    }
                                                                    CaptionStatus::Off => {
                                                                        tint(0xFFFFFF, 0x38)
                                                                    }
                                                                }
                                                            }
                                                        })
                                                    }),
                                            )
                                            .child(
                                                text(move || tr("Bilingual captions"))
                                                    .font_family(EDITORIAL_SANS)
                                                    .font_weight(FontWeight::BOLD)
                                                    .text_size(px(13.5))
                                                    .text_color(rgb(BRIGHT_TEXT)),
                                            ),
                                    )
                                    .child(
                                        text(move || {
                                            if is_enabled() {
                                                tr("On")
                                            } else {
                                                tr("Off")
                                            }
                                        })
                                        .font_family(EDITORIAL_SANS)
                                        .font_weight(FontWeight::BOLD)
                                        .text_size(px(11.5))
                                        .text_color(move || {
                                            if is_enabled() {
                                                rgb(RADIO_GREEN)
                                            } else {
                                                tint(0xFFFFFF, 0x72)
                                            }
                                        }),
                                    ),
                            )
                            // Row 2: Caption Mode Segmented Control (includes Off directly!)
                            .child(
                                view()
                                    .gap(px(6.0))
                                    .child(
                                        text(move || tr("Caption mode"))
                                            .font_family(EDITORIAL_SANS)
                                            .text_size(px(11.0))
                                            .text_color(tint(0xFFFFFF, 0x8C)),
                                    )
                                    .child(when(is_chinese, move || {
                                        view()
                                            .flex_row()
                                            .gap(px(6.0))
                                            .child(
                                                view()
                                                    .flex_1()
                                                    .role(AccessibilityRole::Button)
                                                    .accessible(true)
                                                    .label(move || tr("Off"))
                                                    .cursor(Cursor::Pointer)
                                                    .py(px(6.5))
                                                    .px(px(6.0))
                                                    .rounded(px(8.0))
                                                    .border(px(1.0))
                                                    .border_color(move || {
                                                        if !is_enabled() {
                                                            rgb(FOCUSED_CELL)
                                                        } else {
                                                            tint(0xFFFFFF, 0x18)
                                                        }
                                                    })
                                                    .bg(move || {
                                                        if !is_enabled() {
                                                            rgb(FOCUSED_CELL)
                                                        } else {
                                                            tint(0xFFFFFF, 0x0C)
                                                        }
                                                    })
                                                    .hover(|s| {
                                                        s.border_color(tint(ZAP_CYAN, 0x88))
                                                    })
                                                    .items_center()
                                                    .justify_center()
                                                    .on_press(move || {
                                                        crate::host::set_captions_enabled(false);
                                                        refresh();
                                                    })
                                                    .child(
                                                        text(move || tr("Off"))
                                                            .number_of_lines(1)
                                                            .font_family(EDITORIAL_SANS)
                                                            .font_weight(FontWeight::SEMIBOLD)
                                                            .text_size(px(11.5))
                                                            .text_color(move || {
                                                                rgb(if !is_enabled() {
                                                                    FOCUSED_TEXT
                                                                } else {
                                                                    BRIGHT_TEXT
                                                                })
                                                            }),
                                                    ),
                                            )
                                            .child(
                                                view()
                                                    .flex_1()
                                                    .role(AccessibilityRole::Button)
                                                    .accessible(true)
                                                    .label(move || tr("Single language"))
                                                    .cursor(Cursor::Pointer)
                                                    .py(px(6.5))
                                                    .px(px(6.0))
                                                    .rounded(px(8.0))
                                                    .border(px(1.0))
                                                    .border_color(move || {
                                                        if is_enabled() {
                                                            rgb(FOCUSED_CELL)
                                                        } else {
                                                            tint(0xFFFFFF, 0x18)
                                                        }
                                                    })
                                                    .bg(move || {
                                                        if is_enabled() {
                                                            rgb(FOCUSED_CELL)
                                                        } else {
                                                            tint(0xFFFFFF, 0x0C)
                                                        }
                                                    })
                                                    .hover(|s| {
                                                        s.border_color(tint(ZAP_CYAN, 0x88))
                                                    })
                                                    .items_center()
                                                    .justify_center()
                                                    .on_press(move || {
                                                        crate::host::set_captions_enabled(true);
                                                        refresh();
                                                    })
                                                    .child(
                                                        text(move || tr("Single language"))
                                                            .number_of_lines(1)
                                                            .font_family(EDITORIAL_SANS)
                                                            .font_weight(FontWeight::SEMIBOLD)
                                                            .text_size(px(11.5))
                                                            .text_color(move || {
                                                                rgb(if is_enabled() {
                                                                    FOCUSED_TEXT
                                                                } else {
                                                                    BRIGHT_TEXT
                                                                })
                                                            }),
                                                    ),
                                            )
                                    }))
                                    .child(when(
                                        move || !is_chinese(),
                                        move || {
                                            view().flex_row().gap(px(5.0)).children(
                                                [
                                                    None,
                                                    Some(CaptionMode::Bilingual),
                                                    Some(CaptionMode::ChineseOnly),
                                                    Some(CaptionMode::OriginalOnly),
                                                ]
                                                .into_iter()
                                                .map(move |choice| {
                                                    let label_of = move || match choice {
                                                        None => tr("Off"),
                                                        Some(CaptionMode::Bilingual) => {
                                                            tr("Bilingual")
                                                        }
                                                        Some(CaptionMode::ChineseOnly) => {
                                                            tr("Chinese only")
                                                        }
                                                        Some(CaptionMode::OriginalOnly) => {
                                                            tr("Original only")
                                                        }
                                                    };
                                                    let active = move || match choice {
                                                        None => !is_enabled(),
                                                        Some(m) => is_enabled() && cur_mode() == m,
                                                    };
                                                    view()
                                                        .flex_1()
                                                        .role(AccessibilityRole::Button)
                                                        .accessible(true)
                                                        .label(label_of)
                                                        .cursor(Cursor::Pointer)
                                                        .py(px(6.5))
                                                        .px(px(4.0))
                                                        .rounded(px(8.0))
                                                        .border(px(1.0))
                                                        .border_color(move || {
                                                            if active() {
                                                                rgb(FOCUSED_CELL)
                                                            } else {
                                                                tint(0xFFFFFF, 0x18)
                                                            }
                                                        })
                                                        .bg(move || {
                                                            if active() {
                                                                rgb(FOCUSED_CELL)
                                                            } else {
                                                                tint(0xFFFFFF, 0x0C)
                                                            }
                                                        })
                                                        .hover(|s| {
                                                            s.border_color(tint(ZAP_CYAN, 0x88))
                                                        })
                                                        .items_center()
                                                        .justify_center()
                                                        .on_press(move || {
                                                            match choice {
                                                                None => {
                                                                    crate::host::set_captions_enabled(
                                                                        false,
                                                                    );
                                                                }
                                                                Some(mode) => {
                                                                    crate::host::set_caption_mode(
                                                                        mode,
                                                                    );
                                                                    crate::host::set_captions_enabled(
                                                                        true,
                                                                    );
                                                                }
                                                            }
                                                            refresh();
                                                        })
                                                        .child(
                                                            text(label_of)
                                                                .number_of_lines(1)
                                                                .font_family(EDITORIAL_SANS)
                                                                .font_weight(FontWeight::SEMIBOLD)
                                                                .text_size(px(11.5))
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
                                        },
                                    )),
                            )
                            // Row 3: Subtitle Size Segmented Control (Small / Medium / Large)
                            .child(
                                view()
                                    .gap(px(6.0))
                                    .child(
                                        text(move || tr("Subtitle size"))
                                            .font_family(EDITORIAL_SANS)
                                            .text_size(px(11.0))
                                            .text_color(tint(0xFFFFFF, 0x8C)),
                                    )
                                    .child(view().flex_row().gap(px(6.0)).children(
                                        [0u8, 1u8, 2u8].into_iter().map(move |scale| {
                                            let label_of = move || match scale {
                                                0 => tr("Small"),
                                                2 => tr("Large"),
                                                _ => tr("Medium"),
                                            };
                                            let active = move || cur_font() == scale;
                                            view()
                                                .flex_1()
                                                .role(AccessibilityRole::Button)
                                                .accessible(true)
                                                .label(label_of)
                                                .cursor(Cursor::Pointer)
                                                .py(px(6.5))
                                                .rounded(px(8.0))
                                                .border(px(1.0))
                                                .border_color(move || {
                                                    if active() {
                                                        rgb(FOCUSED_CELL)
                                                    } else {
                                                        tint(0xFFFFFF, 0x18)
                                                    }
                                                })
                                                .bg(move || {
                                                    if active() {
                                                        rgb(FOCUSED_CELL)
                                                    } else {
                                                        tint(0xFFFFFF, 0x0C)
                                                    }
                                                })
                                                .hover(|s| s.border_color(tint(ZAP_CYAN, 0x88)))
                                                .items_center()
                                                .justify_center()
                                                .on_press(move || {
                                                    crate::host::set_caption_font(scale);
                                                    refresh();
                                                })
                                                .child(
                                                    text(label_of)
                                                        .number_of_lines(1)
                                                        .font_family(EDITORIAL_SANS)
                                                        .font_weight(FontWeight::SEMIBOLD)
                                                        .text_size(px(11.5))
                                                        .text_color(move || {
                                                            rgb(if active() {
                                                                FOCUSED_TEXT
                                                            } else {
                                                                BRIGHT_TEXT
                                                            })
                                                        }),
                                                )
                                        }),
                                    )),
                            )
                            // Row 4: Local Cohere 2 Nano Q8 Model Status / One-Click Download
                            .child(
                                view()
                                    .test_id("caption-model-row")
                                    .gap(px(6.0))
                                    .child(
                                        view()
                                            .flex_row()
                                            .items_center()
                                            .justify_between()
                                            .child(
                                                text(move || tr("Local ASR model"))
                                                    .font_family(EDITORIAL_SANS)
                                                    .text_size(px(11.0))
                                                    .text_color(tint(0xFFFFFF, 0x8C)),
                                            )
                                            .child(
                                                text(move || {
                                                    snap.with(|s| match &s.model_download {
                                                        AsrModelDownloadState::Ready => {
                                                            tr("Model ready").to_owned()
                                                        }
                                                        AsrModelDownloadState::Downloading {
                                                            percent,
                                                            ..
                                                        } => format!("{percent}%"),
                                                        AsrModelDownloadState::NotInstalled
                                                        | AsrModelDownloadState::Failed(_) => {
                                                            "Cohere 2 Nano Q8".to_owned()
                                                        }
                                                    })
                                                })
                                                .font_family(EDITORIAL_SANS)
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_size(px(10.5))
                                                .text_color(move || {
                                                    snap.with(|s| match s.model_download {
                                                        AsrModelDownloadState::Ready => {
                                                            rgb(RADIO_GREEN)
                                                        }
                                                        AsrModelDownloadState::Downloading {
                                                            ..
                                                        } => rgb(ZAP_CYAN),
                                                        AsrModelDownloadState::Failed(_) => {
                                                            rgb(RECORDING)
                                                        }
                                                        AsrModelDownloadState::NotInstalled => {
                                                            tint(0xFFFFFF, 0x72)
                                                        }
                                                    })
                                                }),
                                            ),
                                    )
                                    .child(when(
                                        move || {
                                            snap.with(|s| {
                                                matches!(
                                                    s.model_download,
                                                    AsrModelDownloadState::NotInstalled
                                                        | AsrModelDownloadState::Failed(_)
                                                )
                                            })
                                        },
                                        move || {
                                            view()
                                                .gap(px(5.0))
                                                .child(when(
                                                    move || {
                                                        snap.with(|s| {
                                                            matches!(
                                                                s.model_download,
                                                                AsrModelDownloadState::Failed(_)
                                                            )
                                                        })
                                                    },
                                                    move || {
                                                        text(move || {
                                                            snap.with(|s| match &s.model_download {
                                                                AsrModelDownloadState::Failed(
                                                                    err,
                                                                ) => err.clone(),
                                                                _ => String::new(),
                                                            })
                                                        })
                                                        .font_family(EDITORIAL_SANS)
                                                        .text_size(px(10.5))
                                                        .text_color(rgb(RECORDING))
                                                        .number_of_lines(2)
                                                    },
                                                ))
                                                .child(
                                                    view()
                                                        .test_id("caption-model-download-btn")
                                                        .role(AccessibilityRole::Button)
                                                        .accessible(true)
                                                        .label(move || {
                                                            snap.with(|s| match s.model_download {
                                                                AsrModelDownloadState::Failed(_) => {
                                                                    tr("Retry download")
                                                                }
                                                                _ => tr(
                                                                    "Download local model (503 MB)",
                                                                ),
                                                            })
                                                        })
                                                        .cursor(Cursor::Pointer)
                                                        .py(px(7.5))
                                                        .px(px(10.0))
                                                        .rounded(px(8.0))
                                                        .border(px(1.0))
                                                        .border_color(tint(ZAP_CYAN, 0x66))
                                                        .bg(tint(ZAP_CYAN, 0x1E))
                                                        .hover(|s| {
                                                            s.border_color(tint(ZAP_CYAN, 0xAA))
                                                                .bg(tint(ZAP_CYAN, 0x2C))
                                                        })
                                                        .items_center()
                                                        .justify_center()
                                                        .on_press(move || {
                                                            crate::host::start_asr_model_download();
                                                            refresh();
                                                        })
                                                        .child(
                                                            text(move || {
                                                                snap.with(|s| match s.model_download
                                                                {
                                                                    AsrModelDownloadState::Failed(
                                                                        _,
                                                                    ) => tr("Retry download"),
                                                                    _ => tr(
                                                                        "Download local model (503 MB)",
                                                                    ),
                                                                })
                                                            })
                                                            .font_family(EDITORIAL_SANS)
                                                            .font_weight(FontWeight::SEMIBOLD)
                                                            .text_size(px(11.5))
                                                            .text_color(rgb(BRIGHT_TEXT)),
                                                        ),
                                                )
                                        },
                                    ))
                                    .child(when(
                                        move || {
                                            snap.with(|s| {
                                                matches!(
                                                    s.model_download,
                                                    AsrModelDownloadState::Downloading { .. }
                                                )
                                            })
                                        },
                                        move || {
                                            view()
                                                .gap(px(6.0))
                                                .p(px(8.0))
                                                .rounded(px(8.0))
                                                .border(px(1.0))
                                                .border_color(tint(ZAP_CYAN, 0x44))
                                                .bg(tint(0xFFFFFF, 0x08))
                                                .child(
                                                    view()
                                                        .flex_row()
                                                        .items_center()
                                                        .justify_between()
                                                        .gap(px(6.0))
                                                        .child(
                                                            text(move || {
                                                                snap.with(|s| match s.model_download
                                                                {
                                                                    AsrModelDownloadState::Downloading {
                                                                        downloaded_mb,
                                                                        total_mb,
                                                                        percent,
                                                                    } => trf(
                                                                        "Downloading model ({done}/{total} MB · {pct}%)",
                                                                        &[
                                                                            ("done", (&downloaded_mb.to_string()).into()),
                                                                            ("total", (&total_mb.to_string()).into()),
                                                                            ("pct", (&percent.to_string()).into()),
                                                                        ],
                                                                    ),
                                                                    _ => String::new(),
                                                                })
                                                            })
                                                            .font_family(EDITORIAL_SANS)
                                                            .text_size(px(11.0))
                                                            .text_color(rgb(BRIGHT_TEXT))
                                                            .flex_1(),
                                                        )
                                                        .child(
                                                            view()
                                                                .role(AccessibilityRole::Button)
                                                                .accessible(true)
                                                                .label(move || tr("Cancel"))
                                                                .cursor(Cursor::Pointer)
                                                                .px(px(8.0))
                                                                .py(px(3.0))
                                                                .rounded(px(6.0))
                                                                .border(px(1.0))
                                                                .border_color(tint(0xFFFFFF, 0x22))
                                                                .bg(tint(0xFFFFFF, 0x0C))
                                                                .hover(|s| {
                                                                    s.border_color(tint(
                                                                        0xFFFFFF, 0x4C,
                                                                    ))
                                                                })
                                                                .on_press(move || {
                                                                    crate::host::cancel_asr_model_download();
                                                                    refresh();
                                                                })
                                                                .child(
                                                                    text(move || tr("Cancel"))
                                                                        .font_family(EDITORIAL_SANS)
                                                                        .text_size(px(10.5))
                                                                        .text_color(tint(
                                                                            0xFFFFFF, 0xCC,
                                                                        )),
                                                                ),
                                                        ),
                                                )
                                                .child(
                                                    view()
                                                        .h(px(4.0))
                                                        .rounded(px(2.0))
                                                        .bg(tint(0xFFFFFF, 0x1A))
                                                        .overflow_hidden()
                                                        .child(
                                                            view()
                                                                .h(px(4.0))
                                                                .w(move || {
                                                                    let pct = snap.with(|s| match s.model_download {
                                                                        AsrModelDownloadState::Downloading { percent, .. } => percent,
                                                                        _ => 0,
                                                                    });
                                                                    percentage(f32::from(pct) / 100.0)
                                                                })
                                                                .bg(rgb(ZAP_CYAN)),
                                                        ),
                                                )
                                        },
                                    )),
                            )
                            // Row 5: Reset Subtitle Position + Drag Hint
                            .child(
                                view()
                                    .gap(px(5.0))
                                    .child(
                                        view()
                                            .role(AccessibilityRole::Button)
                                            .accessible(true)
                                            .label(move || tr("Reset subtitle position"))
                                            .cursor(Cursor::Pointer)
                                            .py(px(7.0))
                                            .rounded(px(8.0))
                                            .border(px(1.0))
                                            .border_color(tint(0xFFFFFF, 0x1A))
                                            .bg(tint(0xFFFFFF, 0x0A))
                                            .hover(|s| s.border_color(tint(0xFFFFFF, 0x44)))
                                            .items_center()
                                            .justify_center()
                                            .on_press(move || {
                                                crate::host::set_caption_position(8);
                                                refresh();
                                            })
                                            .child(
                                                text(move || tr("Reset subtitle position"))
                                                    .font_family(EDITORIAL_SANS)
                                                    .text_size(px(12.0))
                                                    .text_color(rgb(BRIGHT_TEXT)),
                                            ),
                                    )
                                    .child(
                                        text(move || tr("Drag subtitles to reposition"))
                                            .font_family(EDITORIAL_SANS)
                                            .text_size(px(10.5))
                                            .text_center()
                                            .text_color(tint(0xFFFFFF, 0x6E)),
                                    ),
                            )
                    },
                ))
}

fn schedule_poll(
    alive: Rc<Cell<bool>>,
    snap: Signal<CaptionSnapshot>,
    audio: Signal<AudioUniforms>,
    audio_buf: Rc<RefCell<AudioUniforms>>,
    tick: Signal<u64>,
    visible: Rc<dyn Fn() -> bool>,
    audio_only: Rc<dyn Fn() -> bool>,
) {
    let _task = set_timeout(CAPTION_POLL, move || {
        if !alive.get() {
            return;
        }
        if !visible() {
            return;
        }
        let next = crate::host::caption_snapshot();
        let levels = next.audio_levels;
        if snap.with_untracked(|cur| *cur != next) {
            snap.set(next);
        }
        let t = tick.get_untracked().wrapping_add(1);
        tick.set(t);
        if audio_only() {
            let (changed, updated) = {
                let mut st = audio_buf.borrow_mut();
                let prev = *st;
                step_audio_uniforms(&mut st, &levels, t, true);
                (*st != prev, *st)
            };
            if changed {
                audio.set(updated);
            }
        }
        schedule_poll(alive, snap, audio, audio_buf, tick, visible, audio_only);
    });
}

/// Cinema bilingual subtitle overlay (silent sync — never exposes countdown/buffering banners)
/// plus Fullscreen Native Metal/WGPU WGSL Full-Stage Ambient Audio Visualizer.
pub(crate) fn layer(
    visible: Rc<dyn Fn() -> bool>,
    audio_only: Rc<dyn Fn() -> bool>,
    station_title: Rc<dyn Fn() -> String>,
    bottom_offset: Rc<dyn Fn() -> f32>,
) -> impl IntoElement {
    let alive = Rc::new(Cell::new(true));
    let cleanup_alive = Rc::clone(&alive);
    cleanup(move || cleanup_alive.set(false));

    let snap = signal(CaptionSnapshot::default());
    let audio = signal(AudioUniforms::default());
    let audio_buf = Rc::new(RefCell::new(AudioUniforms::default()));
    let dark_only = signal(false);
    let viz_mode = signal(AudioVizMode::SilkAurora);
    let tick = signal(0u64);
    let compiled_shader = if cfg!(feature = "test-support") {
        None
    } else {
        compile_radio_shader()
    };

    let effect_visible = Rc::clone(&visible);
    let effect_audio = Rc::clone(&audio_only);
    let effect_buf = Rc::clone(&audio_buf);
    effect(move || {
        if effect_visible() {
            let next = crate::host::caption_snapshot();
            if snap.with_untracked(|cur| *cur != next) {
                snap.set(next);
            }
            schedule_poll(
                Rc::clone(&alive),
                snap,
                audio,
                Rc::clone(&effect_buf),
                tick,
                Rc::clone(&effect_visible),
                Rc::clone(&effect_audio),
            );
        }
    });

    let show_visible = Rc::clone(&visible);
    let show_audio = Rc::clone(&audio_only);
    view()
        .absolute()
        .inset_0()
        .pointer_events(PointerEvents::BoxNone)
        // Fullscreen Audio-Only Native Metal GPU Ambient Visualizer Stage (0 DOM bar thrashing!)
        .child(when(
            move || !cfg!(feature = "test-support") && show_audio(),
            move || {
                let station_title = Rc::clone(&station_title);
                let title_for_hue = Rc::clone(&station_title);
                let station_hue = stored(move || {
                    let t = title_for_hue();
                    let mut hash = 2166136261u32;
                    for b in t.as_bytes() {
                        hash ^= u32::from(*b);
                        hash = hash.wrapping_mul(16777619);
                    }
                    const HUES: [u32; 6] = [
                        0xD94808, 0xC81E1E, 0x2563EB, 0x0D9488, 0x7C3AED, 0xD97706,
                    ];
                    HUES[(hash as usize) % HUES.len()]
                });
                view()
                    .test_id("fullscreen-audio-visualizer")
                    .absolute()
                    .inset_0()
                    .pointer_events(PointerEvents::None)
                    .bg(rgb(0x0B0A0D))
                    .items_center()
                    .justify_center()
                    .child(ambient_stage_shader(
                        compiled_shader.clone(),
                        audio,
                        viz_mode,
                        dark_only,
                        move || station_hue.with(|f| f()),
                        [0.50, 0.42],
                    ))
                    .child(
                        view()
                            .items_center()
                            .gap(px(18.0))
                            .pb(px(120.0))
                            .child(
                                image(move || crate::kit::content_image::zap_logo_src())
                                    .w(px(92.0))
                                    .h(px(92.0))
                                    .object_fit(ResizeMode::Contain),
                            )
                            .child(
                                text(move || {
                                    let t = station_title();
                                    if t.is_empty() {
                                        tr("Zap Radio").to_owned()
                                    } else {
                                        t
                                    }
                                })
                                .font_family(EDITORIAL_SANS)
                                .font_weight(FontWeight::BOLD)
                                .text_size(px(28.0))
                                .text_color(rgb(BRIGHT_TEXT)),
                            ),
                    )
            },
        ))
        .child(when(
            move || show_visible(),
            move || {
                let bottom_offset = Rc::clone(&bottom_offset);
                let bottom = stored(bottom_offset);
                let menu = signal(false);
                subtitle_text(
                    snap,
                    menu,
                    || crate::kit::viewport::size().height.0,
                    move || bottom.with(|offset| offset()),
                )
            },
        ))
}
