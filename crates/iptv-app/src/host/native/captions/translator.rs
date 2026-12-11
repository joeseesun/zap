// [INPUT]: depends on `iptv_import::Fetch`, `iptv_net::{NetClient, NetConfig}`, `iptv_providers::{HttpRequest, Method}`, `serde_json`, `tokio`, and `super::audio_dsp::cjk_ratio`.
// [OUTPUT]: exports `CaptionsConfig` loader and `CaptionTranslator` (OpenAI/DeepSeek LLM + Google Translate fallback with 256-entry LRU cache).
// [POS]: pure-Rust subtitle translation stage under `crates/iptv-app/src/host/native/captions`.
// [PROTOCOL]: Update this header on change, then check ../../../../../GEMINI.md

use std::collections::VecDeque;
use std::path::Path;
use std::time::Duration;

use iptv_net::{NetClient, NetConfig};
use iptv_providers::{HttpRequest, Method};

use super::audio_dsp::cjk_ratio;

const MAX_CACHE: usize = 256;

#[derive(Clone, Debug, Default)]
pub(super) struct CaptionsConfig {
    pub(super) llm_mode: String,
    pub(super) llm_provider: String,
    pub(super) endpoint: String,
    pub(super) api_key: String,
    pub(super) model: String,
    pub(super) asr_mode: String,
    pub(super) asr_provider: String,
    pub(super) asr_endpoint: String,
    pub(super) asr_api_key: String,
    pub(super) asr_model: String,
    pub(super) target_lang: String,
}

impl CaptionsConfig {
    pub(super) fn load(config_path: Option<&Path>) -> Self {
        let mut cfg = Self {
            llm_mode: "free".to_owned(),
            asr_mode: "local".to_owned(),
            asr_provider: "cohere_q8".to_owned(),
            target_lang: "zh".to_owned(),
            ..Self::default()
        };
        if let Some(path) = config_path
            && let Ok(raw) = std::fs::read_to_string(path)
            && let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw)
            && let Some(obj) = val.as_object()
        {
            let read_str = |keys: &[&str]| -> Option<String> {
                keys.iter()
                    .find_map(|k| obj.get(*k).and_then(|v| v.as_str()))
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
            };
            if let Some(v) = read_str(&["llmMode"]) {
                cfg.llm_mode = v;
            }
            if let Some(v) = read_str(&["llmProvider"]) {
                cfg.llm_provider = v;
            }
            if let Some(v) = read_str(&["llmEndpoint", "endpoint", "api_base"]) {
                cfg.endpoint = v;
            }
            if let Some(v) = read_str(&["llmApiKey", "apiKey", "api_key"]) {
                cfg.api_key = v;
                if obj.get("llmMode").is_none() && !cfg.api_key.starts_with("sk-YOUR") {
                    cfg.llm_mode = "cloud".to_owned();
                }
            }
            if let Some(v) = read_str(&["llmModel", "model"]) {
                cfg.model = v;
            }
            if let Some(v) = read_str(&["asrMode"]) {
                cfg.asr_mode = v;
            }
            if let Some(v) = read_str(&["asrProvider"]) {
                cfg.asr_provider = v;
            }
            if let Some(v) = read_str(&["asrEndpoint"]) {
                cfg.asr_endpoint = v;
            }
            if let Some(v) = read_str(&["asrApiKey"]) {
                cfg.asr_api_key = v;
            }
            if let Some(v) = read_str(&["asrModel", "whisperModel"]) {
                cfg.asr_model = v;
            }
            if let Some(v) = read_str(&["targetLang"]) {
                cfg.target_lang = v;
            }
        }
        if let Ok(v) = std::env::var("ZAP_TRANSLATE_URL")
            && !v.trim().is_empty()
        {
            cfg.endpoint = v.trim().to_owned();
        }
        if let Ok(v) = std::env::var("ZAP_TRANSLATE_API_KEY")
            && !v.trim().is_empty()
        {
            cfg.api_key = v.trim().to_owned();
            cfg.llm_mode = "cloud".to_owned();
        } else if cfg.api_key.is_empty()
            && cfg.llm_mode == "cloud"
            && let Ok(v) = std::env::var("OPENAI_API_KEY")
            && !v.trim().is_empty()
        {
            cfg.api_key = v.trim().to_owned();
        }
        if let Ok(v) = std::env::var("ZAP_TRANSLATE_MODEL")
            && !v.trim().is_empty()
        {
            cfg.model = v.trim().to_owned();
        }
        cfg
    }

    pub(super) fn has_llm_api(&self) -> bool {
        if self.llm_mode == "free" {
            return self.llm_provider == "bilibili" && !self.endpoint.is_empty();
        }
        if self.llm_mode == "local" {
            return !self.endpoint.is_empty();
        }
        !self.endpoint.is_empty()
            && !self.api_key.is_empty()
            && !self.api_key.starts_with("sk-YOUR")
    }

    pub(super) fn has_cloud_asr(&self) -> bool {
        self.asr_mode == "cloud"
            && !self.asr_endpoint.is_empty()
            && !self.asr_api_key.is_empty()
    }

    pub(super) fn llm_model_name(&self) -> &str {
        if self.model.is_empty() {
            "deepseek-chat"
        } else {
            &self.model
        }
    }
}

