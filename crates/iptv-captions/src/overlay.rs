// [INPUT]: depends on `crate::audio::WindowChunk`, `crate::models::CaptionSettings`, and `crate::translate::{TranscriptSegment, TranslationCache, guess_language, split_sentences}`.
// [OUTPUT]: exports `CaptionDisplayMode`, `CaptionCue`, `AsrEngine`, `TranslatorEngine`, and `LiveCaptionState`.
// [POS]: bilingual subtitle overlay controller & backend trait boundary of `iptv-captions`.
// [PROTOCOL]: Update this header on change, then check GEMINI.md

use serde::{Deserialize, Serialize};

use crate::audio::WindowChunk;
use crate::models::CaptionSettings;
use crate::translate::{TranscriptSegment, TranslationCache, guess_language, split_sentences};

/// How live captions are formatted on screen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CaptionDisplayMode {
    /// Original spoken transcript on top, translated subtitle below.
    #[default]
    Bilingual,
    /// Translated subtitle only (falls back to source when languages match).
    TranslatedOnly,
    /// Original spoken transcript only.
    SourceOnly,
}

/// One live or finalized subtitle cue rendered above the video surface.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptionCue {
    /// Monotonic cue ID.
    pub id: u64,
    /// Start time in stream seconds.
    pub start_sec: f64,
    /// End time in stream seconds.
    pub end_sec: f64,
    /// Recognized spoken text.
    pub source_text: String,
    /// Translated subtitle text (empty if not translated or same language).
    pub translated_text: String,
    /// Detected or configured source ISO-639-1 language code.
    pub source_lang: String,
    /// Target ISO-639-1 language code.
    pub target_lang: String,
    /// `true` once committed at a silence/window boundary.
    pub is_final: bool,
}

impl CaptionCue {
    /// Formats up to two display lines according to `mode`.
    #[must_use]
    pub fn display_lines(&self, mode: CaptionDisplayMode) -> Vec<&str> {
        match mode {
            CaptionDisplayMode::SourceOnly => vec![self.source_text.as_str()],
            CaptionDisplayMode::TranslatedOnly => {
                if !self.translated_text.is_empty() {
                    vec![self.translated_text.as_str()]
                } else {
                    vec![self.source_text.as_str()]
                }
            }
            CaptionDisplayMode::Bilingual => {
                if !self.translated_text.is_empty() && self.translated_text != self.source_text {
                    vec![self.source_text.as_str(), self.translated_text.as_str()]
                } else {
                    vec![self.source_text.as_str()]
                }
            }
        }
    }
}

/// Pluggable speech-to-text backend (e.g. Earshot Cohere Transcribe 2 ONNX Q4, Apple Speech, Whisper).
pub trait AsrEngine {
    /// Error type returned on transcription failure.
    type Error;

    /// Transcribes a 16 kHz mono PCM [`WindowChunk`] into timestamped segments.
    fn transcribe(
        &mut self,
        chunk: &WindowChunk,
        language_hint: Option<&str>,
    ) -> Result<Vec<TranscriptSegment>, Self::Error>;
}

/// Pluggable subtitle translation backend (e.g. Firefox Translations / Bergamot local models or LLM).
pub trait TranslatorEngine {
    /// Error type returned on translation failure.
    type Error;

    /// Translates `text` from `source_lang` into `target_lang`.
    fn translate(
        &mut self,
        source_lang: &str,
        target_lang: &str,
        text: &str,
    ) -> Result<String, Self::Error>;
}

/// Rolling live caption overlay controller keeping recent finalized cues plus an optional live tail.
#[derive(Clone, Debug)]
pub struct LiveCaptionState {
    settings: CaptionSettings,
    next_id: u64,
    max_visible: usize,
    cues: Vec<CaptionCue>,
    cache: TranslationCache,
}

impl LiveCaptionState {
    /// Creates a new live caption state with `settings` and up to `max_visible` rolling cues.
    #[must_use]
    pub fn new(settings: CaptionSettings, max_visible: usize) -> Self {
        Self {
            settings,
            next_id: 1,
            max_visible: max_visible.max(1),
            cues: Vec::new(),
            cache: TranslationCache::with_capacity(512),
        }
    }

    /// Returns current caption settings.
    #[must_use]
    pub fn settings(&self) -> &CaptionSettings {
        &self.settings
    }

    /// Updates caption settings (clears cues if disabled).
    pub fn set_settings(&mut self, settings: CaptionSettings) {
        if !settings.enabled {
            self.cues.clear();
        }
        self.settings = settings;
    }

    /// Currently visible cues (oldest to newest).
    #[must_use]
    pub fn visible_cues(&self) -> &[CaptionCue] {
        &self.cues
    }

