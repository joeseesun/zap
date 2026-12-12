// [INPUT]: depends on `std::collections::VecDeque`, `std::io`, `std::process`, `std::sync`, `std::time::Instant`, `crate::host::{CaptionMode, CaptionSnapshot, CaptionStatus}`, and submodules `audio_dsp`, `native_runner`, `transcribe_ffi`, `translator`.
// [OUTPUT]: manages Zap's primary pure-Rust `transcribe.cpp` (`cohere-transcribe-2.0-nano-Q8_0.gguf`) live caption engine with automatic Python `earshot-live.py` fallback for non-14 languages, plus 24-band FFT audio levels.
// [POS]: desktop native caption engine controller under `crates/iptv-app/src/host/native`.
// [PROTOCOL]: Update this header on change, then check ../../../../GEMINI.md

mod audio_dsp;
mod discover_fetch;
mod health_probe;
mod model_config;
mod model_downloader;
mod native_runner;
mod transcribe_ffi;
mod translator;

use std::collections::{HashMap, VecDeque};
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::host::{
    AiModelConfig, AsrModelDownloadState, CaptionMode, CaptionSnapshot, CaptionStatus,
    ChannelHealthEntry, DiscoverCatalogSnapshot, DiscoverEntry, DiscoverPackState,
    HealthProbeSnapshot, HealthStatus, ModelListState, ModelTestStatus,
};
use native_runner::{NativeCaptionDaemon, NativeEvent};

/// Fallback wall-clock readability window when playing an unsynced stream.
const CUE_DISPLAY_MS: u64 = 6_500;
/// Minimum readability floor so a late-arriving cue on a PTS-synced stream never flashes away.
const MIN_PTS_READABLE_MS: u64 = 2_400;
/// Linger past `end_ms` in PTS-locked mode before clearing the subtitle.
const PTS_LINGER_MS: i64 = 2_200;
/// Maximum interpolation past the last 5Hz `mpv` position tick before freezing (buffering guard).
const MAX_INTERP_MS: i64 = 450;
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
    /// Active interaction mode (Desktop pointer-first vs TV 10-foot D-pad).
    ui_mode: crate::host::UiMode,
    /// Desktop light/dark color scheme preference (`false` = Obsidian Dark, `true` = Warm Paper Light).
    light_mode: bool,
    /// Built-in 3D app icon & brand accent variant (`false` = Ember Bolt default, `true` = Crimson Origami).
    crimson_icon: bool,
    /// User preference for real-time bilingual captions on non-Chinese channels.
    /// Chinese channels default OFF on tune (manual toggle still works on demand).
    foreign_pref_enabled: bool,
    /// Local disk cache TTL in hours for Discover global catalogs (default 24h, 1..=168h).
    discover_cache_hours: u32,
    /// Opt-in anonymous SHA-256 stream health telemetry sharing with community snapshot.
    telemetry_enabled: bool,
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
    native_daemon: Option<NativeCaptionDaemon>,
    active_is_native: bool,
    model_download: AsrModelDownloadState,
    download_cancel: Option<Arc<AtomicBool>>,
    onboarding_predownload_pending: bool,
    llm_test: ModelTestStatus,
    model_list_provider: String,
    model_list: ModelListState,
    health_running: bool,
    health_done: usize,
    health_total: usize,
    health_entries: HashMap<String, ChannelHealthEntry>,
    community_health: HashMap<String, ChannelHealthEntry>,
    community_fetched: bool,
    health_cancel: Option<Arc<AtomicBool>>,
    taste_profile: iptv_runtime::radio::TasteProfile,
    discover_state: DiscoverPackState,
    discover_catalogs: HashMap<String, Vec<DiscoverEntry>>,
    discover_loading: Option<String>,
    discover_error: Option<String>,
    discover_subscribed: Vec<DiscoverEntry>,
    discover_preview_pending: Option<DiscoverEntry>,
    discover_preview_active: Option<DiscoverEntry>,
    child: Option<Child>,
    child_stdin: Option<ChildStdin>,
}

impl Default for EngineState {
    fn default() -> Self {
        Self {
            // Default ON for foreign channels; Chinese channels auto-pause captions on tune.
            enabled: false,
            foreign_pref_enabled: !cfg!(feature = "test-support"),
            discover_cache_hours: 24,
            mode: CaptionMode::Bilingual,
            font_scale: 1,
            position: 8,
            sync_offset_ms: 0,
            ui_mode: if crate::host::DESKTOP {
                crate::host::UiMode::Desktop
            } else {
                crate::host::UiMode::Tv
            },
            light_mode: false,
            crimson_icon: false,
            telemetry_enabled: !cfg!(feature = "test-support"),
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
            native_daemon: None,
            active_is_native: false,
            model_download: if transcribe_ffi::find_gguf_model_path(None).is_some() {
                AsrModelDownloadState::Ready
            } else {
                AsrModelDownloadState::NotInstalled
            },
            download_cancel: None,
            onboarding_predownload_pending: false,
            llm_test: ModelTestStatus::Idle,
            model_list_provider: String::new(),
            model_list: ModelListState::Idle,
            health_running: false,
            health_done: 0,
            health_total: 0,
            health_entries: health_probe::load_health_cache(health_cache_path().as_deref()),
            community_health: HashMap::new(),
            community_fetched: false,
            health_cancel: None,
            taste_profile: discover_fetch::load_taste_profile(
                (!cfg!(feature = "test-support"))
                    .then(|| super::platform_data::resolve_data_dir().ok())
                    .flatten()
                    .as_deref(),
            ),
            discover_state: DiscoverPackState::Idle,
            discover_catalogs: HashMap::new(),
            discover_loading: None,
            discover_error: None,
            discover_subscribed: discover_fetch::load_subscribed_entries(
                (!cfg!(feature = "test-support"))
                    .then(|| super::platform_data::resolve_data_dir().ok())
                    .flatten()
                    .as_deref(),
            ),
            discover_preview_pending: None,
            discover_preview_active: None,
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
            if !cfg!(feature = "test-support")
                && let Some(mode) = style["ui_mode"].as_str()
            {
                state.ui_mode = match mode {
                    "tv" => crate::host::UiMode::Tv,
                    "desktop" if crate::host::DESKTOP => crate::host::UiMode::Desktop,
                    _ => state.ui_mode,
                };
            }
            if !cfg!(feature = "test-support")
                && let Some(light) = style["light_mode"].as_bool()
            {
                state.light_mode = light;
            }
            if !cfg!(feature = "test-support")
                && let Some(crimson) = style["crimson_icon"].as_bool()
            {
                state.crimson_icon = crimson;
                if crimson {
                    apply_macos_dock_icon(true);
                }
            }
            if !cfg!(feature = "test-support")
                && let Some(tel) = style["telemetry_enabled"].as_bool()
            {
                state.telemetry_enabled = tel;
            }
            if let Some(hours) = style["discover_cache_hours"].as_u64() {
                state.discover_cache_hours = (hours as u32).clamp(1, 168);
            }
        }
        Mutex::new(state)
    })
}