pub(super) struct CaptionTranslator {
    rt: tokio::runtime::Runtime,
    net: NetClient,
    cache: VecDeque<(String, String)>,
}

impl CaptionTranslator {
    pub(super) fn new() -> Result<Self, String> {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| format!("translator runtime init failed: {e}"))?;
        let mut net_cfg = NetConfig::default();
        net_cfg.connect_timeout = Duration::from_secs(4);
        net_cfg.read_timeout = Duration::from_secs(5);
        net_cfg.request_timeout = Duration::from_secs(6);
        net_cfg.allow_files = false;
        net_cfg.user_agent = "Mozilla/5.0".to_owned();
        let net = NetClient::new(net_cfg).map_err(|e| format!("translator net init failed: {e}"))?;
        Ok(Self {
            rt,
            net,
            cache: VecDeque::with_capacity(MAX_CACHE),
        })
    }

    pub(super) fn translate(
        &mut self,
        text: &str,
        prev_context: &str,
        target_lang: &str,
        cfg: &CaptionsConfig,
    ) -> String {
        let clean = text.trim();
        if clean.is_empty() {
            return String::new();
        }
        if target_lang.to_ascii_lowercase().starts_with("zh") && cjk_ratio(clean) >= 0.45 {
            return clean.to_owned();
        }

        let cache_key = format!("{target_lang}:{clean}");
        if let Some(pos) = self.cache.iter().position(|(k, _)| k == &cache_key) {
            let entry = self.cache.remove(pos).unwrap();
            let result = entry.1.clone();
            self.cache.push_back(entry);
            return result;
        }

        let mut translated = self.translate_via_llm(clean, prev_context, target_lang, cfg);
        if translated.is_empty() {
            translated = self.translate_google_fallback(clean, target_lang);
        }

        if !translated.is_empty() {
            if self.cache.len() >= MAX_CACHE {
                self.cache.pop_front();
            }
            self.cache.push_back((cache_key, translated.clone()));
        }
        translated
    }

    fn translate_via_llm(
        &self,
        text: &str,
        prev_context: &str,
        target_lang: &str,
        cfg: &CaptionsConfig,
    ) -> String {
        if !cfg.has_llm_api() {
            return String::new();
        }
        let endpoint = if cfg.endpoint.ends_with("/chat/completions") {
            cfg.endpoint.clone()
        } else {
            format!("{}/chat/completions", cfg.endpoint.trim_end_matches('/'))
        };
        let target_label = if target_lang.to_ascii_lowercase().starts_with("zh") {
            "简体中文"
        } else {
            target_lang
        };
        let user_prompt = if prev_context.is_empty() {
            text.to_owned()
        } else {
            format!("上一句语境：{prev_context}\n当前字幕：{text}")
        };
        let body = serde_json::json!({
            "model": cfg.llm_model_name(),
            "temperature": 0.1,
            "messages": [
                {
                    "role": "system",
                    "content": format!("你是专业影视字幕组译者。请把直播语音精准、简练、自然地译为{target_label}。只输出译文本身，不要解释。")
                },
                {"role": "user", "content": user_prompt}
            ]
        })
        .to_string();

        let mut req = HttpRequest::get(endpoint).with_header("Content-Type", "application/json");
        if !cfg.api_key.trim().is_empty() {
            req = req.with_header("Authorization", format!("Bearer {}", cfg.api_key.trim()));
        }
        req.method = Method::Post;
        req.body = Some(body.into_bytes());
        req.timeout = Some(Duration::from_millis(4500));

        let resp = match self.rt.block_on(self.net.fetch(req)) {
            Ok(r) if r.status >= 200 && r.status < 300 => r,
            _ => return String::new(),
        };
        let Ok(val) = serde_json::from_slice::<serde_json::Value>(&resp.body) else {
            return String::new();
        };
        val.get("choices")
            .and_then(|c| c.get(0))
            .and_then(|c| c.get("message"))
            .and_then(|m| m.get("content"))
            .and_then(|s| s.as_str())
            .map(str::trim)
            .unwrap_or("")
            .to_owned()
    }

    /// Transcribes 16 kHz mono f32 PCM via an OpenAI/Groq-compatible `/audio/transcriptions` API.
    pub(super) fn transcribe_cloud_audio(
        &self,
        pcm_f32: &[f32],
        source_lang: &str,
        cfg: &CaptionsConfig,
    ) -> Result<(String, String), String> {
        let wav = encode_pcm16_wav(pcm_f32, 16_000);
        let endpoint = if cfg.asr_endpoint.ends_with("/audio/transcriptions") {
            cfg.asr_endpoint.clone()
        } else {
            format!(
                "{}/audio/transcriptions",
                cfg.asr_endpoint.trim_end_matches('/')
            )
        };
        let model = if cfg.asr_model.trim().is_empty() {
            "whisper-1"
        } else {
            cfg.asr_model.trim()
        };
        let boundary = "----ZapAudioBoundary7MA4YWxkTrZu0gW";
        let mut body = Vec::with_capacity(wav.len() + 512);
        let push_field = |buf: &mut Vec<u8>, name: &str, value: &str| {
            buf.extend_from_slice(b"--");
            buf.extend_from_slice(boundary.as_bytes());
            buf.extend_from_slice(b"\r\nContent-Disposition: form-data; name=\"");
            buf.extend_from_slice(name.as_bytes());
            buf.extend_from_slice(b"\"\r\n\r\n");
            buf.extend_from_slice(value.as_bytes());
            buf.extend_from_slice(b"\r\n");
        };
        push_field(&mut body, "model", model);
        push_field(&mut body, "response_format", "json");
        let lang_norm = source_lang.trim().to_ascii_lowercase();
        if !lang_norm.is_empty() && lang_norm != "auto" {
            push_field(&mut body, "language", &lang_norm);
        }
        body.extend_from_slice(b"--");
        body.extend_from_slice(boundary.as_bytes());
        body.extend_from_slice(
            b"\r\nContent-Disposition: form-data; name=\"file\"; filename=\"chunk.wav\"\r\nContent-Type: audio/wav\r\n\r\n",
        );
        body.extend_from_slice(&wav);
        body.extend_from_slice(b"\r\n--");
        body.extend_from_slice(boundary.as_bytes());
        body.extend_from_slice(b"--\r\n");

        let mut req = HttpRequest::get(endpoint)
            .with_header(
                "Content-Type",
                format!("multipart/form-data; boundary={boundary}"),
            )
            .with_header("Authorization", format!("Bearer {}", cfg.asr_api_key.trim()));
        req.method = Method::Post;
        req.body = Some(body);
        req.timeout = Some(Duration::from_secs(8));

        let resp = self
            .rt
            .block_on(self.net.fetch(req))
            .map_err(|e| format!("Cloud ASR request failed: {e}"))?;
        if resp.status < 200 || resp.status >= 300 {
            return Err(format!("Cloud ASR HTTP {}", resp.status));
        }
        let val: serde_json::Value =
            serde_json::from_slice(&resp.body).map_err(|e| format!("Invalid ASR JSON: {e}"))?;
        let text = val
            .get("text")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("")
            .trim()
            .to_owned();
        let detected = val
            .get("language")
            .and_then(serde_json::Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(if lang_norm.is_empty() { "auto" } else { &lang_norm })
            .to_owned();
        Ok((text, detected))
    }

    fn translate_google_fallback(&self, text: &str, target_lang: &str) -> String {
        let tl = match target_lang.to_ascii_lowercase().as_str() {
            "zh" | "zh-cn" | "zh-hans" => "zh-CN",
            _ => target_lang,
        };
        let encoded = encode_query_component(text);
        let urls = [
            format!(
                "https://clients5.google.com/translate_a/t?client=dict-chrome-ex&sl=auto&tl={tl}&q={encoded}"
            ),
            format!(
                "https://translate.googleapis.com/translate_a/single?client=gtx&sl=auto&tl={tl}&dt=t&q={encoded}"
            ),
        ];
        for url in urls {
            let mut req = HttpRequest::get(url).with_header("User-Agent", "Mozilla/5.0");
            req.timeout = Some(Duration::from_millis(4500));
            let Ok(resp) = self.rt.block_on(self.net.fetch(req)) else {
                continue;
            };
            if resp.status < 200 || resp.status >= 300 {
                continue;
            }
            let Ok(data) = serde_json::from_slice::<serde_json::Value>(&resp.body) else {
                continue;
            };
            if let Some(arr) = data.as_array()
                && let Some(first) = arr.first()
            {
                if let Some(s) = first.as_str() {
                    let t = s.trim();
                    if !t.is_empty() {
                        return t.to_owned();
                    }
                }
                if let Some(segs) = first.as_array() {
                    let joined: String = segs
                        .iter()
                        .filter_map(|seg| seg.as_array()?.first()?.as_str())
                        .collect();
                    let t = joined.trim();
                    if !t.is_empty() {
                        return t.to_owned();
                    }
                }
            }
        }
        String::new()
    }
}

fn encode_pcm16_wav(samples: &[f32], sample_rate: u32) -> Vec<u8> {
    let data_bytes = (samples.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + data_bytes as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_bytes).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&(sample_rate * 2).to_le_bytes()); // byte rate
    out.extend_from_slice(&2u16.to_le_bytes()); // block align
    out.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes.to_le_bytes());
    for &s in samples {
        let clamped = (s.clamp(-1.0, 1.0) * 32767.0) as i16;
        out.extend_from_slice(&clamped.to_le_bytes());
    }
    out
}

fn encode_query_component(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for byte in input.as_bytes() {
        match *byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*byte as char);
            }
            _ => {
                use std::fmt::Write as _;
                let _ = write!(&mut out, "%{byte:02X}");
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percent_encodes_spaces_and_unicode() {
        assert_eq!(encode_query_component("hello world"), "hello%20world");
        assert_eq!(encode_query_component("你好"), "%E4%BD%A0%E5%A5%BD");
    }
}
