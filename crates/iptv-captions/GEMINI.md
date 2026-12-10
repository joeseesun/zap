# iptv-captions/
> L2 | Parent: ../../GEMINI.md

Member list
Cargo.toml: portable Rust crate manifest, depends on serde/serde_json, wasm32-safe
src/lib.rs: crate entry and public API re-exports for Earshot-inspired live captions
src/models.rs: Earshot Cohere Transcribe 2 ONNX Q4 model catalog, Firefox Translations (Bergamot) registry parser, pivot routing, and CaptionSettings
src/audio.rs: 16 kHz mono PCM ring window, RMS silence/VAD detector, and Earshot committed+tail live chunking window
src/translate.rs: sentence boundary splitter, CJK unspaced joining, 14-language automatic detector, and incremental deduplicating translation cache
src/overlay.rs: LiveCaptionState rolling bilingual subtitle overlay state machine and pluggable AsrEngine / TranslatorEngine traits

[PROTOCOL]: Update this header on change, then check GEMINI.md