fn save_style(state: &EngineState) {
    if cfg!(feature = "test-support") {
        return;
    }
    let Some(dir) = super::platform_data::resolve_data_dir().ok() else {
        return;
    };
    let ui_mode = match state.ui_mode {
        crate::host::UiMode::Desktop => "desktop",
        crate::host::UiMode::Tv => "tv",
    };
    let raw = serde_json::json!({
        "size": state.font_scale,
        "position": state.position,
        "ui_mode": ui_mode,
        "light_mode": state.light_mode,
        "crimson_icon": state.crimson_icon,
        "telemetry_enabled": state.telemetry_enabled,
        "discover_cache_hours": state.discover_cache_hours,
    })
    .to_string();
    if let Err(error) = std::fs::write(dir.join("caption-style.json"), raw) {
        log::warn!("Cannot save caption style: {error}");
    }
}

#[cfg(target_os = "macos")]
fn apply_macos_dock_icon(crimson: bool) {
    if cfg!(feature = "test-support") {
        return;
    }
    use std::ffi::{CString, c_char, c_void};
    unsafe extern "C" {
        fn objc_getClass(name: *const c_char) -> *mut c_void;
        fn sel_registerName(name: *const c_char) -> *mut c_void;
        fn objc_msgSend();
    }
    let filename = if crimson {
        "AppIconCrimson.png"
    } else {
        "AppIconEmber.png"
    };
    let candidate = std::env::current_exe()
        .ok()
        .and_then(|exe| {
            exe.parent()
                .and_then(|macos| macos.parent())
                .map(|contents| contents.join("Resources").join(filename))
        })
        .filter(|p| p.exists());
    let Some(path) = candidate else {
        return;
    };
    let Ok(path_c) = CString::new(path.to_string_lossy().as_bytes()) else {
        return;
    };
    // SAFETY: calls standard AppKit main-thread-safe NSImage + NSApplication icon setter on valid selectors.
    unsafe {
        let send0: extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
            std::mem::transmute(objc_msgSend as *const ());
        let send1_ptr: extern "C" fn(*mut c_void, *mut c_void, *const c_char) -> *mut c_void =
            std::mem::transmute(objc_msgSend as *const ());
        let send1_obj: extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> *mut c_void =
            std::mem::transmute(objc_msgSend as *const ());
        let send_main_thread: extern "C" fn(*mut c_void, *mut c_void, *mut c_void, *mut c_void, bool) =
            std::mem::transmute(objc_msgSend as *const ());

        let ns_string_cls = objc_getClass(c"NSString".as_ptr());
        let ns_image_cls = objc_getClass(c"NSImage".as_ptr());
        let ns_app_cls = objc_getClass(c"NSApplication".as_ptr());
        if ns_string_cls.is_null() || ns_image_cls.is_null() || ns_app_cls.is_null() {
            return;
        }
        let s_utf8 = sel_registerName(c"stringWithUTF8String:".as_ptr());
        let s_alloc = sel_registerName(c"alloc".as_ptr());
        let s_init_file = sel_registerName(c"initWithContentsOfFile:".as_ptr());
        let s_shared = sel_registerName(c"sharedApplication".as_ptr());
        let s_set_icon = sel_registerName(c"setApplicationIconImage:".as_ptr());
        let s_perform_main = sel_registerName(c"performSelectorOnMainThread:withObject:waitUntilDone:".as_ptr());

        let ns_path = send1_ptr(ns_string_cls, s_utf8, path_c.as_ptr());
        if ns_path.is_null() {
            return;
        }
        let img_alloc = send0(ns_image_cls, s_alloc);
        let ns_img = send1_obj(img_alloc, s_init_file, ns_path);
        if ns_img.is_null() {
            return;
        }
        let app = send0(ns_app_cls, s_shared);
        if !app.is_null() {
            // AppKit requires Dock icon updates on the main queue; NSH UI runs on its own thread.
            send_main_thread(app, s_perform_main, s_set_icon, ns_img, false);
        }
    }
}

#[cfg(not(target_os = "macos"))]
fn apply_macos_dock_icon(_crimson: bool) {}

pub(crate) fn app_icon_crimson() -> bool {
    state()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .crimson_icon
}

