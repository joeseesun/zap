// [INPUT]: depends on `GuideStore`, `Kit`, `TouchHook`, `crate::host::{CaptionMode, CaptionSnapshot}`, `crate::kit::audio_shader::{AudioUniforms, AudioVizMode, ambient_stage_shader, compile_radio_shader, step_audio_uniforms}`, `super::cards::{is_radio_channel, short_group_label}`, `super::channel::{monogram_color, monogram_text, no_logo}`, `crate::kit::fonts::EDITORIAL_SANS`, `crate::kit::i18n::tr`, and `crate::theme`.
// [OUTPUT]: exports `RadioStageModel`, `render_stage`, and `stage` — shared full-stage 60/120fps Metal/WGPU WGSL ambient audio radio stage (GPU-rotated static vinyl + articulated tonearm, frameless editorial rolling transcript, and floating transport dock) reused by both Subscribed Zap Radio and Discover Radio.
// [POS]: ambient audio/radio listening surface under `crates/iptv-app/src/guide/grid`, keeping `iptv-radio` 100% portable and wasm32-clean.
// [PROTOCOL]: Update this header on change, then check ../../../../GEMINI.md

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use nsh_core::prelude::*;

use crate::host::{CaptionMode, CaptionSnapshot};
use crate::kit::audio_shader::{
    AudioUniforms, AudioVizMode, ambient_stage_shader, compile_radio_shader, step_audio_uniforms,
};
use crate::kit::facts::{Kit, TouchHook};
use crate::kit::fonts::EDITORIAL_SANS;
use crate::kit::i18n::tr;
use crate::stores::guide::{GuideCommand, GuideStore};
use crate::theme::{BRIGHT_TEXT, PAD_PAGE, RADIUS_PILL, ZAP_CRIMSON, ZAP_CYAN, ZAP_GOLD};
use crate::tint;

use super::cards::{is_radio_channel, short_group_label};
use super::channel::{monogram_color, monogram_text, no_logo};

const VINYL_SIZE: f32 = 212.0;

fn brand_accent_rgb() -> u32 {
    if crate::kit::layout::app_icon_crimson() {
        ZAP_CRIMSON
    } else {
        ZAP_CYAN
    }
}

fn brand_accent_hex(light: bool) -> &'static str {
    let crimson = crate::kit::layout::app_icon_crimson();
    match (light, crimson) {
        (true, true) => "#C81E1E",
        (true, false) => "#D44D00",
        (false, true) => "#E53528",
        (false, false) => "#FF832B",
    }
}

/// Static vinyl platter artwork cached per station; rotation runs on GPU via `.rotate(...)`
/// with ZERO per-frame SVG formatting or `resvg` CPU rasterization!
fn static_vinyl_disc_svg(label_hex: u32) -> nsh_core::element::ImageSrc {
    let brand = brand_accent_rgb();
    let br = (brand >> 16) & 0xFF;
    let bg = (brand >> 8) & 0xFF;
    let bb = brand & 0xFF;
    let lr = (label_hex >> 16) & 0xFF;
    let lg = (label_hex >> 8) & 0xFF;
    let lb = label_hex & 0xFF;
    let markup = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 220 220">
  <defs>
    <radialGradient id="disc" cx="50%" cy="50%" r="50%">
      <stop offset="0%" stop-color="#27272A"/>
      <stop offset="52%" stop-color="#141417"/>
      <stop offset="100%" stop-color="#09090B"/>
    </radialGradient>
    <radialGradient id="rim" cx="50%" cy="50%" r="50%">
      <stop offset="78%" stop-color="rgb({br},{bg},{bb})" stop-opacity="0"/>
      <stop offset="93%" stop-color="rgb({br},{bg},{bb})" stop-opacity="0.24"/>
      <stop offset="100%" stop-color="rgb({br},{bg},{bb})" stop-opacity="0"/>
    </radialGradient>
  </defs>
  <circle cx="110" cy="110" r="108" fill="url(#rim)"/>
  <circle cx="110" cy="110" r="99" fill="url(#disc)" stroke="#FFFFFF" stroke-opacity="0.14" stroke-width="1"/>
  <circle cx="110" cy="110" r="90" fill="none" stroke="#FFFFFF" stroke-opacity="0.065" stroke-width="0.9"/>
  <circle cx="110" cy="110" r="80" fill="none" stroke="#FFFFFF" stroke-opacity="0.055" stroke-width="0.9"/>
  <circle cx="110" cy="110" r="70" fill="none" stroke="#FFFFFF" stroke-opacity="0.055" stroke-width="0.9"/>
  <circle cx="110" cy="110" r="60" fill="none" stroke="#FFFFFF" stroke-opacity="0.045" stroke-width="0.9"/>
  <path d="M110 14 A96 96 0 0 1 198 76" fill="none" stroke="#FFFFFF" stroke-opacity="0.22" stroke-width="2.4" stroke-linecap="round"/>
  <path d="M110 206 A96 96 0 0 1 22 144" fill="none" stroke="#FFFFFF" stroke-opacity="0.12" stroke-width="2.0" stroke-linecap="round"/>
  <circle cx="110" cy="110" r="45" fill="rgb({lr},{lg},{lb})" fill-opacity="0.88" stroke="#FFFFFF" stroke-opacity="0.22" stroke-width="1.2"/>
  <circle cx="110" cy="110" r="6" fill="#0B0A0D" stroke="#FFFFFF" stroke-opacity="0.32" stroke-width="1"/>
</svg>"##
    );
    nsh_core::element::ImageSrc::svg_markup(&markup)
}

