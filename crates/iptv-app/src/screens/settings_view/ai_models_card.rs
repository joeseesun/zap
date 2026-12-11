// [INPUT]: depends on `nsh_core::prelude`, `nsh_base::input`, `crate::host::{AiModelConfig, AsrModelDownloadState, ModelListState, ModelSlot, ModelTestStatus, ProviderProfile}`, `Kit`, `TouchHook`, `super::desktop_cards::toggle_switch`, `crate::kit::fonts::EDITORIAL_SANS`, `crate::kit::i18n::{tr, trf}`, and `crate::theme`.
// [OUTPUT]: exports `ai_models_card` — SubCast-inspired AI model configuration card with decoupled Provider Profiles, live `/models` discovery + multi-model search/add, per-scene LLM routing, and masked API key inputs with Eye/EyeOff toggle.
// [POS]: pointer-first AI model settings panel under `crates/iptv-app/src/screens/settings_view`.
// [PROTOCOL]: Update this header on change, then check ../../../../../GEMINI.md

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use nsh_base::input;
use nsh_core::prelude::*;

use super::WHITE;
use super::desktop_cards::toggle_switch;
use crate::host::{
    AiModelConfig, AsrModelDownloadState, ModelListState, ModelSlot, ModelTestStatus,
    ProviderProfile,
};
use crate::kit::facts::{Kit, TouchHook};
use crate::kit::fonts::EDITORIAL_SANS;
use crate::kit::i18n::{tr, trf};
use crate::theme::{
    BRIGHT_TEXT, GLASS_TOP_ALPHA, RADIO_GREEN, RADIUS_CARD, RADIUS_PILL, RECORDING, RESTING_ALPHA,
    SURFACE_BORDER_ALPHA, TEXT_SECONDARY_ALPHA, ZAP_CYAN,
};
use crate::tint;

#[derive(Clone, Copy, PartialEq, Eq)]
enum ModelTab {
    Asr,
    Llm,
    Tts,
}

#[derive(Clone, Copy)]
struct ProviderSpec {
    id: &'static str,
    mode: &'static str,
    title: &'static str,
    default_endpoint: &'static str,
    default_model: &'static str,
    default_voice: &'static str,
    needs_key: bool,
    needs_endpoint: bool,
}

const ASR_PROVIDERS: [ProviderSpec; 6] = [
    ProviderSpec {
        id: "cohere_q8",
        mode: "local",
        title: "Cohere 2 Nano Q8 (Metal)",
        default_endpoint: "",
        default_model: "cohere-transcribe-2.0-nano-Q8_0.gguf",
        default_voice: "",
        needs_key: false,
        needs_endpoint: false,
    },
    ProviderSpec {
        id: "qwen3_mlx",
        mode: "local",
        title: "Qwen3-ASR 0.6B (MLX)",
        default_endpoint: "",
        default_model: "mlx-community/Qwen3-ASR-0.6B-8bit",
        default_voice: "",
        needs_key: false,
        needs_endpoint: false,
    },
    ProviderSpec {
        id: "whisper_mlx",
        mode: "local",
        title: "Whisper v3 Turbo (MLX)",
        default_endpoint: "",
        default_model: "mlx-community/whisper-large-v3-turbo",
        default_voice: "",
        needs_key: false,
        needs_endpoint: false,
    },
    ProviderSpec {
        id: "openai",
        mode: "cloud",
        title: "OpenAI Whisper",
        default_endpoint: "https://api.openai.com/v1",
        default_model: "whisper-1",
        default_voice: "",
        needs_key: true,
        needs_endpoint: true,
    },
    ProviderSpec {
        id: "groq",
        mode: "cloud",
        title: "Groq Whisper Turbo",
        default_endpoint: "https://api.groq.com/openai/v1",
        default_model: "whisper-large-v3-turbo",
        default_voice: "",
        needs_key: true,
        needs_endpoint: true,
    },
    ProviderSpec {
        id: "siliconflow",
        mode: "cloud",
        title: "SiliconFlow SenseVoice",
        default_endpoint: "https://api.siliconflow.cn/v1",
        default_model: "FunAudioLLM/SenseVoiceSmall",
        default_voice: "",
        needs_key: true,
        needs_endpoint: true,
    },
];

const LLM_PROVIDERS: [ProviderSpec; 13] = [
    ProviderSpec {
        id: "google",
        mode: "free",
        title: "Google Translate",
        default_endpoint: "",
        default_model: "google-translate",
        default_voice: "",
        needs_key: false,
        needs_endpoint: false,
    },
    ProviderSpec {
        id: "bilibili",
        mode: "free",
        title: "Index-Translate-35B-A3B",
        default_endpoint: "https://index-translate.bilibili.com/v1",
        default_model: "Index-Translate-35B-A3B",
        default_voice: "",
        needs_key: false,
        needs_endpoint: false,
    },
    ProviderSpec {
        id: "ollama",
        mode: "local",
        title: "Ollama",
        default_endpoint: "http://127.0.0.1:11434/v1",
        default_model: "qwen4:35b",
        default_voice: "",
        needs_key: false,
        needs_endpoint: true,
    },
    ProviderSpec {
        id: "lmstudio",
        mode: "local",
        title: "LM Studio",
        default_endpoint: "http://127.0.0.1:1234/v1",
        default_model: "qwen4-35b",
        default_voice: "",
        needs_key: false,
        needs_endpoint: true,
    },
    ProviderSpec {
        id: "omlx",
        mode: "local",
        title: "oMLX / MLX-LM",
        default_endpoint: "http://127.0.0.1:8000/v1",
        default_model: "Qwen4-35B-MLX",
        default_voice: "",
        needs_key: false,
        needs_endpoint: true,
    },
    ProviderSpec {
        id: "llamacpp",
        mode: "local",
        title: "llama.cpp",
        default_endpoint: "http://127.0.0.1:8080/v1",
        default_model: "qwen4-35b",
        default_voice: "",
        needs_key: false,
        needs_endpoint: true,
    },
    ProviderSpec {
        id: "magpie_local",
        mode: "local",
        title: "Magpie Local",
        default_endpoint: "http://127.0.0.1:3425/v1",
        default_model: "qwen4:35b",
        default_voice: "",
        needs_key: false,
        needs_endpoint: true,
    },
    ProviderSpec {
        id: "vllm",
        mode: "local",
        title: "vLLM",
        default_endpoint: "http://127.0.0.1:8000/v1",
        default_model: "Qwen/Qwen4-35B",
        default_voice: "",
        needs_key: false,
        needs_endpoint: true,
    },
    ProviderSpec {
        id: "deepseek",
        mode: "cloud",
        title: "DeepSeek",
        default_endpoint: "https://api.deepseek.com/v1",
        default_model: "deepseek-flash",
        default_voice: "",
        needs_key: true,
        needs_endpoint: true,
    },
    ProviderSpec {
        id: "openai",
        mode: "cloud",
        title: "OpenAI",
        default_endpoint: "https://api.openai.com/v1",
        default_model: "gpt-4o-mini",
        default_voice: "",
        needs_key: true,
        needs_endpoint: true,
    },
    ProviderSpec {
        id: "siliconflow",
        mode: "cloud",
        title: "SiliconFlow",
        default_endpoint: "https://api.siliconflow.cn/v1",
        default_model: "Qwen/Qwen2.5-7B-Instruct",
        default_voice: "",
        needs_key: true,
        needs_endpoint: true,
    },
    ProviderSpec {
        id: "openrouter",
        mode: "cloud",
        title: "OpenRouter",
        default_endpoint: "https://openrouter.ai/api/v1",
        default_model: "openai/gpt-4o-mini",
        default_voice: "",
        needs_key: true,
        needs_endpoint: true,
    },
    ProviderSpec {
        id: "magpie",
        mode: "cloud",
        title: "Magpie",
        default_endpoint: "https://magpie.qiaomu.ai/v1",
        default_model: "deepseek/deepseek-flash",
        default_voice: "",
        needs_key: true,
        needs_endpoint: true,
    },
];

const TTS_PROVIDERS: [ProviderSpec; 4] = [
    ProviderSpec {
        id: "system",
        mode: "local",
        title: "macOS System TTS",
        default_endpoint: "",
        default_model: "system",
        default_voice: "Tingting",
        needs_key: false,
        needs_endpoint: false,
    },
    ProviderSpec {
        id: "openai",
        mode: "cloud",
        title: "OpenAI TTS",
        default_endpoint: "https://api.openai.com/v1",
        default_model: "tts-1",
        default_voice: "alloy",
        needs_key: true,
        needs_endpoint: true,
    },
    ProviderSpec {
        id: "siliconflow",
        mode: "cloud",
        title: "SiliconFlow CosyVoice2",
        default_endpoint: "https://api.siliconflow.cn/v1",
        default_model: "FunAudioLLM/CosyVoice2-0.5B",
        default_voice: "alex",
        needs_key: true,
        needs_endpoint: true,
    },
    ProviderSpec {
        id: "doubao",
        mode: "cloud",
        title: "Volcengine Doubao",
        default_endpoint: "https://openspeech.bytedance.com/api/v1/tts",
        default_model: "volcano_tts",
        default_voice: "zh_female_cancan",
        needs_key: true,
        needs_endpoint: true,
    },
];

fn spec_for(prefix: &str, id: &str) -> ProviderSpec {
    let list: &[ProviderSpec] = match prefix {
        "asr" => &ASR_PROVIDERS,
        "tts" => &TTS_PROVIDERS,
        _ => &LLM_PROVIDERS,
    };
    list.iter()
        .copied()
        .find(|p| p.id == id)
        .unwrap_or(list[0])
}

fn eye_icon_svg(revealed: bool) -> nsh_core::element::ImageSrc {
    if revealed {
        nsh_core::element::ImageSrc::svg_markup(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#EAEAEF" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M9.88 9.88a3 3 0 1 0 4.24 4.24"/><path d="M10.73 5.08A10.43 10.43 0 0 1 12 5c7 0 10 7 10 7a13.16 13.16 0 0 1-1.67 2.68"/><path d="M6.61 6.61A13.526 13.526 0 0 0 2 12s3 7 10 7a9.74 9.74 0 0 0 5.39-1.61"/><line x1="2" x2="22" y1="2" y2="22"/></svg>"##,
        )
    } else {
        nsh_core::element::ImageSrc::svg_markup(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#A1A1AA" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M2 12s3-7 10-7 10 7 10 7-3 7-10 7-10-7-10-7Z"/><circle cx="12" cy="12" r="3"/></svg>"##,
        )
    }
}

fn mask_secret(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let chars: Vec<char> = trimmed.chars().collect();
    if chars.len() <= 8 {
        return "•".repeat(chars.len().max(6));
    }
    let prefix: String = chars[..3].iter().collect();
    let suffix: String = chars[chars.len() - 4..].iter().collect();
    format!("{prefix}••••••••{suffix}")
}

const LLM_SCENES: [&str; 3] = ["live_caption", "epg_translate", "summary"];

fn scene_title(scene_id: &str) -> &'static str {
    match scene_id {
        "live_caption" => tr("Live captions"),
        "epg_translate" => tr("EPG & metadata"),
        _ => tr("Summary"),
    }
}