pub(crate) fn set_app_icon_crimson(crimson: bool) -> bool {
    let mut guard = state()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    guard.crimson_icon = crimson;
    save_style(&guard);
    drop(guard);
    apply_macos_dock_icon(crimson);
    crimson
}

pub(crate) fn telemetry_enabled() -> bool {
    state()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .telemetry_enabled
}

pub(crate) fn set_telemetry_enabled(enabled: bool) -> bool {
    let mut guard = state()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    guard.telemetry_enabled = enabled;
    save_style(&guard);
    enabled
}

pub(crate) fn ui_mode() -> crate::host::UiMode {
    state()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .ui_mode
}

pub(crate) fn set_ui_mode(mode: crate::host::UiMode) -> crate::host::UiMode {
    let mut state = state()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    state.ui_mode = if crate::host::DESKTOP {
        mode
    } else {
        crate::host::UiMode::Tv
    };
    save_style(&state);
    state.ui_mode
}

pub(crate) fn light_mode() -> bool {
    state()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .light_mode
}

pub(crate) fn set_light_mode(light: bool) -> bool {
    let mut state = state()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    state.light_mode = crate::host::DESKTOP && light;
    save_style(&state);
    state.light_mode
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
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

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
                            "ready_failed" => {
                                if guard
                                    .ready_waiter
                                    .as_ref()
                                    .is_some_and(|(wait_gen, _)| *wait_gen == guard.generation)
                                {
                                    guard.ready_waiter = None;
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

const EMBEDDED_EARSHOT_SCRIPT: &str = include_str!("../../../../../tools/earshot-live.py");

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
    if let Ok(data_dir) = super::platform_data::resolve_data_dir() {
        let runtime_dir = data_dir.join("runtime");
        let materialized = runtime_dir.join("earshot-live.py");
        let needs_write = std::fs::metadata(&materialized)
            .map(|m| m.len() != EMBEDDED_EARSHOT_SCRIPT.len() as u64)
            .unwrap_or(true);
        if needs_write {
            let _ = std::fs::create_dir_all(&runtime_dir);
            let tmp = runtime_dir.join("earshot-live.py.tmp");
            if std::fs::write(&tmp, EMBEDDED_EARSHOT_SCRIPT).is_ok() {
                let _ = std::fs::rename(&tmp, &materialized);
            }
        }
        if materialized.is_file() {
            return Some(materialized);
        }
    }
    None
}

fn find_python_for_mlx() -> String {
    #[cfg(windows)]
    {
        return "python".to_owned();
    }
    #[cfg(not(windows))]
    {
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
}

fn enriched_path() -> String {
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        dirs.push(dir.to_path_buf());
        dirs.push(dir.join("bin"));
    }
    #[cfg(windows)]
    {
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            let links = PathBuf::from(&local).join("Microsoft\\WinGet\\Links");
            if links.is_dir() {
                dirs.push(links);
            }
        }
        if let Ok(home) = std::env::var("USERPROFILE") {
            let scoop = PathBuf::from(&home).join("scoop\\shims");
            if scoop.is_dir() {
                dirs.push(scoop);
            }
        }
        for common in [
            "C:\\ProgramData\\chocolatey\\bin",
            "C:\\ffmpeg\\bin",
            "C:\\Program Files\\ffmpeg\\bin",
        ] {
            let p = PathBuf::from(common);
            if p.is_dir() {
                dirs.push(p);
            }
        }
    }
    #[cfg(not(windows))]
    {
        for p in ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin", "/bin"] {
            dirs.push(PathBuf::from(p));
        }
    }
    if let Some(existing) = std::env::var_os("PATH") {
        dirs.extend(std::env::split_paths(&existing));
    }
    std::env::join_paths(dirs)
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|_| std::env::var("PATH").unwrap_or_default())
}

