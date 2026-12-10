// [INPUT]: depends on `serde` and `serde_json` (sans-IO, wasm32-safe).
// [OUTPUT]: exports Earshot-compatible ASR/MT model registries, 16 kHz silence/VAD live windowing, sentence segmentation & 14-language detection, incremental translation cache, and bilingual live subtitle overlay state.
// [POS]: portable real-time transcription & subtitle translation engine crate inside the Zap workspace, inspired by `rjwittams/earshot` (Apache-2.0).
// [PROTOCOL]: Update this header on change, then check GEMINI.md

pub mod audio;
pub mod models;
pub mod overlay;
pub mod translate;

pub use audio::{LiveAudioWindow, SAMPLE_RATE_HZ, SilenceConfig, SilenceDetector, WindowChunk};
pub use models::{
    AsrModelId, AsrModelSpec, CaptionSettings, FIREFOX_MT_REGISTRY_URL, ModelFile, MtDirectionPlan,
    MtModelEntry, MtRegistry, translation_route,
};
pub use overlay::{
    AsrEngine, CaptionCue, CaptionDisplayMode, LiveCaptionState, TranslatorEngine,
};
pub use translate::{
    Sentence, TimedWord, TranscriptSegment, TranslationCache, guess_language, is_unspaced_text,
    split_sentences,
};
