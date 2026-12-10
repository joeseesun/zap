// [INPUT]: depends on `nsh_core::prelude`, `crate::host::{caption_snapshot, CaptionMode, CaptionSnapshot, CaptionStatus}`, `crate::kit::content_image::zap_logo_src`, `crate::kit::fonts::EDITORIAL_SANS`, `crate::kit::i18n::tr`, and `crate::theme`.
// [OUTPUT]: shared draggable bilingual captions, preparation/error status, style menu, and fullscreen radio visualizer.
// [POS]: shared live caption & audio-visualizer overlays for guide and fullscreen playback.
// [PROTOCOL]: Update this header on change, then check ../../../../GEMINI.md

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use nsh_core::prelude::*;

use crate::host::{CaptionMode, CaptionSnapshot, CaptionStatus};
use crate::kit::fonts::EDITORIAL_SANS;
use crate::kit::i18n::tr;
use crate::theme::{BRIGHT_TEXT, GLASS_TOP_ALPHA, RADIO_GREEN, ZAP_AZURE, ZAP_BLUE, ZAP_CYAN};
use crate::tint;

const CAPTION_POLL: Duration = Duration::from_millis(85);
const BAR_COUNT: usize = 24;

/// Shared by the windowed preview and full-screen video; position is a percentage of picture height.
pub(crate) fn subtitle_text(
    snap: Signal<CaptionSnapshot>,
    height: impl Fn() -> f32 + Copy + 'static,
    bottom: impl Fn() -> f32 + Copy + 'static,
) -> impl IntoElement {
    let position = signal(snap.with_untracked(|s| s.position));
    let drag = stored(None::<(f32, u8)>);
    let menu = signal(false);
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
            move || !cue() && snap.with(|s| s.enabled && s.status != CaptionStatus::Off),
            move || {
                view()
                    .test_id("caption-activity")
                    .absolute()
                    .left(px(18.0))
                    .top(px(18.0))
                    .rounded(px(7.0))
                    .px(px(12.0))
                    .py(px(8.0))
                    .bg(tint(0x000000, 0x99))
                    .pointer_events(PointerEvents::None)
                    .child(
                        text(move || {
                            snap.with(|s| match &s.status {
                                CaptionStatus::Error(error) => {
                                    format!("{} · {error}", tr("Captions unavailable"))
                                }
                                CaptionStatus::Live => tr("Listening for speech…").to_owned(),
                                _ => tr("Generating bilingual captions…").to_owned(),
                            })
                        })
                        .font_family(EDITORIAL_SANS)
                        .text_size(px(12.0))
                        .text_color(tint(0xFFFFFF, 0xD8)),
                    )
            },
        ))
        .child(
            view()
                .absolute()
                .right(px(14.0))
                .top(px(14.0))
                .items_end()
                .gap(px(8.0))
                .child(
                    view()
                        .test_id("caption-style-button")
                        .role(AccessibilityRole::Button)
                        .accessible(true)
                        .label(move || tr("Bilingual captions"))
                        .cursor(Cursor::Pointer)
                        .w(px(36.0))
                        .h(px(32.0))
                        .rounded(px(6.0))
                        .bg(tint(0x000000, 0x99))
                        .items_center()
                        .justify_center()
                        .on_press(move || menu.set(!menu.get_untracked()))
                        .child(
                            svg(crate::kit::ui_kit::icons::src(
                                crate::kit::ui_kit::icons::Icon::Subtitles,
                            ))
                            .w(px(20.0))
                            .h(px(20.0))
                            .text_color(rgb(BRIGHT_TEXT)),
                        ),
                )
                .child(when(
                    move || menu.get(),
                    move || {
                        view()
                            .test_id("caption-style-menu")
                            .w(px(220.0))
                            .p(px(8.0))
                            .rounded(px(10.0))
                            .bg(tint(0x11151C, 0xFA))
                            .gap(px(4.0))
                            .children((0..4).map(move |at| {
                                view()
                                    .role(AccessibilityRole::Button)
                                    .accessible(true)
                                    .cursor(Cursor::Pointer)
                                    .h(px(36.0))
                                    .px(px(8.0))
                                    .justify_center()
                                    .rounded(px(5.0))
                                    .hover(|s| s.bg(tint(0xFFFFFF, 0x18)))
                                    .label(move || match at {
                                        0 => tr("Bilingual captions"),
                                        1 => tr("Caption mode"),
                                        2 => tr("Subtitle size"),
                                        _ => tr("Reset subtitle position"),
                                    })
                                    .on_press(move || {
                                        match at {
                                            0 => {
                                                crate::host::toggle_captions();
                                            }
                                            1 => {
                                                crate::host::cycle_caption_mode();
                                            }
                                            2 => {
                                                crate::host::cycle_caption_font();
                                            }
                                            _ => crate::host::set_caption_position(8),
                                        }
                                        refresh();
                                    })
                                    .child(
                                        text(move || match at {
                                            0 => format!(
                                                "{} · {}",
                                                tr("Bilingual captions"),
                                                if snap.with(|s| s.enabled) {
                                                    tr("On")
                                                } else {
                                                    tr("Off")
                                                }
                                            ),
                                            1 => snap
                                                .with(|s| {
                                                    if s.source_lang == "zh" {
                                                        tr("Single language")
                                                    } else {
                                                        match s.mode {
                                                            CaptionMode::Bilingual => {
                                                                tr("Bilingual")
                                                            }
                                                            CaptionMode::ChineseOnly => {
                                                                tr("Chinese only")
                                                            }
                                                            CaptionMode::OriginalOnly => {
                                                                tr("Original only")
                                                            }
                                                        }
                                                    }
                                                })
                                                .to_owned(),
                                            2 => format!(
                                                "{} · {}",
                                                tr("Subtitle size"),
                                                snap.with(|s| match s.font_scale {
                                                    0 => tr("Small"),
                                                    2 => tr("Large"),
                                                    _ => tr("Medium"),
                                                })
                                            ),
                                            _ => tr("Reset subtitle position").to_owned(),
                                        })
                                        .font_family(EDITORIAL_SANS)
                                        .text_size(px(12.0))
                                        .text_color(rgb(BRIGHT_TEXT)),
                                    )
                            }))
                    },
                )),
        )
}