fn handle_native_event(ev: NativeEvent) {
    let now = Instant::now();
    let mut guard = state()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    match ev {
        NativeEvent::Levels { generation, bands } => {
            if generation != 0 && generation != guard.generation {
                return;
            }
            guard.audio_levels = bands;
            guard.audio_levels_at = Some(now);
        }
        NativeEvent::Ready {
            generation,
            media_path,
        } => {
            if generation != 0 && generation != guard.generation {
                return;
            }
            guard.pts_synced = true;
            if let Some((wait_gen, tx)) = guard.ready_waiter.take()
                && wait_gen == guard.generation
            {
                let _ = tx.send(media_path);
            }
        }
        NativeEvent::ReadyFailed { generation } => {
            if generation != 0 && generation != guard.generation {
                return;
            }
            if guard
                .ready_waiter
                .as_ref()
                .is_some_and(|(wait_gen, _)| *wait_gen == guard.generation)
            {
                guard.ready_waiter = None;
            }
        }
        NativeEvent::Listening { generation } => {
            if generation != 0 && generation != guard.generation {
                return;
            }
            if guard.enabled {
                guard.sync_clock = SyncClock::Running { paused: false };
                guard.status = CaptionStatus::Listening;
            }
        }
        NativeEvent::Live {
            generation,
            start_ms,
            end_ms,
            source,
            target,
            detected_lang,
        } => {
            if (generation != 0 && generation != guard.generation) || !guard.enabled {
                return;
            }
            let target = if is_chinese_lang(&guard.stream_lang) {
                String::new()
            } else {
                target
            };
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
        NativeEvent::Error { generation, detail } => {
            if generation != 0 && generation != guard.generation {
                return;
            }
            if guard.enabled {
                guard.status = CaptionStatus::Error(detail);
            }
        }
    }
}

fn ensure_native_started(guard: &mut EngineState, override_model: Option<&str>) -> bool {
    if guard.native_daemon.is_some() {
        return true;
    }
    let cfg_path = config_file_path();
    let live_path = super::platform_data::resolve_data_dir()
        .ok()
        .map(|d| d.join("live_captions.json"));
    match NativeCaptionDaemon::start(
        override_model,
        cfg_path,
        live_path,
        Arc::new(handle_native_event),
    ) {
        Ok(daemon) => {
            guard.native_daemon = Some(daemon);
            true
        }
        Err(err) => {
            log::warn!("Native transcribe.cpp daemon unavailable, falling back: {err}");
            false
        }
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
        if let Some(ref mut daemon) = guard.native_daemon {
            daemon.stop_stream();
        }
        let _ = send_daemon_json(guard, &serde_json::json!({ "cmd": "stop" }));
        guard.status = CaptionStatus::Off;
        return None;
    }

    let Some(url) = guard.stream_url.clone() else {
        if let Some(ref mut daemon) = guard.native_daemon {
            daemon.stop_stream();
        }
        let _ = send_daemon_json(guard, &serde_json::json!({ "cmd": "stop" }));
        guard.status = CaptionStatus::Listening;
        return None;
    };

    let chinese = is_chinese_lang(&guard.stream_lang);
    let source = guard.stream_lang.clone();
    let cfg = translator::CaptionsConfig::load(config_file_path().as_deref());
    let override_model = (!cfg.asr_model.is_empty()).then_some(cfg.asr_model.as_str());

    // Primary path: pure-Rust native `transcribe.cpp` (`cohere-transcribe-2.0-nano-Q8_0.gguf`)
    // or OpenAI/Groq-compatible cloud ASR (`/audio/transcriptions`).
    let want_cloud_asr = cfg.has_cloud_asr();
    let want_cohere_local = cfg.asr_mode != "cloud"
        && (cfg.asr_provider.is_empty() || cfg.asr_provider == "cohere_q8")
        && transcribe_ffi::is_cohere_supported_lang(&source)
        && transcribe_ffi::is_native_available(override_model);
    let can_use_native = want_cloud_asr || want_cohere_local;
    if can_use_native && ensure_native_started(guard, override_model) {
        let _ = send_daemon_json(guard, &serde_json::json!({ "cmd": "stop" }));
        let rx = if tee {
            let (tx, rx) = mpsc::channel();
            guard.ready_waiter = Some((run_gen, tx));
            Some(rx)
        } else {
            None
        };
        let path_env = enriched_path();
        if let Some(ref mut daemon) = guard.native_daemon {
            match daemon.switch_stream(run_gen, &url, &source, true, !chinese, tee, &path_env) {
                Ok(()) => {
                    guard.active_is_native = true;
                    guard.status = CaptionStatus::Starting;
                    return rx;
                }
                Err(err) => {
                    guard.ready_waiter = None;
                    guard.status = CaptionStatus::Error(err);
                    return None;
                }
            }
        }
    }

    // Fallback path: Python `earshot-live.py` (`Qwen3-ASR-0.6B-8bit` / `mlx_whisper`)
    // for non-14 languages (e.g. `ru`) on macOS, or surface an actionable error instead of a cryptic script failure.
    if let Some(ref mut daemon) = guard.native_daemon {
        daemon.stop_stream();
    }
    guard.active_is_native = false;

    if cfg.asr_mode == "cloud" && !want_cloud_asr {
        guard.status = CaptionStatus::Error("请先在「设置 → AI 模型」填写云端 ASR 的 API Key 与地址".to_owned());
        return None;
    }
    if cfg!(not(target_os = "macos"))
        && matches!(cfg.asr_provider.as_str(), "qwen3_mlx" | "whisper_mlx")
    {
        guard.status = CaptionStatus::Error(
            "MLX 引擎仅支持 Apple Silicon Mac，请切换 Cohere 本地模型或云端 ASR".to_owned(),
        );
        return None;
    }
    if cfg.asr_mode != "cloud"
        && (cfg.asr_provider.is_empty() || cfg.asr_provider == "cohere_q8")
        && transcribe_ffi::is_cohere_supported_lang(&source)
    {
        if transcribe_ffi::find_gguf_model_path(override_model).is_none() {
            guard.status = CaptionStatus::Error(
                "请先在「设置 → AI 模型」一键下载本地语音模型，或切换云端 ASR".to_owned(),
            );
            return None;
        }
        if transcribe_ffi::find_runtime_dir().is_none() {
            guard.status = CaptionStatus::Error(
                "未检测到本地 transcribe 运行时，请重新安装最新版本或切换云端 ASR".to_owned(),
            );
            return None;
        }
    }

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
    // behind ASR, locking captions to `mpv`'s `time-pos` with zero drift.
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
        // Chinese channels default to real-time captions OFF (avoids overlapping burned-in TV subs
        // and skips the 3.5s HLS tee for instant zapping); foreign channels follow user preference.
        let want_enabled = !is_chinese_lang(&lang) && guard.foreign_pref_enabled;
        guard.enabled = want_enabled;
        guard.stream_url = Some(url);
        guard.stream_lang = lang;
        if !guard.enabled {
            let _ = sync_worker_locked(&mut guard, false);
            return None;
        }
        sync_worker_locked(&mut guard, true)?
    };
    rx.recv_timeout(Duration::from_millis(10_000)).ok()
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
    if url.is_some() {
        guard.enabled = !is_chinese_lang(&lang) && guard.foreign_pref_enabled;
    }
    guard.stream_url = url;
    guard.stream_lang = lang;
    let _ = sync_worker_locked(&mut guard, false);
}

