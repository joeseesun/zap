// [INPUT]: depends on `serde` and `serde_json`.
// [OUTPUT]: exports ASR model descriptors (`CohereTranscribe2NanoGgufQ8`, `CohereTranscribe2NanoQ4`, `CohereTranscribe2Q4`), Firefox Translations / Bergamot registry parsing, pivot routing via English, and `CaptionSettings`.
// [POS]: model & configuration contract of `iptv-captions`, supporting native `transcribe.cpp` GGUF (`handy-computer/cohere-transcribe-2.0-nano-gguf`) and web Earshot ONNX Q4 descriptors.
// [PROTOCOL]: Update this header on change, then check GEMINI.md

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// HuggingFace mirror of Mozilla's Firefox Translations (Bergamot) model registry used by Earshot.
pub const FIREFOX_MT_REGISTRY_URL: &str =
    "https://huggingface.co/rjwittams/firefox-translations-models/resolve/main/models.json";

/// Supported local ASR models (native `transcribe.cpp` GGUF and web Earshot ONNX Q4).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AsrModelId {
    /// Cohere Transcribe 2.0 Nano GGUF Q8_0 (528 MB single file; 49x realtime on Apple Silicon Metal, 28x CPU via `transcribe.cpp`).
    #[default]
    CohereTranscribe2NanoGgufQ8,
    /// Cohere Transcribe 2.0 Nano ONNX Q4 (~290 MB total, web/WASM fallback).
    CohereTranscribe2NanoQ4,
    /// Cohere Transcribe 2.0 full ONNX Q4 (higher accuracy, heavier footprint).
    CohereTranscribe2Q4,
}

/// Static descriptor for a single downloadable model file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelFile {
    /// Relative path inside the model repository or cache directory.
    pub path: String,
    /// Full HTTPS download URL.
    pub url: String,
    /// Expected size in bytes when known.
    pub bytes: u64,
}

/// Complete manifest metadata for an Earshot ASR model.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AsrModelSpec {
    /// Stable model identifier.
    pub id: AsrModelId,
    /// HuggingFace repository slug.
    pub repo_id: &'static str,
    /// Human-readable display label.
    pub display_name: &'static str,
    /// Relative artifact paths required for encoder + decoder + aligner inference.
    pub files: &'static [&'static str],
}

impl AsrModelId {
    /// Returns the static HuggingFace specification for this model.
    #[must_use]
    pub const fn spec(self) -> AsrModelSpec {
        match self {
            Self::CohereTranscribe2NanoGgufQ8 => AsrModelSpec {
                id: self,
                repo_id: "handy-computer/cohere-transcribe-2.0-nano-gguf",
                display_name: "Cohere Transcribe 2 Nano (GGUF Q8_0)",
                files: &["cohere-transcribe-2.0-nano-Q8_0.gguf"],
            },
            Self::CohereTranscribe2NanoQ4 => AsrModelSpec {
                id: self,
                repo_id: "rjwittams/cohere-transcribe-2-nano-onnx-q4",
                display_name: "Cohere Transcribe 2 Nano (ONNX Q4)",
                files: &[
                    "manifest.json",
                    "encoder.onnx",
                    "encoder.onnx.data",
                    "decoder.onnx",
                    "decoder.onnx.data",
                    "align.onnx",
                    "align.onnx.data",
                ],
            },
            Self::CohereTranscribe2Q4 => AsrModelSpec {
                id: self,
                repo_id: "rjwittams/cohere-transcribe-2-onnx-q4",
                display_name: "Cohere Transcribe 2 (ONNX Q4)",
                files: &[
                    "manifest.json",
                    "encoder.onnx",
                    "encoder.onnx.data",
                    "decoder.onnx",
                    "decoder.onnx.data",
                    "align.onnx",
                    "align.onnx.data",
                ],
            },
        }
    }