fn audio_stage_bg_svg() -> nsh_core::element::ImageSrc {
    nsh_core::element::ImageSrc::svg_markup(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1200 720" preserveAspectRatio="xMidYMid slice">
  <defs>
    <radialGradient id="aud1" cx="50%" cy="38%" r="58%">
      <stop offset="0%" stop-color="#0EA5E9" stop-opacity="0.28"/>
      <stop offset="48%" stop-color="#2563EB" stop-opacity="0.12"/>
      <stop offset="100%" stop-color="#07080B" stop-opacity="0.98"/>
    </radialGradient>
    <radialGradient id="aud2" cx="50%" cy="80%" r="44%">
      <stop offset="0%" stop-color="#10B981" stop-opacity="0.16"/>
      <stop offset="100%" stop-color="#07080B" stop-opacity="0"/>
    </radialGradient>
  </defs>
  <rect width="1200" height="720" fill="#07080B"/>
  <rect width="1200" height="720" fill="url(#aud1)"/>
  <rect width="1200" height="720" fill="url(#aud2)"/>
</svg>"##,
    )
}

fn schedule_poll(
    alive: Rc<Cell<bool>>,
    snap: Signal<CaptionSnapshot>,
    tick: Signal<u64>,
    visible: Rc<dyn Fn() -> bool>,
) {
    let _task = set_timeout(CAPTION_POLL, move || {
        if !alive.get() {
            return;
        }
        if !visible() {
            return;
        }
        let next = crate::host::caption_snapshot();
        if snap.with_untracked(|cur| *cur != next) {
            snap.set(next);
        }
        tick.set(tick.get_untracked().wrapping_add(1));
        schedule_poll(alive, snap, tick, visible);
    });
}

fn bar_color(idx: usize) -> Rgba {
    if idx < 8 {
        rgb(ZAP_BLUE)
    } else if idx < 16 {
        rgb(ZAP_AZURE)
    } else if idx < 21 {
        rgb(ZAP_CYAN)
    } else {
        rgb(RADIO_GREEN)
    }
}