fn tonearm_svg(arm_deg: f32, light: bool) -> nsh_core::element::ImageSrc {
    let accent = brand_accent_hex(light);
    let metal = if light { "#52525B" } else { "#D4D4D8" };
    let base = if light { "#E4E4E7" } else { "#27272A" };
    let markup = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 112 172">
  <g transform="rotate({arm_deg:.1} 82 24)">
    <circle cx="82" cy="24" r="14.5" fill="{base}" stroke="{metal}" stroke-opacity="0.40" stroke-width="1.4"/>
    <circle cx="82" cy="24" r="6" fill="{metal}" fill-opacity="0.88"/>
    <path d="M82 24 L76 92 Q74 112 52 130 L34 144" fill="none" stroke="{metal}" stroke-width="3.8" stroke-linecap="round" stroke-linejoin="round"/>
    <path d="M82 24 L76 92 Q74 112 52 130 L34 144" fill="none" stroke="#FFFFFF" stroke-opacity="0.40" stroke-width="1.1" stroke-linecap="round"/>
    <rect x="24" y="138" width="17" height="10" rx="3" transform="rotate(-38 32 143)" fill="{base}" stroke="{metal}" stroke-width="1.2"/>
    <circle cx="27" cy="147" r="2.3" fill="{accent}"/>
  </g>
</svg>"##
    );
    nsh_core::element::ImageSrc::svg_markup(&markup)
}

fn star_btn_svg(fav: bool, light: bool) -> nsh_core::element::ImageSrc {
    if fav {
        nsh_core::element::ImageSrc::svg_markup(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="#EAB308" stroke="#EAB308" stroke-width="2" stroke-linejoin="round"><polygon points="12 3 14.9 8.9 21.4 9.8 16.7 14.4 17.8 20.9 12 17.8 6.2 20.9 7.3 14.4 2.6 9.8 9.1 8.9 12 3"/></svg>"##,
        )
    } else {
        let s = if light { "#52525B" } else { "#D4D4D8" };
        let m = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="{s}" stroke-width="1.9" stroke-linejoin="round"><polygon points="12 3 14.9 8.9 21.4 9.8 16.7 14.4 17.8 20.9 12 17.8 6.2 20.9 7.3 14.4 2.6 9.8 9.1 8.9 12 3"/></svg>"##
        );
        nsh_core::element::ImageSrc::svg_markup(&m)
    }
}

fn volume_btn_svg(light: bool) -> nsh_core::element::ImageSrc {
    let s = if light { "#52525B" } else { "#D4D4D8" };
    let m = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="{s}" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5"/><path d="M15.54 8.46a5 5 0 0 1 0 7.07"/><path d="M19.07 4.93a10 10 0 0 1 0 14.14"/></svg>"##
    );
    nsh_core::element::ImageSrc::svg_markup(&m)
}

fn viz_icon_svg(light: bool) -> nsh_core::element::ImageSrc {
    let s = if light { "#171717" } else { "#F4F4F5" };
    let m = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="{s}" stroke-width="2" stroke-linecap="round"><line x1="4" y1="14" x2="4" y2="10"/><line x1="9" y1="18" x2="9" y2="6"/><line x1="14" y1="20" x2="14" y2="4"/><line x1="19" y1="15" x2="19" y2="9"/></svg>"##
    );
    nsh_core::element::ImageSrc::svg_markup(&m)
}

pub(super) struct RadioStageModel {
    pub(super) test_id: &'static str,
    pub(super) station_name: Rc<dyn Fn() -> String>,
    pub(super) station_subtitle: Rc<dyn Fn() -> String>,
    pub(super) has_logo: Rc<dyn Fn() -> bool>,
    pub(super) logo_url: Rc<dyn Fn() -> String>,
    pub(super) is_playing_this: Rc<dyn Fn() -> bool>,
    pub(super) is_paused: Rc<dyn Fn() -> bool>,
    pub(super) on_play_pause: Rc<dyn Fn()>,
    pub(super) on_prev: Rc<dyn Fn()>,
    pub(super) on_next: Rc<dyn Fn()>,
    pub(super) on_mute: Rc<dyn Fn()>,
}