pub(crate) fn set_enabled(enabled: bool) -> bool {
    let mut guard = state()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if guard.enabled == enabled {
        return guard.enabled;
    }
    guard.enabled = enabled;
    if !is_chinese_lang(&guard.stream_lang) {
        guard.foreign_pref_enabled = enabled;
    }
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
        if guard.active_is_native {
            if let Some(ref daemon) = guard.native_daemon {
                daemon.set_asr_enabled(enabled);
            }
        } else {
            let _ = send_daemon_json(
                &mut guard,
                &serde_json::json!({ "cmd": "asr", "enabled": enabled }),
            );
        }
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
    guard.active_is_native = false;
    if let Some(mut daemon) = guard.native_daemon.take() {
        daemon.stop_stream();
    }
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
    let model_download = match &guard.model_download {
        AsrModelDownloadState::Downloading { .. } => guard.model_download.clone(),
        _ => {
            if transcribe_ffi::find_gguf_model_path(None).is_some() {
                AsrModelDownloadState::Ready
            } else {
                guard.model_download.clone()
            }
        }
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
        model_download,
        llm_test: guard.llm_test.clone(),
    }
}

/// Returns `true` when the local Cohere GGUF model is already installed on disk.
pub(crate) fn is_model_ready() -> bool {
    let guard = state()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    matches!(guard.model_download, AsrModelDownloadState::Ready)
}

/// Returns `true` while an onboarding staggered pre-download is waiting to start
/// or actively downloading in the background.
pub(crate) fn is_model_download_active() -> bool {
    let guard = state()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    guard.onboarding_predownload_pending
        || matches!(guard.model_download, AsrModelDownloadState::Downloading { .. })
}

/// Schedules a staggered background pre-download after first-run onboarding so the
/// initial live stream gets full startup bandwidth before pulling the 503 MB model.
/// Network failures stay silent (`NotInstalled`) until the user explicitly requests captions.
pub(crate) fn schedule_onboarding_model_download() {
    if cfg!(feature = "test-support") {
        return;
    }
    {
        let mut guard = state()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if matches!(
            guard.model_download,
            AsrModelDownloadState::Ready | AsrModelDownloadState::Downloading { .. }
        ) || guard.onboarding_predownload_pending
        {
            return;
        }
        guard.onboarding_predownload_pending = true;
    }
    let _ = std::thread::Builder::new()
        .name("zap-asr-onboarding-delay".to_owned())
        .spawn(move || {
            std::thread::sleep(Duration::from_secs(4));
            let still_wanted = {
                let mut guard = state()
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                let wanted = guard.onboarding_predownload_pending;
                guard.onboarding_predownload_pending = false;
                wanted
            };
            if still_wanted {
                start_model_download_inner(true);
            }
        });
}

/// Starts (or resumes) the background download of `cohere-transcribe-2.0-nano-Q8_0.gguf`.
pub(crate) fn start_model_download() {
    {
        let mut guard = state()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.onboarding_predownload_pending = false;
    }
    start_model_download_inner(false);
}

fn start_model_download_inner(silent_on_fail: bool) {
    let cancel = {
        let mut guard = state()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if matches!(guard.model_download, AsrModelDownloadState::Downloading { .. }) {
            return;
        }
        if transcribe_ffi::find_gguf_model_path(None).is_some() {
            guard.model_download = AsrModelDownloadState::Ready;
            return;
        }
        let flag = Arc::new(AtomicBool::new(false));
        guard.download_cancel = Some(Arc::clone(&flag));
        guard.model_download = AsrModelDownloadState::Downloading {
            downloaded_mb: 0,
            total_mb: 503,
            percent: 0,
        };
        flag
    };

    let _ = std::thread::Builder::new()
        .name("zap-asr-model-download".to_owned())
        .spawn(move || {
            let outcome = model_downloader::download_default_cohere_q8(
                Arc::clone(&cancel),
                |progress| {
                    let mut guard = state()
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    if matches!(guard.model_download, AsrModelDownloadState::Downloading { .. }) {
                        guard.model_download = AsrModelDownloadState::Downloading {
                            downloaded_mb: progress.downloaded_mb,
                            total_mb: progress.total_mb,
                            percent: progress.percent,
                        };
                    }
                },
            );

            let mut guard = state()
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            guard.download_cancel = None;
            match outcome {
                Ok(_path) => {
                    guard.model_download = AsrModelDownloadState::Ready;
                    // Hot-upgrade active captions from fallback onto native Cohere Q8_0 immediately!
                    if guard.enabled && guard.stream_url.is_some() && !guard.active_is_native {
                        let _ = sync_worker_locked(&mut guard, false);
                    }
                }
                Err(model_downloader::DownloadError::Cancelled) => {
                    guard.model_download = AsrModelDownloadState::NotInstalled;
                }
                Err(model_downloader::DownloadError::Failed(msg)) => {
                    if silent_on_fail {
                        log::warn!("Onboarding ASR pre-download deferred silently: {msg}");
                        guard.model_download = AsrModelDownloadState::NotInstalled;
                    } else {
                        guard.model_download = AsrModelDownloadState::Failed(msg);
                    }
                }
            }
        });
}

/// Cancels an active model download cleanly (retaining `.part` bytes for resume).
pub(crate) fn cancel_model_download() {
    let mut guard = state()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    guard.onboarding_predownload_pending = false;
    if let Some(flag) = guard.download_cancel.take() {
        flag.store(true, Ordering::SeqCst);
    }
    if matches!(guard.model_download, AsrModelDownloadState::Downloading { .. }) {
        guard.model_download = AsrModelDownloadState::NotInstalled;
    }
}

fn config_file_path() -> Option<PathBuf> {
    let dir = super::platform_data::resolve_data_dir().ok()?;
    Some(dir.join("captions_config.json"))
}

