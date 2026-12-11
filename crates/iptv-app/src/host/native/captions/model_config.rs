// [INPUT]: depends on `serde_json`, `std::collections::HashMap`, `std::path::Path`, `std::process::Command`, `iptv_net::{NetClient, NetConfig}`, `iptv_providers::{HttpRequest, Method}`, and `crate::host::{AiModelConfig, ModelSlot, ProviderProfile}`.
// [OUTPUT]: exports decoupled per-provider profile & multi-model pool + scene-route load/save for `AiModelConfig`, live `/models` discovery fetcher, live LLM connection tester, and native TTS voice previewer.
// [POS]: unified ASR/LLM/TTS model persistence, discovery & verification layer under `crates/iptv-app/src/host/native/captions`.
// [PROTOCOL]: Update this header on change, then check ../../../../../GEMINI.md

use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use std::time::{Duration, Instant};

use iptv_net::{NetClient, NetConfig};
use iptv_providers::{HttpRequest, Method};

use crate::host::{AiModelConfig, ModelSlot, ProviderProfile};

fn llm_mode_for_provider(provider: &str) -> &'static str {
    match provider {
        "google" | "bilibili" => "free",
        "ollama" | "lmstudio" | "omlx" | "llamacpp" | "magpie_local" | "vllm" => "local",
        _ => "cloud",
    }
}

fn default_profiles() -> HashMap<String, ProviderProfile> {
    let mut m = HashMap::new();
    let mut put = |k: &str, ep: &str, model: &str, voice: &str| {
        let models = if model.is_empty() {
            Vec::new()
        } else {
            vec![model.to_owned()]
        };
        m.insert(
            k.to_owned(),
            ProviderProfile {
                endpoint: ep.to_owned(),
                api_key: String::new(),
                model: model.to_owned(),
                models,
                voice: voice.to_owned(),
            },
        );
    };
    // ASR
    put("asr:cohere_q8", "", "cohere-transcribe-2.0-nano-Q8_0.gguf", "");
    put("asr:qwen3_mlx", "", "mlx-community/Qwen3-ASR-0.6B-8bit", "");
    put("asr:whisper_mlx", "", "mlx-community/whisper-large-v3-turbo", "");
    put("asr:openai", "https://api.openai.com/v1", "whisper-1", "");
    put("asr:groq", "https://api.groq.com/openai/v1", "whisper-large-v3-turbo", "");
    put("asr:siliconflow", "https://api.siliconflow.cn/v1", "FunAudioLLM/SenseVoiceSmall", "");
    // LLM (Free / Local / Cloud)
    put("llm:google", "", "google-translate", "");
    put("llm:bilibili", "https://index-translate.bilibili.com/v1", "Index-Translate-35B-A3B", "");
    put("llm:ollama", "http://127.0.0.1:11434/v1", "qwen4:35b", "");
    put("llm:lmstudio", "http://127.0.0.1:1234/v1", "qwen4-35b", "");
    put("llm:omlx", "http://127.0.0.1:8000/v1", "Qwen4-35B-MLX", "");
    put("llm:llamacpp", "http://127.0.0.1:8080/v1", "qwen4-35b", "");
    put("llm:magpie_local", "http://127.0.0.1:3425/v1", "qwen4:35b", "");
    put("llm:vllm", "http://127.0.0.1:8000/v1", "Qwen/Qwen4-35B", "");
    put("llm:deepseek", "https://api.deepseek.com/v1", "deepseek-flash", "");
    put("llm:openai", "https://api.openai.com/v1", "gpt-4o-mini", "");
    put("llm:siliconflow", "https://api.siliconflow.cn/v1", "Qwen/Qwen2.5-7B-Instruct", "");
    put("llm:openrouter", "https://openrouter.ai/api/v1", "openai/gpt-4o-mini", "");
    put("llm:magpie", "https://magpie.qiaomu.ai/v1", "deepseek/deepseek-flash", "");
    // TTS
    put("tts:system", "", "system", "Tingting");
    put("tts:openai", "https://api.openai.com/v1", "tts-1", "alloy");
    put("tts:siliconflow", "https://api.siliconflow.cn/v1", "FunAudioLLM/CosyVoice2-0.5B", "alex");
    put("tts:doubao", "https://openspeech.bytedance.com/api/v1/tts", "volcano_tts", "zh_female_cancan");
    m
}