fn read_profile(cfg: &AiModelConfig, prefix: &str, provider_id: &str) -> ProviderProfile {
    let spec = spec_for(prefix, provider_id);
    cfg.profiles
        .get(&format!("{prefix}:{provider_id}"))
        .cloned()
        .unwrap_or_else(|| ProviderProfile {
            endpoint: spec.default_endpoint.to_owned(),
            api_key: String::new(),
            model: spec.default_model.to_owned(),
            models: if spec.default_model.is_empty() {
                Vec::new()
            } else {
                vec![spec.default_model.to_owned()]
            },
            voice: spec.default_voice.to_owned(),
        })
}

fn edit_profile(
    cfg: Signal<AiModelConfig>,
    save_note: Signal<Option<Result<(), String>>>,
    prefix: &'static str,
    provider_id: &'static str,
    mutate: impl FnOnce(&mut ProviderProfile),
) {
    let mut next = cfg.get_untracked();
    let key = format!("{prefix}:{provider_id}");
    let spec = spec_for(prefix, provider_id);
    let entry = next.profiles.entry(key).or_insert_with(|| ProviderProfile {
        endpoint: spec.default_endpoint.to_owned(),
        api_key: String::new(),
        model: spec.default_model.to_owned(),
        models: if spec.default_model.is_empty() {
            Vec::new()
        } else {
            vec![spec.default_model.to_owned()]
        },
        voice: spec.default_voice.to_owned(),
    });
    mutate(entry);
    cfg.set(next);
    save_note.set(None);
}

fn add_model_to_profile(
    cfg: Signal<AiModelConfig>,
    save_note: Signal<Option<Result<(), String>>>,
    provider_id: &'static str,
    model_id: &str,
) {
    let trimmed = model_id.trim();
    if trimmed.is_empty() {
        return;
    }
    edit_profile(cfg, save_note, "llm", provider_id, |p| {
        if !p.models.iter().any(|m| m == trimmed) {
            p.models.push(trimmed.to_owned());
        }
        p.model = trimmed.to_owned();
    });
    let res = crate::host::save_ai_model_config(cfg.get_untracked());
    save_note.set(Some(res));
}

fn remove_model_from_profile(
    cfg: Signal<AiModelConfig>,
    save_note: Signal<Option<Result<(), String>>>,
    provider_id: &'static str,
    model_id: &str,
) {
    edit_profile(cfg, save_note, "llm", provider_id, |p| {
        p.models.retain(|m| m != model_id);
        if p.model == model_id {
            p.model = p.models.first().cloned().unwrap_or_default();
        }
    });
    let res = crate::host::save_ai_model_config(cfg.get_untracked());
    save_note.set(Some(res));
}

fn scene_slot(cfg: &AiModelConfig, scene_id: &str) -> ModelSlot {
    if let Some(slot) = cfg.scene_routes.get(scene_id)
        && !slot.provider.is_empty()
    {
        return slot.clone();
    }
    if scene_id != "live_caption"
        && let Some(slot) = cfg.scene_routes.get("live_caption")
        && !slot.provider.is_empty()
    {
        return slot.clone();
    }
    let prof = read_profile(cfg, "llm", &cfg.llm_provider);
    ModelSlot {
        provider: cfg.llm_provider.clone(),
        model: if !cfg.llm_model.is_empty() {
            cfg.llm_model.clone()
        } else {
            prof.model
        },
    }
}

fn assign_scene_model(
    cfg: Signal<AiModelConfig>,
    save_note: Signal<Option<Result<(), String>>>,
    scene_id: &'static str,
    provider_id: &'static str,
    model_id: String,
) {
    let mut next = cfg.get_untracked();
    let spec = spec_for("llm", provider_id);
    let prof = read_profile(&next, "llm", provider_id);
    let chosen_model = if model_id.trim().is_empty() {
        if !prof.model.is_empty() {
            prof.model.clone()
        } else {
            spec.default_model.to_owned()
        }
    } else {
        model_id.trim().to_owned()
    };
    next.scene_routes.insert(
        scene_id.to_owned(),
        ModelSlot {
            provider: provider_id.to_owned(),
            model: chosen_model.clone(),
        },
    );
    if scene_id == "live_caption" {
        next.llm_mode = spec.mode.to_owned();
        next.llm_provider = provider_id.to_owned();
        next.llm_endpoint = prof.endpoint;
        next.llm_api_key = prof.api_key;
        next.llm_model = chosen_model;
    }
    let res = crate::host::save_ai_model_config(next.clone());
    cfg.set(next);
    save_note.set(Some(res));
}

fn saved_llm_candidates(cfg: &AiModelConfig) -> Vec<(&'static str, &'static str, String)> {
    let mut out = Vec::new();
    for sp in LLM_PROVIDERS {
        let prof = read_profile(cfg, "llm", sp.id);
        let assigned = cfg.scene_routes.values().any(|s| s.provider == sp.id);
        let include = sp.mode == "free"
            || sp.mode == "local"
            || !prof.api_key.trim().is_empty()
            || prof.models.len() > 1
            || (prof.models.len() == 1 && prof.models[0] != sp.default_model)
            || assigned;
        if !include {
            continue;
        }
        if prof.models.is_empty() {
            out.push((sp.id, sp.title, sp.default_model.to_owned()));
        } else {
            for m in prof.models {
                if !m.trim().is_empty() {
                    out.push((sp.id, sp.title, m));
                }
            }
        }
    }
    out
}

fn matches_model_query(model_id: &str, query: &str) -> bool {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return true;
    }
    let lower = model_id.to_ascii_lowercase();
    q.split_whitespace().all(|tok| lower.contains(tok))
}

fn set_preferred(
    cfg: Signal<AiModelConfig>,
    save_note: Signal<Option<Result<(), String>>>,
    prefix: &'static str,
    provider_id: &'static str,
) {
    if prefix == "llm" {
        let cur = cfg.get_untracked();
        let prof = read_profile(&cur, "llm", provider_id);
        assign_scene_model(cfg, save_note, "live_caption", provider_id, prof.model);
        return;
    }
    let mut next = cfg.get_untracked();
    let spec = spec_for(prefix, provider_id);
    let prof = read_profile(&next, prefix, provider_id);
    match prefix {
        "asr" => {
            next.asr_mode = spec.mode.to_owned();
            next.asr_provider = provider_id.to_owned();
            next.asr_endpoint = prof.endpoint;
            next.asr_api_key = prof.api_key;
            next.asr_model = prof.model;
        }
        _ => {
            next.tts_mode = spec.mode.to_owned();
            next.tts_provider = provider_id.to_owned();
            next.tts_endpoint = prof.endpoint;
            next.tts_api_key = prof.api_key;
            next.tts_model = prof.model;
            next.tts_voice = prof.voice;
        }
    }
    let res = crate::host::save_ai_model_config(next.clone());
    cfg.set(next);
    save_note.set(Some(res));
}

fn seg_chip(
    touch: TouchHook,
    active: impl Fn() -> bool + Copy + 'static,
    label: impl Fn() -> String + Clone + 'static,
    on_pick: impl Fn() + 'static,
) -> impl IntoElement {
    let aria = label.clone();
    view()
        .role(AccessibilityRole::Button)
        .accessible(true)
        .label(aria)
        .cursor(Cursor::Pointer)
        .px(px(11.0))
        .py(px(5.5))
        .rounded(px(8.0))
        .border(px(1.0))
        .border_color(move || {
            if active() {
                tint(ZAP_CYAN, 0x99)
            } else {
                tint(WHITE, 0)
            }
        })
        .bg(move || {
            if active() {
                tint(ZAP_CYAN, 0x30)
            } else {
                tint(WHITE, 0)
            }
        })
        .hover(|s| s.bg(tint(WHITE, 0x0E)))
        .on_press(move || {
            touch.notify();
            on_pick();
        })
        .child(
            text(label)
                .font_family(EDITORIAL_SANS)
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(px(12.0))
                .text_color(move || {
                    if active() {
                        rgb(BRIGHT_TEXT)
                    } else {
                        tint(WHITE, TEXT_SECONDARY_ALPHA)
                    }
                }),
        )
}

fn provider_chip(
    touch: TouchHook,
    selected: impl Fn() -> bool + Copy + 'static,
    is_preferred: impl Fn() -> bool + Copy + 'static,
    title: &'static str,
    on_pick: impl Fn() + 'static,
) -> impl IntoElement {
    view()
        .role(AccessibilityRole::Button)
        .accessible(true)
        .label(title)
        .cursor(Cursor::Pointer)
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .px(px(10.0))
        .py(px(5.0))
        .rounded(px(RADIUS_PILL))
        .border(px(1.0))
        .border_color(move || {
            if selected() {
                tint(ZAP_CYAN, 0xAA)
            } else if is_preferred() {
                tint(RADIO_GREEN, 0x66)
            } else {
                tint(WHITE, SURFACE_BORDER_ALPHA)
            }
        })
        .bg(move || {
            if selected() {
                tint(ZAP_CYAN, 0x28)
            } else if is_preferred() {
                tint(RADIO_GREEN, 0x16)
            } else {
                tint(WHITE, RESTING_ALPHA)
            }
        })
        .hover(|s| s.border_color(tint(ZAP_CYAN, 0x88)))
        .on_press(move || {
            touch.notify();
            on_pick();
        })
        .child(when(is_preferred, move || {
            view()
                .w(px(6.0))
                .h(px(6.0))
                .rounded(px(3.0))
                .bg(rgb(RADIO_GREEN))
        }))
        .child(
            text(title)
                .font_family(EDITORIAL_SANS)
                .font_weight(FontWeight::MEDIUM)
                .text_size(px(11.5))
                .text_color(move || {
                    if selected() {
                        rgb(BRIGHT_TEXT)
                    } else {
                        tint(WHITE, TEXT_SECONDARY_ALPHA)
                    }
                }),
        )
}

fn preset_pill(
    touch: TouchHook,
    active: impl Fn() -> bool + Copy + 'static,
    title: &'static str,
    on_pick: impl Fn() + 'static,
) -> impl IntoElement {
    view()
        .role(AccessibilityRole::Button)
        .accessible(true)
        .label(title)
        .cursor(Cursor::Pointer)
        .px(px(9.0))
        .py(px(4.0))
        .rounded(px(RADIUS_PILL))
        .border(px(1.0))
        .border_color(move || {
            if active() {
                tint(ZAP_CYAN, 0x99)
            } else {
                tint(WHITE, SURFACE_BORDER_ALPHA)
            }
        })
        .bg(move || {
            if active() {
                tint(ZAP_CYAN, 0x24)
            } else {
                tint(WHITE, RESTING_ALPHA)
            }
        })
        .hover(|s| s.border_color(tint(ZAP_CYAN, 0x88)))
        .on_press(move || {
            touch.notify();
            on_pick();
        })
        .child(
            text(title)
                .font_family(EDITORIAL_SANS)
                .font_weight(FontWeight::MEDIUM)
                .text_size(px(11.0))
                .text_color(move || {
                    if active() {
                        rgb(BRIGHT_TEXT)
                    } else {
                        tint(WHITE, TEXT_SECONDARY_ALPHA)
                    }
                }),
        )
}