fn health_cache_path() -> Option<PathBuf> {
    if cfg!(feature = "test-support") {
        return None;
    }
    let dir = super::platform_data::resolve_data_dir().ok()?;
    Some(dir.join("channel_health.json"))
}

pub(crate) fn health_probe_snapshot() -> HealthProbeSnapshot {
    let guard = state()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut fast = 0;
    let mut slow = 0;
    let mut dead = 0;
    for entry in guard.health_entries.values() {
        match entry.status {
            HealthStatus::Fast => fast += 1,
            HealthStatus::Slow => slow += 1,
            HealthStatus::Dead => dead += 1,
        }
    }
    HealthProbeSnapshot {
        running: guard.health_running,
        done: guard.health_done,
        total: guard.health_total,
        fast,
        slow,
        dead,
        entries: guard.health_entries.clone(),
        community_by_hash: guard.community_health.clone(),
    }
}

pub(crate) fn refresh_community_health() {
    if cfg!(feature = "test-support") {
        return;
    }
    {
        let mut guard = state()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if guard.community_fetched {
            return;
        }
        guard.community_fetched = true;
    }
    let _ = std::thread::Builder::new()
        .name("zap-community-health".to_owned())
        .spawn(|| {
            let map = health_probe::fetch_community_health_snapshot();
            if !map.is_empty() {
                let mut guard = state()
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                guard.community_health = map;
            }
        });
}

pub(crate) fn start_health_probe(urls: Vec<String>) {
    let mut deduped = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for u in urls {
        let trimmed = u.trim();
        if (trimmed.starts_with("http://") || trimmed.starts_with("https://"))
            && seen.insert(trimmed.to_owned())
        {
            deduped.push(trimmed.to_owned());
        }
    }
    if deduped.is_empty() {
        return;
    }

    let (cancel, queue) = {
        let mut guard = state()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(prev) = guard.health_cancel.take() {
            prev.store(true, Ordering::SeqCst);
        }
        let now_sec = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let cutoff = now_sec.saturating_sub(6 * 3600);
        // Prioritize unchecked or stale channels first; if every channel is already fresh, re-probe all.
        let pending: Vec<String> = deduped
            .iter()
            .filter(|u| {
                guard
                    .health_entries
                    .get(u.as_str())
                    .is_none_or(|e| e.from_community || e.checked_at_unix < cutoff)
            })
            .cloned()
            .collect();
        let to_probe = if pending.is_empty() { deduped } else { pending };
        let flag = Arc::new(AtomicBool::new(false));
        guard.health_cancel = Some(Arc::clone(&flag));
        guard.health_running = true;
        guard.health_done = 0;
        guard.health_total = to_probe.len();
        (flag, to_probe)
    };

    let _ = std::thread::Builder::new()
        .name("zap-health-probe".to_owned())
        .spawn(move || {
            let batch_buf = Arc::new(Mutex::new(Vec::<(String, ChannelHealthEntry)>::new()));
            let sink_buf = Arc::clone(&batch_buf);
            health_probe::probe_urls(
                queue,
                Arc::clone(&cancel),
                Arc::new(move |url, entry| {
                    let flush_batch = {
                        let mut sink = sink_buf
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner);
                        sink.push((url.clone(), entry.clone()));
                        if sink.len() >= 40 {
                            Some(std::mem::take(&mut *sink))
                        } else {
                            None
                        }
                    };
                    let (snapshot_inc, should_report) = {
                        let mut guard = state()
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner);
                        guard.health_entries.insert(url, entry);
                        guard.health_done = guard.health_done.saturating_add(1);
                        let snap = flush_batch
                            .as_ref()
                            .map(|_| guard.health_entries.clone());
                        (snap, guard.telemetry_enabled)
                    };
                    if let Some(snap) = snapshot_inc
                        && let Some(path) = health_cache_path()
                    {
                        health_probe::save_health_cache(&path, &snap);
                    }
                    if should_report && let Some(batch) = flush_batch {
                        let _ = std::thread::Builder::new()
                            .name("zap-telemetry-batch".to_owned())
                            .spawn(move || {
                                health_probe::report_health_telemetry(&batch);
                            });
                    }
                }),
            );
            let (snapshot_to_save, should_report) = {
                let mut guard = state()
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                guard.health_running = false;
                guard.health_cancel = None;
                (guard.health_entries.clone(), guard.telemetry_enabled)
            };
            if let Some(path) = health_cache_path() {
                health_probe::save_health_cache(&path, &snapshot_to_save);
            }
            let remaining = batch_buf
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .clone();
            if should_report && !remaining.is_empty() {
                health_probe::report_health_telemetry(&remaining);
                let fresh = health_probe::fetch_community_health_snapshot();
                if !fresh.is_empty() {
                    let mut guard = state()
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    guard.community_health = fresh;
                }
            }
        });
}

pub(crate) fn cancel_health_probe() {
    let mut guard = state()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(flag) = guard.health_cancel.take() {
        flag.store(true, Ordering::SeqCst);
    }
    guard.health_running = false;
}

pub(crate) fn discover_catalog_snapshot(source: &str) -> DiscoverCatalogSnapshot {
    let guard = state()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let items = guard
        .discover_catalogs
        .get(source)
        .cloned()
        .unwrap_or_default();
    let subscribed_urls = guard
        .discover_subscribed
        .iter()
        .map(|e| e.stream_url.clone())
        .collect();
    DiscoverCatalogSnapshot {
        loading: guard.discover_loading.as_deref() == Some(source),
        source: source.to_owned(),
        items,
        subscribed_urls,
        subscribed_count: guard.discover_subscribed.len(),
        error: guard.discover_error.clone(),
    }
}

pub(crate) fn discover_cache_hours() -> u32 {
    state()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .discover_cache_hours
}