    /// Clears all displayed cues (for example on channel zap).
    pub fn clear(&mut self) {
        self.cues.clear();
    }

    /// Drops finalized cues older than `now_sec - ttl_sec`.
    pub fn expire_stale(&mut self, now_sec: f64, ttl_sec: f64) {
        self.cues
            .retain(|cue| !cue.is_final || (now_sec - cue.end_sec) <= ttl_sec);
    }

    /// Runs ASR + incremental sentence translation for one [`WindowChunk`] and updates visible cues.
    pub fn process_chunk<A, T>(
        &mut self,
        chunk: &WindowChunk,
        asr: &mut A,
        translator: &mut T,
    ) -> Result<(), String>
    where
        A: AsrEngine,
        A::Error: std::fmt::Display,
        T: TranslatorEngine,
        T::Error: std::fmt::Display,
    {
        if !self.settings.enabled {
            return Ok(());
        }
        let hint = match self.settings.source_language.as_str() {
            "" | "auto" => None,
            other => Some(other),
        };
        let segments = asr.transcribe(chunk, hint).map_err(|e| e.to_string())?;
        let sentences = split_sentences(&segments);

        // Replace any previous interim tail before appending fresh results.
        self.cues.retain(|cue| cue.is_final);

        for sentence in sentences {
            let source_lang = hint
                .or_else(|| guess_language(&sentence.text))
                .unwrap_or("en")
                .to_owned();
            let target_lang = self.settings.target_language.clone();
            let translated_text = if target_lang.is_empty()
                || target_lang.eq_ignore_ascii_case(&source_lang)
            {
                String::new()
            } else if let Some(cached) = self.cache.get(&source_lang, &target_lang, &sentence.text)
            {
                cached.to_owned()
            } else {
                let translated = translator
                    .translate(&source_lang, &target_lang, &sentence.text)
                    .map_err(|e| e.to_string())?;
                if chunk.is_final {
                    self.cache.insert(
                        &source_lang,
                        &target_lang,
                        &sentence.text,
                        translated.clone(),
                    );
                }
                translated
            };

            let cue = CaptionCue {
                id: self.next_id,
                start_sec: chunk.start_sec + sentence.start,
                end_sec: chunk.start_sec + sentence.end,
                source_text: sentence.text,
                translated_text,
                source_lang,
                target_lang,
                is_final: chunk.is_final,
            };
            self.next_id += 1;
            self.cues.push(cue);
        }

        while self.cues.len() > self.max_visible {
            self.cues.remove(0);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{AsrEngine, CaptionDisplayMode, LiveCaptionState, TranslatorEngine};
    use crate::audio::WindowChunk;
    use crate::models::CaptionSettings;
    use crate::translate::TranscriptSegment;

    struct FakeAsr;
    impl AsrEngine for FakeAsr {
        type Error = &'static str;
        fn transcribe(
            &mut self,
            _chunk: &WindowChunk,
            _hint: Option<&str>,
        ) -> Result<Vec<TranscriptSegment>, Self::Error> {
            Ok(vec![TranscriptSegment {
                start: 0.0,
                end: 1.5,
                text: "The match is live now.".into(),
                words: vec![],
            }])
        }
    }

    struct CountingTranslator {
        calls: usize,
    }
    impl TranslatorEngine for CountingTranslator {
        type Error = &'static str;
        fn translate(
            &mut self,
            _from: &str,
            _to: &str,
            _text: &str,
        ) -> Result<String, Self::Error> {
            self.calls += 1;
            Ok("比赛正在直播。".into())
        }
    }

    #[test]
    fn final_sentences_are_cached_and_formatted_bilingually() {
        let settings = CaptionSettings {
            enabled: true,
            source_language: "auto".into(),
            target_language: "zh".into(),
            bilingual: true,
            ..CaptionSettings::default()
        };
        let mut state = LiveCaptionState::new(settings, 2);
        let chunk = WindowChunk {
            start_sec: 10.0,
            duration_sec: 1.5,
            is_final: true,
            samples: vec![0.1; 1600],
        };
        let mut asr = FakeAsr;
        let mut mt = CountingTranslator { calls: 0 };

        state.process_chunk(&chunk, &mut asr, &mut mt).expect("ok");
        state.process_chunk(&chunk, &mut asr, &mut mt).expect("ok");

        assert_eq!(mt.calls, 1, "finalized sentence should be translated once");
        assert_eq!(state.visible_cues().len(), 2);
        assert_eq!(
            state.visible_cues()[0].display_lines(CaptionDisplayMode::Bilingual),
            vec!["The match is live now.", "比赛正在直播。"]
        );
    }
}