fn form_field(
    label: fn() -> &'static str,
    placeholder: &'static str,
    value: impl Fn() -> String + Copy + 'static,
    on_change: impl Fn(String) + 'static,
) -> impl IntoElement {
    let editing = signal(false);
    view()
        .gap(px(5.0))
        .child(
            text(label)
                .font_family(EDITORIAL_SANS)
                .font_weight(FontWeight::MEDIUM)
                .text_size(px(11.5))
                .text_color(tint(WHITE, TEXT_SECONDARY_ALPHA)),
        )
        .child(
            view()
                .h(px(34.0))
                .px(px(10.0))
                .rounded(px(8.0))
                .border(px(1.0))
                .border_color(move || {
                    if editing.get() {
                        tint(ZAP_CYAN, 0xBB)
                    } else {
                        tint(WHITE, SURFACE_BORDER_ALPHA)
                    }
                })
                .bg(tint(WHITE, 0x06))
                .child(
                    input()
                        .flex_1()
                        .min_w(px(0.0))
                        .h_full()
                        .font_family(EDITORIAL_SANS)
                        .text_size(px(12.5))
                        .text_color(rgb(BRIGHT_TEXT))
                        .label(label)
                        .placeholder(placeholder)
                        .value(value)
                        .auto_capitalize(AutoCapitalize::None)
                        .auto_correct(false)
                        .on_focus(move || editing.set(true))
                        .on_blur(move || editing.set(false))
                        .on_change(move |v: &str| on_change(v.to_owned())),
                ),
        )
}

/// Masked API key field: hides secrets as `sk-••••••••1234` by default with a Lucide Eye/EyeOff toggle.
fn secret_field(
    touch: TouchHook,
    label: fn() -> &'static str,
    value: impl Fn() -> String + Copy + 'static,
    on_change: impl Fn(String) + Copy + 'static,
) -> impl IntoElement {
    let revealed = signal(false);
    let editing = signal(false);
    let field_ref = element_ref();
    view()
        .gap(px(5.0))
        .child(
            text(label)
                .font_family(EDITORIAL_SANS)
                .font_weight(FontWeight::MEDIUM)
                .text_size(px(11.5))
                .text_color(tint(WHITE, TEXT_SECONDARY_ALPHA)),
        )
        .child(
            view()
                .h(px(34.0))
                .pl(px(10.0))
                .pr(px(4.0))
                .rounded(px(8.0))
                .border(px(1.0))
                .border_color(move || {
                    if editing.get() {
                        tint(ZAP_CYAN, 0xBB)
                    } else {
                        tint(WHITE, SURFACE_BORDER_ALPHA)
                    }
                })
                .bg(tint(WHITE, 0x06))
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .child(
                    when(
                        move || revealed.get() || editing.get() || value().trim().is_empty(),
                        move || {
                            input()
                                .element_ref(&field_ref)
                                .flex_1()
                                .min_w(px(0.0))
                                .h_full()
                                .font_family(EDITORIAL_SANS)
                                .text_size(px(12.5))
                                .text_color(rgb(BRIGHT_TEXT))
                                .label(label)
                                .placeholder("sk-...")
                                .value(value)
                                .auto_capitalize(AutoCapitalize::None)
                                .auto_correct(false)
                                .on_focus(move || editing.set(true))
                                .on_blur(move || {
                                    editing.set(false);
                                    revealed.set(false);
                                })
                                .on_change(move |v: &str| on_change(v.to_owned()))
                        },
                    )
                    .otherwise(move || {
                        view()
                            .role(AccessibilityRole::Button)
                            .accessible(true)
                            .label(label)
                            .cursor(Cursor::Pointer)
                            .flex_1()
                            .h_full()
                            .justify_center()
                            .on_press(move || {
                                touch.notify();
                                editing.set(true);
                            })
                            .child(
                                text(move || mask_secret(&value()))
                                    .number_of_lines(1)
                                    .font_family(EDITORIAL_SANS)
                                    .text_size(px(12.5))
                                    .text_color(rgb(BRIGHT_TEXT)),
                            )
                    }),
                )
                .child(
                    view()
                        .role(AccessibilityRole::Button)
                        .accessible(true)
                        .label(move || {
                            if revealed.get() {
                                tr("Hide key").to_owned()
                            } else {
                                tr("Show key").to_owned()
                            }
                        })
                        .cursor(Cursor::Pointer)
                        .w(px(26.0))
                        .h(px(26.0))
                        .rounded(px(6.0))
                        .items_center()
                        .justify_center()
                        .hover(|s| s.bg(tint(WHITE, 0x10)))
                        .on_press(move || {
                            touch.notify();
                            revealed.set(!revealed.get_untracked());
                        })
                        .child(
                            image(move || eye_icon_svg(revealed.get()))
                                .w(px(14.0))
                                .h(px(14.0)),
                        ),
                ),
        )
}

