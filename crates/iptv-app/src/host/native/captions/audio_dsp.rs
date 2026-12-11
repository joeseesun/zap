// [INPUT]: depends on `std::collections::VecDeque` and `std::f32::consts::PI`.
// [OUTPUT]: exports pure-Rust 24-band CAVA logarithmic FFT spectrum analyzer, 16 kHz adaptive-noise-floor VAD segmenter, CJK ratio, and hallucination filter.
// [POS]: pure-Rust audio DSP & VAD frontend under `crates/iptv-app/src/host/native/captions`.
// [PROTOCOL]: Update this header on change, then check ../../../../../GEMINI.md

use std::collections::{HashSet, VecDeque};
use std::f32::consts::PI;

pub(super) const SAMPLE_RATE: usize = 16_000;
pub(super) const FRAME_MS: i64 = 100;
pub(super) const FRAME_SAMPLES: usize = SAMPLE_RATE * (FRAME_MS as usize) / 1000; // 1600 samples
pub(super) const FRAME_BYTES: usize = FRAME_SAMPLES * 2; // 3200 bytes (s16le mono)

const FFT_SIZE: usize = 1024;

/// CAVA-inspired 24-band logarithmic FFT spectrum smoother (0..100).
pub(super) struct SpectrumAnalyzer {
    smooth: [f32; 24],
    hann: Vec<f32>,
    edges: [f32; 25],
}

impl SpectrumAnalyzer {
    pub(super) fn new() -> Self {
        let hann = (0..FFT_SIZE)
            .map(|n| 0.5 * (1.0 - (2.0 * PI * n as f32 / (FFT_SIZE - 1) as f32).cos()))
            .collect();
        let mut edges = [0.0f32; 25];
        let lo = 65.0f32;
        let hi = 7200.0f32;
        let ratio = (hi / lo).powf(1.0 / 24.0);
        for (i, slot) in edges.iter_mut().enumerate() {
            *slot = lo * ratio.powi(i as i32);
        }
        Self {
            smooth: [0.0; 24],
            hann,
            edges,
        }
    }

    pub(super) fn compute(&mut self, pcm_s16le: &[u8]) -> [u8; 24] {
        let n_samples = pcm_s16le.len() / 2;
        if n_samples < 64 {
            return [0; 24];
        }

        let mut re = [0.0f32; FFT_SIZE];
        let mut im = [0.0f32; FFT_SIZE];
        let take = n_samples.min(FFT_SIZE);
        for i in 0..take {
            let s = i16::from_le_bytes([pcm_s16le[i * 2], pcm_s16le[i * 2 + 1]]) as f32 / 32768.0;
            re[i] = s * self.hann[i];
        }
        fft_radix2(&mut re, &mut im);

        let scale = (FFT_SIZE as f32) * 0.25;
        let bin_hz = (SAMPLE_RATE as f32) / (FFT_SIZE as f32);
        let half = FFT_SIZE / 2;

        let mut out = [0u8; 24];
        for i in 0..24 {
            let f_lo = self.edges[i];
            let f_hi = self.edges[i + 1];
            let mut sum_sq = 0.0f32;
            let mut count = 0u32;
            for k in 1..=half {
                let freq = k as f32 * bin_hz;
                if freq >= f_lo && freq < f_hi {
                    let mag = (re[k] * re[k] + im[k] * im[k]).sqrt() / scale;
                    sum_sq += mag * mag;
                    count += 1;
                }
            }
            let val = if count > 0 {
                (sum_sq / count as f32).sqrt()
            } else {
                0.0
            };
            let db = 20.0 * val.max(1e-5).log10() + 52.0 + (i as f32 * 0.45);
            let cur = (db * 1.95).clamp(0.0, 100.0);
            let prev = self.smooth[i];
            let smoothed = if cur >= prev {
                prev * 0.28 + cur * 0.72
            } else {
                prev * 0.58 + cur * 0.42
            };
            self.smooth[i] = smoothed;
            out[i] = smoothed.round().clamp(0.0, 100.0) as u8;
        }
        out
    }
}

fn fft_radix2(re: &mut [f32; FFT_SIZE], im: &mut [f32; FFT_SIZE]) {
    let n = FFT_SIZE;
    let mut j = 0usize;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2usize;
    while len <= n {
        let half = len >> 1;
        let angle = -2.0 * PI / (len as f32);
        let wlen_re = angle.cos();
        let wlen_im = angle.sin();
        let mut start = 0usize;
        while start < n {
            let mut w_re = 1.0f32;
            let mut w_im = 0.0f32;
            for k in 0..half {
                let u_re = re[start + k];
                let u_im = im[start + k];
                let vr = re[start + k + half];
                let vi = im[start + k + half];
                let v_re = vr * w_re - vi * w_im;
                let v_im = vr * w_im + vi * w_re;
                re[start + k] = u_re + v_re;
                im[start + k] = u_im + v_im;
                re[start + k + half] = u_re - v_re;
                im[start + k + half] = u_im - v_im;
                let next_re = w_re * wlen_re - w_im * wlen_im;
                let next_im = w_re * wlen_im + w_im * wlen_re;
                w_re = next_re;
                w_im = next_im;
            }
            start += len;
        }
        len <<= 1;
    }
}

