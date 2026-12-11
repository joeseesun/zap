// [INPUT]: depends on `nsh_core::shader::Shader`, `nsh_core::prelude::*`, `crate::kit::i18n::tr`, and `crate::theme::{ZAP_CRIMSON, ZAP_CYAN}`.
// [OUTPUT]: exports `AudioVizMode`, `AudioUniforms`, `step_audio_uniforms`, `compile_radio_shader`, and `ambient_stage_shader` — native 60/120fps Metal/WGPU WGSL full-stage ambient audio visualizer with zero-text-interference optical masking.
// [POS]: shared GPU audio visualization engine under `crates/iptv-app/src/kit`, consumed by both Desktop Radio Stage and Fullscreen Audio Stage without CPU SVG rasterization or DOM layout thrashing.
// [PROTOCOL]: Update this header on change, then check ../../../GEMINI.md

use nsh_core::prelude::*;
use nsh_core::shader::Shader;

use crate::kit::i18n::tr;
use crate::theme::{ZAP_CRIMSON, ZAP_CYAN};

pub(crate) const FFT_BANDS: usize = 24;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum AudioVizMode {
    SilkAurora,
    SonicHalo,
    BraunMatrix,
    HarmonicScope,
}

impl AudioVizMode {
    pub(crate) fn next(self) -> Self {
        match self {
            Self::SilkAurora => Self::SonicHalo,
            Self::SonicHalo => Self::BraunMatrix,
            Self::BraunMatrix => Self::HarmonicScope,
            Self::HarmonicScope => Self::SilkAurora,
        }
    }

    pub(crate) fn index(self) -> f32 {
        match self {
            Self::SilkAurora => 0.0,
            Self::SonicHalo => 1.0,
            Self::BraunMatrix => 2.0,
            Self::HarmonicScope => 3.0,
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::SilkAurora => tr("Silk wave"),
            Self::SonicHalo => tr("Sonic halo"),
            Self::BraunMatrix => tr("Dot matrix"),
            Self::HarmonicScope => tr("Harmonic scope"),
        }
    }
}

/// Stack-allocated, zero-heap-allocation audio state fed to the Metal/WGPU fragment shader.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct AudioUniforms {
    pub(crate) bands: [f32; FFT_BANDS],
    pub(crate) peaks: [f32; FFT_BANDS],
    hold: [u8; FFT_BANDS],
    pub(crate) bass: f32,
    pub(crate) mid: f32,
    pub(crate) treble: f32,
    pub(crate) energy: f32,
    pub(crate) playing_mix: f32,
    pub(crate) has_real: f32,
    pub(crate) vinyl_deg: f32,
    pub(crate) arm_deg: f32,
}

impl Default for AudioUniforms {
    fn default() -> Self {
        Self {
            bands: [0.05; FFT_BANDS],
            peaks: [0.05; FFT_BANDS],
            hold: [0; FFT_BANDS],
            bass: 0.05,
            mid: 0.05,
            treble: 0.05,
            energy: 0.05,
            playing_mix: 0.0,
            has_real: 0.0,
            vinyl_deg: 0.0,
            arm_deg: -26.0,
        }
    }
}

impl AudioUniforms {
    #[inline]
    pub(crate) fn band_vec4(&self, group: usize) -> [f32; 4] {
        let o = group * 4;
        [
            self.bands[o],
            self.bands[o + 1],
            self.bands[o + 2],
            self.bands[o + 3],
        ]
    }

    #[inline]
    pub(crate) fn energy_vec4(&self) -> [f32; 4] {
        [self.bass, self.mid, self.treble, self.energy]
    }
}