pub(crate) fn set_discover_cache_hours(hours: u32) -> u32 {
    let clamped = hours.clamp(1, 168);
    let mut guard = state()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    guard.discover_cache_hours = clamped;
    save_style(&guard);
    guard.discover_cache_hours
}

pub(crate) fn load_discover_catalog(source: &'static str, force_refresh: bool) {
    let ttl_hours = {
        let mut guard = state()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if !force_refresh && guard.discover_catalogs.contains_key(source) {
            return;
        }
        if guard.discover_loading.as_deref() == Some(source) {
            return;
        }
        guard.discover_loading = Some(source.to_owned());
        guard.discover_error = None;
        guard.discover_cache_hours
    };
    let _ = std::thread::Builder::new()
        .name("zap-discover-catalog".to_owned())
        .spawn(move || {
            let outcome = super::platform_data::resolve_data_dir()
                .map_err(|e| e.to_string())
                .and_then(|dir| {
                    discover_fetch::fetch_catalog_items(source, &dir, force_refresh, ttl_hours)
                });
            let mut guard = state()
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if guard.discover_loading.as_deref() == Some(source) {
                guard.discover_loading = None;
            }
            match outcome {
                Ok(items) => {
                    guard.discover_catalogs.insert(source.to_owned(), items);
                    guard.discover_error = None;
                }
                Err(err) => {
                    guard.discover_error = Some(err);
                }
            }
        });
}

pub(crate) fn toggle_discover_subscribe(entry: DiscoverEntry) -> usize {
    let mut guard = state()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let subscribed_now = if let Some(pos) = guard
        .discover_subscribed
        .iter()
        .position(|e| e.stream_url == entry.stream_url)
    {
        guard.discover_subscribed.remove(pos);
        false
    } else {
        let item = discover_fetch::item_from_entry(&entry);
        guard.taste_profile.record_discover_engagement(&item, 1.5);
        guard.discover_subscribed.push(entry);
        true
    };
    let entries = guard.discover_subscribed.clone();
    let profile_to_save = subscribed_now.then(|| guard.taste_profile.clone());
    drop(guard);
    if let Ok(dir) = super::platform_data::resolve_data_dir() {
        let _ = discover_fetch::save_subscribed_entries(&dir, &entries);
        if let Some(profile) = profile_to_save {
            discover_fetch::save_taste_profile(&dir, &profile);
        }
    }
    entries.len()
}

pub(crate) fn subscribe_discover_batch(batch: Vec<DiscoverEntry>) -> usize {
    let mut guard = state()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    for entry in batch {
        if !guard
            .discover_subscribed
            .iter()
            .any(|e| e.stream_url == entry.stream_url)
        {
            guard.discover_subscribed.push(entry);
        }
    }
    let entries = guard.discover_subscribed.clone();
    drop(guard);
    if let Ok(dir) = super::platform_data::resolve_data_dir() {
        let _ = discover_fetch::save_subscribed_entries(&dir, &entries);
    }
    entries.len()
}

pub(crate) fn stage_discover_subscriptions_for_import() -> bool {
    let entries = state()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .discover_subscribed
        .clone();
    if entries.is_empty() {
        return false;
    }
    let Ok(dir) = super::platform_data::resolve_data_dir() else {
        return false;
    };
    let Ok(path) = discover_fetch::save_subscribed_entries(&dir, &entries) else {
        return false;
    };
    let mut guard = state()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    guard.discover_state = DiscoverPackState::Ready {
        path: path.to_string_lossy().into_owned(),
        name: "发现订阅".to_owned(),
    };
    true
}

pub(crate) fn take_ready_discover_pack() -> Option<(String, String)> {
    let mut guard = state()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let ready = match &guard.discover_state {
        DiscoverPackState::Ready { path, name, .. } => Some((path.clone(), name.clone())),
        _ => None,
    };
    if ready.is_some() {
        guard.discover_state = DiscoverPackState::Idle;
    }
    ready
}

pub(crate) fn stage_discover_preview(entry: DiscoverEntry) {
    let profile_to_save = {
        let mut guard = state()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let item = discover_fetch::item_from_entry(&entry);
        guard.taste_profile.record_discover_engagement(&item, 0.8);
        guard.discover_preview_active = Some(entry.clone());
        guard.discover_preview_pending = Some(entry);
        guard.taste_profile.clone()
    };
    if !cfg!(feature = "test-support")
        && let Ok(dir) = super::platform_data::resolve_data_dir()
    {
        discover_fetch::save_taste_profile(&dir, &profile_to_save);
    }
}

pub(crate) fn rank_discover_for_you(
    entries: Vec<DiscoverEntry>,
    preferred_lang: &str,
) -> Vec<DiscoverEntry> {
    let (profile, health_local, health_comm) = {
        let guard = state()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        (
            guard.taste_profile.clone(),
            guard.health_entries.clone(),
            guard.community_health.clone(),
        )
    };
    let mut health_scores: HashMap<String, f64> = HashMap::new();
    let mut by_url: HashMap<String, DiscoverEntry> = HashMap::with_capacity(entries.len());
    let mut items = Vec::with_capacity(entries.len());
    for entry in entries {
        let status = health_local.get(&entry.stream_url).or_else(|| {
            if health_comm.is_empty() {
                None
            } else {
                health_comm.get(&crate::host::url_sha256_hex(&entry.stream_url))
            }
        });
        if let Some(h) = status {
            let val = match h.status {
                HealthStatus::Fast => 0.95,
                HealthStatus::Slow => 0.55,
                HealthStatus::Dead => 0.05,
            };
            health_scores.insert(entry.stream_url.clone(), val);
        }
        items.push(discover_fetch::item_from_entry(&entry));
        by_url.insert(entry.stream_url.clone(), entry);
    }
    let ranked = profile.rank_discover_items(&items, &health_scores, preferred_lang);
    ranked
        .into_iter()
        .filter_map(|it| by_url.remove(&it.stream_url))
        .collect()
}

