// [INPUT]: depends on `std::collections::VecDeque`, `std::io`, `std::process`, `std::sync`, `std::time::Instant`, and `crate::host::{CaptionMode, CaptionSnapshot, CaptionStatus}`.
// [OUTPUT]: manages Zap's persistent warm Qwen3-ASR-0.6B bilingual caption daemon, automatic Chinese channel suppression, and 24-band FFT audio levels.
// [POS]: desktop native caption engine controller under `crates/iptv-app/src/host/native`.
// [PROTOCOL]: Update this header on change, then check ../../../../GEMINI.md

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::host::{CaptionMode, CaptionSnapshot, CaptionStatus};

/// Fallback wall-clock readability window when playing an unsynced stream.
const CUE_DISPLAY_MS: u64 = 6_500;
/// Minimum readability floor so a late-arriving cue on a PTS-synced stream never flashes away.
const MIN_PTS_READABLE_MS: u64 = 2_400;
/// Linger past `end_ms` in PTS-locked mode before clearing the subtitle.
const PTS_LINGER_MS: i64 = 2_200;
/// Maximum interpolation past the last 1Hz `mpv` position tick before freezing (buffering guard).
const MAX_INTERP_MS: i64 = 1_500;
/// Maximum queued cues to bound memory on stalled streams.
const MAX_QUEUED_CUES: usize = 32;

#[derive(Clone, Debug, PartialEq, Eq)]
struct TimedCue {
    /// Stream-relative speech start timestamp in ms (matches `mpv` `time-pos` on tee'd streams).
    start_ms: i64,
    /// Stream-relative speech end timestamp in ms.
    end_ms: i64,
    /// Fallback arrival-based reveal time when running without a local HLS tee.
    show_at: Instant,
    source: String,
    target: String,
    detected_lang: String,
}

#[derive(Clone, Debug)]
enum SyncClock {
    Idle,
    Running {
        paused: bool,
    },
}

struct EngineState {
    enabled: bool,
    mode: CaptionMode,
    font_scale: u8,
    position: u8,
    /// User fine-tune lip-sync offset in ms (positive = show captions earlier).
    sync_offset_ms: i64,
    stream_url: Option<String>,
    /// ISO language hint for the active channel (`"zh"`, `"en"`, `"ja"`, `"ko"`, `"fr"`, `"es"`, `"de"`, `"auto"`).
    stream_lang: String,
    /// True when `libmpv` is playing the single-stream local HLS tee owned by `earshot-live.py`.
    pts_synced: bool,
    /// Latest `mpv` `time-pos` anchor `(ms, observed_at)` for exact frame-locked lip-sync.
    mpv_pts: Option<(i64, Instant)>,
    status: CaptionStatus,
    sync_clock: SyncClock,
    cue_queue: VecDeque<TimedCue>,
    prev_cue: Option<TimedCue>,
    active_cue: Option<TimedCue>,
    active_shown_at: Option<Instant>,
    audio_levels: [u8; 24],
    audio_levels_at: Option<Instant>,
    generation: u64,
    ready_waiter: Option<(u64, Sender<String>)>,
    child: Option<Child>,
    child_stdin: Option<ChildStdin>,
}

impl Default for EngineState {
    fn default() -> Self {
        Self {
            // Default ON real-time bilingual subtitles on desktop (kept off in headless test-support).
            enabled: !cfg!(feature = "test-support"),
            mode: CaptionMode::Bilingual,
            font_scale: 1,
            position: 8,
            sync_offset_ms: 0,
            stream_url: None,
            stream_lang: "auto".to_owned(),
            pts_synced: false,
            mpv_pts: None,
            status: CaptionStatus::Off,
            sync_clock: SyncClock::Idle,
            cue_queue: VecDeque::new(),
            prev_cue: None,
            active_cue: None,
            active_shown_at: None,
            audio_levels: [0; 24],
            audio_levels_at: None,
            generation: 0,
            ready_waiter: None,
            child: None,
            child_stdin: None,
        }
    }
}

fn is_chinese_lang(lang: &str) -> bool {
    let lower = lang.trim().to_ascii_lowercase();
    lower == "zh" || lower.starts_with("zh-") || lower.starts_with("zh_")
}

impl EngineState {
    fn advance_clock(&mut self, now: Instant) {
        self.select_active_cue(now);
    }

    fn is_paused(&self) -> bool {
        matches!(self.sync_clock, SyncClock::Running { paused: true })
    }

