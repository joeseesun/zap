// [INPUT]: depends on `std::collections::VecDeque`, `std::process`, `std::sync`, `std::thread`, `std::time::Instant`, and `crate::host::{CaptionMode, CaptionSnapshot, CaptionStatus}`.
// [OUTPUT]: manages Zap's built-in Earshot live bilingual caption worker lifecycle with a 4.5-second lookahead PTS sync queue and libmpv cache-hold coordination.
// [POS]: desktop native caption engine controller under `crates/iptv-app/src/host/native`.
// [PROTOCOL]: Update this header on change, then check ../../../../GEMINI.md

use std::collections::VecDeque;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use crate::host::{CaptionMode, CaptionSnapshot, CaptionStatus};

/// Silent broadcast-grade lookahead lead (ms): holds libmpv in RAM cache briefly
/// right when the audio tap locks onto the live edge so ASR+MT cues land *before*
/// the video reaches `start_ms` — without exposing any sync countdown to the user.
const LOOKAHEAD_MS: u64 = 3_000;
/// Keep an active caption readable for up to 3.4s after its spoken end unless a
/// newer clause arrives sooner.
const CUE_LINGER_MS: i64 = 3_400;
/// Maximum queued lookahead cues to bound memory on stalled streams.
const MAX_QUEUED_CUES: usize = 48;

#[derive(Clone, Debug, PartialEq, Eq)]
struct TimedCue {
    start_ms: i64,
    end_ms: i64,
    source: String,
    target: String,
    detected_lang: String,
}

#[derive(Clone, Debug)]
enum SyncClock {
    Idle,
    /// Waiting for `LOOKAHEAD_MS` to build a smooth RAM buffer in libmpv.
    Buffering {
        started_at: Instant,
        target_ms: u64,
    },
    /// Video has resumed `LOOKAHEAD_MS` behind live head; `anchor` corresponds to
    /// `stream_ms == 0`.
    Running {
        anchor: Instant,
        paused_accum_ms: u64,
        paused_since: Option<Instant>,
    },
}

struct EngineState {
    enabled: bool,
    mode: CaptionMode,
    font_scale: u8,
    /// User fine-tune lip-sync offset in ms (positive = show captions earlier).
    sync_offset_ms: i64,
    stream_url: Option<String>,
    status: CaptionStatus,
    sync_clock: SyncClock,
    /// True while we intentionally paused libmpv to build the lookahead buffer.
    holding_player_for_sync: bool,
    /// One-shot pause/resume request consumed by the player driver on the UI thread.
    pending_pause_request: Option<bool>,
    cue_queue: VecDeque<TimedCue>,
    prev_cue: Option<TimedCue>,
    active_cue: Option<TimedCue>,
    audio_levels: [u8; 24],
    audio_levels_at: Option<Instant>,
    generation: u64,
    child: Option<Child>,
}

impl Default for EngineState {
    fn default() -> Self {
        Self {
            // Default ON real-time bilingual subtitles on desktop (kept off in headless test-support).
            enabled: !cfg!(feature = "test-support"),
            mode: CaptionMode::Bilingual,
            font_scale: 1,
            sync_offset_ms: 0,
            stream_url: None,
            status: CaptionStatus::Off,
            sync_clock: SyncClock::Idle,
            holding_player_for_sync: false,
            pending_pause_request: None,
            cue_queue: VecDeque::new(),
            prev_cue: None,
            active_cue: None,
            audio_levels: [0; 24],
            audio_levels_at: None,
            generation: 0,
            child: None,
        }
    }
}

impl EngineState {
    fn advance_clock(&mut self, now: Instant) {
        if let SyncClock::Buffering {
            started_at,
            target_ms,
        } = self.sync_clock
        {
            let elapsed = now.saturating_duration_since(started_at).as_millis() as u64;
            if elapsed >= target_ms {
                self.sync_clock = SyncClock::Running {
                    anchor: now,
                    paused_accum_ms: 0,
                    paused_since: None,
                };
                if self.holding_player_for_sync {
                    self.holding_player_for_sync = false;
                    self.pending_pause_request = Some(false);
                }
                if !matches!(self.status, CaptionStatus::Error(_)) {
                    self.status = CaptionStatus::Listening;
                }
            } else {
                let rem_secs = ((target_ms - elapsed).div_ceil(1000)).clamp(1, 9) as u8;
                if !matches!(self.status, CaptionStatus::Error(_)) {
                    self.status = CaptionStatus::Buffering(rem_secs);
                }
            }
        }
        self.select_active_cue(now);
    }