/// Advances smooth audio ballistics (CAVA-style fast attack, gravity release, peak hold)
/// plus turntable rotation & tonearm easing at ~50ms cadence while the GPU shader runs at 60/120fps.
pub(crate) fn step_audio_uniforms(
    state: &mut AudioUniforms,
    raw_levels: &[u8; FFT_BANDS],
    tick: u64,
    playing: bool,
) {
    if playing {
        state.vinyl_deg = (state.vinyl_deg + 1.65) % 360.0;
    }
    let arm_target = if playing { 0.0_f32 } else { -26.0_f32 };
    state.arm_deg += (arm_target - state.arm_deg) * 0.24;

    let play_target = if playing { 1.0_f32 } else { 0.0_f32 };
    state.playing_mix += (play_target - state.playing_mix) * 0.16;

    let real_active = playing && raw_levels.iter().any(|&v| v > 2);
    let real_target = if real_active { 1.0_f32 } else { 0.0_f32 };
    state.has_real += (real_target - state.has_real) * 0.20;

    let t = tick as f32 * 0.14;
    let mut bass_sum = 0.0_f32;
    let mut mid_sum = 0.0_f32;
    let mut treble_sum = 0.0_f32;

    for i in 0..FFT_BANDS {
        let target = if !playing {
            0.04
        } else if real_active {
            (f32::from(raw_levels[i]) / 100.0).clamp(0.06, 0.98)
        } else {
            // Musical harmonic envelope when captions/PCM tap is idle (e.g. Chinese stations)
            let p = i as f32 * 0.42;
            let bell = 1.0 - ((i as f32 - 11.5).abs() / 13.5).powi(2) * 0.42;
            let pulse = 0.20
                + 0.26 * (t * 1.15 + p * 0.85).sin().abs()
                + 0.19 * (t * 0.73 - p * 1.18).cos().abs()
                + 0.14 * (t * 1.62 + p * 0.55).sin().powi(2);
            (pulse * bell).clamp(0.08, 0.84)
        };

        let cur = state.bands[i];
        let next = if target >= cur {
            cur * 0.28 + target * 0.72
        } else {
            (cur - 0.045).max(target).max(0.04)
        };
        state.bands[i] = next;

        if next >= state.peaks[i] {
            state.peaks[i] = next;
            state.hold[i] = 7;
        } else if state.hold[i] > 0 {
            state.hold[i] -= 1;
        } else {
            state.peaks[i] = (state.peaks[i] - 0.025).max(next);
        }

        if i < 6 {
            bass_sum += next;
        } else if i < 16 {
            mid_sum += next;
        } else {
            treble_sum += next;
        }
    }

    let bass_t = (bass_sum / 6.0).clamp(0.0, 1.0);
    let mid_t = (mid_sum / 10.0).clamp(0.0, 1.0);
    let treble_t = (treble_sum / 8.0).clamp(0.0, 1.0);
    let energy_t = (bass_t * 0.42 + mid_t * 0.38 + treble_t * 0.20).clamp(0.0, 1.0);

    state.bass += (bass_t - state.bass) * 0.30;
    state.mid += (mid_t - state.mid) * 0.30;
    state.treble += (treble_t - state.treble) * 0.30;
    state.energy += (energy_t - state.energy) * 0.26;
}

#[inline]
pub(crate) fn rgb_to_vec3(hex: u32) -> [f32; 3] {
    [
        ((hex >> 16) & 0xFF) as f32 / 255.0,
        ((hex >> 8) & 0xFF) as f32 / 255.0,
        (hex & 0xFF) as f32 / 255.0,
    ]
}

#[inline]
pub(crate) fn brand_accent_hex() -> u32 {
    if crate::kit::layout::app_icon_crimson() {
        ZAP_CRIMSON
    } else {
        ZAP_CYAN
    }
}

/// Unified 60/120fps Metal/WGPU WGSL Fragment Shader for Full-Stage Ambient Audio Visualization.
pub(crate) const RADIO_STAGE_WGSL: &str = include_str!("radio_stage.wgsl");

/// Compiles the unified Radio Stage WGSL shader once per mount (`Shader` wraps an `Arc`).
pub(crate) fn compile_radio_shader() -> Option<Shader> {
    match Shader::compile(RADIO_STAGE_WGSL) {
        Ok(shader) => Some(shader),
        Err(err) => {
            log::warn!("zap radio GPU shader unavailable: {err}");
            None
        }
    }
}