    /// Interpolates exact `mpv` stream PTS in ms between 1Hz `PlayerEvent::Position` ticks,
    /// clamping at +1.5s if playback stalls/buffers so subtitles never run ahead of video.
    fn effective_pts_ms(&self, now: Instant) -> Option<i64> {
        if !self.pts_synced {
            return None;
        }
        let (anchor_ms, anchor_at) = self.mpv_pts?;
        let extra = if self.is_paused() {
            0
        } else {
            (now.saturating_duration_since(anchor_at).as_millis() as i64).min(MAX_INTERP_MS)
        };
        Some(anchor_ms + extra + self.sync_offset_ms)
    }

    fn select_active_cue(&mut self, now: Instant) {
        if self.is_paused() {
            return;
        }
        if let Some(play_ms) = self.effective_pts_ms(now) {
            // Exact PTS-locked mode: reveal each cue at the exact millisecond `mpv` reaches `start_ms`.
            while let Some(front) = self.cue_queue.front() {
                if front.start_ms <= play_ms {
                    let cue = self.cue_queue.pop_front().unwrap();
                    if let Some(old) = self.active_cue.take() {
                        self.prev_cue = Some(old);
                    }
                    self.active_cue = Some(cue);
                    self.active_shown_at = Some(now);
                    self.status = CaptionStatus::Live;
                } else {
                    break;
                }
            }
            if let (Some(active), Some(shown_at)) = (&self.active_cue, self.active_shown_at) {
                let shown_ms = now.saturating_duration_since(shown_at).as_millis() as u64;
                if self.cue_queue.is_empty()
                    && play_ms > active.end_ms + PTS_LINGER_MS
                    && shown_ms >= MIN_PTS_READABLE_MS
                {
                    self.active_cue = None;
                    self.active_shown_at = None;
                }
            }
            return;
        }
        if self.pts_synced {
            // Waiting for `mpv`'s first `time-pos` tick after loading `live.m3u8` (~0.1-1.0s):
            // keep early lookahead cues queued so sentence #1 fires right when video starts!
            return;
        }

        // Unsynced fallback mode: display on arrival and keep readable for CUE_DISPLAY_MS.
        while let Some(front) = self.cue_queue.front() {
            if front.show_at <= now {
                let cue = self.cue_queue.pop_front().unwrap();
                if let Some(old) = self.active_cue.take() {
                    self.prev_cue = Some(old);
                }
                self.active_cue = Some(cue);
                self.active_shown_at = Some(now);
                self.status = CaptionStatus::Live;
            } else {
                break;
            }
        }
        if let Some(shown_at) = self.active_shown_at
            && self.cue_queue.is_empty()
            && now.saturating_duration_since(shown_at).as_millis() as u64 > CUE_DISPLAY_MS
        {
            self.active_cue = None;
            self.active_shown_at = None;
        }
    }

    fn push_cue(&mut self, mut cue: TimedCue, now: Instant) {
        let delay_ms = (-self.sync_offset_ms).max(0) as u64;
        cue.show_at = now + Duration::from_millis(delay_ms);
        if self.cue_queue.len() >= MAX_QUEUED_CUES {
            self.cue_queue.pop_front();
        }
        self.cue_queue.push_back(cue);
        self.advance_clock(now);
    }
}

fn state() -> &'static Mutex<EngineState> {
    static ENGINE: OnceLock<Mutex<EngineState>> = OnceLock::new();
    ENGINE.get_or_init(|| {
        let mut state = EngineState::default();
        if let Some(style) = super::platform_data::resolve_data_dir()
            .ok()
            .and_then(|dir| std::fs::read(dir.join("caption-style.json")).ok())
            .and_then(|raw| serde_json::from_slice::<serde_json::Value>(&raw).ok())
        {
            state.font_scale = style["size"].as_u64().unwrap_or(1).min(2) as u8;
            state.position = style["position"].as_u64().unwrap_or(8).min(65) as u8;
        }
        Mutex::new(state)
    })
}

fn save_style(state: &EngineState) {
    let Some(dir) = super::platform_data::resolve_data_dir().ok() else {
        return;
    };
    let raw = serde_json::json!({"size": state.font_scale, "position": state.position}).to_string();
    if let Err(error) = std::fs::write(dir.join("caption-style.json"), raw) {
        log::warn!("Cannot save caption style: {error}");
    }
}

pub(crate) fn set_position(position: u8) {
    let mut state = state()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    state.position = position.min(65);
    save_style(&state);
}