pub(super) fn load_ai_config(path: Option<&Path>) -> AiModelConfig {
    let mut cfg = AiModelConfig {
        profiles: default_profiles(),
        ..AiModelConfig::default()
    };
    let Some(path) = path else {
        return cfg;
    };
    let Ok(raw) = std::fs::read_to_string(path) else {
        return cfg;
    };
    let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return cfg;
    };
    let Some(obj) = val.as_object() else {
        return cfg;
    };
    let str_of = |keys: &[&str]| -> Option<String> {
        keys.iter()
            .find_map(|k| obj.get(*k).and_then(|v| v.as_str()))
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    };

    if let Some(v) = str_of(&["asrMode"]) {
        cfg.asr_mode = v;
    }
    if let Some(v) = str_of(&["asrProvider"]) {
        cfg.asr_provider = v;
    }
    if let Some(v) = str_of(&["asrEndpoint"]) {
        cfg.asr_endpoint = v;
    }
    if let Some(v) = str_of(&["asrApiKey"]) {
        cfg.asr_api_key = v;
    }
    if let Some(v) = str_of(&["asrModel", "whisperModel"]) {
        cfg.asr_model = v;
    }

    if let Some(v) = str_of(&["llmMode"]) {
        cfg.llm_mode = v;
    }
    if let Some(v) = str_of(&["llmProvider"]) {
        cfg.llm_provider = v;
    }
    if let Some(v) = str_of(&["llmEndpoint", "endpoint", "api_base"]) {
        cfg.llm_endpoint = v;
    }
    if let Some(v) = str_of(&["llmApiKey", "apiKey", "api_key"]) {
        cfg.llm_api_key = v;
        if obj.get("llmMode").is_none() && !cfg.llm_api_key.starts_with("sk-YOUR") {
            cfg.llm_mode = "cloud".to_owned();
            cfg.llm_provider = "deepseek".to_owned();
        }
    }
    if let Some(v) = str_of(&["llmModel", "model"]) {
        cfg.llm_model = v;
    }

    if let Some(v) = str_of(&["ttsMode"]) {
        cfg.tts_mode = v;
    }
    if let Some(v) = str_of(&["ttsProvider"]) {
        cfg.tts_provider = v;
    }
    if let Some(v) = str_of(&["ttsEndpoint"]) {
        cfg.tts_endpoint = v;
    }
    if let Some(v) = str_of(&["ttsApiKey"]) {
        cfg.tts_api_key = v;
    }
    if let Some(v) = str_of(&["ttsModel"]) {
        cfg.tts_model = v;
    }
    if let Some(v) = str_of(&["ttsVoice"]) {
        cfg.tts_voice = v;
    }
    if let Some(v) = obj.get("ttsEnabled").and_then(|v| v.as_bool()) {
        cfg.tts_enabled = v;
    }
    if let Some(v) = str_of(&["targetLang"]) {
        cfg.target_lang = v;
    }

    // Load saved per-provider profiles + multi-model pools if present.
    if let Some(map) = obj.get("profiles").and_then(serde_json::Value::as_object) {
        for (key, item) in map {
            let Some(pobj) = item.as_object() else {
                continue;
            };
            let entry = cfg.profiles.entry(key.clone()).or_default();
            if let Some(s) = pobj.get("endpoint").and_then(serde_json::Value::as_str) {
                entry.endpoint = s.trim().to_owned();
            }
            if let Some(s) = pobj.get("apiKey").and_then(serde_json::Value::as_str) {
                entry.api_key = s.trim().to_owned();
            }
            if let Some(s) = pobj.get("model").and_then(serde_json::Value::as_str) {
                entry.model = s.trim().to_owned();
            }
            if let Some(arr) = pobj.get("models").and_then(serde_json::Value::as_array) {
                let mut list = Vec::new();
                for v in arr {
                    if let Some(m) = v.as_str().map(str::trim).filter(|s| !s.is_empty())
                        && !list.iter().any(|x| x == m)
                    {
                        list.push(m.to_owned());
                    }
                }
                entry.models = list;
            }
            if !entry.model.is_empty() && !entry.models.iter().any(|m| m == &entry.model) {
                entry.models.insert(0, entry.model.clone());
            }
            if let Some(s) = pobj.get("voice").and_then(serde_json::Value::as_str) {
                entry.voice = s.trim().to_owned();
            }
        }
    } else {
        // Legacy migration: seed active provider's profile from top-level fields.
        let asr_key = format!("asr:{}", cfg.asr_provider);
        let asr_p = cfg.profiles.entry(asr_key).or_default();
        if !cfg.asr_endpoint.is_empty() {
            asr_p.endpoint = cfg.asr_endpoint.clone();
        }
        if !cfg.asr_api_key.is_empty() {
            asr_p.api_key = cfg.asr_api_key.clone();
        }
        if !cfg.asr_model.is_empty() {
            asr_p.model = cfg.asr_model.clone();
            if !asr_p.models.iter().any(|m| m == &asr_p.model) {
                asr_p.models.insert(0, asr_p.model.clone());
            }
        }

        let llm_key = format!("llm:{}", cfg.llm_provider);
        let llm_p = cfg.profiles.entry(llm_key).or_default();
        if !cfg.llm_endpoint.is_empty() {
            llm_p.endpoint = cfg.llm_endpoint.clone();
        }
        if !cfg.llm_api_key.is_empty() {
            llm_p.api_key = cfg.llm_api_key.clone();
        }
        if !cfg.llm_model.is_empty() {
            llm_p.model = cfg.llm_model.clone();
            if !llm_p.models.iter().any(|m| m == &llm_p.model) {
                llm_p.models.insert(0, llm_p.model.clone());
            }
        }

        let tts_key = format!("tts:{}", cfg.tts_provider);
        let tts_p = cfg.profiles.entry(tts_key).or_default();
        if !cfg.tts_endpoint.is_empty() {
            tts_p.endpoint = cfg.tts_endpoint.clone();
        }
        if !cfg.tts_api_key.is_empty() {
            tts_p.api_key = cfg.tts_api_key.clone();
        }
        if !cfg.tts_model.is_empty() {
            tts_p.model = cfg.tts_model.clone();
        }
        if !cfg.tts_voice.is_empty() {
            tts_p.voice = cfg.tts_voice.clone();
        }
    }

    // Load per-scene model routing assignments.
    if let Some(routes) = obj.get("sceneRoutes").and_then(serde_json::Value::as_object) {
        for (scene, slot_val) in routes {
            let Some(sobj) = slot_val.as_object() else {
                continue;
            };
            let provider = sobj
                .get("provider")
                .and_then(serde_json::Value::as_str)
                .map(str::trim)
                .unwrap_or("");
            let model = sobj
                .get("model")
                .and_then(serde_json::Value::as_str)
                .map(str::trim)
                .unwrap_or("");
            if !provider.is_empty() {
                cfg.scene_routes.insert(
                    scene.clone(),
                    ModelSlot {
                        provider: provider.to_owned(),
                        model: model.to_owned(),
                    },
                );
            }
        }
    }
    // Keep `live_caption` synced with top-level preferred LLM if absent.
    cfg.scene_routes
        .entry("live_caption".to_owned())
        .or_insert_with(|| ModelSlot {
            provider: cfg.llm_provider.clone(),
            model: cfg.llm_model.clone(),
        });
    cfg
}