pub(super) fn render_stage(
    kit: Kit,
    touch: TouchHook,
    light_mode: Signal<bool>,
    model: RadioStageModel,
    header_extra: impl IntoElement,
    dock_left_action: impl IntoElement,
) -> impl IntoElement {
    let pal = move || kit.with_theme(|t| t.desktop_palette(light_mode.get()));
    let snap = signal(crate::host::caption_snapshot());
    let viz_mode = signal(AudioVizMode::SilkAurora);
    let audio = signal(AudioUniforms::default());
    let audio_buf = Rc::new(RefCell::new(AudioUniforms::default()));
    let tick = signal(0u64);
    let alive = Rc::new(std::cell::Cell::new(true));
    let cleanup_alive = Rc::clone(&alive);
    cleanup(move || cleanup_alive.set(false));

    // Compile the unified Metal/WGPU WGSL shader once per mount (Arc-backed, <0.4ms).
    let compiled_shader = if cfg!(feature = "test-support") {
        None
    } else {
        compile_radio_shader()
    };

    let RadioStageModel {
        test_id,
        station_name,
        station_subtitle,
        has_logo,
        logo_url,
        is_playing_this,
        is_paused,
        on_play_pause,
        on_prev,
        on_next,
        on_mute,
    } = model;

    let sounding_playing = Rc::clone(&is_playing_this);
    let sounding_paused = Rc::clone(&is_paused);
    let is_actively_sounding: Rc<dyn Fn() -> bool> =
        Rc::new(move || (sounding_playing)() && !(sounding_paused)());

    // Lightweight 50ms FFT/uniform feeder while Metal CVDisplayLink renders at native 60/120fps.
    // Automatically relaxes to 240ms sleep cadence once idle/paused to keep CPU near 0%.
    if !cfg!(feature = "test-support") && crate::host::DESKTOP {
        let poll_buf = Rc::clone(&audio_buf);
        fn poll_stage(
            alive: Rc<std::cell::Cell<bool>>,
            snap: Signal<CaptionSnapshot>,
            audio: Signal<AudioUniforms>,
            buf: Rc<RefCell<AudioUniforms>>,
            tick: Signal<u64>,
            sounding: Rc<dyn Fn() -> bool>,
        ) {
            let playing_now = untracked(|| (sounding)());
            let settled_idle = !playing_now && buf.borrow().playing_mix < 0.01;
            let delay = Duration::from_millis(if settled_idle { 240 } else { 50 });
            let _t = set_timeout(delay, move || {
                if !alive.get() {
                    return;
                }
                let next = crate::host::caption_snapshot();
                let levels = next.audio_levels;
                if snap.with_untracked(|cur| *cur != next) {
                    snap.set(next);
                }
                let t = tick.get_untracked().wrapping_add(1);
                tick.set(t);
                let playing = untracked(|| (sounding)());
                let (changed, updated) = {
                    let mut st = buf.borrow_mut();
                    let prev = *st;
                    step_audio_uniforms(&mut st, &levels, t, playing);
                    (*st != prev, *st)
                };
                if changed {
                    audio.set(updated);
                }
                poll_stage(alive, snap, audio, buf, tick, sounding);
            });
        }
        poll_stage(
            Rc::clone(&alive),
            snap,
            audio,
            poll_buf,
            tick,
            Rc::clone(&is_actively_sounding),
        );
    }

    let hue_name = Rc::clone(&station_name);
    let station_hue = computed(move || monogram_color(&(hue_name)()));
    let mono_name = Rc::clone(&station_name);
    let title_name = Rc::clone(&station_name);
    let cap_on = move || snap.with(|s| s.enabled);
    let cap_mode_label = move || match snap.with(|s| s.mode) {
        CaptionMode::Bilingual => tr("Bilingual"),
        CaptionMode::ChineseOnly => tr("Chinese only"),
        CaptionMode::OriginalOnly => tr("Original only"),
    };

    // Memoize tonearm degrees quantized to 0.5° so SVG stops updating completely once settled
    let quantized_arm_deg = computed(move || (audio.with(|a| a.arm_deg) * 2.0).round() * 0.5);

    let live_dot_sounding = Rc::clone(&is_actively_sounding);
    let label_sounding = Rc::clone(&is_actively_sounding);
    let text_sounding = Rc::clone(&is_actively_sounding);
    let prev_cap_playing = Rc::clone(&is_playing_this);
    let main_cap_playing = Rc::clone(&is_playing_this);
    let size_cap_playing = Rc::clone(&is_playing_this);
    let color_cap_playing = Rc::clone(&is_playing_this);
    let bi_cap_playing = Rc::clone(&is_playing_this);
    let next_cap_playing = Rc::clone(&is_playing_this);
    let logo_check = Rc::clone(&has_logo);
    let logo_src = Rc::clone(&logo_url);

    view()
        .test_id(test_id)
        .flex_1()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .overflow_hidden()
        .bg(move || rgb(pal().window))
        // Full-stage 60/120fps Metal/WGPU WGSL Ambient Visualizer Layer (zero text interference!)
        .child(ambient_stage_shader(
            compiled_shader,
            audio,
            viz_mode,
            light_mode,
            move || station_hue.get(),
            [0.23, 0.42],
        ))
        .child(
            view()
                .flex_1()
                .min_h(px(0.0))
                .px(px(PAD_PAGE + 14.0))
                .pt(px(28.0))
                .pb(px(20.0))
                .gap(px(16.0))
                // Spacious Gallery Zone: GPU-Rotated Vinyl Turntable (left) | Frameless Editorial Lyrics (right)
                .child(
                    view()
                        .flex_1()
                        .min_h(px(0.0))
                        .flex_row()
                        .items_center()
                        .pb(px(42.0))
                        .gap(px(38.0))
                        // Left: 244x244 Turntable with Static SVG + GPU-Rotated Disc + Articulated Tonearm
                        .child(
                            view()
                                .w(px(244.0))
                                .h(px(244.0))
                                .flex_shrink_0()
                                .items_center()
                                .justify_center()
                                .child(
                                    view()
                                        .w(px(VINYL_SIZE))
                                        .h(px(VINYL_SIZE))
                                        .mt(px(20.0))
                                        .items_center()
                                        .justify_center()
                                        // GPU layer transform rotation: zero CPU SVG rasterization!
                                        .rotate(move || deg(audio.with(|a| a.vinyl_deg)))
                                        .child(
                                            svg(move || static_vinyl_disc_svg(station_hue.get()))
                                                .absolute()
                                                .inset_0(),
                                        )
                                        .child(
                                            text(move || monogram_text(&(mono_name)()))
                                                .number_of_lines(1)
                                                .font_family(EDITORIAL_SANS)
                                                .font_weight(FontWeight::BOLD)
                                                .text_size(px(23.0))
                                                .text_color(rgb(BRIGHT_TEXT)),
                                        )
                                        .child(when(
                                            move || (logo_check)(),
                                            move || {
                                                let src = Rc::clone(&logo_src);
                                                image(crate::kit::content_image::source(move || {
                                                    (src)()
                                                }))
                                                .absolute()
                                                .w(px(64.0))
                                                .h(px(64.0))
                                                .rounded(px(32.0))
                                                .object_fit(ResizeMode::Contain)
                                            },
                                        )),
                                )
                                .child(
                                    svg(move || tonearm_svg(quantized_arm_deg.get(), light_mode.get()))
                                        .absolute()
                                        .top(px(0.0))
                                        .right(px(0.0))
                                        .w(px(108.0))
                                        .h(px(164.0))
                                        .pointer_events(PointerEvents::None),
                                ),
                        )
                        // Right: Frameless Editorial Station Header & Rolling Transcript Stream
                        .child(
                            view()
                                .flex_1()
                                .min_w(px(0.0))
                                .h_full()
                                .justify_center()
                                .gap(px(14.0))
                                .child(
                                    view()
                                        .gap(px(6.0))
                                        .child(
                                            text(move || (title_name)())
                                                .number_of_lines(1)
                                                .text_overflow(nsh_core::EllipsizeMode::Tail)
                                                .font_family(EDITORIAL_SANS)
                                                .font_weight(FontWeight::BOLD)
                                                .text_size(px(26.0))
                                                .text_color(move || rgb(pal().text_primary)),
                                        )
                                        .child(
                                            view()
                                                .flex_row()
                                                .flex_wrap()
                                                .items_center()
                                                .gap(px(8.0))
                                                .child(when(
                                                    move || (live_dot_sounding)(),
                                                    move || {
                                                        view()
                                                            .w(px(7.0))
                                                            .h(px(7.0))
                                                            .rounded(px(3.5))
                                                            .bg(move || rgb(pal().accent_green))
                                                    },
                                                ))
                                                .child(
                                                    text(move || (station_subtitle)())
                                                        .font_family(EDITORIAL_SANS)
                                                        .text_size(px(12.5))
                                                        .text_color(move || {
                                                            rgb(pal().text_secondary)
                                                        }),
                                                )
                                                .child(header_extra),
                                        ),
                                )
                                // Quiet neutral hairline divider
                                .child(
                                    view()
                                        .h(px(1.0))
                                        .w(px(56.0))
                                        .bg(move || {
                                            let p = pal();
                                            tint(p.border_rgb, (p.border_alpha as u16 * 2).min(255) as u8)
                                        }),
                                )
                                // Frameless Rolling Transcript (strictly isolated to THIS active station!)
                                .child(
                                    view()
                                        .min_h(px(136.0))
                                        .justify_center()
                                        .gap(px(10.0))
                                        .child(when(
                                            move || {
                                                (prev_cap_playing)()
                                                    && snap.with(|s| {
                                                        s.enabled && !s.prev_target.is_empty()
                                                    })
                                            },
                                            move || {
                                                text(move || snap.with(|s| s.prev_target.clone()))
                                                    .number_of_lines(1)
                                                    .text_overflow(nsh_core::EllipsizeMode::Tail)
                                                    .font_family(EDITORIAL_SANS)
                                                    .text_size(px(14.5))
                                                    .text_color(move || {
                                                        let p = pal();
                                                        tint(p.text_secondary, 0x99)
                                                    })
                                            },
                                        ))
                                        .child(
                                            text(move || {
                                                if !(main_cap_playing)() {
                                                    return tr("Listening to live audio…")
                                                        .to_owned();
                                                }
                                                snap.with(|s| {
                                                    if !s.enabled {
                                                        return tr("Enable real-time captions to read live transcripts.")
                                                            .to_owned();
                                                    }
                                                    let main = match s.mode {
                                                        CaptionMode::OriginalOnly => {
                                                            s.source.as_str()
                                                        }
                                                        _ if !s.target.is_empty() => {
                                                            s.target.as_str()
                                                        }
                                                        _ => s.source.as_str(),
                                                    };
                                                    if !main.is_empty() {
                                                        main.to_owned()
                                                    } else {
                                                        tr("Listening to live audio…").to_owned()
                                                    }
                                                })
                                            })
                                            .number_of_lines(3)
                                            .text_overflow(nsh_core::EllipsizeMode::Tail)
                                            .font_family(EDITORIAL_SANS)
                                            .font_weight(FontWeight::BOLD)
                                            .text_size(move || {
                                                px(if (size_cap_playing)() && cap_on() {
                                                    23.0
                                                } else {
                                                    15.0
                                                })
                                            })
                                            .text_color(move || {
                                                let p = pal();
                                                if (color_cap_playing)() && cap_on() {
                                                    rgb(p.text_primary)
                                                } else {
                                                    rgb(p.text_secondary)
                                                }
                                            }),
                                        )
                                        .child(when(
                                            move || {
                                                (bi_cap_playing)()
                                                    && snap.with(|s| {
                                                        s.enabled
                                                            && s.mode == CaptionMode::Bilingual
                                                            && !s.source.is_empty()
                                                            && !s.target.is_empty()
                                                            && s.source != s.target
                                                    })
                                            },
                                            move || {
                                                text(move || snap.with(|s| s.source.clone()))
                                                    .number_of_lines(2)
                                                    .text_overflow(nsh_core::EllipsizeMode::Tail)
                                                    .font_family(EDITORIAL_SANS)
                                                    .text_size(px(15.0))
                                                    .text_color(move || rgb(pal().text_secondary))
                                            },
                                        ))
                                        .child(when(
                                            move || {
                                                (next_cap_playing)()
                                                    && snap.with(|s| {
                                                        s.enabled && !s.next_target.is_empty()
                                                    })
                                            },
                                            move || {
                                                text(move || snap.with(|s| s.next_target.clone()))
                                                    .number_of_lines(1)
                                                    .text_overflow(nsh_core::EllipsizeMode::Tail)
                                                    .font_family(EDITORIAL_SANS)
                                                    .text_size(px(14.0))
                                                    .text_color(move || {
                                                        let p = pal();
                                                        tint(p.text_secondary, 0x70)
                                                    })
                                            },
                                        )),
                                ),
                        ),
                )
                // Vercel-Minimalist Floating Bottom Transport Dock
                .child(
                    view()
                        .test_id("radio-stage-transport")
                        .h(px(56.0))
                        .px(px(14.0))
                        .rounded(px(16.0))
                        .border(px(1.0))
                        .border_color(move || {
                            let p = pal();
                            tint(p.border_rgb, p.border_alpha)
                        })
                        .bg(move || {
                            let p = pal();
                            if p.light {
                                tint(p.card, 0xE6)
                            } else {
                                tint(p.card, 0xC8)
                            }
                        })
                        .flex_row()
                        .items_center()
                        .gap(px(10.0))
                        // Left Cluster: Contextual Primary Action (Favorite / Subscribe) + Live Captions + Mode
                        .child(
                            view()
                                .flex_1()
                                .min_w(px(0.0))
                                .flex_row()
                                .items_center()
                                .gap(px(6.0))
                                .child(dock_left_action)
                                .child(
                                    view()
                                        .role(AccessibilityRole::Button)
                                        .accessible(true)
                                        .label(move || tr("Bilingual captions").to_owned())
                                        .cursor(Cursor::Pointer)
                                        .h(px(32.0))
                                        .px(px(12.0))
                                        .rounded(px(RADIUS_PILL))
                                        .items_center()
                                        .justify_center()
                                        .bg(move || {
                                            let p = pal();
                                            if cap_on() {
                                                rgb(p.focused_bg)
                                            } else {
                                                tint(p.resting_rgb, p.resting_alpha)
                                            }
                                        })
                                        .hover(|s| s.opacity(0.88))
                                        .on_press(move || {
                                            touch.notify();
                                            crate::host::toggle_captions();
                                            snap.set(crate::host::caption_snapshot());
                                        })
                                        .child(
                                            text(move || tr("Bilingual captions"))
                                                .font_family(EDITORIAL_SANS)
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_size(px(11.5))
                                                .text_color(move || {
                                                    let p = pal();
                                                    if cap_on() {
                                                        rgb(p.focused_text)
                                                    } else {
                                                        rgb(p.text_primary)
                                                    }
                                                }),
                                        ),
                                )
                                .child(when(cap_on, move || {
                                    view()
                                        .role(AccessibilityRole::Button)
                                        .accessible(true)
                                        .label(move || cap_mode_label().to_owned())
                                        .cursor(Cursor::Pointer)
                                        .h(px(32.0))
                                        .px(px(10.0))
                                        .rounded(px(RADIUS_PILL))
                                        .items_center()
                                        .justify_center()
                                        .bg(move || {
                                            let p = pal();
                                            tint(p.resting_rgb, p.resting_alpha)
                                        })
                                        .hover(|s| s.bg(tint(0x888888, 0x1A)))
                                        .on_press(move || {
                                            touch.notify();
                                            crate::host::cycle_caption_mode();
                                            snap.set(crate::host::caption_snapshot());
                                        })
                                        .child(
                                            text(cap_mode_label)
                                                .font_family(EDITORIAL_SANS)
                                                .text_size(px(11.5))
                                                .text_color(move || rgb(pal().text_secondary)),
                                        )
                                })),
                        )
                        // Center Cluster: Prev · Primary Play/Pause · Next
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .gap(px(8.0))
                                .child(
                                    view()
                                        .test_id("radio-stage-prev")
                                        .role(AccessibilityRole::Button)
                                        .accessible(true)
                                        .label(move || tr("Previous station").to_owned())
                                        .cursor(Cursor::Pointer)
                                        .w(px(34.0))
                                        .h(px(34.0))
                                        .rounded(px(17.0))
                                        .bg(move || {
                                            let p = pal();
                                            tint(p.resting_rgb, p.resting_alpha)
                                        })
                                        .hover(|s| s.bg(tint(0x888888, 0x1A)))
                                        .items_center()
                                        .justify_center()
                                        .on_press(move || {
                                            touch.notify();
                                            (on_prev)();
                                        })
                                        .child(
                                            text("⏮")
                                                .font_family(EDITORIAL_SANS)
                                                .text_size(px(12.5))
                                                .text_color(move || rgb(pal().text_primary)),
                                        ),
                                )
                                .child(
                                    view()
                                        .test_id("radio-stage-play-pause")
                                        .role(AccessibilityRole::Button)
                                        .accessible(true)
                                        .label(move || {
                                            if (label_sounding)() {
                                                tr("Pause").to_owned()
                                            } else {
                                                tr("Play").to_owned()
                                            }
                                        })
                                        .cursor(Cursor::Pointer)
                                        .px(px(22.0))
                                        .h(px(38.0))
                                        .rounded(px(RADIUS_PILL))
                                        .bg(move || rgb(pal().focused_bg))
                                        .hover(|s| s.opacity(0.88))
                                        .items_center()
                                        .justify_center()
                                        .on_press(move || {
                                            touch.notify();
                                            (on_play_pause)();
                                        })
                                        .child(
                                            text(move || {
                                                if (text_sounding)() {
                                                    format!("⏸  {}", tr("Pause"))
                                                } else {
                                                    format!("▶  {}", tr("Play"))
                                                }
                                            })
                                            .font_family(EDITORIAL_SANS)
                                            .font_weight(FontWeight::BOLD)
                                            .text_size(px(13.0))
                                            .text_color(move || rgb(pal().focused_text)),
                                        ),
                                )
                                .child(
                                    view()
                                        .test_id("radio-stage-next")
                                        .role(AccessibilityRole::Button)
                                        .accessible(true)
                                        .label(move || tr("Next station").to_owned())
                                        .cursor(Cursor::Pointer)
                                        .w(px(34.0))
                                        .h(px(34.0))
                                        .rounded(px(17.0))
                                        .bg(move || {
                                            let p = pal();
                                            tint(p.resting_rgb, p.resting_alpha)
                                        })
                                        .hover(|s| s.bg(tint(0x888888, 0x1A)))
                                        .items_center()
                                        .justify_center()
                                        .on_press(move || {
                                            touch.notify();
                                            (on_next)();
                                        })
                                        .child(
                                            text("⏭")
                                                .font_family(EDITORIAL_SANS)
                                                .text_size(px(12.5))
                                                .text_color(move || rgb(pal().text_primary)),
                                        ),
                                ),
                        )
                        // Right Cluster: 4-Mode GPU Visualizer Switcher + Mute (clean neutral monochrome!)
                        .child(
                            view()
                                .flex_1()
                                .min_w(px(0.0))
                                .flex_row()
                                .items_center()
                                .justify_end()
                                .gap(px(6.0))
                                .child(
                                    view()
                                        .test_id("radio-stage-visualizer-mode")
                                        .role(AccessibilityRole::Button)
                                        .accessible(true)
                                        .label(move || viz_mode.get().label().to_owned())
                                        .cursor(Cursor::Pointer)
                                        .h(px(32.0))
                                        .px(px(11.0))
                                        .rounded(px(RADIUS_PILL))
                                        .flex_row()
                                        .items_center()
                                        .gap(px(6.0))
                                        .bg(move || {
                                            let p = pal();
                                            tint(p.resting_rgb, p.resting_alpha)
                                        })
                                        .hover(|s| s.bg(tint(0x888888, 0x1C)))
                                        .on_press(move || {
                                            touch.notify();
                                            viz_mode.set(viz_mode.get_untracked().next());
                                        })
                                        .child(
                                            svg(move || viz_icon_svg(light_mode.get()))
                                                .w(px(13.5))
                                                .h(px(13.5)),
                                        )
                                        .child(
                                            text(move || viz_mode.get().label())
                                                .font_family(EDITORIAL_SANS)
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_size(px(11.5))
                                                .text_color(move || rgb(pal().text_primary)),
                                        ),
                                )
                                .child(
                                    view()
                                        .test_id("radio-stage-mute")
                                        .role(AccessibilityRole::Button)
                                        .accessible(true)
                                        .label(move || tr("Mute").to_owned())
                                        .cursor(Cursor::Pointer)
                                        .w(px(34.0))
                                        .h(px(34.0))
                                        .rounded(px(17.0))
                                        .bg(move || {
                                            let p = pal();
                                            tint(p.resting_rgb, p.resting_alpha)
                                        })
                                        .hover(|s| s.bg(tint(0x888888, 0x1A)))
                                        .items_center()
                                        .justify_center()
                                        .on_press(move || {
                                            touch.notify();
                                            (on_mute)();
                                        })
                                        .child(
                                            svg(move || volume_btn_svg(light_mode.get()))
                                                .w(px(15.0))
                                                .h(px(15.0)),
                                        ),
                                ),
                        ),
                ),
        )
}