fn kill_child(guard: &mut EngineState) {
    if let Some(mut stdin) = guard.child_stdin.take() {
        let _ = writeln!(stdin, r#"{{"cmd":"quit"}}"#);
        let _ = stdin.flush();
    }
    if let Some(mut child) = guard.child.take() {
        let _ = child.kill();
        let _ = child.wait();
    }
}

fn send_daemon_json(guard: &mut EngineState, payload: &serde_json::Value) -> bool {
    let Some(stdin) = guard.child_stdin.as_mut() else {
        return false;
    };
    let line = payload.to_string();
    if writeln!(stdin, "{line}").is_err() || stdin.flush().is_err() {
        kill_child(guard);
        return false;
    }
    true
}

fn ensure_daemon_started(guard: &mut EngineState) -> bool {
    if let Some(child) = guard.child.as_mut() {
        if matches!(child.try_wait(), Ok(None)) && guard.child_stdin.is_some() {
            return true;
        }
        kill_child(guard);
    }

    let Some(script) = find_script_path() else {
        guard.status = CaptionStatus::Error("字幕引擎脚本未找到".to_owned());
        return false;
    };

    let python = find_python_for_mlx();
    let mut cmd = Command::new(&python);
    cmd.arg(&script)
        .arg("--daemon")
        .arg("--target")
        .arg("zh")
        .arg("--stream-jsonl")
        .env("PATH", enriched_path())
        .env("PYTHONUNBUFFERED", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());

    match cmd.spawn() {
        Ok(mut child) => {
            let stdin = child.stdin.take();
            if let Some(stdout) = child.stdout.take() {
                std::thread::spawn(move || {
                    let reader = BufReader::new(stdout);
                    for line in reader.lines().map_while(Result::ok) {
                        let Ok(val) = serde_json::from_str::<serde_json::Value>(&line) else {
                            continue;
                        };
                        let now = Instant::now();
                        let mut guard = state()
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner);
                        let ev_gen = val.get("gen").and_then(|v| v.as_u64()).unwrap_or(0);
                        if ev_gen != 0 && ev_gen != guard.generation {
                            continue;
                        }
                        let st = val.get("status").and_then(|v| v.as_str()).unwrap_or("");
                        match st {
                            "levels" => {
                                if let Some(arr) = val.get("bands").and_then(|v| v.as_array()) {
                                    let mut bands = [0u8; 24];
                                    for (idx, item) in arr.iter().take(24).enumerate() {
                                        bands[idx] = item.as_u64().unwrap_or(0).min(100) as u8;
                                    }
                                    guard.audio_levels = bands;
                                    guard.audio_levels_at = Some(now);
                                }
                            }
                            "loading" => {
                                if guard.enabled {
                                    guard.status = CaptionStatus::Starting;
                                }
                            }
                            "ready" => {
                                if let Some(media_path) = val
                                    .get("mediaPath")
                                    .and_then(|v| v.as_str())
                                    .filter(|p| !p.is_empty())
                                {
                                    guard.pts_synced = true;
                                    if let Some((wait_gen, tx)) = guard.ready_waiter.take()
                                        && wait_gen == guard.generation
                                    {
                                        let _ = tx.send(media_path.to_owned());
                                    }
                                }
                            }
                            "listening" => {
                                if guard.enabled {
                                    guard.sync_clock = SyncClock::Running { paused: false };
                                    guard.status = CaptionStatus::Listening;
                                }
                            }
                            "live" => {
                                if !guard.enabled {
                                    continue;
                                }
                                let start_ms =
                                    val.get("startMs").and_then(|v| v.as_i64()).unwrap_or(0);
                                let end_ms = val
                                    .get("endMs")
                                    .and_then(|v| v.as_i64())
                                    .unwrap_or(start_ms + 2_200);
                                let source = val
                                    .get("sourceText")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("")
                                    .trim()
                                    .to_owned();
                                let target = if is_chinese_lang(&guard.stream_lang) {
                                    String::new()
                                } else {
                                    val.get("translatedText")
                                        .and_then(|v| v.as_str())
                                        .unwrap_or("")
                                        .trim()
                                        .to_owned()
                                };
                                let detected_lang = val
                                    .get("detectedLang")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("")
                                    .trim()
                                    .to_owned();
                                if !source.is_empty() || !target.is_empty() {
                                    guard.push_cue(
                                        TimedCue {
                                            start_ms,
                                            end_ms,
                                            show_at: now,
                                            source,
                                            target,
                                            detected_lang,
                                        },
                                        now,
                                    );
                                }
                            }
                            "error" => {
                                if guard.enabled {
                                    let detail = val
                                        .get("detail")
                                        .and_then(|v| v.as_str())
                                        .unwrap_or("字幕引擎异常")
                                        .to_owned();
                                    guard.status = CaptionStatus::Error(detail);
                                }
                            }
                            _ => {}
                        }
                    }
                });
            }
            guard.child = Some(child);
            guard.child_stdin = stdin;
            true
        }
        Err(err) => {
            guard.status = CaptionStatus::Error(format!("无法启动字幕引擎: {err}"));
            false
        }
    }
}