pub(super) fn save_ai_config(path: &Path, cfg: &AiModelConfig) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let asr_p = cfg
        .profiles
        .get(&format!("asr:{}", cfg.asr_provider))
        .cloned()
        .unwrap_or_else(|| ProviderProfile {
            endpoint: cfg.asr_endpoint.clone(),
            api_key: cfg.asr_api_key.clone(),
            model: cfg.asr_model.clone(),
            models: Vec::new(),
            voice: String::new(),
        });

    // Resolve `live_caption` scene route as the active runtime LLM translator.
    let live_slot = cfg.scene_routes.get("live_caption");
    let active_llm_provider = live_slot
        .map(|s| s.provider.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or(cfg.llm_provider.as_str());
    let active_llm_mode = llm_mode_for_provider(active_llm_provider);
    let llm_p = cfg
        .profiles
        .get(&format!("llm:{active_llm_provider}"))
        .cloned()
        .unwrap_or_else(|| ProviderProfile {
            endpoint: cfg.llm_endpoint.clone(),
            api_key: cfg.llm_api_key.clone(),
            model: cfg.llm_model.clone(),
            models: Vec::new(),
            voice: String::new(),
        });
    let active_llm_model = live_slot
        .map(|s| s.model.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            if !llm_p.model.is_empty() {
                llm_p.model.as_str()
            } else {
                cfg.llm_model.as_str()
            }
        });

    let tts_p = cfg
        .profiles
        .get(&format!("tts:{}", cfg.tts_provider))
        .cloned()
        .unwrap_or_else(|| ProviderProfile {
            endpoint: cfg.tts_endpoint.clone(),
            api_key: cfg.tts_api_key.clone(),
            model: cfg.tts_model.clone(),
            models: Vec::new(),
            voice: cfg.tts_voice.clone(),
        });

    let effective_api_key = if active_llm_mode == "free" {
        String::new()
    } else {
        llm_p.api_key.clone()
    };
    let effective_asr_model = match (cfg.asr_mode.as_str(), cfg.asr_provider.as_str()) {
        ("local", "cohere_q8") => String::new(),
        ("local", "qwen3_mlx") => "mlx-community/Qwen3-ASR-0.6B-8bit".to_owned(),
        ("local", "whisper_mlx") => "mlx-community/whisper-large-v3-turbo".to_owned(),
        _ => asr_p.model.clone(),
    };

    let mut profiles_json = serde_json::Map::new();
    for (k, p) in &cfg.profiles {
        profiles_json.insert(
            k.clone(),
            serde_json::json!({
                "endpoint": p.endpoint,
                "apiKey": p.api_key,
                "model": p.model,
                "models": p.models,
                "voice": p.voice,
            }),
        );
    }

    let mut routes_json = serde_json::Map::new();
    for (scene, slot) in &cfg.scene_routes {
        routes_json.insert(
            scene.clone(),
            serde_json::json!({
                "provider": slot.provider,
                "model": slot.model,
            }),
        );
    }

    let payload = serde_json::json!({
        "asrMode": cfg.asr_mode,
        "asrProvider": cfg.asr_provider,
        "asrEndpoint": asr_p.endpoint,
        "asrApiKey": asr_p.api_key,
        "asrModel": effective_asr_model,
        "llmMode": active_llm_mode,
        "llmProvider": active_llm_provider,
        "llmEndpoint": llm_p.endpoint,
        "llmApiKey": llm_p.api_key,
        "llmModel": active_llm_model,
        "ttsMode": cfg.tts_mode,
        "ttsProvider": cfg.tts_provider,
        "ttsEndpoint": tts_p.endpoint,
        "ttsApiKey": tts_p.api_key,
        "ttsModel": tts_p.model,
        "ttsVoice": tts_p.voice,
        "ttsEnabled": cfg.tts_enabled,
        "targetLang": cfg.target_lang,
        "profiles": serde_json::Value::Object(profiles_json),
        "sceneRoutes": serde_json::Value::Object(routes_json),
        // Legacy keys kept in sync for `earshot-live.py` fallback compatibility.
        "api_base": llm_p.endpoint,
        "api_key": effective_api_key,
        "model": active_llm_model,
    });
    let pretty = serde_json::to_string_pretty(&payload).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, pretty).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())?;
    Ok(())
}