pub(super) fn stage(
    store: GuideStore,
    kit: Kit,
    touch: TouchHook,
    light_mode: Signal<bool>,
) -> impl IntoElement {
    let pal = move || kit.with_theme(|t| t.desktop_palette(light_mode.get()));
    let all_radio_stations = computed(move || {
        (store.hooks().guide_data)();
        let len = store.list_len();
        let catalog = (store.hooks().catalog)();
        (0..len)
            .filter_map(|row| {
                let ch = store.list_channel(row)?;
                let name = catalog.channel_name(ch);
                let grp = catalog
                    .channel_group_label(ch)
                    .map(crate::kit::listing_labels::group)
                    .unwrap_or_default();
                if is_radio_channel(&grp, &name) {
                    Some((row, ch))
                } else {
                    None
                }
            })
            .collect::<Vec<_>>()
    });

    let active_ch = computed(move || {
        (store.hooks().guide_data)();
        let catalog = (store.hooks().catalog)();
        (store.hooks().playing_channel)()
            .filter(|&ch| {
                let name = catalog.channel_name(ch);
                let grp = catalog
                    .channel_group_label(ch)
                    .map(crate::kit::listing_labels::group)
                    .unwrap_or_default();
                is_radio_channel(&grp, &name)
            })
            .or_else(|| all_radio_stations.with(|s| s.first().map(|(_, ch)| *ch)))
    });
    let is_playing_this = move || {
        (store.hooks().has_active_playback)()
            && active_ch.get().is_some()
            && active_ch.get() == (store.hooks().playing_channel)()
    };
    let is_favorite = move || {
        active_ch
            .get()
            .is_some_and(|ch| (store.hooks().favorites_contains)(ch))
    };
    let ch_name = move || {
        (store.hooks().guide_data)();
        active_ch
            .get()
            .map(|ch| (store.hooks().catalog)().channel_name(ch))
            .unwrap_or_else(|| tr("Zap Radio").to_owned())
    };
    let ch_group_raw = move || {
        (store.hooks().guide_data)();
        active_ch
            .get()
            .and_then(|ch| (store.hooks().catalog)().channel_group_label(ch))
            .map(crate::kit::listing_labels::group)
            .unwrap_or_default()
    };
    let ch_group = move || {
        let raw = ch_group_raw();
        if raw.is_empty() {
            tr("Zap Radio").to_owned()
        } else {
            short_group_label(&raw)
        }
    };
    let ch_lang = move || {
        crate::kit::listing_labels::detect_channel_language(&ch_group_raw(), &ch_name())
    };
    let tune_station_at = move |row: usize, ch: usize| {
        touch.notify();
        (store.hooks().forgo_preview)();
        let list_view = (store.hooks().list_view)();
        let now = store.focus_now_untracked();
        store.command(GuideCommand::Tap {
            row,
            minute: now,
            view: list_view,
        });
        (store.hooks().tune_channel)(ch);
    };
    let step_station = move |delta: isize| {
        let stations = all_radio_stations.get_untracked();
        if stations.is_empty() {
            return;
        }
        let cur = active_ch.get_untracked();
        let cur_idx = cur
            .and_then(|c| stations.iter().position(|(_, ch)| *ch == c))
            .unwrap_or(0);
        let len = stations.len() as isize;
        let next_idx = (cur_idx as isize + delta).rem_euclid(len) as usize;
        let (row, ch) = stations[next_idx];
        tune_station_at(row, ch);
    };

    let fav_button = view()
        .test_id("radio-stage-favorite")
        .role(AccessibilityRole::Button)
        .accessible(true)
        .label(move || tr("Favorites").to_owned())
        .cursor(Cursor::Pointer)
        .w(px(34.0))
        .h(px(34.0))
        .rounded(px(17.0))
        .bg(move || {
            if is_favorite() {
                tint(ZAP_GOLD, 0x20)
            } else {
                let p = pal();
                tint(p.resting_rgb, p.resting_alpha)
            }
        })
        .hover(|s| s.bg(tint(0x888888, 0x1A)))
        .items_center()
        .justify_center()
        .on_press(move || {
            touch.notify();
            if !is_playing_this()
                && let Some(ch) = active_ch.get_untracked()
            {
                let row = all_radio_stations
                    .get_untracked()
                    .iter()
                    .find(|(_, c)| *c == ch)
                    .map(|(r, _)| *r)
                    .unwrap_or(0);
                tune_station_at(row, ch);
            }
            (store.hooks().player_action)(iptv_presentation::play_bar::Control::Favorite);
        })
        .child(
            svg(move || star_btn_svg(is_favorite(), light_mode.get()))
                .w(px(15.0))
                .h(px(15.0)),
        );

    render_stage(
        kit,
        touch,
        light_mode,
        RadioStageModel {
            test_id: "zap-radio-stage",
            station_name: Rc::new(ch_name),
            station_subtitle: Rc::new(move || {
                let badge = crate::kit::listing_labels::language_badge(ch_lang());
                format!("{} · {}", ch_group(), badge)
            }),
            has_logo: Rc::new(move || {
                (store.hooks().guide_data)();
                active_ch
                    .get()
                    .and_then(|ch| (store.hooks().catalog)().channel_logo(ch))
                    .is_some_and(|u| !u.is_empty())
            }),
            logo_url: Rc::new(move || {
                (store.hooks().guide_data)();
                active_ch
                    .get()
                    .and_then(|ch| (store.hooks().catalog)().channel_logo(ch))
                    .unwrap_or_else(no_logo)
            }),
            is_playing_this: Rc::new(is_playing_this),
            is_paused: Rc::new(move || (store.hooks().paused)()),
            on_play_pause: Rc::new(move || {
                if is_playing_this() {
                    (store.hooks().player_action)(iptv_presentation::play_bar::Control::PlayPause);
                } else if let Some(ch) = active_ch.get_untracked() {
                    let row = all_radio_stations
                        .get_untracked()
                        .iter()
                        .find(|(_, c)| *c == ch)
                        .map(|(r, _)| *r)
                        .unwrap_or(0);
                    tune_station_at(row, ch);
                }
            }),
            on_prev: Rc::new(move || step_station(-1)),
            on_next: Rc::new(move || step_station(1)),
            on_mute: Rc::new(move || {
                (store.hooks().player_action)(iptv_presentation::play_bar::Control::Mute);
            }),
        },
        view(),
        fav_button,
    )
}