    /// Resolves direct HuggingFace download URLs for all files of this ASR model.
    #[must_use]
    pub fn download_urls(self) -> Vec<ModelFile> {
        let spec = self.spec();
        spec.files
            .iter()
            .map(|file| ModelFile {
                path: (*file).to_owned(),
                url: format!(
                    "https://huggingface.co/{}/resolve/main/{file}",
                    spec.repo_id
                ),
                bytes: 0,
            })
            .collect()
    }
}

/// User-facing live caption & translation preferences.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptionSettings {
    /// Master toggle for live on-device transcription.
    pub enabled: bool,
    /// Source spoken language ISO-639-1 code, or `"auto"` for live detection.
    pub source_language: String,
    /// Target subtitle translation language ISO-639-1 code (empty disables translation).
    pub target_language: String,
    /// When `true`, displays both source transcript and translated subtitle together.
    pub bilingual: bool,
    /// Preferred local Earshot ASR model.
    pub asr_model: AsrModelId,
}

impl Default for CaptionSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            source_language: "auto".to_owned(),
            target_language: "zh".to_owned(),
            bilingual: true,
            asr_model: AsrModelId::CohereTranscribe2NanoGgufQ8,
        }
    }
}

/// File metadata inside a Firefox Translations (Bergamot) model entry.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MtFileMeta {
    /// Relative path under `baseUrl`.
    pub path: String,
    /// Compressed download size in bytes when present.
    #[serde(default)]
    pub size: Option<u64>,
    /// Uncompressed size fallback in bytes.
    #[serde(default)]
    pub uncompressed_size: Option<u64>,
    /// Content hash when published by Mozilla's registry.
    #[serde(default)]
    pub uncompressed_hash: Option<String>,
}

impl MtFileMeta {
    /// Effective byte size reported by the registry.
    #[must_use]
    pub fn effective_bytes(&self) -> u64 {
        self.size.or(self.uncompressed_size).unwrap_or(0)
    }
}

/// One language-pair model record in the Firefox Translations registry.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MtModelEntry {
    /// Release channel marker (e.g. `"Release"`, `"Release Android"`).
    #[serde(default)]
    pub release_status: String,
    /// Named model files (`model`, `vocab`, `lex`, etc.).
    #[serde(default)]
    pub files: BTreeMap<String, MtFileMeta>,
}

impl MtModelEntry {
    /// Total download size across all files in this direction.
    #[must_use]
    pub fn total_bytes(&self) -> u64 {
        self.files.values().map(MtFileMeta::effective_bytes).sum()
    }
}

/// Parsed Firefox Translations (Bergamot) registry (`models.json`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MtRegistry {
    /// Base URL prefix for all relative model file paths.
    pub base_url: String,
    /// Map of `"<from>-<to>"` -> available entries.
    pub models: BTreeMap<String, Vec<MtModelEntry>>,
}

/// Resolved translation step (direct or English-pivoted hop) and its required files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MtDirectionPlan {
    /// Source language code for this hop.
    pub from: String,
    /// Target language code for this hop.
    pub to: String,
    /// Files to download/cache for this hop.
    pub files: Vec<ModelFile>,
    /// Total bytes for this hop.
    pub total_bytes: u64,
}

/// Computes the Bergamot translation hops from `from` to `to`: direct when either side is English,
/// otherwise two hops pivoting through English (`from -> en -> to`), matching Earshot's `mt.js`.
#[must_use]
pub fn translation_route<'a>(from: &'a str, to: &'a str) -> Vec<(&'a str, &'a str)> {
    if from.is_empty() || to.is_empty() || from.eq_ignore_ascii_case(to) {
        return Vec::new();
    }
    if from.eq_ignore_ascii_case("en") || to.eq_ignore_ascii_case("en") {
        vec![(from, to)]
    } else {
        vec![(from, "en"), ("en", to)]
    }
}