/// Parses OpenAI/OpenRouter `{"data":[{"id":"..."}]}` and Ollama `{"models":[{"name":"..."}]}` model lists.
pub(super) fn parse_models_response(bytes: &[u8]) -> Result<Vec<String>, String> {
    let val: serde_json::Value =
        serde_json::from_slice(bytes).map_err(|e| format!("Invalid JSON: {e}"))?;
    let mut unique = BTreeSet::new();
    if let Some(arr) = val.get("data").and_then(serde_json::Value::as_array) {
        for item in arr {
            if let Some(id) = item
                .get("id")
                .and_then(serde_json::Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                unique.insert(id.to_owned());
            }
        }
    }
    if unique.is_empty()
        && let Some(arr) = val.get("models").and_then(serde_json::Value::as_array)
    {
        for item in arr {
            if let Some(name) = item
                .get("name")
                .or_else(|| item.get("id"))
                .and_then(serde_json::Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                unique.insert(name.to_owned());
            }
        }
    }
    if unique.is_empty() {
        return Err("No models found in API response".to_owned());
    }
    Ok(unique.into_iter().collect())
}

/// Fetches available model IDs from any OpenAI-compatible `/models` endpoint (OpenRouter, Ollama, LM Studio, DeepSeek, etc.).
pub(super) fn fetch_provider_models(endpoint: &str, api_key: &str) -> Result<Vec<String>, String> {
    let ep = endpoint.trim();
    if ep.is_empty() {
        return Err("Missing API endpoint".to_owned());
    }
    let url = if ep.ends_with("/models") {
        ep.to_owned()
    } else {
        format!("{}/models", ep.trim_end_matches('/'))
    };
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    let mut net_cfg = NetConfig::default();
    net_cfg.connect_timeout = Duration::from_secs(6);
    net_cfg.read_timeout = Duration::from_secs(12);
    net_cfg.request_timeout = Duration::from_secs(15);
    net_cfg.allow_files = false;
    net_cfg.user_agent = "Zap/0.2.4".to_owned();
    let net = NetClient::new(net_cfg).map_err(|e| e.to_string())?;

    let mut req = HttpRequest::get(url).with_header("Accept", "application/json");
    if !api_key.trim().is_empty() {
        req = req.with_header("Authorization", format!("Bearer {}", api_key.trim()));
    }
    req.timeout = Some(Duration::from_secs(14));
    let resp = rt.block_on(net.fetch(req)).map_err(|e| format!("{e}"))?;
    if resp.status < 200 || resp.status >= 300 {
        return Err(format!("HTTP {}", resp.status));
    }
    parse_models_response(&resp.body)
}

