// [INPUT]: depends on `std::process`, `std::sync`, `std::thread`, and `crate::host::{CaptionMode, CaptionSnapshot, CaptionStatus}`.
// [OUTPUT]: manages Zap's built-in Earshot live bilingual caption worker lifecycle and zero-latency stdout JSONL state.
// [POS]: desktop native caption engine controller under `crates/iptv-app/src/host/native`.
// [PROTOCOL]: Update this header on change, then check ../../../../GEMINI.md

use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, OnceLock};

use crate::host::{CaptionMode, CaptionSnapshot, CaptionStatus};

struct EngineState {
    enabled: bool,
    mode: CaptionMode,
    font_scale: u8,
    stream_url: Option<String>,
    status: CaptionStatus,
    source: String,
    target: String,
    detected_lang: String,
    generation: u64,
    child: Option<Child>,
}

impl Default for EngineState {
    fn default() -> Self {
        Self {
            enabled: false,
            mode: CaptionMode::Bilingual,
            font_scale: 1,
            stream_url: None,
            status: CaptionStatus::Off,
            source: String::new(),
            target: String::new(),
            detected_lang: String::new(),
            generation: 0,
            child: None,
        }
    }
}

fn state() -> &'static Mutex<EngineState> {
    static ENGINE: OnceLock<Mutex<EngineState>> = OnceLock::new();
    ENGINE.get_or_init(|| Mutex::new(EngineState::default()))
}

fn kill_child(guard: &mut EngineState) {
    if let Some(mut child) = guard.child.take() {
        let _ = child.kill();
        let _ = child.wait();
    }
}

fn find_script_path() -> Option<PathBuf> {
    if let Ok(exe) = std::env::current_exe() {
        // macOS bundle: Zap.app/Contents/MacOS/Zap -> ../Resources/earshot-live.py
        if let Some(macos_dir) = exe.parent() {
            let bundled = macos_dir.join("../Resources/earshot-live.py");
            if bundled.exists() {
                return Some(bundled);
            }
            let adjacent = macos_dir.join("earshot-live.py");
            if adjacent.exists() {
                return Some(adjacent);
            }
        }
    }
    let workspace_dev = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tools/earshot-live.py");
    if workspace_dev.exists() {
        return Some(workspace_dev);
    }
    None
}

fn find_python_for_mlx() -> String {
    // Prefer the exact Python interpreter that has `mlx_whisper` installed (read from its shebang)
    // so Apple Silicon Metal GPU weights stay warm in-process (<250ms per chunk).
    for candidate in ["/opt/homebrew/bin/mlx_whisper", "/usr/local/bin/mlx_whisper"] {
        if let Ok(content) = std::fs::read_to_string(candidate)
            && let Some(first_line) = content.lines().next()
            && let Some(shebang) = first_line.strip_prefix("#!")
        {
            let interp = shebang.trim().split_whitespace().next().unwrap_or("");
            if !interp.is_empty() && PathBuf::from(interp).exists() {
                return interp.to_owned();
            }
        }
    }
    for py in [
        "/opt/homebrew/bin/python3",
        "/usr/local/bin/python3",
        "/usr/bin/python3",
    ] {
        if PathBuf::from(py).exists() {
            return py.to_owned();
        }
    }
    "python3".to_owned()
}

fn enriched_path() -> String {
    let base = std::env::var("PATH").unwrap_or_default();
    let extra = "/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin";
    if base.is_empty() {
        extra.to_owned()
    } else {
        format!("{extra}:{base}")
    }
}

fn restart_locked(guard: &mut EngineState) {
    kill_child(guard);
    guard.generation = guard.generation.wrapping_add(1);
    let run_gen = guard.generation;
    guard.source.clear();
    guard.target.clear();
    guard.detected_lang.clear();

    if !guard.enabled {
        guard.status = CaptionStatus::Off;
        return;
    }

    let Some(url) = guard.stream_url.clone() else {
        guard.status = CaptionStatus::Listening;
        return;
    };

    let Some(script) = find_script_path() else {
        guard.status = CaptionStatus::Error("字幕引擎脚本未找到".to_owned());
        return;
    };

    let python = find_python_for_mlx();
    guard.status = CaptionStatus::Starting;

    let mut cmd = Command::new(&python);
    cmd.arg(&script)
        .arg("--url")
        .arg(&url)
        .arg("--target")
        .arg("zh")
        .arg("--stream-jsonl")
        .env("PATH", enriched_path())
        .env("PYTHONUNBUFFERED", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());

    match cmd.spawn() {
        Ok(mut child) => {
            if let Some(stdout) = child.stdout.take() {
                std::thread::spawn(move || {
                    let reader = BufReader::new(stdout);
                    for line in reader.lines().map_while(Result::ok) {
                        let Ok(val) = serde_json::from_str::<serde_json::Value>(&line) else {
                            continue;
                        };
                        let mut guard = state()
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner);
                        if guard.generation != run_gen || !guard.enabled {
                            break;
                        }
                        let st = val.get("status").and_then(|v| v.as_str()).unwrap_or("");
                        match st {
                            "loading" => guard.status = CaptionStatus::Starting,
                            "listening" => guard.status = CaptionStatus::Listening,
                            "live" => {
                                guard.status = CaptionStatus::Live;
                                guard.source = val
                                    .get("sourceText")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("")
                                    .trim()
                                    .to_owned();
                                guard.target = val
                                    .get("translatedText")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("")
                                    .trim()
                                    .to_owned();
                                guard.detected_lang = val
                                    .get("detectedLang")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("")
                                    .trim()
                                    .to_owned();
                            }
                            "error" => {
                                let detail = val
                                    .get("detail")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("字幕引擎异常")
                                    .to_owned();
                                guard.status = CaptionStatus::Error(detail);
                            }
                            _ => {}
                        }
                    }
                });
            }
            guard.child = Some(child);
        }
        Err(err) => {
            guard.status = CaptionStatus::Error(format!("无法启动字幕引擎: {err}"));
        }
    }
}

pub(crate) fn set_stream_url(url: Option<String>) {
    let mut guard = state()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if guard.stream_url == url {
        return;
    }
    guard.stream_url = url;
    if guard.enabled {
        restart_locked(&mut guard);
    }
}

pub(crate) fn toggle_enabled() -> bool {
    let mut guard = state()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    guard.enabled = !guard.enabled;
    restart_locked(&mut guard);
    guard.enabled
}

pub(crate) fn cycle_mode() -> CaptionMode {
    let mut guard = state()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    guard.mode = match guard.mode {
        CaptionMode::Bilingual => CaptionMode::ChineseOnly,
        CaptionMode::ChineseOnly => CaptionMode::OriginalOnly,
        CaptionMode::OriginalOnly => CaptionMode::Bilingual,
    };
    guard.mode
}

pub(crate) fn cycle_font_scale() -> u8 {
    let mut guard = state()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    guard.font_scale = (guard.font_scale + 1) % 3;
    guard.font_scale
}

pub(crate) fn stop_all() {
    let mut guard = state()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    guard.enabled = false;
    restart_locked(&mut guard);
}

pub(crate) fn snapshot() -> CaptionSnapshot {
    let guard = state()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    CaptionSnapshot {
        enabled: guard.enabled,
        mode: guard.mode,
        font_scale: guard.font_scale,
        status: guard.status.clone(),
        source: guard.source.clone(),
        target: guard.target.clone(),
        detected_lang: guard.detected_lang.clone(),
    }
}