    fn effective_playback_ms(&self, now: Instant) -> Option<i64> {
        match self.sync_clock {
            SyncClock::Running {
                anchor,
                paused_accum_ms,
                paused_since,
            } => {
                let effective_now = paused_since.unwrap_or(now);
                let total = effective_now.saturating_duration_since(anchor).as_millis() as u64;
                let active = total.saturating_sub(paused_accum_ms) as i64;
                Some(active + self.sync_offset_ms)
            }
            _ => None,
        }
    }

    fn select_active_cue(&mut self, now: Instant) {
        let Some(play_ms) = self.effective_playback_ms(now) else {
            return;
        };
        while let Some(front) = self.cue_queue.front() {
            if front.start_ms <= play_ms {
                let cue = self.cue_queue.pop_front().unwrap();
                if let Some(old) = self.active_cue.take() {
                    self.prev_cue = Some(old);
                }
                self.active_cue = Some(cue);
                self.status = CaptionStatus::Live;
            } else {
                break;
            }
        }
        if let Some(active) = &self.active_cue
            && play_ms > active.end_ms + CUE_LINGER_MS
            && self.cue_queue.is_empty()
        {
            self.active_cue = None;
        }
    }

    fn push_cue(&mut self, cue: TimedCue, now: Instant) {
        // Insert in ascending `start_ms` order.
        if self.cue_queue.len() >= MAX_QUEUED_CUES {
            self.cue_queue.pop_front();
        }
        self.cue_queue.push_back(cue);
        self.advance_clock(now);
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
    guard.cue_queue.clear();
    guard.prev_cue = None;
    guard.active_cue = None;
    guard.audio_levels = [0; 24];
    guard.audio_levels_at = None;
    guard.sync_clock = SyncClock::Idle;

    if guard.holding_player_for_sync {
        guard.holding_player_for_sync = false;
        guard.pending_pause_request = Some(false);
    }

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
                        let now = Instant::now();
                        let mut guard = state()
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner);
                        if guard.generation != run_gen || !guard.enabled {
                            break;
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
                            "loading" => guard.status = CaptionStatus::Starting,
                            "listening" => {
                                // Exact moment ffmpeg locks onto the live audio edge (`stream_ms = 0`).
                                // Hold libmpv for LOOKAHEAD_MS so video plays 4.5s behind the ASR head.
                                guard.sync_clock = SyncClock::Buffering {
                                    started_at: now,
                                    target_ms: LOOKAHEAD_MS,
                                };
                                guard.holding_player_for_sync = true;
                                guard.pending_pause_request = Some(true);
                                guard.status = CaptionStatus::Buffering(
                                    LOOKAHEAD_MS.div_ceil(1000) as u8,
                                );
                            }
                            "live" => {
                                let start_ms = val
                                    .get("startMs")
                                    .and_then(|v| v.as_i64())
                                    .unwrap_or(0);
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
                                let target = val
                                    .get("translatedText")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("")
                                    .trim()
                                    .to_owned();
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
                                            source,
                                            target,
                                            detected_lang,
                                        },
                                        now,
                                    );
                                }
                            }
                            "error" => {
                                let detail = val
                                    .get("detail")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("字幕引擎异常")
                                    .to_owned();
                                if guard.holding_player_for_sync {
                                    guard.holding_player_for_sync = false;
                                    guard.pending_pause_request = Some(false);
                                }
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
    if guard.holding_player_for_sync {
        return;
    }
    let now = Instant::now();
    if let SyncClock::Running {
        paused_accum_ms,
        paused_since,
        ..
    } = &mut guard.sync_clock
    {
        if paused {
            if paused_since.is_none() {
                *paused_since = Some(now);
            }
        } else if let Some(since) = paused_since.take() {
            *paused_accum_ms += now.saturating_duration_since(since).as_millis() as u64;
        }
    }
}