/// Tests the given LLM configuration (supports testing any edited provider profile directly).
pub(super) fn run_llm_connection_test(cfg: &AiModelConfig) -> Result<String, String> {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    let mut net_cfg = NetConfig::default();
    net_cfg.connect_timeout = Duration::from_secs(5);
    net_cfg.read_timeout = Duration::from_secs(8);
    net_cfg.request_timeout = Duration::from_secs(10);
    net_cfg.allow_files = false;
    net_cfg.user_agent = "Zap/0.2.4".to_owned();
    let net = NetClient::new(net_cfg).map_err(|e| e.to_string())?;

    let started = Instant::now();
    if cfg.llm_mode == "free" && cfg.llm_provider != "bilibili" {
        let mut req = HttpRequest::get(
            "https://clients5.google.com/translate_a/t?client=dict-chrome-ex&sl=en&tl=zh-CN&q=Hello",
        );
        req.timeout = Some(Duration::from_secs(5));
        let resp = rt.block_on(net.fetch(req)).map_err(|e| format!("{e}"))?;
        if resp.status >= 200 && resp.status < 300 {
            return Ok(format!("{}ms", started.elapsed().as_millis()));
        }
        return Err(format!("HTTP {}", resp.status));
    }

    let endpoint = cfg.llm_endpoint.trim();
    if endpoint.is_empty() {
        return Err("Missing API endpoint".to_owned());
    }
    if cfg.llm_mode == "cloud" && cfg.llm_api_key.trim().is_empty() {
        return Err("Missing API Key".to_owned());
    }
    let url = if endpoint.ends_with("/chat/completions") {
        endpoint.to_owned()
    } else {
        format!("{}/chat/completions", endpoint.trim_end_matches('/'))
    };
    let model = if cfg.llm_model.trim().is_empty() {
        "deepseek-flash"
    } else {
        cfg.llm_model.trim()
    };
    let body = serde_json::json!({
        "model": model,
        "max_tokens": 12,
        "temperature": 0.0,
        "messages": [{"role": "user", "content": "ping"}]
    })
    .to_string();

    let mut req = HttpRequest::get(url).with_header("Content-Type", "application/json");
    if !cfg.llm_api_key.trim().is_empty() {
        req = req.with_header("Authorization", format!("Bearer {}", cfg.llm_api_key.trim()));
    }
    req.method = Method::Post;
    req.body = Some(body.into_bytes());
    req.timeout = Some(Duration::from_secs(8));

    let resp = rt.block_on(net.fetch(req)).map_err(|e| format!("{e}"))?;
    if resp.status >= 200 && resp.status < 300 {
        Ok(format!("{}ms", started.elapsed().as_millis()))
    } else {
        Err(format!("HTTP {}", resp.status))
    }
}