pub(crate) fn take_discover_preview() -> Option<DiscoverEntry> {
    let mut guard = state()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    guard.discover_preview_pending.take()
}

pub(crate) fn active_discover_preview() -> Option<DiscoverEntry> {
    let guard = state()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    guard.discover_preview_active.clone()
}

pub(crate) fn clear_discover_preview() {
    let mut guard = state()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    guard.discover_preview_pending = None;
    guard.discover_preview_active = None;
}

pub(crate) fn load_ai_model_config() -> AiModelConfig {
    model_config::load_ai_config(config_file_path().as_deref())
}

pub(crate) fn save_ai_model_config(cfg: AiModelConfig) -> Result<(), String> {
    let path = config_file_path().ok_or_else(|| "Cannot resolve data directory".to_owned())?;
    model_config::save_ai_config(&path, &cfg)?;
    let mut guard = state()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    guard.llm_test = ModelTestStatus::Idle;
    // Hot-reload active stream if captions are running so new ASR/LLM settings take effect immediately.
    if guard.enabled && guard.stream_url.is_some() {
        let _ = sync_worker_locked(&mut guard, false);
    }
    Ok(())
}

pub(crate) fn start_llm_connection_test(cfg: AiModelConfig) {
    {
        let mut guard = state()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if matches!(guard.llm_test, ModelTestStatus::Testing) {
            return;
        }
        guard.llm_test = ModelTestStatus::Testing;
    }
    let _ = std::thread::Builder::new()
        .name("zap-llm-conn-test".to_owned())
        .spawn(move || {
            let outcome = model_config::run_llm_connection_test(&cfg);
            let mut guard = state()
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            guard.llm_test = match outcome {
                Ok(ms) => ModelTestStatus::Ok(ms),
                Err(err) => ModelTestStatus::Err(err),
            };
        });
}

pub(crate) fn start_fetch_provider_models(provider_id: String, endpoint: String, api_key: String) {
    {
        let mut guard = state()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if guard.model_list_provider == provider_id
            && matches!(guard.model_list, ModelListState::Loading)
        {
            return;
        }
        guard.model_list_provider = provider_id.clone();
        guard.model_list = ModelListState::Loading;
    }
    let _ = std::thread::Builder::new()
        .name("zap-fetch-models".to_owned())
        .spawn(move || {
            let outcome = model_config::fetch_provider_models(&endpoint, &api_key);
            let mut guard = state()
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if guard.model_list_provider == provider_id {
                guard.model_list = match outcome {
                    Ok(models) => ModelListState::Loaded(models),
                    Err(err) => ModelListState::Err(err),
                };
            }
        });
}

pub(crate) fn provider_models_snapshot(provider_id: &str) -> ModelListState {
    let guard = state()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if guard.model_list_provider == provider_id {
        guard.model_list.clone()
    } else {
        ModelListState::Idle
    }
}

pub(crate) fn preview_tts_voice(cfg: AiModelConfig) {
    model_config::preview_tts_sample(&cfg);
}

pub(crate) fn open_external_url(url: &str) {
    let trimmed = url.trim();
    if !trimmed.starts_with("https://") && !trimmed.starts_with("http://") {
        return;
    }
    #[cfg(target_os = "macos")]
    {
        let _ = Command::new("open").arg(trimmed).spawn();
    }
    #[cfg(target_os = "linux")]
    {
        let _ = Command::new("xdg-open").arg(trimmed).spawn();
    }
    #[cfg(target_os = "windows")]
    {
        let _ = Command::new("cmd")
            .args(["/C", "start", ""])
            .arg(trimmed)
            .spawn();
    }
}

pub(crate) fn backend_summary() -> String {
    let cfg = translator::CaptionsConfig::load(config_file_path().as_deref());
    let override_model = (!cfg.asr_model.is_empty()).then_some(cfg.asr_model.as_str());
    let mt_label = if cfg.llm_mode == "local" && cfg.has_llm_api() {
        format!("Local · {}", cfg.llm_model_name())
    } else if cfg.has_llm_api() {
        cfg.llm_model_name().to_owned()
    } else {
        "Google".to_owned()
    };
    let asr_label = if cfg.has_cloud_asr() {
        let model = if cfg.asr_model.is_empty() {
            "whisper-1"
        } else {
            cfg.asr_model.as_str()
        };
        format!("Cloud ASR ({model})")
    } else if cfg.asr_provider == "whisper_mlx" {
        "Whisper Turbo (MLX)".to_owned()
    } else if cfg.asr_provider == "qwen3_mlx" {
        "Qwen3-ASR 0.6B".to_owned()
    } else {
        let guard = state()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(ref daemon) = guard.native_daemon {
            format!("Cohere 2 Nano Q8 ({})", daemon.backend_label())
        } else if transcribe_ffi::is_native_available(override_model) {
            "Cohere 2 Nano Q8 (GGUF)".to_owned()
        } else {
            "Qwen3-ASR 0.6B".to_owned()
        }
    };
    format!("{asr_label} + {mt_label}")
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

    #[test]
    fn find_script_path_and_enriched_path_resolve_cleanly() {
        let script = find_script_path().expect("earshot-live.py should always resolve or materialize");
        assert!(script.is_file());
        let path_val = enriched_path();
        assert!(!path_val.is_empty());
        assert!(std::env::split_paths(&path_val).next().is_some());
    }
}
