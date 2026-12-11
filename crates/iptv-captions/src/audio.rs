// [INPUT]: depends only on Rust `std`.
// [OUTPUT]: exports `SAMPLE_RATE_HZ`, `SilenceConfig`, `SilenceDetector`, `LiveAudioWindow`, and `WindowChunk`.
// [POS]: 16 kHz mono PCM silence/VAD & committed+tail live windowing layer of `iptv-captions`, adapting Earshot's `silence.js` and `live.js`.
// [PROTOCOL]: Update this header on change, then check GEMINI.md

/// Standard ASR audio sample rate (16 kHz mono float32 PCM).
pub const SAMPLE_RATE_HZ: u32 = 16_000;

/// Configuration for RMS-based voice-activity and silence boundary detection.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SilenceConfig {
    /// Minimum RMS amplitude considered speech (linear `[0.0, 1.0]`).
    pub speech_rms_threshold: f32,
    /// Trailing silence duration (seconds) that triggers committing the live window.
    pub commit_silence_sec: f32,
    /// Hard upper bound (seconds) before forcing a chunk commit during continuous speech.
    pub max_window_sec: f32,
    /// Minimum speech duration (seconds) required before emitting a live chunk.
    pub min_speech_sec: f32,
}

impl Default for SilenceConfig {
    fn default() -> Self {
        Self {
            speech_rms_threshold: 0.012,
            commit_silence_sec: 0.75,
            max_window_sec: 15.0,
            min_speech_sec: 0.6,
        }
    }
}

/// Computes root-mean-square loudness for a slice of mono PCM samples in `[-1.0, 1.0]`.
#[must_use]
pub fn rms(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum_sq: f64 = samples.iter().map(|&s| f64::from(s) * f64::from(s)).sum();
    (sum_sq / samples.len() as f64).sqrt() as f32
}

/// Frame-by-frame speech vs silence detector.
#[derive(Clone, Debug)]
pub struct SilenceDetector {
    config: SilenceConfig,
    trailing_silence_samples: usize,
    heard_speech: bool,
}

impl SilenceDetector {
    /// Creates a new detector using `config`.
    #[must_use]
    pub const fn new(config: SilenceConfig) -> Self {
        Self {
            config,
            trailing_silence_samples: 0,
            heard_speech: false,
        }
    }

    /// Feeds one audio frame and returns `true` when the frame contains speech energy.
    pub fn observe(&mut self, frame: &[f32]) -> bool {
        let energy = rms(frame);
        if energy >= self.config.speech_rms_threshold {
            self.heard_speech = true;
            self.trailing_silence_samples = 0;
            true
        } else {
            self.trailing_silence_samples =
                self.trailing_silence_samples.saturating_add(frame.len());
            false
        }
    }

    /// Returns `true` when speech was heard and followed by at least `commit_silence_sec` of quiet.
    #[must_use]
    pub fn silence_commit_ready(&self) -> bool {
        let needed = (self.config.commit_silence_sec * SAMPLE_RATE_HZ as f32) as usize;
        self.heard_speech && self.trailing_silence_samples >= needed
    }

    /// Resets detector state after committing a window.
    pub fn reset(&mut self) {
        self.trailing_silence_samples = 0;
        self.heard_speech = false;
    }
}

/// An emitted audio slice ready for the ASR engine.
#[derive(Clone, Debug, PartialEq)]
pub struct WindowChunk {
    /// Offset in seconds from stream start where this chunk begins.
    pub start_sec: f64,
    /// Duration in seconds of this chunk.
    pub duration_sec: f64,
    /// `true` when this chunk closes a sentence/window boundary; `false` for interim live updates.
    pub is_final: bool,
    /// 16 kHz mono float32 PCM samples.
    pub samples: Vec<f32>,
}

/// Rolling live audio accumulator that emits interim and silence-committed 16 kHz chunks.
#[derive(Clone, Debug)]
pub struct LiveAudioWindow {
    config: SilenceConfig,
    detector: SilenceDetector,
    buffer: Vec<f32>,
    window_start_samples: u64,
}

impl LiveAudioWindow {
    /// Creates an empty live audio window.
    #[must_use]
    pub const fn new(config: SilenceConfig) -> Self {
        Self {
            config,
            detector: SilenceDetector::new(config),
            buffer: Vec::new(),
            window_start_samples: 0,
        }
    }

    /// Appends 16 kHz mono PCM samples and returns a finalized [`WindowChunk`] when either a
    /// silence boundary or `max_window_sec` is reached.
    pub fn push(&mut self, frame: &[f32]) -> Option<WindowChunk> {
        if frame.is_empty() {
            return None;
        }
        self.detector.observe(frame);
        self.buffer.extend_from_slice(frame);

        let max_samples = (self.config.max_window_sec * SAMPLE_RATE_HZ as f32) as usize;
        let min_samples = (self.config.min_speech_sec * SAMPLE_RATE_HZ as f32) as usize;

        if self.buffer.len() >= min_samples
            && (self.detector.silence_commit_ready() || self.buffer.len() >= max_samples)
        {
            return Some(self.take_chunk(true));
        }
        None
    }

    /// Snapshots the current uncommitted tail as an interim chunk when speech is present.
    #[must_use]
    pub fn snapshot_interim(&self) -> Option<WindowChunk> {
        let min_samples = (self.config.min_speech_sec * SAMPLE_RATE_HZ as f32) as usize;
        if !self.detector.heard_speech || self.buffer.len() < min_samples {
            return None;
        }
        Some(WindowChunk {
            start_sec: self.window_start_samples as f64 / f64::from(SAMPLE_RATE_HZ),
            duration_sec: self.buffer.len() as f64 / f64::from(SAMPLE_RATE_HZ),
            is_final: false,
            samples: self.buffer.clone(),
        })
    }

    /// Flushes any remaining buffered audio as a final chunk (e.g. on channel change or stop).
    pub fn flush(&mut self) -> Option<WindowChunk> {
        if !self.detector.heard_speech || self.buffer.is_empty() {
            self.buffer.clear();
            self.detector.reset();
            return None;
        }
        Some(self.take_chunk(true))
    }

    fn take_chunk(&mut self, is_final: bool) -> WindowChunk {
        let start_sec = self.window_start_samples as f64 / f64::from(SAMPLE_RATE_HZ);
        let len = self.buffer.len();
        self.window_start_samples = self.window_start_samples.saturating_add(len as u64);
        let samples = std::mem::take(&mut self.buffer);
        self.detector.reset();
        WindowChunk {
            start_sec,
            duration_sec: len as f64 / f64::from(SAMPLE_RATE_HZ),
            is_final,
            samples,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{LiveAudioWindow, SAMPLE_RATE_HZ, SilenceConfig};

    #[test]
    fn silence_after_speech_commits_window_and_advances_clock() {
        let mut window = LiveAudioWindow::new(SilenceConfig::default());
        let speech = vec![0.1_f32; SAMPLE_RATE_HZ as usize]; // 1.0 s speech
        assert!(window.push(&speech).is_none());
        assert!(window.snapshot_interim().is_some());

        let quiet = vec![0.0_f32; SAMPLE_RATE_HZ as usize]; // 1.0 s silence (> 0.75 s)
        let chunk = window.push(&quiet).expect("silence commits chunk");
        assert!(chunk.is_final);
        assert_eq!(chunk.start_sec, 0.0);
        assert!((chunk.duration_sec - 2.0).abs() < 0.01);

        let next = window.push(&speech);
        assert!(next.is_none());
        let flushed = window.flush().expect("flushed tail");
        assert!((flushed.start_sec - 2.0).abs() < 0.01);
    }
}