impl MtRegistry {
    /// Parses a Firefox Translations `models.json` document (ignoring non-object sentinel entries).
    pub fn parse_json(raw: &str) -> Result<Self, serde_json::Error> {
        let value: serde_json::Value = serde_json::from_str(raw)?;
        let base_url = value
            .get("baseUrl")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .trim_end_matches('/')
            .to_owned();
        let mut models = BTreeMap::new();
        if let Some(map) = value.get("models").and_then(serde_json::Value::as_object) {
            for (pair, list) in map {
                if let Some(items) = list.as_array() {
                    let entries: Vec<MtModelEntry> = items
                        .iter()
                        .filter(|item| item.is_object())
                        .filter_map(|item| {
                            serde_json::from_value::<MtModelEntry>(item.clone()).ok()
                        })
                        .collect();
                    if !entries.is_empty() {
                        models.insert(pair.clone(), entries);
                    }
                }
            }
        }
        Ok(Self { base_url, models })
    }

    /// Selects the preferred entry for `from -> to` (preferring `"Release*"` status).
    #[must_use]
    pub fn pick_entry(&self, from: &str, to: &str) -> Option<&MtModelEntry> {
        let key = format!("{}-{}", from.to_ascii_lowercase(), to.to_ascii_lowercase());
        let list = self.models.get(&key)?;
        list.iter()
            .find(|entry| entry.release_status.starts_with("Release"))
            .or_else(|| list.first())
    }

    /// Builds a complete download plan for `from -> to`, returning `None` if any required hop is missing.
    #[must_use]
    pub fn plan(&self, from: &str, to: &str) -> Option<Vec<MtDirectionPlan>> {
        let route = translation_route(from, to);
        if route.is_empty() {
            return Some(Vec::new());
        }
        let mut hops = Vec::with_capacity(route.len());
        for (a, b) in route {
            let entry = self.pick_entry(a, b)?;
            let files = entry
                .files
                .values()
                .map(|file| ModelFile {
                    path: file.path.clone(),
                    url: format!("{}/{}", self.base_url, file.path.trim_start_matches('/')),
                    bytes: file.effective_bytes(),
                })
                .collect();
            hops.push(MtDirectionPlan {
                from: a.to_ascii_lowercase(),
                to: b.to_ascii_lowercase(),
                files,
                total_bytes: entry.total_bytes(),
            });
        }
        Some(hops)
    }
}

#[cfg(test)]
mod tests {
    use super::{AsrModelId, MtRegistry, translation_route};

    #[test]
    fn route_pivots_through_english_for_non_english_pairs() {
        assert_eq!(translation_route("en", "zh"), vec![("en", "zh")]);
        assert_eq!(translation_route("ja", "en"), vec![("ja", "en")]);
        assert_eq!(
            translation_route("ja", "zh"),
            vec![("ja", "en"), ("en", "zh")]
        );
        assert!(translation_route("zh", "zh").is_empty());
    }

    #[test]
    fn registry_plans_download_and_prefers_release_entries() {
        let json = r#"{
            "baseUrl": "https://huggingface.co/rjwittams/firefox-translations-models/resolve/main",
            "models": {
                "ja-en": [
                    {"releaseStatus": "Nightly", "files": {"model": {"path": "models/ja-en/nightly.bin.gz", "size": 100}}},
                    {"releaseStatus": "Release", "files": {"model": {"path": "models/ja-en/release.bin.gz", "size": 200}}}
                ],
                "en-zh": [
                    {"releaseStatus": "Release", "files": {"model": {"path": "models/en-zh/model.bin.gz", "size": 300}}}
                ]
            }
        }"#;
        let reg = MtRegistry::parse_json(json).expect("valid registry");
        let plan = reg.plan("ja", "zh").expect("two-hop plan");
        assert_eq!(plan.len(), 2);
        assert_eq!(plan[0].total_bytes, 200);
        assert!(
            plan[0].files[0]
                .url
                .ends_with("models/ja-en/release.bin.gz")
        );
        assert_eq!(plan[1].total_bytes, 300);
        assert_eq!(AsrModelId::CohereTranscribe2NanoGgufQ8.download_urls().len(), 1);
        assert_eq!(AsrModelId::CohereTranscribe2NanoQ4.download_urls().len(), 7);
    }
}