/// Unified SubCast-style AI Model card with decoupled Provider Profiles & Active Preferred selections.
pub(super) fn ai_models_card(kit: Kit, touch: TouchHook) -> impl IntoElement {
    let initial = crate::host::load_ai_model_config();
    let initial_asr: &'static str = spec_for("asr", &initial.asr_provider).id;
    let initial_llm: &'static str = spec_for("llm", &initial.llm_provider).id;
    let initial_tts: &'static str = spec_for("tts", &initial.tts_provider).id;

    let tab = signal(ModelTab::Asr);
    let cfg = signal(initial);
    // Decoupled editing focus: browsing/configuring a provider NEVER overrides the active preferred choice!
    let edit_asr = signal(initial_asr);
    let edit_llm = signal(initial_llm);
    let edit_tts = signal(initial_tts);
    let llm_filter = signal(spec_for("llm", initial_llm).mode);
    let active_scene = signal(Option::<&'static str>::None);
    let model_query = signal(String::new());
    let save_note = signal(Option::<Result<(), String>>::None);
    let tick = signal(0u64);
    let bump = move || tick.set(tick.get_untracked().wrapping_add(1));

    let alive = Rc::new(Cell::new(true));
    let cleanup_alive = Rc::clone(&alive);
    cleanup(move || cleanup_alive.set(false));

    fn poll_async(alive: Rc<Cell<bool>>, tick: Signal<u64>, edit_llm: Signal<&'static str>) {
        let _task = set_timeout(Duration::from_millis(280), move || {
            if !alive.get() {
                return;
            }
            tick.set(tick.get_untracked().wrapping_add(1));
            let snap = crate::host::caption_snapshot();
            let models_loading = matches!(
                crate::host::provider_models_snapshot(edit_llm.get_untracked()),
                ModelListState::Loading
            );
            if matches!(snap.model_download, AsrModelDownloadState::Downloading { .. })
                || matches!(snap.llm_test, ModelTestStatus::Testing)
                || models_loading
            {
                poll_async(alive, tick, edit_llm);
            }
        });
    }

    let snap = move || {
        let _ = tick.get();
        crate::host::caption_snapshot()
    };
    if matches!(
        crate::host::caption_snapshot().model_download,
        AsrModelDownloadState::Downloading { .. }
    ) || matches!(
        crate::host::caption_snapshot().llm_test,
        ModelTestStatus::Testing
    ) {
        poll_async(Rc::clone(&alive), tick, edit_llm);
    }

    let poll_dl = Rc::clone(&alive);
    let poll_test = Rc::clone(&alive);
    let poll_fetch = Rc::clone(&alive);

    fn active_summary_pill(
        role: &'static str,
        summary: impl Fn() -> String + 'static,
    ) -> impl IntoElement {
        view()
            .flex_row()
            .items_center()
            .gap(px(5.0))
            .px(px(9.0))
            .py(px(4.0))
            .rounded(px(RADIUS_PILL))
            .bg(tint(RADIO_GREEN, 0x16))
            .border(px(1.0))
            .border_color(tint(RADIO_GREEN, 0x44))
            .child(
                view()
                    .w(px(6.0))
                    .h(px(6.0))
                    .rounded(px(3.0))
                    .bg(rgb(RADIO_GREEN)),
            )
            .child(
                text(role)
                    .font_family(EDITORIAL_SANS)
                    .font_weight(FontWeight::BOLD)
                    .text_size(px(10.5))
                    .text_color(rgb(RADIO_GREEN)),
            )
            .child(
                text(summary)
                    .font_family(EDITORIAL_SANS)
                    .text_size(px(11.0))
                    .text_color(rgb(BRIGHT_TEXT)),
            )
    }

    view()
        .test_id("settings-ai-models-card")
        .rounded(px(RADIUS_CARD))
        .border(px(1.0))
        .border_color(tint(WHITE, GLASS_TOP_ALPHA))
        .bg(move || rgb(kit.with_theme(|t| t.background.panel)))
        .px(px(18.0))
        .py(px(15.0))
        .gap(px(13.0))
        // Card header
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(10.0))
                .child(
                    text(move || tr("AI Model Settings"))
                        .font_family(EDITORIAL_SANS)
                        .font_weight(FontWeight::BOLD)
                        .text_size(px(14.5))
                        .text_color(rgb(BRIGHT_TEXT)),
                )
                .child(view().flex_1())
                .child(
                    view()
                        .role(AccessibilityRole::Button)
                        .accessible(true)
                        .label(move || tr("Open JSON").to_owned())
                        .cursor(Cursor::Pointer)
                        .px(px(9.0))
                        .py(px(4.5))
                        .rounded(px(8.0))
                        .border(px(1.0))
                        .border_color(tint(WHITE, SURFACE_BORDER_ALPHA))
                        .bg(tint(WHITE, RESTING_ALPHA))
                        .hover(|s| s.border_color(tint(WHITE, 0x48)))
                        .on_press(move || {
                            touch.notify();
                            crate::host::open_caption_config();
                        })
                        .child(
                            text(move || tr("Open JSON"))
                                .font_family(EDITORIAL_SANS)
                                .text_size(px(11.0))
                                .text_color(tint(WHITE, TEXT_SECONDARY_ALPHA)),
                        ),
                ),
        )
        // Active Preferred Models summary strip (decoupled from whichever provider is being edited below)
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(8.0))
                .child(
                    text(move || tr("Preferred"))
                        .font_family(EDITORIAL_SANS)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(11.5))
                        .text_color(tint(WHITE, TEXT_SECONDARY_ALPHA)),
                )
                .child(active_summary_pill("ASR", move || {
                    cfg.with(|c| spec_for("asr", &c.asr_provider).title.to_owned())
                }))
                .child(active_summary_pill("LLM", move || {
                    cfg.with(|c| {
                        let slot = scene_slot(c, "live_caption");
                        let sp = spec_for("llm", &slot.provider);
                        if sp.id == "google" || slot.model.is_empty() {
                            sp.title.to_owned()
                        } else {
                            format!("{} · {}", sp.title, slot.model)
                        }
                    })
                }))
                .child(active_summary_pill("TTS", move || {
                    cfg.with(|c| {
                        let sp = spec_for("tts", &c.tts_provider);
                        let prof = read_profile(c, "tts", sp.id);
                        if prof.voice.is_empty() {
                            sp.title.to_owned()
                        } else {
                            format!("{} · {}", sp.title, prof.voice)
                        }
                    })
                })),
        )
        // Category tabs: ASR / LLM / TTS
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(4.0))
                .p(px(3.0))
                .rounded(px(11.0))
                .border(px(1.0))
                .border_color(tint(WHITE, SURFACE_BORDER_ALPHA))
                .bg(tint(WHITE, RESTING_ALPHA))
                .child(seg_chip(
                    touch,
                    move || tab.get() == ModelTab::Asr,
                    || tr("ASR (Speech-to-Text)").to_owned(),
                    move || tab.set(ModelTab::Asr),
                ))
                .child(seg_chip(
                    touch,
                    move || tab.get() == ModelTab::Llm,
                    || tr("LLM (Translation)").to_owned(),
                    move || tab.set(ModelTab::Llm),
                ))
                .child(seg_chip(
                    touch,
                    move || tab.get() == ModelTab::Tts,
                    || tr("TTS (Voice)").to_owned(),
                    move || tab.set(ModelTab::Tts),
                )),
        )
        // Tab 0: ASR
        .child(when(
            move || tab.get() == ModelTab::Asr,
            move || {
                let poll_dl = Rc::clone(&poll_dl);
                let dl_state = move || snap().model_download;
                let mut chips = view().flex_row().flex_wrap().gap(px(7.0));
                for sp in ASR_PROVIDERS {
                    let id = sp.id;
                    chips = chips.child(provider_chip(
                        touch,
                        move || edit_asr.get() == id,
                        move || cfg.with(|c| c.asr_provider == id),
                        sp.title,
                        move || {
                            edit_asr.set(id);
                            save_note.set(None);
                        },
                    ));
                }
                let is_active_pref = move || cfg.with(|c| c.asr_provider == edit_asr.get());
                view()
                    .gap(px(12.0))
                    .child(chips)
                    // Provider config editor box
                    .child(
                        view()
                            .p(px(14.0))
                            .rounded(px(11.0))
                            .border(px(1.0))
                            .border_color(tint(WHITE, 0x14))
                            .bg(tint(WHITE, 0x04))
                            .gap(px(10.0))
                            .child(
                                view()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(
                                        text(move || spec_for("asr", edit_asr.get()).title)
                                            .font_family(EDITORIAL_SANS)
                                            .font_weight(FontWeight::BOLD)
                                            .text_size(px(13.0))
                                            .text_color(rgb(BRIGHT_TEXT)),
                                    )
                                    .child(view().flex_1())
                                    .child(
                                        when(is_active_pref, move || {
                                            view()
                                                .px(px(10.0))
                                                .py(px(4.0))
                                                .rounded(px(RADIUS_PILL))
                                                .bg(tint(RADIO_GREEN, 0x22))
                                                .border(px(1.0))
                                                .border_color(tint(RADIO_GREEN, 0x66))
                                                .child(
                                                    text(move || {
                                                        format!("✓ {}", tr("Current preferred"))
                                                    })
                                                    .font_family(EDITORIAL_SANS)
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_size(px(11.0))
                                                    .text_color(rgb(RADIO_GREEN)),
                                                )
                                        })
                                        .otherwise(move || {
                                            view()
                                                .role(AccessibilityRole::Button)
                                                .accessible(true)
                                                .label(move || tr("Set as preferred").to_owned())
                                                .cursor(Cursor::Pointer)
                                                .px(px(11.0))
                                                .py(px(4.5))
                                                .rounded(px(8.0))
                                                .border(px(1.0))
                                                .border_color(tint(ZAP_CYAN, 0x88))
                                                .bg(tint(ZAP_CYAN, 0x22))
                                                .hover(|s| s.border_color(tint(ZAP_CYAN, 0xCC)))
                                                .on_press(move || {
                                                    touch.notify();
                                                    set_preferred(
                                                        cfg,
                                                        save_note,
                                                        "asr",
                                                        edit_asr.get_untracked(),
                                                    );
                                                    bump();
                                                })
                                                .child(
                                                    text(move || tr("Set as preferred"))
                                                        .font_family(EDITORIAL_SANS)
                                                        .font_weight(FontWeight::SEMIBOLD)
                                                        .text_size(px(11.0))
                                                        .text_color(rgb(BRIGHT_TEXT)),
                                                )
                                        }),
                                    ),
                            )
                            // Local Cohere 1-click download status
                            .child(when(
                                move || edit_asr.get() == "cohere_q8",
                                move || {
                                    let poll_dl = Rc::clone(&poll_dl);
                                    view()
                                        .test_id("settings-asr-model-row")
                                        .flex_row()
                                        .flex_wrap()
                                        .items_center()
                                        .gap(px(10.0))
                                        .child(
                                            text(move || tr("Local ASR model"))
                                                .font_family(EDITORIAL_SANS)
                                                .text_size(px(12.0))
                                                .text_color(tint(WHITE, TEXT_SECONDARY_ALPHA)),
                                        )
                                        .child(when(
                                            move || {
                                                matches!(dl_state(), AsrModelDownloadState::Ready)
                                            },
                                            move || {
                                                view()
                                                    .px(px(10.0))
                                                    .py(px(4.0))
                                                    .rounded(px(RADIUS_PILL))
                                                    .bg(tint(RADIO_GREEN, 0x22))
                                                    .border(px(1.0))
                                                    .border_color(tint(RADIO_GREEN, 0x55))
                                                    .child(
                                                        text(move || tr("Model ready"))
                                                            .font_family(EDITORIAL_SANS)
                                                            .font_weight(FontWeight::SEMIBOLD)
                                                            .text_size(px(11.5))
                                                            .text_color(rgb(RADIO_GREEN)),
                                                    )
                                            },
                                        ))
                                        .child(when(
                                            move || {
                                                matches!(
                                                    dl_state(),
                                                    AsrModelDownloadState::NotInstalled
                                                        | AsrModelDownloadState::Failed(_)
                                                )
                                            },
                                            move || {
                                                let poll_alive = Rc::clone(&poll_dl);
                                                view()
                                                    .test_id("settings-asr-download-btn")
                                                    .role(AccessibilityRole::Button)
                                                    .accessible(true)
                                                    .label(move || {
                                                        tr("Download local model (503 MB)")
                                                            .to_owned()
                                                    })
                                                    .cursor(Cursor::Pointer)
                                                    .px(px(12.0))
                                                    .py(px(5.5))
                                                    .rounded(px(8.0))
                                                    .border(px(1.0))
                                                    .border_color(tint(ZAP_CYAN, 0x66))
                                                    .bg(tint(ZAP_CYAN, 0x1E))
                                                    .hover(|s| {
                                                        s.border_color(tint(ZAP_CYAN, 0xAA))
                                                            .bg(tint(ZAP_CYAN, 0x2C))
                                                    })
                                                    .on_press(move || {
                                                        touch.notify();
                                                        crate::host::start_asr_model_download();
                                                        bump();
                                                        poll_async(Rc::clone(&poll_alive), tick, edit_llm);
                                                    })
                                                    .child(
                                                        text(move || match dl_state() {
                                                            AsrModelDownloadState::Failed(_) => {
                                                                tr("Retry download")
                                                            }
                                                            _ => tr(
                                                                "Download local model (503 MB)",
                                                            ),
                                                        })
                                                        .font_family(EDITORIAL_SANS)
                                                        .font_weight(FontWeight::SEMIBOLD)
                                                        .text_size(px(11.5))
                                                        .text_color(rgb(BRIGHT_TEXT)),
                                                    )
                                            },
                                        ))
                                        .child(when(
                                            move || {
                                                matches!(
                                                    dl_state(),
                                                    AsrModelDownloadState::Downloading { .. }
                                                )
                                            },
                                            move || {
                                                view()
                                                    .flex_1()
                                                    .flex_row()
                                                    .items_center()
                                                    .gap(px(10.0))
                                                    .child(
                                                        text(move || match dl_state() {
                                                            AsrModelDownloadState::Downloading {
                                                                downloaded_mb,
                                                                total_mb,
                                                                percent,
                                                            } => trf(
                                                                "Downloading model ({done}/{total} MB · {pct}%)",
                                                                &[
                                                                    (
                                                                        "done",
                                                                        (&downloaded_mb
                                                                            .to_string())
                                                                            .into(),
                                                                    ),
                                                                    (
                                                                        "total",
                                                                        (&total_mb.to_string())
                                                                            .into(),
                                                                    ),
                                                                    (
                                                                        "pct",
                                                                        (&percent.to_string())
                                                                            .into(),
                                                                    ),
                                                                ],
                                                            ),
                                                            _ => String::new(),
                                                        })
                                                        .font_family(EDITORIAL_SANS)
                                                        .text_size(px(11.5))
                                                        .text_color(rgb(BRIGHT_TEXT)),
                                                    )
                                                    .child(
                                                        view()
                                                            .role(AccessibilityRole::Button)
                                                            .accessible(true)
                                                            .label(move || tr("Cancel").to_owned())
                                                            .cursor(Cursor::Pointer)
                                                            .px(px(10.0))
                                                            .py(px(4.5))
                                                            .rounded(px(8.0))
                                                            .border(px(1.0))
                                                            .border_color(tint(
                                                                WHITE,
                                                                SURFACE_BORDER_ALPHA,
                                                            ))
                                                            .bg(tint(WHITE, RESTING_ALPHA))
                                                            .on_press(move || {
                                                                touch.notify();
                                                                crate::host::cancel_asr_model_download();
                                                                bump();
                                                            })
                                                            .child(
                                                                text(move || tr("Cancel"))
                                                                    .font_family(EDITORIAL_SANS)
                                                                    .text_size(px(11.0))
                                                                    .text_color(tint(
                                                                        WHITE,
                                                                        TEXT_SECONDARY_ALPHA,
                                                                    )),
                                                            ),
                                                    )
                                            },
                                        ))
                                },
                            ))
                            // Cloud ASR fields
                            .child(when(
                                move || spec_for("asr", edit_asr.get()).needs_endpoint,
                                move || {
                                    view()
                                        .gap(px(10.0))
                                        .child(form_field(
                                            || tr("API Endpoint"),
                                            "https://api.openai.com/v1",
                                            move || {
                                                cfg.with(|c| {
                                                    read_profile(c, "asr", edit_asr.get()).endpoint
                                                })
                                            },
                                            move |v| {
                                                edit_profile(
                                                    cfg,
                                                    save_note,
                                                    "asr",
                                                    edit_asr.get_untracked(),
                                                    |p| p.endpoint = v,
                                                )
                                            },
                                        ))
                                        .child(secret_field(
                                            touch,
                                            || tr("API Key"),
                                            move || {
                                                cfg.with(|c| {
                                                    read_profile(c, "asr", edit_asr.get()).api_key
                                                })
                                            },
                                            move |v| {
                                                edit_profile(
                                                    cfg,
                                                    save_note,
                                                    "asr",
                                                    edit_asr.get_untracked(),
                                                    |p| p.api_key = v,
                                                )
                                            },
                                        ))
                                        .child(form_field(
                                            || tr("Model name"),
                                            "whisper-1",
                                            move || {
                                                cfg.with(|c| {
                                                    read_profile(c, "asr", edit_asr.get()).model
                                                })
                                            },
                                            move |v| {
                                                edit_profile(
                                                    cfg,
                                                    save_note,
                                                    "asr",
                                                    edit_asr.get_untracked(),
                                                    |p| p.model = v,
                                                )
                                            },
                                        ))
                                },
                            )),
                    )
            },
        ))
        // Tab 1: LLM (Scene Preferred Routing + Multi-Model Provider Pool & Live Fetcher)
        .child(when(
            move || tab.get() == ModelTab::Llm,
            move || {
                let poll_test = Rc::clone(&poll_test);
                let poll_fetch = Rc::clone(&poll_fetch);
                let test_state = move || snap().llm_test;
                let fetched_state = move || {
                    let _ = tick.get();
                    crate::host::provider_models_snapshot(edit_llm.get())
                };
                let is_active_pref = move || {
                    cfg.with(|c| scene_slot(c, "live_caption").provider == edit_llm.get())
                };
                view()
                    .gap(px(12.0))
                    // 1) Scene-based preferred routing card (assign any saved model to each scene)
                    .child(
                        view()
                            .p(px(12.0))
                            .rounded(px(11.0))
                            .border(px(1.0))
                            .border_color(tint(WHITE, 0x16))
                            .bg(tint(WHITE, 0x05))
                            .gap(px(9.0))
                            .child(
                                text(move || tr("Scene routing"))
                                    .font_family(EDITORIAL_SANS)
                                    .font_weight(FontWeight::BOLD)
                                    .text_size(px(12.0))
                                    .text_color(rgb(BRIGHT_TEXT)),
                            )
                            .child({
                                let mut row = view().flex_row().flex_wrap().gap(px(8.0));
                                for scene_id in LLM_SCENES {
                                    row = row.child(
                                        view()
                                            .role(AccessibilityRole::Button)
                                            .accessible(true)
                                            .label(move || scene_title(scene_id).to_owned())
                                            .cursor(Cursor::Pointer)
                                            .flex_1()
                                            .min_w(px(160.0))
                                            .px(px(10.0))
                                            .py(px(8.0))
                                            .rounded(px(9.0))
                                            .border(px(1.0))
                                            .border_color(move || {
                                                if active_scene.get() == Some(scene_id) {
                                                    tint(ZAP_CYAN, 0xBB)
                                                } else {
                                                    tint(WHITE, SURFACE_BORDER_ALPHA)
                                                }
                                            })
                                            .bg(move || {
                                                if active_scene.get() == Some(scene_id) {
                                                    tint(ZAP_CYAN, 0x20)
                                                } else {
                                                    tint(WHITE, RESTING_ALPHA)
                                                }
                                            })
                                            .hover(|s| s.border_color(tint(ZAP_CYAN, 0x88)))
                                            .gap(px(3.0))
                                            .on_press(move || {
                                                touch.notify();
                                                if active_scene.get_untracked() == Some(scene_id) {
                                                    active_scene.set(None);
                                                } else {
                                                    active_scene.set(Some(scene_id));
                                                }
                                            })
                                            .child(
                                                text(move || scene_title(scene_id))
                                                    .font_family(EDITORIAL_SANS)
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_size(px(11.0))
                                                    .text_color(tint(WHITE, TEXT_SECONDARY_ALPHA)),
                                            )
                                            .child(
                                                text(move || {
                                                    cfg.with(|c| {
                                                        let sl = scene_slot(c, scene_id);
                                                        let sp = spec_for("llm", &sl.provider);
                                                        if sp.id == "google" || sl.model.is_empty()
                                                        {
                                                            sp.title.to_owned()
                                                        } else {
                                                            format!("{} · {}", sp.title, sl.model)
                                                        }
                                                    })
                                                })
                                                .number_of_lines(1)
                                                .font_family(EDITORIAL_SANS)
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_size(px(11.5))
                                                .text_color(rgb(BRIGHT_TEXT)),
                                            ),
                                    );
                                }
                                row
                            })
                            .child(dynamic(move || {
                                let Some(scene_id) = active_scene.get() else {
                                    return view();
                                };
                                let (cur_slot, candidates) = cfg.with(|c| {
                                    (scene_slot(c, scene_id), saved_llm_candidates(c))
                                });
                                let mut list = view().flex_row().flex_wrap().gap(px(6.0));
                                for (pid, ptitle, model_id) in candidates {
                                    let is_cur =
                                        cur_slot.provider == pid && cur_slot.model == model_id;
                                    let label = if pid == "google" {
                                        ptitle.to_owned()
                                    } else {
                                        format!("{ptitle} · {model_id}")
                                    };
                                    let pick_model = model_id.clone();
                                    list = list.child(
                                        view()
                                            .role(AccessibilityRole::Button)
                                            .accessible(true)
                                            .label(label.clone())
                                            .cursor(Cursor::Pointer)
                                            .flex_row()
                                            .items_center()
                                            .gap(px(5.0))
                                            .px(px(9.0))
                                            .py(px(4.5))
                                            .rounded(px(RADIUS_PILL))
                                            .border(px(1.0))
                                            .border_color(if is_cur {
                                                tint(RADIO_GREEN, 0x88)
                                            } else {
                                                tint(WHITE, SURFACE_BORDER_ALPHA)
                                            })
                                            .bg(if is_cur {
                                                tint(RADIO_GREEN, 0x22)
                                            } else {
                                                tint(WHITE, RESTING_ALPHA)
                                            })
                                            .hover(|s| s.border_color(tint(ZAP_CYAN, 0x99)))
                                            .on_press(move || {
                                                touch.notify();
                                                assign_scene_model(
                                                    cfg,
                                                    save_note,
                                                    scene_id,
                                                    pid,
                                                    pick_model.clone(),
                                                );
                                                bump();
                                            })
                                            .child(when(
                                                move || is_cur,
                                                move || {
                                                    view()
                                                        .w(px(6.0))
                                                        .h(px(6.0))
                                                        .rounded(px(3.0))
                                                        .bg(rgb(RADIO_GREEN))
                                                },
                                            ))
                                            .child(
                                                text(label)
                                                    .font_family(EDITORIAL_SANS)
                                                    .text_size(px(11.0))
                                                    .text_color(if is_cur {
                                                        rgb(BRIGHT_TEXT)
                                                    } else {
                                                        tint(WHITE, TEXT_SECONDARY_ALPHA)
                                                    }),
                                            ),
                                    );
                                }
                                view()
                                    .pt(px(4.0))
                                    .gap(px(7.0))
                                    .child(
                                        text(move || {
                                            trf(
                                                "Assign a saved model for {scene}",
                                                &[("scene", scene_title(scene_id).into())],
                                            )
                                        })
                                        .font_family(EDITORIAL_SANS)
                                        .text_size(px(11.0))
                                        .text_color(tint(WHITE, TEXT_SECONDARY_ALPHA)),
                                    )
                                    .child(list)
                            })),
                    )
                    // 2) Provider browser: Free / Local / Cloud (browsing only — never changes scene routes!)
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .gap(px(4.0))
                            .p(px(2.5))
                            .rounded(px(9.5))
                            .border(px(1.0))
                            .border_color(tint(WHITE, SURFACE_BORDER_ALPHA))
                            .bg(tint(WHITE, RESTING_ALPHA))
                            .child(seg_chip(
                                touch,
                                move || llm_filter.get() == "free",
                                || tr("Free").to_owned(),
                                move || {
                                    llm_filter.set("free");
                                    model_query.set(String::new());
                                    if spec_for("llm", edit_llm.get_untracked()).mode != "free" {
                                        edit_llm.set("google");
                                    }
                                },
                            ))
                            .child(seg_chip(
                                touch,
                                move || llm_filter.get() == "local",
                                || tr("Local").to_owned(),
                                move || {
                                    llm_filter.set("local");
                                    model_query.set(String::new());
                                    if spec_for("llm", edit_llm.get_untracked()).mode != "local" {
                                        edit_llm.set("ollama");
                                    }
                                },
                            ))
                            .child(seg_chip(
                                touch,
                                move || llm_filter.get() == "cloud",
                                || tr("Cloud").to_owned(),
                                move || {
                                    llm_filter.set("cloud");
                                    model_query.set(String::new());
                                    if spec_for("llm", edit_llm.get_untracked()).mode != "cloud" {
                                        edit_llm.set("openrouter");
                                    }
                                },
                            )),
                    )
                    // Provider chips in selected mode
                    .child(dynamic(move || {
                        let group = llm_filter.get();
                        let mut chips = view().flex_row().flex_wrap().gap(px(7.0));
                        for sp in LLM_PROVIDERS.into_iter().filter(|p| p.mode == group) {
                            let id = sp.id;
                            chips = chips.child(provider_chip(
                                touch,
                                move || edit_llm.get() == id,
                                move || {
                                    cfg.with(|c| scene_slot(c, "live_caption").provider == id)
                                },
                                sp.title,
                                move || {
                                    edit_llm.set(id);
                                    model_query.set(String::new());
                                    save_note.set(None);
                                },
                            ));
                        }
                        chips
                    }))
                    // Provider profile & multi-model editor box
                    .child(
                        view()
                            .p(px(14.0))
                            .rounded(px(11.0))
                            .border(px(1.0))
                            .border_color(tint(WHITE, 0x14))
                            .bg(tint(WHITE, 0x04))
                            .gap(px(10.0))
                            .child(
                                view()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(
                                        text(move || spec_for("llm", edit_llm.get()).title)
                                            .font_family(EDITORIAL_SANS)
                                            .font_weight(FontWeight::BOLD)
                                            .text_size(px(13.0))
                                            .text_color(rgb(BRIGHT_TEXT)),
                                    )
                                    .child(view().flex_1())
                                    .child(
                                        when(is_active_pref, move || {
                                            view()
                                                .px(px(10.0))
                                                .py(px(4.0))
                                                .rounded(px(RADIUS_PILL))
                                                .bg(tint(RADIO_GREEN, 0x22))
                                                .border(px(1.0))
                                                .border_color(tint(RADIO_GREEN, 0x66))
                                                .child(
                                                    text(move || {
                                                        format!("✓ {}", tr("Current preferred"))
                                                    })
                                                    .font_family(EDITORIAL_SANS)
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_size(px(11.0))
                                                    .text_color(rgb(RADIO_GREEN)),
                                                )
                                        })
                                        .otherwise(move || {
                                            view()
                                                .role(AccessibilityRole::Button)
                                                .accessible(true)
                                                .label(move || tr("Set as preferred").to_owned())
                                                .cursor(Cursor::Pointer)
                                                .px(px(11.0))
                                                .py(px(4.5))
                                                .rounded(px(8.0))
                                                .border(px(1.0))
                                                .border_color(tint(ZAP_CYAN, 0x88))
                                                .bg(tint(ZAP_CYAN, 0x22))
                                                .hover(|s| s.border_color(tint(ZAP_CYAN, 0xCC)))
                                                .on_press(move || {
                                                    touch.notify();
                                                    set_preferred(
                                                        cfg,
                                                        save_note,
                                                        "llm",
                                                        edit_llm.get_untracked(),
                                                    );
                                                    bump();
                                                })
                                                .child(
                                                    text(move || tr("Set as preferred"))
                                                        .font_family(EDITORIAL_SANS)
                                                        .font_weight(FontWeight::SEMIBOLD)
                                                        .text_size(px(11.0))
                                                        .text_color(rgb(BRIGHT_TEXT)),
                                                )
                                        }),
                                    ),
                            )
                            // Local model quick chips (Qwen4 35B, Qwen3.5 35B-A3B, Gemma4, GPT-OSS)
                            .child(when(
                                move || spec_for("llm", edit_llm.get()).mode == "local",
                                move || {
                                    let presets = [
                                        "qwen4:35b",
                                        "qwen3.5:35b-a3b",
                                        "qwen3.5:9b",
                                        "gemma4:26b",
                                        "gpt-oss:20b",
                                    ];
                                    let mut row = view().flex_row().flex_wrap().gap(px(6.0));
                                    for name in presets {
                                        row = row.child(preset_pill(
                                            touch,
                                            move || {
                                                cfg.with(|c| {
                                                    read_profile(c, "llm", edit_llm.get())
                                                        .models
                                                        .iter()
                                                        .any(|m| m == name)
                                                })
                                            },
                                            name,
                                            move || {
                                                add_model_to_profile(
                                                    cfg,
                                                    save_note,
                                                    edit_llm.get_untracked(),
                                                    name,
                                                );
                                            },
                                        ));
                                    }
                                    row
                                },
                            ))
                            .child(when(
                                move || spec_for("llm", edit_llm.get()).mode == "free",
                                move || {
                                    text(move || {
                                        tr("Free Google Translate fallback is active with zero setup required.")
                                    })
                                    .font_family(EDITORIAL_SANS)
                                    .text_size(px(12.0))
                                    .text_color(tint(WHITE, TEXT_SECONDARY_ALPHA))
                                },
                            ))
                            .child(when(
                                move || spec_for("llm", edit_llm.get()).needs_endpoint,
                                move || {
                                    form_field(
                                        || tr("API Endpoint"),
                                        "https://openrouter.ai/api/v1",
                                        move || {
                                            cfg.with(|c| {
                                                read_profile(c, "llm", edit_llm.get()).endpoint
                                            })
                                        },
                                        move |v| {
                                            edit_profile(
                                                cfg,
                                                save_note,
                                                "llm",
                                                edit_llm.get_untracked(),
                                                |p| p.endpoint = v,
                                            )
                                        },
                                    )
                                },
                            ))
                            .child(when(
                                move || spec_for("llm", edit_llm.get()).needs_key,
                                move || {
                                    secret_field(
                                        touch,
                                        || tr("API Key"),
                                        move || {
                                            cfg.with(|c| {
                                                read_profile(c, "llm", edit_llm.get()).api_key
                                            })
                                        },
                                        move |v| {
                                            edit_profile(
                                                cfg,
                                                save_note,
                                                "llm",
                                                edit_llm.get_untracked(),
                                                |p| p.api_key = v,
                                            )
                                        },
                                    )
                                },
                            ))
                            // Model name input + Add to pool + Fetch remote `/models`
                            .child(when(
                                move || spec_for("llm", edit_llm.get()).needs_endpoint,
                                move || {
                                    let poll_fetch = Rc::clone(&poll_fetch);
                                    view()
                                        .gap(px(8.0))
                                        .child(
                                            view()
                                                .flex_row()
                                                .items_end()
                                                .gap(px(8.0))
                                                .child(
                                                    view().flex_1().min_w(px(0.0)).child(form_field(
                                                        || tr("Model name"),
                                                        "openai/gpt-4o-mini",
                                                        move || {
                                                            cfg.with(|c| {
                                                                read_profile(
                                                                    c,
                                                                    "llm",
                                                                    edit_llm.get(),
                                                                )
                                                                .model
                                                            })
                                                        },
                                                        move |v| {
                                                            edit_profile(
                                                                cfg,
                                                                save_note,
                                                                "llm",
                                                                edit_llm.get_untracked(),
                                                                |p| p.model = v,
                                                            )
                                                        },
                                                    )),
                                                )
                                                .child(
                                                    view()
                                                        .role(AccessibilityRole::Button)
                                                        .accessible(true)
                                                        .label(move || tr("Add").to_owned())
                                                        .cursor(Cursor::Pointer)
                                                        .h(px(34.0))
                                                        .px(px(12.0))
                                                        .rounded(px(8.0))
                                                        .border(px(1.0))
                                                        .border_color(tint(ZAP_CYAN, 0x77))
                                                        .bg(tint(ZAP_CYAN, 0x20))
                                                        .items_center()
                                                        .justify_center()
                                                        .hover(|s| {
                                                            s.border_color(tint(ZAP_CYAN, 0xBB))
                                                        })
                                                        .on_press(move || {
                                                            touch.notify();
                                                            let pid = edit_llm.get_untracked();
                                                            let cur_model = cfg.with(|c| {
                                                                read_profile(c, "llm", pid).model
                                                            });
                                                            add_model_to_profile(
                                                                cfg,
                                                                save_note,
                                                                pid,
                                                                &cur_model,
                                                            );
                                                        })
                                                        .child(
                                                            text(move || {
                                                                format!("+ {}", tr("Add"))
                                                            })
                                                            .font_family(EDITORIAL_SANS)
                                                            .font_weight(FontWeight::SEMIBOLD)
                                                            .text_size(px(12.0))
                                                            .text_color(rgb(BRIGHT_TEXT)),
                                                        ),
                                                )
                                                .child(
                                                    view()
                                                        .test_id("settings-llm-fetch-models-btn")
                                                        .role(AccessibilityRole::Button)
                                                        .accessible(true)
                                                        .label(move || tr("Fetch models").to_owned())
                                                        .cursor(Cursor::Pointer)
                                                        .h(px(34.0))
                                                        .px(px(12.0))
                                                        .rounded(px(8.0))
                                                        .border(px(1.0))
                                                        .border_color(tint(
                                                            WHITE,
                                                            SURFACE_BORDER_ALPHA,
                                                        ))
                                                        .bg(tint(WHITE, RESTING_ALPHA))
                                                        .items_center()
                                                        .justify_center()
                                                        .opacity(move || {
                                                            if matches!(
                                                                fetched_state(),
                                                                ModelListState::Loading
                                                            ) {
                                                                0.55_f32
                                                            } else {
                                                                1.0
                                                            }
                                                        })
                                                        .hover(|s| {
                                                            s.border_color(tint(ZAP_CYAN, 0x99))
                                                        })
                                                        .on_press(move || {
                                                            if matches!(
                                                                fetched_state(),
                                                                ModelListState::Loading
                                                            ) {
                                                                return;
                                                            }
                                                            touch.notify();
                                                            let pid = edit_llm.get_untracked();
                                                            let prof = cfg.with(|c| {
                                                                read_profile(c, "llm", pid)
                                                            });
                                                            crate::host::start_fetch_provider_models(
                                                                pid.to_owned(),
                                                                prof.endpoint,
                                                                prof.api_key,
                                                            );
                                                            bump();
                                                            poll_async(
                                                                Rc::clone(&poll_fetch),
                                                                tick,
                                                                edit_llm,
                                                            );
                                                        })
                                                        .child(
                                                            text(move || {
                                                                if matches!(
                                                                    fetched_state(),
                                                                    ModelListState::Loading
                                                                ) {
                                                                    tr("Fetching models…")
                                                                } else {
                                                                    tr("Fetch models")
                                                                }
                                                            })
                                                            .font_family(EDITORIAL_SANS)
                                                            .font_weight(FontWeight::MEDIUM)
                                                            .text_size(px(12.0))
                                                            .text_color(rgb(BRIGHT_TEXT)),
                                                        ),
                                                ),
                                        )
                                        // Fetch error proximity feedback
                                        .child(when(
                                            move || {
                                                matches!(fetched_state(), ModelListState::Err(_))
                                            },
                                            move || {
                                                text(move || match fetched_state() {
                                                    ModelListState::Err(err) => err,
                                                    _ => String::new(),
                                                })
                                                .font_family(EDITORIAL_SANS)
                                                .text_size(px(11.5))
                                                .text_color(rgb(RECORDING))
                                            },
                                        ))
                                        // Live searchable fetched models browser (e.g. OpenRouter 300+ models)
                                        .child(when(
                                            move || {
                                                matches!(fetched_state(), ModelListState::Loaded(_))
                                            },
                                            move || {
                                                view()
                                                    .p(px(10.0))
                                                    .rounded(px(9.0))
                                                    .border(px(1.0))
                                                    .border_color(tint(ZAP_CYAN, 0x3A))
                                                    .bg(tint(WHITE, 0x05))
                                                    .gap(px(8.0))
                                                    .child(
                                                        view()
                                                            .flex_row()
                                                            .items_center()
                                                            .gap(px(8.0))
                                                            .child(
                                                                view()
                                                                    .flex_1()
                                                                    .h(px(30.0))
                                                                    .px(px(9.0))
                                                                    .rounded(px(7.0))
                                                                    .border(px(1.0))
                                                                    .border_color(tint(
                                                                        WHITE,
                                                                        SURFACE_BORDER_ALPHA,
                                                                    ))
                                                                    .bg(tint(WHITE, 0x06))
                                                                    .child(
                                                                        input()
                                                                            .flex_1()
                                                                            .min_w(px(0.0))
                                                                            .h_full()
                                                                            .font_family(
                                                                                EDITORIAL_SANS,
                                                                            )
                                                                            .text_size(px(12.0))
                                                                            .text_color(rgb(
                                                                                BRIGHT_TEXT,
                                                                            ))
                                                                            .label(move || {
                                                                                tr("Search fetched models…")
                                                                                    .to_owned()
                                                                            })
                                                                            .placeholder(move || {
                                                                                tr("Search fetched models…")
                                                                                    .to_owned()
                                                                            })
                                                                            .value(move || {
                                                                                model_query.get()
                                                                            })
                                                                            .auto_capitalize(
                                                                                AutoCapitalize::None,
                                                                            )
                                                                            .auto_correct(false)
                                                                            .on_change(
                                                                                move |v: &str| {
                                                                                    model_query
                                                                                        .set(
                                                                                            v.to_owned(),
                                                                                        );
                                                                                },
                                                                            ),
                                                                    ),
                                                            )
                                                            .child(
                                                                text(move || {
                                                                    if let ModelListState::Loaded(
                                                                        list,
                                                                    ) = fetched_state()
                                                                    {
                                                                        trf(
                                                                            "{count} models",
                                                                            &[(
                                                                                "count",
                                                                                (&list
                                                                                    .len()
                                                                                    .to_string())
                                                                                    .into(),
                                                                            )],
                                                                        )
                                                                    } else {
                                                                        String::new()
                                                                    }
                                                                })
                                                                .font_family(EDITORIAL_SANS)
                                                                .text_size(px(11.0))
                                                                .text_color(tint(
                                                                    WHITE,
                                                                    TEXT_SECONDARY_ALPHA,
                                                                )),
                                                            ),
                                                    )
                                                    .child(dynamic(move || {
                                                        let ModelListState::Loaded(all) =
                                                            fetched_state()
                                                        else {
                                                            return view();
                                                        };
                                                        let q = model_query.get();
                                                        let pid = edit_llm.get();
                                                        let added_set = cfg.with(|c| {
                                                            read_profile(c, "llm", pid).models
                                                        });
                                                        let mut rows = view().gap(px(4.0));
                                                        for mid in all
                                                            .into_iter()
                                                            .filter(|m| matches_model_query(m, &q))
                                                            .take(60)
                                                        {
                                                            let is_added =
                                                                added_set.iter().any(|x| x == &mid);
                                                            let m_toggle = mid.clone();
                                                            rows = rows.child(
                                                                view()
                                                                    .flex_row()
                                                                    .items_center()
                                                                    .gap(px(8.0))
                                                                    .px(px(8.0))
                                                                    .py(px(5.0))
                                                                    .rounded(px(7.0))
                                                                    .bg(if is_added {
                                                                        tint(RADIO_GREEN, 0x12)
                                                                    } else {
                                                                        tint(WHITE, 0x04)
                                                                    })
                                                                    .hover(|s| {
                                                                        s.bg(tint(WHITE, 0x0C))
                                                                    })
                                                                    .child(
                                                                        text(mid.clone())
                                                                            .flex_1()
                                                                            .min_w(px(0.0))
                                                                            .number_of_lines(1)
                                                                            .font_family(
                                                                                EDITORIAL_SANS,
                                                                            )
                                                                            .text_size(px(11.5))
                                                                            .text_color(rgb(
                                                                                BRIGHT_TEXT,
                                                                            )),
                                                                    )
                                                                    .child(
                                                                        view()
                                                                            .role(
                                                                                AccessibilityRole::Button,
                                                                            )
                                                                            .accessible(true)
                                                                            .label(move || {
                                                                                if is_added {
                                                                                    tr("Added")
                                                                                        .to_owned()
                                                                                } else {
                                                                                    tr("Add")
                                                                                        .to_owned()
                                                                                }
                                                                            })
                                                                            .cursor(Cursor::Pointer)
                                                                            .px(px(9.0))
                                                                            .py(px(3.0))
                                                                            .rounded(px(RADIUS_PILL))
                                                                            .border(px(1.0))
                                                                            .border_color(
                                                                                if is_added {
                                                                                    tint(
                                                                                        RADIO_GREEN,
                                                                                        0x66,
                                                                                    )
                                                                                } else {
                                                                                    tint(
                                                                                        ZAP_CYAN,
                                                                                        0x66,
                                                                                    )
                                                                                },
                                                                            )
                                                                            .bg(if is_added {
                                                                                tint(
                                                                                    RADIO_GREEN,
                                                                                    0x22,
                                                                                )
                                                                            } else {
                                                                                tint(ZAP_CYAN, 0x1C)
                                                                            })
                                                                            .on_press(move || {
                                                                                touch.notify();
                                                                                if is_added {
                                                                                    remove_model_from_profile(
                                                                                        cfg,
                                                                                        save_note,
                                                                                        pid,
                                                                                        &m_toggle,
                                                                                    );
                                                                                } else {
                                                                                    add_model_to_profile(
                                                                                        cfg,
                                                                                        save_note,
                                                                                        pid,
                                                                                        &m_toggle,
                                                                                    );
                                                                                }
                                                                                bump();
                                                                            })
                                                                            .child(
                                                                                text(move || {
                                                                                    if is_added {
                                                                                        format!(
                                                                                            "✓ {}",
                                                                                            tr("Added")
                                                                                        )
                                                                                    } else {
                                                                                        format!(
                                                                                            "+ {}",
                                                                                            tr("Add")
                                                                                        )
                                                                                    }
                                                                                })
                                                                                .font_family(
                                                                                    EDITORIAL_SANS,
                                                                                )
                                                                                .font_weight(
                                                                                    FontWeight::SEMIBOLD,
                                                                                )
                                                                                .text_size(px(10.5))
                                                                                .text_color(
                                                                                    if is_added {
                                                                                        rgb(RADIO_GREEN)
                                                                                    } else {
                                                                                        rgb(BRIGHT_TEXT)
                                                                                    },
                                                                                ),
                                                                            ),
                                                                    ),
                                                            );
                                                        }
                                                        view().child(scroll().max_h(px(196.0)).child(rows))
                                                    }))
                                            },
                                        ))
                                        // Saved multi-model pool for this provider with 1-click scene assignment
                                        .child(dynamic(move || {
                                            let pid = edit_llm.get();
                                            let (models, routes) = cfg.with(|c| {
                                                let prof = read_profile(c, "llm", pid);
                                                (prof.models, c.scene_routes.clone())
                                            });
                                            if models.is_empty() {
                                                return view();
                                            }
                                            let can_remove = models.len() > 1;
                                            let mut list = view().gap(px(5.0)).child(
                                                text(move || tr("Added models"))
                                                    .font_family(EDITORIAL_SANS)
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .text_size(px(11.0))
                                                    .text_color(tint(WHITE, TEXT_SECONDARY_ALPHA)),
                                            );
                                            for mid in models {
                                                let mut row = view()
                                                    .flex_row()
                                                    .flex_wrap()
                                                    .items_center()
                                                    .gap(px(6.0))
                                                    .px(px(9.0))
                                                    .py(px(6.0))
                                                    .rounded(px(8.0))
                                                    .border(px(1.0))
                                                    .border_color(tint(WHITE, 0x12))
                                                    .bg(tint(WHITE, 0x05))
                                                    .child(
                                                        text(mid.clone())
                                                            .flex_1()
                                                            .min_w(px(120.0))
                                                            .number_of_lines(1)
                                                            .font_family(EDITORIAL_SANS)
                                                            .font_weight(FontWeight::MEDIUM)
                                                            .text_size(px(11.5))
                                                            .text_color(rgb(BRIGHT_TEXT)),
                                                    );
                                                for scene_id in LLM_SCENES {
                                                    let assigned = routes
                                                        .get(scene_id)
                                                        .is_some_and(|s| {
                                                            s.provider == pid && s.model == mid
                                                        });
                                                    let m_assign = mid.clone();
                                                    row = row.child(
                                                        view()
                                                            .role(AccessibilityRole::Button)
                                                            .accessible(true)
                                                            .label(move || {
                                                                scene_title(scene_id).to_owned()
                                                            })
                                                            .cursor(Cursor::Pointer)
                                                            .px(px(8.0))
                                                            .py(px(3.0))
                                                            .rounded(px(RADIUS_PILL))
                                                            .border(px(1.0))
                                                            .border_color(if assigned {
                                                                tint(RADIO_GREEN, 0x77)
                                                            } else {
                                                                tint(WHITE, SURFACE_BORDER_ALPHA)
                                                            })
                                                            .bg(if assigned {
                                                                tint(RADIO_GREEN, 0x22)
                                                            } else {
                                                                tint(WHITE, RESTING_ALPHA)
                                                            })
                                                            .hover(|s| {
                                                                s.border_color(tint(ZAP_CYAN, 0x99))
                                                            })
                                                            .on_press(move || {
                                                                touch.notify();
                                                                assign_scene_model(
                                                                    cfg,
                                                                    save_note,
                                                                    scene_id,
                                                                    pid,
                                                                    m_assign.clone(),
                                                                );
                                                                bump();
                                                            })
                                                            .child(
                                                                text(move || {
                                                                    if assigned {
                                                                        format!(
                                                                            "✓ {}",
                                                                            scene_title(scene_id)
                                                                        )
                                                                    } else {
                                                                        scene_title(scene_id)
                                                                            .to_owned()
                                                                    }
                                                                })
                                                                .font_family(EDITORIAL_SANS)
                                                                .font_weight(FontWeight::MEDIUM)
                                                                .text_size(px(10.5))
                                                                .text_color(if assigned {
                                                                    rgb(RADIO_GREEN)
                                                                } else {
                                                                    tint(
                                                                        WHITE,
                                                                        TEXT_SECONDARY_ALPHA,
                                                                    )
                                                                }),
                                                            ),
                                                    );
                                                }
                                                if can_remove {
                                                    let m_rm = mid.clone();
                                                    row = row.child(
                                                        view()
                                                            .role(AccessibilityRole::Button)
                                                            .accessible(true)
                                                            .label(move || tr("Remove").to_owned())
                                                            .cursor(Cursor::Pointer)
                                                            .w(px(22.0))
                                                            .h(px(22.0))
                                                            .rounded(px(6.0))
                                                            .items_center()
                                                            .justify_center()
                                                            .hover(|s| {
                                                                s.bg(tint(RECORDING, 0x28))
                                                            })
                                                            .on_press(move || {
                                                                touch.notify();
                                                                remove_model_from_profile(
                                                                    cfg,
                                                                    save_note,
                                                                    pid,
                                                                    &m_rm,
                                                                );
                                                                bump();
                                                            })
                                                            .child(
                                                                text("×")
                                                                    .font_family(EDITORIAL_SANS)
                                                                    .text_size(px(13.0))
                                                                    .text_color(tint(
                                                                        WHITE,
                                                                        TEXT_SECONDARY_ALPHA,
                                                                    )),
                                                            ),
                                                    );
                                                }
                                                list = list.child(row);
                                            }
                                            list
                                        }))
                                },
                            ))
                            // Proximity connection test button for the edited provider
                            .child(
                                view()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(10.0))
                                    .child(
                                        view()
                                            .test_id("settings-llm-test-btn")
                                            .role(AccessibilityRole::Button)
                                            .accessible(true)
                                            .label(move || tr("Test connection").to_owned())
                                            .cursor(Cursor::Pointer)
                                            .px(px(12.0))
                                            .py(px(6.0))
                                            .rounded(px(8.0))
                                            .border(px(1.0))
                                            .border_color(tint(WHITE, SURFACE_BORDER_ALPHA))
                                            .bg(tint(WHITE, RESTING_ALPHA))
                                            .opacity(move || {
                                                if matches!(test_state(), ModelTestStatus::Testing)
                                                {
                                                    0.55_f32
                                                } else {
                                                    1.0
                                                }
                                            })
                                            .hover(|s| s.border_color(tint(ZAP_CYAN, 0x99)))
                                            .on_press(move || {
                                                if matches!(test_state(), ModelTestStatus::Testing)
                                                {
                                                    return;
                                                }
                                                touch.notify();
                                                let cur = cfg.get_untracked();
                                                let pid = edit_llm.get_untracked();
                                                let sp = spec_for("llm", pid);
                                                let prof = read_profile(&cur, "llm", pid);
                                                let mut probe_cfg = cur;
                                                probe_cfg.llm_mode = sp.mode.to_owned();
                                                probe_cfg.llm_provider = pid.to_owned();
                                                probe_cfg.llm_endpoint = prof.endpoint;
                                                probe_cfg.llm_api_key = prof.api_key;
                                                probe_cfg.llm_model = prof.model;
                                                crate::host::start_llm_connection_test(probe_cfg);
                                                bump();
                                                poll_async(Rc::clone(&poll_test), tick, edit_llm);
                                            })
                                            .child(
                                                text(move || {
                                                    if matches!(
                                                        test_state(),
                                                        ModelTestStatus::Testing
                                                    ) {
                                                        tr("Testing…")
                                                    } else {
                                                        tr("Test connection")
                                                    }
                                                })
                                                .font_family(EDITORIAL_SANS)
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_size(px(12.0))
                                                .text_color(rgb(BRIGHT_TEXT)),
                                            ),
                                    )
                                    .child(when(
                                        move || matches!(test_state(), ModelTestStatus::Ok(_)),
                                        move || {
                                            text(move || match test_state() {
                                                ModelTestStatus::Ok(ms) => {
                                                    trf("Connected · {ms}", &[("ms", (&ms).into())])
                                                }
                                                _ => String::new(),
                                            })
                                            .font_family(EDITORIAL_SANS)
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_size(px(11.5))
                                            .text_color(rgb(RADIO_GREEN))
                                        },
                                    ))
                                    .child(when(
                                        move || matches!(test_state(), ModelTestStatus::Err(_)),
                                        move || {
                                            text(move || match test_state() {
                                                ModelTestStatus::Err(err) => err,
                                                _ => String::new(),
                                            })
                                            .font_family(EDITORIAL_SANS)
                                            .text_size(px(11.5))
                                            .text_color(rgb(RECORDING))
                                        },
                                    )),
                            ),
                    )
            },
        ))
        // Tab 2: TTS
        .child(when(
            move || tab.get() == ModelTab::Tts,
            move || {
                let mut chips = view().flex_row().flex_wrap().gap(px(7.0));
                for sp in TTS_PROVIDERS {
                    let id = sp.id;
                    chips = chips.child(provider_chip(
                        touch,
                        move || edit_tts.get() == id,
                        move || cfg.with(|c| c.tts_provider == id),
                        sp.title,
                        move || {
                            edit_tts.set(id);
                            save_note.set(None);
                        },
                    ));
                }
                let is_active_pref = move || cfg.with(|c| c.tts_provider == edit_tts.get());
                view()
                    .gap(px(12.0))
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(
                                text(move || tr("Enable voice readout"))
                                    .font_family(EDITORIAL_SANS)
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_size(px(13.0))
                                    .text_color(rgb(BRIGHT_TEXT)),
                            )
                            .child(toggle_switch(
                                touch,
                                move || tr("Enable voice readout").to_owned(),
                                move || cfg.with(|c| c.tts_enabled),
                                || false,
                                move || {
                                    let mut next = cfg.get_untracked();
                                    next.tts_enabled = !next.tts_enabled;
                                    cfg.set(next);
                                    save_note.set(None);
                                },
                            )),
                    )
                    .child(chips)
                    .child(
                        view()
                            .p(px(14.0))
                            .rounded(px(11.0))
                            .border(px(1.0))
                            .border_color(tint(WHITE, 0x14))
                            .bg(tint(WHITE, 0x04))
                            .gap(px(10.0))
                            .child(
                                view()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(
                                        text(move || spec_for("tts", edit_tts.get()).title)
                                            .font_family(EDITORIAL_SANS)
                                            .font_weight(FontWeight::BOLD)
                                            .text_size(px(13.0))
                                            .text_color(rgb(BRIGHT_TEXT)),
                                    )
                                    .child(view().flex_1())
                                    .child(
                                        when(is_active_pref, move || {
                                            view()
                                                .px(px(10.0))
                                                .py(px(4.0))
                                                .rounded(px(RADIUS_PILL))
                                                .bg(tint(RADIO_GREEN, 0x22))
                                                .border(px(1.0))
                                                .border_color(tint(RADIO_GREEN, 0x66))
                                                .child(
                                                    text(move || {
                                                        format!("✓ {}", tr("Current preferred"))
                                                    })
                                                    .font_family(EDITORIAL_SANS)
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_size(px(11.0))
                                                    .text_color(rgb(RADIO_GREEN)),
                                                )
                                        })
                                        .otherwise(move || {
                                            view()
                                                .role(AccessibilityRole::Button)
                                                .accessible(true)
                                                .label(move || tr("Set as preferred").to_owned())
                                                .cursor(Cursor::Pointer)
                                                .px(px(11.0))
                                                .py(px(4.5))
                                                .rounded(px(8.0))
                                                .border(px(1.0))
                                                .border_color(tint(ZAP_CYAN, 0x88))
                                                .bg(tint(ZAP_CYAN, 0x22))
                                                .hover(|s| s.border_color(tint(ZAP_CYAN, 0xCC)))
                                                .on_press(move || {
                                                    touch.notify();
                                                    set_preferred(
                                                        cfg,
                                                        save_note,
                                                        "tts",
                                                        edit_tts.get_untracked(),
                                                    );
                                                    bump();
                                                })
                                                .child(
                                                    text(move || tr("Set as preferred"))
                                                        .font_family(EDITORIAL_SANS)
                                                        .font_weight(FontWeight::SEMIBOLD)
                                                        .text_size(px(11.0))
                                                        .text_color(rgb(BRIGHT_TEXT)),
                                                )
                                        }),
                                    ),
                            )
                            .child(when(
                                move || edit_tts.get() == "system",
                                move || {
                                    view()
                                        .gap(px(10.0))
                                        .child(
                                            view()
                                                .flex_row()
                                                .flex_wrap()
                                                .gap(px(7.0))
                                                .child(preset_pill(
                                                    touch,
                                                    move || {
                                                        cfg.with(|c| {
                                                            read_profile(c, "tts", "system").voice
                                                                == "Tingting"
                                                        })
                                                    },
                                                    "Tingting (zh-CN)",
                                                    move || {
                                                        edit_profile(
                                                            cfg,
                                                            save_note,
                                                            "tts",
                                                            "system",
                                                            |p| p.voice = "Tingting".to_owned(),
                                                        )
                                                    },
                                                ))
                                                .child(preset_pill(
                                                    touch,
                                                    move || {
                                                        cfg.with(|c| {
                                                            read_profile(c, "tts", "system").voice
                                                                == "Meijia"
                                                        })
                                                    },
                                                    "Meijia (zh-TW)",
                                                    move || {
                                                        edit_profile(
                                                            cfg,
                                                            save_note,
                                                            "tts",
                                                            "system",
                                                            |p| p.voice = "Meijia".to_owned(),
                                                        )
                                                    },
                                                ))
                                                .child(preset_pill(
                                                    touch,
                                                    move || {
                                                        cfg.with(|c| {
                                                            read_profile(c, "tts", "system").voice
                                                                == "Sinji"
                                                        })
                                                    },
                                                    "Sinji (zh-HK)",
                                                    move || {
                                                        edit_profile(
                                                            cfg,
                                                            save_note,
                                                            "tts",
                                                            "system",
                                                            |p| p.voice = "Sinji".to_owned(),
                                                        )
                                                    },
                                                ))
                                                .child(preset_pill(
                                                    touch,
                                                    move || {
                                                        cfg.with(|c| {
                                                            read_profile(c, "tts", "system").voice
                                                                == "Samantha"
                                                        })
                                                    },
                                                    "Samantha (en-US)",
                                                    move || {
                                                        edit_profile(
                                                            cfg,
                                                            save_note,
                                                            "tts",
                                                            "system",
                                                            |p| p.voice = "Samantha".to_owned(),
                                                        )
                                                    },
                                                )),
                                        )
                                        .child(
                                            view()
                                                .flex_row()
                                                .items_center()
                                                .child(
                                                    view()
                                                        .role(AccessibilityRole::Button)
                                                        .accessible(true)
                                                        .label(move || {
                                                            tr("Preview voice").to_owned()
                                                        })
                                                        .cursor(Cursor::Pointer)
                                                        .px(px(12.0))
                                                        .py(px(6.0))
                                                        .rounded(px(8.0))
                                                        .border(px(1.0))
                                                        .border_color(tint(ZAP_CYAN, 0x66))
                                                        .bg(tint(ZAP_CYAN, 0x1E))
                                                        .hover(|s| {
                                                            s.border_color(tint(ZAP_CYAN, 0xAA))
                                                                .bg(tint(ZAP_CYAN, 0x2C))
                                                        })
                                                        .on_press(move || {
                                                            touch.notify();
                                                            let mut tmp = cfg.get_untracked();
                                                            tmp.tts_voice =
                                                                read_profile(&tmp, "tts", "system")
                                                                    .voice;
                                                            crate::host::preview_tts_voice(tmp);
                                                        })
                                                        .child(
                                                            text(move || tr("Preview voice"))
                                                                .font_family(EDITORIAL_SANS)
                                                                .font_weight(FontWeight::SEMIBOLD)
                                                                .text_size(px(12.0))
                                                                .text_color(rgb(BRIGHT_TEXT)),
                                                        ),
                                                ),
                                        )
                                },
                            ))
                            .child(when(
                                move || spec_for("tts", edit_tts.get()).needs_endpoint,
                                move || {
                                    view()
                                        .gap(px(10.0))
                                        .child(form_field(
                                            || tr("API Endpoint"),
                                            "https://api.openai.com/v1",
                                            move || {
                                                cfg.with(|c| {
                                                    read_profile(c, "tts", edit_tts.get()).endpoint
                                                })
                                            },
                                            move |v| {
                                                edit_profile(
                                                    cfg,
                                                    save_note,
                                                    "tts",
                                                    edit_tts.get_untracked(),
                                                    |p| p.endpoint = v,
                                                )
                                            },
                                        ))
                                        .child(secret_field(
                                            touch,
                                            || tr("API Key"),
                                            move || {
                                                cfg.with(|c| {
                                                    read_profile(c, "tts", edit_tts.get()).api_key
                                                })
                                            },
                                            move |v| {
                                                edit_profile(
                                                    cfg,
                                                    save_note,
                                                    "tts",
                                                    edit_tts.get_untracked(),
                                                    |p| p.api_key = v,
                                                )
                                            },
                                        ))
                                        .child(form_field(
                                            || tr("Model name"),
                                            "tts-1",
                                            move || {
                                                cfg.with(|c| {
                                                    read_profile(c, "tts", edit_tts.get()).model
                                                })
                                            },
                                            move |v| {
                                                edit_profile(
                                                    cfg,
                                                    save_note,
                                                    "tts",
                                                    edit_tts.get_untracked(),
                                                    |p| p.model = v,
                                                )
                                            },
                                        ))
                                        .child(form_field(
                                            || tr("Voice name"),
                                            "alloy",
                                            move || {
                                                cfg.with(|c| {
                                                    read_profile(c, "tts", edit_tts.get()).voice
                                                })
                                            },
                                            move |v| {
                                                edit_profile(
                                                    cfg,
                                                    save_note,
                                                    "tts",
                                                    edit_tts.get_untracked(),
                                                    |p| p.voice = v,
                                                )
                                            },
                                        ))
                                },
                            )),
                    )
            },
        ))
        // Save all provider profiles footer (preserves active preferred choices independently!)
        .child(view().h(px(1.0)).bg(tint(WHITE, 0x10)))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(12.0))
                .child(
                    view()
                        .test_id("settings-ai-save-btn")
                        .role(AccessibilityRole::Button)
                        .accessible(true)
                        .label(move || tr("Save settings").to_owned())
                        .cursor(Cursor::Pointer)
                        .px(px(14.0))
                        .py(px(6.5))
                        .rounded(px(8.0))
                        .border(px(1.0))
                        .border_color(tint(ZAP_CYAN, 0x88))
                        .bg(tint(ZAP_CYAN, 0x26))
                        .hover(|s| {
                            s.border_color(tint(ZAP_CYAN, 0xCC))
                                .bg(tint(ZAP_CYAN, 0x36))
                        })
                        .on_press(move || {
                            touch.notify();
                            let res = crate::host::save_ai_model_config(cfg.get_untracked());
                            save_note.set(Some(res));
                            bump();
                        })
                        .child(
                            text(move || tr("Save settings"))
                                .font_family(EDITORIAL_SANS)
                                .font_weight(FontWeight::BOLD)
                                .text_size(px(12.0))
                                .text_color(rgb(BRIGHT_TEXT)),
                        ),
                )
                .child(when(
                    move || matches!(save_note.get(), Some(Ok(()))),
                    move || {
                        text(move || format!("✓ {}", tr("Saved")))
                            .font_family(EDITORIAL_SANS)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(12.0))
                            .text_color(rgb(RADIO_GREEN))
                    },
                ))
                .child(when(
                    move || matches!(save_note.get(), Some(Err(_))),
                    move || {
                        text(move || match save_note.get() {
                            Some(Err(err)) => err,
                            _ => String::new(),
                        })
                        .font_family(EDITORIAL_SANS)
                        .text_size(px(11.5))
                        .text_color(rgb(RECORDING))
                    },
                )),
        )
}