pub(super) fn pcm16_rms(pcm: &[u8]) -> f32 {
    let count = pcm.len() / 2;
    if count == 0 {
        return 0.0;
    }
    let mut sum_sq = 0.0f64;
    for chunk in pcm.chunks_exact(2) {
        let s = i16::from_le_bytes([chunk[0], chunk[1]]) as f64 / 32768.0;
        sum_sq += s * s;
    }
    (sum_sq / count as f64).sqrt() as f32
}

pub(super) fn s16le_frames_to_f32(frames: &[(i64, f32, Vec<u8>)]) -> Vec<f32> {
    let total_samples: usize = frames.iter().map(|(_, _, b)| b.len() / 2).sum();
    let mut out = Vec::with_capacity(total_samples);
    for (_, _, bytes) in frames {
        for chunk in bytes.chunks_exact(2) {
            out.push(i16::from_le_bytes([chunk[0], chunk[1]]) as f32 / 32768.0);
        }
    }
    out
}

/// Completed VAD speech segment ready for in-memory ASR inference.
pub(super) struct SpeechSegment {
    pub(super) start_ms: i64,
    pub(super) end_ms: i64,
    pub(super) pcm_f32: Vec<f32>,
}

/// Adaptive-noise-floor VAD segmenter with 200ms pre-roll and energy-dip clause splitting.
pub(super) struct VadSegmenter {
    base_rms: f32,
    min_speech_ms: i64,
    max_speech_ms: i64,
    pause_commit_ms: i64,
    noise_floor: f32,
    in_speech: bool,
    silence_ms: i64,
    speech_start_ms: i64,
    stream_ms: i64,
    pre_roll: VecDeque<(i64, Vec<u8>)>,
    active_frames: Vec<(i64, f32, Vec<u8>)>,
}

impl VadSegmenter {
    pub(super) fn new() -> Self {
        let base_rms = 0.008;
        Self {
            base_rms,
            min_speech_ms: 900,
            max_speech_ms: 2_200,
            pause_commit_ms: 220,
            noise_floor: (base_rms * 0.5).max(0.003),
            in_speech: false,
            silence_ms: 0,
            speech_start_ms: 0,
            stream_ms: 0,
            pre_roll: VecDeque::with_capacity(3),
            active_frames: Vec::new(),
        }
    }

    /// Advances the segmenter by one 100ms frame (`FRAME_BYTES` bytes).
    pub(super) fn push_frame(&mut self, frame: Vec<u8>, asr_enabled: bool) -> Option<SpeechSegment> {
        let now_ms = self.stream_ms;
        self.stream_ms += FRAME_MS;

        if !asr_enabled {
            self.active_frames.clear();
            self.pre_roll.clear();
            self.in_speech = false;
            self.silence_ms = 0;
            return None;
        }

        let rms = pcm16_rms(&frame);
        let threshold = self.base_rms.max(self.noise_floor * 2.2);
        let is_voice = rms >= threshold;

        if !self.in_speech {
            if !is_voice {
                self.noise_floor = self.noise_floor * 0.94 + rms * 0.06;
                if self.pre_roll.len() >= 2 {
                    self.pre_roll.pop_front();
                }
                self.pre_roll.push_back((now_ms, frame));
            } else {
                self.in_speech = true;
                self.silence_ms = 0;
                self.active_frames.clear();
                while let Some((t, b)) = self.pre_roll.pop_front() {
                    self.active_frames.push((t, 0.0, b));
                }
                self.speech_start_ms = self.active_frames.first().map_or(now_ms, |(t, _, _)| *t);
                self.active_frames.push((now_ms, rms, frame));
            }
            return None;
        }

        self.active_frames.push((now_ms, rms, frame));
        let speech_dur_ms = (now_ms + FRAME_MS) - self.speech_start_ms;
        if is_voice {
            self.silence_ms = 0;
        } else {
            self.silence_ms += FRAME_MS;
        }

        if speech_dur_ms >= self.min_speech_ms && self.silence_ms >= self.pause_commit_ms {
            let pcm_f32 = s16le_frames_to_f32(&self.active_frames);
            let seg = SpeechSegment {
                start_ms: self.speech_start_ms,
                end_ms: now_ms + FRAME_MS,
                pcm_f32,
            };
            self.active_frames.clear();
            self.in_speech = false;
            self.silence_ms = 0;
            return Some(seg);
        }

        if speech_dur_ms >= self.max_speech_ms {
            let tail_start = self.active_frames.len().saturating_sub(4).max(1);
            let dip_idx = (tail_start..self.active_frames.len())
                .min_by(|&a, &b| {
                    self.active_frames[a]
                        .1
                        .total_cmp(&self.active_frames[b].1)
                })
                .unwrap_or(self.active_frames.len() - 1);
            let commit_end = self.active_frames[dip_idx].0 + FRAME_MS;
            let pcm_f32 = s16le_frames_to_f32(&self.active_frames[..=dip_idx]);
            let seg = SpeechSegment {
                start_ms: self.speech_start_ms,
                end_ms: commit_end,
                pcm_f32,
            };
            let carry_from = dip_idx.saturating_sub(1);
            let carry = self.active_frames.split_off(carry_from);
            self.active_frames = carry;
            self.speech_start_ms = self.active_frames[0].0;
            self.silence_ms = 0;
            return Some(seg);
        }

        None
    }