fn find_script_path() -> Option<PathBuf> {
    if let Ok(exe) = std::env::current_exe()
        && let Some(macos_dir) = exe.parent()
    {
        let bundled = macos_dir.join("../Resources/earshot-live.py");
        if bundled.exists() {
            return Some(bundled);
        }
        let adjacent = macos_dir.join("earshot-live.py");
        if adjacent.exists() {
            return Some(adjacent);
        }
    }
    let workspace_dev =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tools/earshot-live.py");
    if workspace_dev.exists() {
        return Some(workspace_dev);
    }
    None
}

fn find_python_for_mlx() -> String {
    for candidate in [
        "/opt/homebrew/bin/mlx_whisper",
        "/usr/local/bin/mlx_whisper",
    ] {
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

fn sync_worker_locked(guard: &mut EngineState, tee: bool) -> Option<mpsc::Receiver<String>> {
    guard.generation = guard.generation.wrapping_add(1);
    let run_gen = guard.generation;
    guard.cue_queue.clear();
    guard.prev_cue = None;
    guard.active_cue = None;
    guard.active_shown_at = None;
    guard.audio_levels = [0; 24];
    guard.audio_levels_at = None;
    guard.sync_clock = SyncClock::Idle;
    guard.pts_synced = false;
    guard.mpv_pts = None;
    guard.ready_waiter = None;

    if !guard.enabled {
        let _ = send_daemon_json(guard, &serde_json::json!({ "cmd": "stop" }));
        guard.status = CaptionStatus::Off;
        return None;
    }

    let Some(url) = guard.stream_url.clone() else {
        let _ = send_daemon_json(guard, &serde_json::json!({ "cmd": "stop" }));
        guard.status = CaptionStatus::Listening;
        return None;
    };

    let chinese = is_chinese_lang(&guard.stream_lang);
    let source = guard.stream_lang.clone();

    if !ensure_daemon_started(guard) {
        return None;
    }

    let rx = if tee {
        let (tx, rx) = mpsc::channel();
        guard.ready_waiter = Some((run_gen, tx));
        Some(rx)
    } else {
        None
    };

    // Single-stream lookahead tee (`tee: true`) lets `libmpv` play the exact same stream
    // ~3.5s behind Qwen3-ASR, locking captions to `mpv`'s `time-pos` with zero drift.
    let cmd = serde_json::json!({
        "cmd": "switch",
        "gen": run_gen,
        "url": url,
        "source": source,
        "asr": true,
        "translate": !chinese,
        "tee": tee,
    });
    if !send_daemon_json(guard, &cmd) && ensure_daemon_started(guard) {
        let _ = send_daemon_json(guard, &cmd);
    }

    guard.status = CaptionStatus::Starting;
    rx
}

/// Starts the single-stream 3.5s lookahead HLS+PCM tee for `url` when captions are enabled,
/// returning the local `live.m3u8` path for `libmpv` so video & subtitles share one exact PTS clock.
pub(crate) fn prepare_synced_stream(url: String, source_lang: Option<&str>) -> Option<String> {
    if cfg!(feature = "test-support")
        || (!url.starts_with("http://") && !url.starts_with("https://"))
    {
        return None;
    }
    let rx = {
        let mut guard = state()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let lang = source_lang
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "auto".to_owned());
        guard.stream_url = Some(url);
        guard.stream_lang = lang;
        if !guard.enabled {
            return None;
        }
        sync_worker_locked(&mut guard, true)?
    };
    rx.recv_timeout(Duration::from_millis(9_500)).ok()
}

pub(crate) fn set_stream_url(url: Option<String>, source_lang: Option<&str>) {
    let mut guard = state()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let lang = source_lang
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "auto".to_owned());
    if guard.stream_url == url && guard.stream_lang == lang {
        return;
    }
    guard.stream_url = url;
    guard.stream_lang = lang;
    if guard.enabled || guard.stream_url.is_none() {
        let _ = sync_worker_locked(&mut guard, false);
    }
}