fn bar_height_px(levels: &[u8; BAR_COUNT], idx: usize, tick: u64, max_h: f32) -> f32 {
    let has_real = levels.iter().any(|&v| v > 2);
    let pct = if has_real {
        f32::from(levels[idx]) / 100.0
    } else {
        // Gentle breathing wave while stream audio warms up or if captions are toggled off.
        let t = tick as f32 * 0.22;
        let p = idx as f32 * 0.42;
        let w = 0.22 + 0.16 * (t + p).sin().abs() + 0.12 * (t * 0.65 - p * 1.3).cos().abs();
        w.clamp(0.10, 0.56)
    };
    (max_h * pct).clamp(6.0, max_h)
}

/// Cinema bilingual subtitle overlay (silent sync — never exposes countdown/buffering banners)
/// plus Fullscreen Ambient Audio-Only 24-Band FFT Level Visualizer.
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
    let tick = signal(0u64);
    let effect_visible = Rc::clone(&visible);
    effect(move || {
        if effect_visible() {
            let next = crate::host::caption_snapshot();
            if snap.with_untracked(|cur| *cur != next) {
                snap.set(next);
            }
            schedule_poll(Rc::clone(&alive), snap, tick, Rc::clone(&effect_visible));
        }
    });

    let show_visible = Rc::clone(&visible);
    let show_audio = Rc::clone(&audio_only);
    view()
        .absolute()
        .inset_0()
        .pointer_events(PointerEvents::BoxNone)
        // Fullscreen Audio-Only Ambient Visualizer Stage (24-Band CAVA FFT Level Bars)
        .child(when(
            move || !cfg!(feature = "test-support") && show_audio(),
            move || {
                let station_title = Rc::clone(&station_title);
                view()
                    .test_id("fullscreen-audio-visualizer")
                    .absolute()
                    .inset_0()
                    .pointer_events(PointerEvents::None)
                    .items_center()
                    .justify_center()
                    .child(svg(audio_stage_bg_svg()).absolute().inset_0())
                    .child(
                        view()
                            .items_center()
                            .gap(px(22.0))
                            .pb(px(96.0))
                            .child(
                                view()
                                    .w(px(124.0))
                                    .h(px(124.0))
                                    .rounded(px(30.0))
                                    .border(px(1.5))
                                    .border_color(tint(ZAP_CYAN, 0x55))
                                    .bg(tint(0x0B0F19, 0xCC))
                                    .items_center()
                                    .justify_center()
                                    .child(
                                        image(crate::kit::content_image::zap_logo_src())
                                            .w(px(88.0))
                                            .h(px(88.0))
                                            .rounded(px(20.0))
                                            .object_fit(ResizeMode::Contain),
                                    ),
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
                                .text_size(px(26.0))
                                .text_color(rgb(BRIGHT_TEXT)),
                            )
                            // 24-Band Real-Time CAVA FFT Audio Level Bars
                            .child(
                                view()
                                    .h(px(92.0))
                                    .flex_row()
                                    .items_end()
                                    .justify_center()
                                    .gap(px(6.0))
                                    .px(px(22.0))
                                    .py(px(12.0))
                                    .rounded(px(18.0))
                                    .border(px(1.0))
                                    .border_color(tint(0xFFFFFF, GLASS_TOP_ALPHA))
                                    .bg(tint(0x0B0F19, 0xB8))
                                    .children((0..BAR_COUNT).map(move |idx| {
                                        view()
                                            .w(px(8.0))
                                            .h(move || {
                                                let t = tick.get();
                                                px(snap.with(|s| {
                                                    bar_height_px(&s.audio_levels, idx, t, 68.0)
                                                }))
                                            })
                                            .rounded(px(4.0))
                                            .bg(bar_color(idx))
                                    })),
                            ),
                    )
            },
        ))
        .child(when(
            move || show_visible(),
            move || {
                let bottom_offset = Rc::clone(&bottom_offset);
                let bottom = stored(bottom_offset);
                subtitle_text(
                    snap,
                    || crate::kit::viewport::size().height.0,
                    move || bottom.with(|offset| offset()),
                )
            },
        ))
}