    pub(super) fn flush(&mut self, asr_enabled: bool) -> Option<SpeechSegment> {
        if asr_enabled && !self.active_frames.is_empty() && (self.stream_ms - self.speech_start_ms) >= 600 {
            let pcm_f32 = s16le_frames_to_f32(&self.active_frames);
            let seg = SpeechSegment {
                start_ms: self.speech_start_ms,
                end_ms: self.stream_ms,
                pcm_f32,
            };
            self.active_frames.clear();
            self.in_speech = false;
            return Some(seg);
        }
        None
    }
}

pub(super) fn cjk_ratio(text: &str) -> f32 {
    let mut total = 0usize;
    let mut cjk = 0usize;
    for ch in text.chars() {
        if !ch.is_whitespace() {
            total += 1;
            if ('\u{4e00}'..='\u{9fff}').contains(&ch) {
                cjk += 1;
            }
        }
    }
    if total == 0 {
        0.0
    } else {
        cjk as f32 / total as f32
    }
}

pub(super) fn is_hallucination(text: &str) -> bool {
    let low = text
        .trim()
        .to_ascii_lowercase()
        .trim_matches(|c: char| matches!(c, '.' | '!' | '?' | '。' | '！' | '？' | ',' | '，' | ' '))
        .to_owned();
    if low.is_empty() || low.chars().count() <= 1 {
        return true;
    }
    if matches!(
        low.as_str(),
        "thank you"
            | "thanks for watching"
            | "thank you for watching"
            | "subscribe"
            | "you"
            | "bye"
            | "mbc"
            | "music"
            | "applause"
            | "laughter"
            | "oh"
            | "ah"
            | "uh"
            | "um"
            | "hmm"
            | "subtitles by"
            | "谢谢观看"
            | "请不吝点赞"
    ) {
        return true;
    }
    let tokens: Vec<&str> = low.split_whitespace().collect();
    if tokens.len() >= 8 {
        let uniq: HashSet<&str> = tokens.iter().copied().collect();
        if uniq.len() <= 2 {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spectrum_detects_sine_energy_and_stays_in_range() {
        let mut analyzer = SpectrumAnalyzer::new();
        let mut pcm = Vec::with_capacity(FRAME_BYTES);
        for i in 0..FRAME_SAMPLES {
            let val = ((2.0 * PI * 440.0 * i as f32 / SAMPLE_RATE as f32).sin() * 12000.0) as i16;
            pcm.extend_from_slice(&val.to_le_bytes());
        }
        let bands = analyzer.compute(&pcm);
        assert!(bands.iter().any(|&b| b > 20));
        assert!(bands.iter().all(|&b| b <= 100));
    }

    #[test]
    fn vad_commits_on_pause_after_speech() {
        let mut vad = VadSegmenter::new();
        let voice: Vec<u8> = (0..FRAME_SAMPLES)
            .flat_map(|i| {
                let v = if i % 2 == 0 { 4000i16 } else { -4000i16 };
                v.to_le_bytes()
            })
            .collect();
        let silence = vec![0u8; FRAME_BYTES];
        for _ in 0..10 {
            assert!(vad.push_frame(voice.clone(), true).is_none());
        }
        assert!(vad.push_frame(silence.clone(), true).is_none());
        assert!(vad.push_frame(silence.clone(), true).is_none());
        let seg = vad.push_frame(silence, true).expect("should commit after 300ms pause");
        assert!(seg.pcm_f32.len() >= FRAME_SAMPLES * 10);
        assert_eq!(seg.start_ms, 0);
    }

    #[test]
    fn hallucination_filter_catches_common_fillers_and_loops() {
        assert!(is_hallucination("Thank you for watching."));
        assert!(is_hallucination("ddb ddb ddb ddb ddb ddb ddb ddb"));
        assert!(!is_hallucination("Welcome to the evening news."));
    }
}