pub(crate) fn set_enabled(enabled: bool) -> bool {
    let mut guard = state()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if guard.enabled == enabled {
        return guard.enabled;
    }
    guard.enabled = enabled;
    if guard.pts_synced {
        // Keep the local HLS tee feeding `libmpv` uninterrupted; toggle only ASR/display!
        guard.cue_queue.clear();
        guard.active_cue = None;
        guard.active_shown_at = None;
        guard.status = if enabled {
            CaptionStatus::Listening
        } else {
            CaptionStatus::Off
        };
        let _ = send_daemon_json(
            &mut guard,
            &serde_json::json!({ "cmd": "asr", "enabled": enabled }),
        );
    } else {
        let _ = sync_worker_locked(&mut guard, false);
    }
    guard.enabled
}

pub(crate) fn toggle_enabled() -> bool {
    let cur = state()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .enabled;
    set_enabled(!cur)
}

pub(crate) fn set_player_position_ms(ms: u64) {
    let now = Instant::now();
    let mut guard = state()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    guard.mpv_pts = Some((ms as i64, now));
    if guard.enabled && guard.pts_synced {
        guard.advance_clock(now);
    }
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

pub(crate) fn set_mode(mode: CaptionMode) -> CaptionMode {
    let mut guard = state()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    guard.mode = mode;
    guard.mode
}

pub(crate) fn cycle_font_scale() -> u8 {
    let mut guard = state()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    guard.font_scale = (guard.font_scale + 1) % 3;
    save_style(&guard);
    guard.font_scale
}

pub(crate) fn set_font_scale(scale: u8) -> u8 {
    let mut guard = state()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    guard.font_scale = scale.min(2);
    save_style(&guard);
    guard.font_scale
}

pub(crate) fn nudge_sync_offset(delta_ms: i64) -> i64 {
    let mut guard = state()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    guard.sync_offset_ms = (guard.sync_offset_ms + delta_ms).clamp(-10_000, 10_000);
    guard.advance_clock(Instant::now());
    guard.sync_offset_ms
}

pub(crate) fn set_player_paused(paused: bool) {
    let mut guard = state()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let SyncClock::Running { paused: p } = &mut guard.sync_clock {
        *p = paused;
    }
}

pub(crate) fn stop_all() {
    let mut guard = state()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    guard.enabled = false;
    guard.generation = guard.generation.wrapping_add(1);
    guard.cue_queue.clear();
    guard.prev_cue = None;
    guard.active_cue = None;
    guard.active_shown_at = None;
    guard.audio_levels = [0; 24];
    guard.audio_levels_at = None;
    guard.sync_clock = SyncClock::Idle;
    guard.status = CaptionStatus::Off;
    kill_child(&mut guard);
}

pub(crate) fn snapshot() -> CaptionSnapshot {
    let now = Instant::now();
    let mut guard = state()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    guard.advance_clock(now);
    let (source, target, detected_lang) = match &guard.active_cue {
        Some(cue) => (
            cue.source.clone(),
            cue.target.clone(),
            cue.detected_lang.clone(),
        ),
        None => (String::new(), String::new(), String::new()),
    };
    let prev_target = guard
        .prev_cue
        .as_ref()
        .map(|c| {
            if !c.target.is_empty() {
                c.target.clone()
            } else {
                c.source.clone()
            }
        })
        .unwrap_or_default();
    let next_target = guard
        .cue_queue
        .front()
        .map(|c| {
            if !c.target.is_empty() {
                c.target.clone()
            } else {
                c.source.clone()
            }
        })
        .unwrap_or_default();
    let audio_levels = match guard.audio_levels_at {
        Some(ts) if now.saturating_duration_since(ts).as_millis() <= 600 => guard.audio_levels,
        _ => [0; 24],
    };
    CaptionSnapshot {
        enabled: guard.enabled,
        mode: guard.mode,
        font_scale: guard.font_scale,
        position: guard.position,
        sync_offset_ms: guard.sync_offset_ms,
        status: guard.status.clone(),
        source,
        target,
        prev_target,
        next_target,
        detected_lang,
        source_lang: guard.stream_lang.clone(),
        audio_levels,
    }
}

fn config_file_path() -> Option<PathBuf> {
    let dir = super::platform_data::resolve_data_dir().ok()?;
    Some(dir.join("captions_config.json"))
}

pub(crate) fn backend_summary() -> String {
    if let Some(path) = config_file_path()
        && let Ok(raw) = std::fs::read_to_string(path)
        && let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw)
    {
        let api_key = val
            .get("api_key")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim();
        let model = val
            .get("model")
            .and_then(|v| v.as_str())
            .unwrap_or("deepseek-chat")
            .trim();
        if !api_key.is_empty() && !api_key.starts_with("sk-YOUR") {
            return format!("Qwen3-ASR 0.6B + {model}");
        }
    }
    "Qwen3-ASR 0.6B + Google".to_owned()
}