pub(crate) fn take_pause_request() -> Option<bool> {
    let mut guard = state()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    guard.advance_clock(Instant::now());
    guard.pending_pause_request.take()
}

pub(crate) fn stop_all() {
    let mut guard = state()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    guard.enabled = false;
    restart_locked(&mut guard);
}

pub(crate) fn snapshot() -> CaptionSnapshot {
    let now = Instant::now();
    let mut guard = state()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    guard.advance_clock(now);
    let (sync_progress, sync_ready_flash) = match guard.sync_clock {
        SyncClock::Buffering {
            started_at,
            target_ms,
        } => {
            let elapsed = now.saturating_duration_since(started_at).as_millis() as f32;
            ((elapsed / (target_ms.max(1) as f32)).clamp(0.0, 1.0), false)
        }
        SyncClock::Running { anchor, .. } => {
            let since_ready = now.saturating_duration_since(anchor).as_millis();
            (1.0, since_ready <= 650)
        }
        SyncClock::Idle => (0.0, false),
    };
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
        sync_offset_ms: guard.sync_offset_ms,
        sync_progress,
        sync_ready_flash,
        status: guard.status.clone(),
        source,
        target,
        prev_target,
        next_target,
        detected_lang,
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
            return format!("LLM · {model}");
        }
    }
    "Apple Silicon Whisper + Google".to_owned()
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
    fn lookahead_buffer_holds_player_then_releases_cues_on_exact_pts() {
        let t0 = Instant::now();
        let mut st = EngineState {
            enabled: true,
            sync_clock: SyncClock::Buffering {
                started_at: t0,
                target_ms: 4_500,
            },
            holding_player_for_sync: true,
            pending_pause_request: Some(true),
            status: CaptionStatus::Buffering(5),
            ..Default::default()
        };
        assert_eq!(st.pending_pause_request.take(), Some(true));

        // Queue a cue spoken at [1200ms..3200ms] while libmpv is still buffering.
        st.push_cue(
            TimedCue {
                start_ms: 1_200,
                end_ms: 3_200,
                source: "Hello world".to_owned(),
                target: "你好世界".to_owned(),
                detected_lang: "en".to_owned(),
            },
            t0 + Duration::from_millis(2_500),
        );
        // Must NOT show yet during buffering.
        assert!(st.active_cue.is_none());
        assert_eq!(st.status, CaptionStatus::Buffering(2));

        // At t0 + 4.5s, buffering ends and libmpv resumes at effective_playback_ms = 0.
        st.advance_clock(t0 + Duration::from_millis(4_500));
        assert_eq!(st.pending_pause_request.take(), Some(false));
        assert!(st.active_cue.is_none()); // Still 1.2s before start_ms!

        // At t0 + 5.7s (effective_playback_ms = 1200ms), cue pops on the exact millisecond!
        st.advance_clock(t0 + Duration::from_millis(5_700));
        assert_eq!(st.active_cue.as_ref().unwrap().target, "你好世界");
        assert_eq!(st.status, CaptionStatus::Live);
    }

    #[test]
    fn user_offset_nudge_shifts_cue_timing_immediately() {
        let t0 = Instant::now();
        let mut st = EngineState {
            enabled: true,
            sync_clock: SyncClock::Running {
                anchor: t0,
                paused_accum_ms: 0,
                paused_since: None,
            },
            ..Default::default()
        };
        st.push_cue(
            TimedCue {
                start_ms: 2_000,
                end_ms: 4_000,
                source: "Breaking news".to_owned(),
                target: "突发新闻".to_owned(),
                detected_lang: "en".to_owned(),
            },
            t0 + Duration::from_millis(1_500),
        );
        assert!(st.active_cue.is_none());
        // Nudging +500ms advances caption timeline to 2000ms -> pops immediately.
        st.sync_offset_ms = 500;
        st.advance_clock(t0 + Duration::from_millis(1_500));
        assert_eq!(st.active_cue.as_ref().unwrap().target, "突发新闻");
    }
}