/// Mounts the full-bleed GPU ambient audio shader layer (`absolute().inset_0()`).
/// Falls back cleanly to a subtle static canvas if GPU shaders are unavailable (e.g. headless tests).
#[allow(clippy::too_many_arguments)]
pub(crate) fn ambient_stage_shader(
    compiled: Option<Shader>,
    audio: Signal<AudioUniforms>,
    mode: Signal<AudioVizMode>,
    light_mode: Signal<bool>,
    station_hex: impl Fn() -> u32 + Copy + 'static,
    anchor: [f32; 2],
) -> View {
    let Some(program) = compiled else {
        return view()
            .absolute()
            .inset_0()
            .pointer_events(PointerEvents::None);
    };
    view()
        .absolute()
        .inset_0()
        .pointer_events(PointerEvents::None)
        .child(
            shader()
                .test_id("zap-gpu-audio-shader")
                .absolute()
                .inset_0()
                .pointer_events(PointerEvents::None)
                .source(program)
                .uniform("b0", move || audio.with(|a| a.band_vec4(0)))
                .uniform("b1", move || audio.with(|a| a.band_vec4(1)))
                .uniform("b2", move || audio.with(|a| a.band_vec4(2)))
                .uniform("b3", move || audio.with(|a| a.band_vec4(3)))
                .uniform("b4", move || audio.with(|a| a.band_vec4(4)))
                .uniform("b5", move || audio.with(|a| a.band_vec4(5)))
                .uniform("energy", move || audio.with(|a| a.energy_vec4()))
                .uniform("accent", move || {
                    let c = rgb_to_vec3(brand_accent_hex());
                    let play = audio.with(|a| a.playing_mix);
                    [c[0], c[1], c[2], play]
                })
                .uniform("station", move || {
                    let c = rgb_to_vec3(station_hex());
                    let real = audio.with(|a| a.has_real);
                    [c[0], c[1], c[2], real]
                })
                .uniform("params", move || {
                    let m = mode.get().index();
                    let l = if light_mode.get() { 1.0 } else { 0.0 };
                    [m, l, anchor[0], anchor[1]]
                }),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use nsh_core::shader::{ShaderLayer, UniformType, UniformValue};
    use std::sync::Arc;

    #[test]
    fn radio_stage_wgsl_compiles_is_animated_and_packs_cleanly() {
        let compiled = Shader::compile(RADIO_STAGE_WGSL)
            .expect("RADIO_STAGE_WGSL must pass naga WGSL validation");
        assert!(
            compiled.animated(),
            "shader must read nsh.time to drive native 60/120fps GPU animation"
        );
        assert_eq!(compiled.uniform_size(), 160);
        assert_eq!(compiled.uniforms().len(), 10);
        for f in compiled.uniforms() {
            assert_eq!(f.ty, UniformType::Vec4, "uniform {} must be vec4f", f.name);
        }

        let u = AudioUniforms::default();
        let values: Vec<(Arc<str>, UniformValue)> = vec![
            ("b0".into(), UniformValue::from(u.band_vec4(0))),
            ("b1".into(), UniformValue::from(u.band_vec4(1))),
            ("b2".into(), UniformValue::from(u.band_vec4(2))),
            ("b3".into(), UniformValue::from(u.band_vec4(3))),
            ("b4".into(), UniformValue::from(u.band_vec4(4))),
            ("b5".into(), UniformValue::from(u.band_vec4(5))),
            ("energy".into(), UniformValue::from(u.energy_vec4())),
            ("accent".into(), UniformValue::from([0.9, 0.2, 0.15, 1.0])),
            ("station".into(), UniformValue::from([0.2, 0.4, 0.8, 1.0])),
            ("params".into(), UniformValue::from([0.0, 1.0, 0.24, 0.44])),
        ];
        let mut warnings = Vec::new();
        let _layer = ShaderLayer::new(compiled, &values, &mut warnings);
        assert!(
            warnings.is_empty(),
            "shader uniform packing produced warnings: {warnings:?}"
        );
    }

    #[test]
    fn step_audio_uniforms_tracks_real_fft_and_decays_when_paused() {
        let mut st = AudioUniforms::default();
        let loud = [80u8; FFT_BANDS];
        for tick in 1..=12 {
            step_audio_uniforms(&mut st, &loud, tick, true);
        }
        assert!(st.playing_mix > 0.85);
        assert!(st.energy > 0.65);
        assert!(st.arm_deg > -3.0);

        let silent = [0u8; FFT_BANDS];
        for tick in 13..=50 {
            step_audio_uniforms(&mut st, &silent, tick, false);
        }
        assert!(st.playing_mix < 0.05);
        assert!(st.energy < 0.08);
        assert!(st.arm_deg < -24.0);
    }
}