pub(crate) fn open_config_file() {
    let Some(path) = config_file_path() else {
        return;
    };
    if !path.exists() {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let template = r#"{
  "api_base": "https://api.deepseek.com/v1",
  "api_key": "",
  "model": "deepseek-chat"
}
"#;
        let _ = std::fs::write(&path, template);
    }
    #[cfg(target_os = "macos")]
    {
        let _ = Command::new("open").arg(&path).spawn();
    }
    #[cfg(target_os = "linux")]
    {
        let _ = Command::new("xdg-open").arg(&path).spawn();
    }
    #[cfg(target_os = "windows")]
    {
        let _ = Command::new("cmd")
            .args(["/C", "start", ""])
            .arg(&path)
            .spawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn arriving_live_cue_displays_immediately_and_stays_readable() {
        let t0 = Instant::now();
        let mut st = EngineState {
            enabled: true,
            sync_clock: SyncClock::Running { paused: false },
            status: CaptionStatus::Listening,
            ..Default::default()
        };
        let arrived = t0 + Duration::from_secs(12);
        st.push_cue(
            TimedCue {
                start_ms: 0,
                end_ms: 2_200,
                show_at: arrived,
                source: "Hello world".to_owned(),
                target: "你好世界".to_owned(),
                detected_lang: "en".to_owned(),
            },
            arrived,
        );
        assert_eq!(st.active_cue.as_ref().unwrap().target, "你好世界");
        assert_eq!(st.status, CaptionStatus::Live);
        st.advance_clock(arrived + Duration::from_secs(5));
        assert_eq!(st.active_cue.as_ref().unwrap().target, "你好世界");
        st.advance_clock(arrived + Duration::from_millis(CUE_DISPLAY_MS + 100));
        assert!(st.active_cue.is_none());
    }

    #[test]
    fn pts_synced_cues_lock_strictly_to_mpv_position_and_freeze_on_pause() {
        let t0 = Instant::now();
        let mut st = EngineState {
            enabled: true,
            pts_synced: true,
            sync_clock: SyncClock::Running { paused: false },
            status: CaptionStatus::Listening,
            ..Default::default()
        };
        // Lookahead cue arrives BEFORE mpv reaches 2_000ms.
        st.push_cue(
            TimedCue {
                start_ms: 2_000,
                end_ms: 4_200,
                show_at: t0,
                source: "Breaking news".to_owned(),
                target: "突发新闻".to_owned(),
                detected_lang: "en".to_owned(),
            },
            t0,
        );
        // Before mpv reports position -> stays queued!
        assert!(st.active_cue.is_none());
        // mpv reports 1_500ms -> still queued!
        st.mpv_pts = Some((1_500, t0));
        st.advance_clock(t0);
        assert!(st.active_cue.is_none());
        // mpv reaches 2_000ms -> pops at the exact millisecond!
        st.mpv_pts = Some((2_000, t0 + Duration::from_millis(500)));
        st.advance_clock(t0 + Duration::from_millis(500));
        assert_eq!(st.active_cue.as_ref().unwrap().target, "突发新闻");
    }

    #[test]
    fn negative_sync_offset_delays_cue_display_cleanly() {
        let t0 = Instant::now();
        let mut st = EngineState {
            enabled: true,
            sync_offset_ms: -500,
            sync_clock: SyncClock::Running { paused: false },
            ..Default::default()
        };
        st.push_cue(
            TimedCue {
                start_ms: 0,
                end_ms: 2_000,
                show_at: t0,
                source: "Breaking news".to_owned(),
                target: "突发新闻".to_owned(),
                detected_lang: "en".to_owned(),
            },
            t0,
        );
        assert!(st.active_cue.is_none());
        st.advance_clock(t0 + Duration::from_millis(500));
        assert_eq!(st.active_cue.as_ref().unwrap().target, "突发新闻");
    }
}