/// Speaks a short preview sample using native OS TTS (macOS `say`) for instant audio feedback.
pub(super) fn preview_tts_sample(cfg: &AiModelConfig) {
    #[cfg(target_os = "macos")]
    {
        let voice = cfg.tts_voice.trim().to_owned();
        let sample =
            if voice.eq_ignore_ascii_case("Samantha") || voice.eq_ignore_ascii_case("Daniel") {
                "Hello, this is Zap live voice preview."
            } else {
                "你好，这是闪电台实时语音朗读试听。"
            };
        let _ = std::thread::Builder::new()
            .name("zap-tts-preview".to_owned())
            .spawn(move || {
                let mut cmd = std::process::Command::new("say");
                if !voice.is_empty() {
                    cmd.arg("-v").arg(&voice);
                }
                let _ = cmd.arg(sample).status();
            });
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = cfg;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_openrouter_and_ollama_model_payloads() {
        let or_json = br#"{"data":[{"id":"openai/gpt-4o-mini"},{"id":"anthropic/claude-3.5-haiku"},{"id":"openai/gpt-4o-mini"}]}"#;
        let models = parse_models_response(or_json).expect("openrouter models");
        assert_eq!(
            models,
            vec!["anthropic/claude-3.5-haiku", "openai/gpt-4o-mini"]
        );

        let ollama_json = br#"{"models":[{"name":"qwen4:35b"},{"name":"gemma4:26b"}]}"#;
        let local = parse_models_response(ollama_json).expect("ollama models");
        assert_eq!(local, vec!["gemma4:26b", "qwen4:35b"]);
    }

    #[test]
    fn saves_and_loads_multi_model_profiles_and_scene_routes() {
        let dir = std::env::temp_dir().join(format!(
            "zap-model-cfg-test-{}",
            std::process::id()
        ));
        let path = dir.join("captions_config.json");
        let mut cfg = load_ai_config(None);
        cfg.profiles.insert(
            "llm:openrouter".to_owned(),
            ProviderProfile {
                endpoint: "https://openrouter.ai/api/v1".to_owned(),
                api_key: "sk-or-test-123456".to_owned(),
                model: "google/gemini-2.5-flash".to_owned(),
                models: vec![
                    "google/gemini-2.5-flash".to_owned(),
                    "anthropic/claude-3.5-haiku".to_owned(),
                ],
                voice: String::new(),
            },
        );
        cfg.scene_routes.insert(
            "live_caption".to_owned(),
            ModelSlot {
                provider: "openrouter".to_owned(),
                model: "google/gemini-2.5-flash".to_owned(),
            },
        );
        cfg.scene_routes.insert(
            "summary".to_owned(),
            ModelSlot {
                provider: "openrouter".to_owned(),
                model: "anthropic/claude-3.5-haiku".to_owned(),
            },
        );
        save_ai_config(&path, &cfg).expect("save config");
        let loaded = load_ai_config(Some(&path));
        assert_eq!(loaded.llm_provider, "openrouter");
        assert_eq!(loaded.llm_model, "google/gemini-2.5-flash");
        assert_eq!(loaded.llm_mode, "cloud");
        assert_eq!(
            loaded.profiles["llm:openrouter"].models,
            vec!["google/gemini-2.5-flash", "anthropic/claude-3.5-haiku"]
        );
        assert_eq!(
            loaded.scene_routes["summary"].model,
            "anthropic/claude-3.5-haiku"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
