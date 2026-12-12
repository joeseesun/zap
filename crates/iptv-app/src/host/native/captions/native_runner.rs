// [INPUT]: depends on `std::process::Command` (`ffmpeg` on desktop) or Android Media3 `CaptionAudioTap` JNI PCM stream, `super::audio_dsp`, `super::transcribe_ffi`, and `super::translator`.
// [OUTPUT]: exports `NativeCaptionDaemon` (zero-Python persistent warm `cohere-transcribe-2.0-nano-Q8_0.gguf` / cloud ASR + 24-band FFT + HLS/PCM tee + translator) and Android JNI PCM tap entry points.
// [POS]: pure-Rust real-time caption runtime under `crates/iptv-app/src/host/native/captions`.
// [PROTOCOL]: Update this header on change, then check ../../../../../GEMINI.md

use std::collections::VecDeque;
#[cfg(not(target_os = "android"))]
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Child;
#[cfg(not(target_os = "android"))]
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[cfg(target_os = "android")]
struct AndroidPcmTap {
    active: AtomicBool,
    tx: Mutex<Option<std::sync::mpsc::SyncSender<Vec<u8>>>>,
}

#[cfg(target_os = "android")]
fn android_pcm_tap() -> &'static AndroidPcmTap {
    static ANDROID_PCM_TAP: std::sync::OnceLock<AndroidPcmTap> = std::sync::OnceLock::new();
    ANDROID_PCM_TAP.get_or_init(|| AndroidPcmTap {
        active: AtomicBool::new(false),
        tx: Mutex::new(None),
    })
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_hantekllc_iptvrs_host_CaptionAudioTap_isActive(
    _env: jni::JNIEnv<'_>,
    _class: jni::objects::JClass<'_>,
) -> jni::sys::jboolean {
    u8::from(android_pcm_tap().active.load(Ordering::Relaxed))
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_hantekllc_iptvrs_host_CaptionAudioTap_pushPcm16k(
    env: jni::JNIEnv<'_>,
    _class: jni::objects::JClass<'_>,
    data: jni::objects::JByteArray<'_>,
) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let tap = android_pcm_tap();
        if !tap.active.load(Ordering::Relaxed) {
            return;
        }
        let Ok(bytes) = env.convert_byte_array(&data) else {
            return;
        };
        if bytes.len() != FRAME_BYTES {
            return;
        }
        if let Ok(guard) = tap.tx.lock()
            && let Some(tx) = guard.as_ref()
        {
            let _ = tx.try_send(bytes);
        }
    }));
}

enum PcmSource {
    #[cfg(not(target_os = "android"))]
    Pipe(std::process::ChildStdout),
    #[cfg(target_os = "android")]
    Channel(std::sync::mpsc::Receiver<Vec<u8>>),
}

impl PcmSource {
    fn next_frame(&mut self) -> Option<Vec<u8>> {
        match self {
            #[cfg(not(target_os = "android"))]
            Self::Pipe(stdout) => {
                let mut frame = vec![0u8; FRAME_BYTES];
                stdout.read_exact(&mut frame).ok()?;
                Some(frame)
            }
            #[cfg(target_os = "android")]
            Self::Channel(rx) => rx.recv().ok(),
        }
    }
}

use super::audio_dsp::{
    FRAME_BYTES, SAMPLE_RATE, SpectrumAnalyzer, VadSegmenter, cjk_ratio, is_hallucination,
};
use super::transcribe_ffi::{NativeAsrSession, find_gguf_model_path, find_runtime_dir};
use super::translator::{CaptionTranslator, CaptionsConfig};

pub(super) enum NativeEvent {
    Levels {
        generation: u64,
        bands: [u8; 24],
    },
    Ready {
        generation: u64,
        media_path: String,
    },
    ReadyFailed {
        generation: u64,
    },
    Listening {
        generation: u64,
    },
    Live {
        generation: u64,
        start_ms: i64,
        end_ms: i64,
        source: String,
        target: String,
        detected_lang: String,
    },
    Error {
        generation: u64,
        detail: String,
    },
}

struct AsrJob {
    generation: u64,
    start_ms: i64,
    end_ms: i64,
    pcm_f32: Vec<f32>,
    source_lang: String,
    translate_enabled: bool,
    target_lang: String,
    cfg: CaptionsConfig,
    asr_active: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
}

struct JobQueueState {
    jobs: VecDeque<AsrJob>,
    shutdown: bool,
    active_gen: u64,
}

struct JobQueue {
    inner: Mutex<JobQueueState>,
    cv: Condvar,
}

impl JobQueue {
    fn new() -> Self {
        Self {
            inner: Mutex::new(JobQueueState {
                jobs: VecDeque::new(),
                shutdown: false,
                active_gen: 0,
            }),
            cv: Condvar::new(),
        }
    }

    fn set_active_gen(&self, generation: u64) {
        let mut st = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        st.active_gen = generation;
        st.jobs.clear();
        self.cv.notify_all();
    }

    fn push(&self, job: AsrJob, max_len: usize) {
        let mut st = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if st.shutdown || job.generation != st.active_gen {
            return;
        }
        while st.jobs.len() >= max_len {
            st.jobs.pop_front();
        }
        st.jobs.push_back(job);
        self.cv.notify_one();
    }

    fn pop_blocking(&self) -> Option<AsrJob> {
        let mut st = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        loop {
            if st.shutdown {
                return None;
            }
            if let Some(job) = st.jobs.pop_front() {
                if job.generation == st.active_gen {
                    return Some(job);
                }
                continue;
            }
            st = self
                .cv
                .wait(st)
                .unwrap_or_else(std::sync::PoisonError::into_inner);
        }
    }

    fn shutdown(&self) {
        let mut st = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        st.shutdown = true;
        st.jobs.clear();
        self.cv.notify_all();
    }
}

struct ActiveStream {
    stop: Arc<AtomicBool>,
    asr_active: Arc<AtomicBool>,
    child: Option<Child>,
    sync_dir: Option<PathBuf>,
}

impl ActiveStream {
    fn stop_and_cleanup(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        #[cfg(target_os = "android")]
        {
            let tap = android_pcm_tap();
            tap.active.store(false, Ordering::SeqCst);
            if let Ok(mut guard) = tap.tx.lock() {
                *guard = None;
            }
        }
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        if let Some(dir) = self.sync_dir.take() {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

impl Drop for ActiveStream {
    fn drop(&mut self) {
        self.stop_and_cleanup();
    }
}

/// Pure-Rust persistent warm ASR daemon (`libtranscribe` + `cohere-transcribe-2.0-nano-Q8_0.gguf`).
pub(super) struct NativeCaptionDaemon {
    queue: Arc<JobQueue>,
    backend_label: Arc<Mutex<String>>,
    active_stream: Option<ActiveStream>,
    emit: Arc<dyn Fn(NativeEvent) + Send + Sync>,
    config_path: Option<PathBuf>,
    live_json_path: Option<PathBuf>,
}

impl Drop for NativeCaptionDaemon {
    fn drop(&mut self) {
        self.stop_stream();
        self.queue.shutdown();
    }
}

impl NativeCaptionDaemon {
    /// Starts the persistent background ASR/translation worker, pre-warming the GGUF model once.
    pub(super) fn start(
        override_model: Option<&str>,
        config_path: Option<PathBuf>,
        live_json_path: Option<PathBuf>,
        emit: Arc<dyn Fn(NativeEvent) + Send + Sync>,
    ) -> Result<Self, String> {
        cleanup_stale_sync_dirs();
        let runtime_dir = find_runtime_dir();
        let model_path = find_gguf_model_path(override_model);
        let cfg = CaptionsConfig::load(config_path.as_deref());
        if !cfg.has_cloud_asr() && (runtime_dir.is_none() || model_path.is_none()) {
            return Err("未检测到本地 GGUF 模型或云端 ASR 配置".to_owned());
        }

        let queue = Arc::new(JobQueue::new());
        let backend_label = Arc::new(Mutex::new(if cfg.has_cloud_asr() {
            "Cloud ASR".to_owned()
        } else if cfg!(target_os = "macos") {
            "Metal".to_owned()
        } else {
            "Vulkan/CPU".to_owned()
        }));

        let worker_queue = Arc::clone(&queue);
        let worker_backend = Arc::clone(&backend_label);
        let worker_emit = Arc::clone(&emit);
        let worker_live_path = live_json_path.clone();

        std::thread::Builder::new()
            .name("zap-native-asr".to_owned())
            .spawn(move || {
                asr_worker_main(
                    runtime_dir,
                    model_path,
                    worker_queue,
                    worker_backend,
                    worker_emit,
                    worker_live_path,
                );
            })
            .map_err(|e| format!("无法启动原生字幕线程: {e}"))?;

        Ok(Self {
            queue,
            backend_label,
            active_stream: None,
            emit,
            config_path,
            live_json_path,
        })
    }

    pub(super) fn backend_label(&self) -> String {
        self.backend_label
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    pub(super) fn set_asr_enabled(&self, enabled: bool) {
        if let Some(stream) = &self.active_stream {
            stream.asr_active.store(enabled, Ordering::SeqCst);
        }
    }

    pub(super) fn stop_stream(&mut self) {
        self.queue.set_active_gen(0);
        if let Some(mut stream) = self.active_stream.take() {
            stream.stop_and_cleanup();
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn switch_stream(
        &mut self,
        generation: u64,
        url: &str,
        source_lang: &str,
        asr_enabled: bool,
        translate_enabled: bool,
        tee_enabled: bool,
        path_env: &str,
    ) -> Result<(), String> {
        self.stop_stream();
        self.queue.set_active_gen(generation);

        #[cfg(target_os = "android")]
        let (pcm_source, child, sync_dir, m3u8_path): (
            PcmSource,
            Option<Child>,
            Option<PathBuf>,
            Option<PathBuf>,
        ) = {
            let _ = (url, tee_enabled, path_env);
            let (tx, rx) = std::sync::mpsc::sync_channel::<Vec<u8>>(64);
            let tap = android_pcm_tap();
            if let Ok(mut guard) = tap.tx.lock() {
                *guard = Some(tx);
            }
            tap.active.store(true, Ordering::SeqCst);
            (PcmSource::Channel(rx), None, None, None)
        };

        #[cfg(not(target_os = "android"))]
        let (pcm_source, child, sync_dir, m3u8_path): (
            PcmSource,
            Option<Child>,
            Option<PathBuf>,
            Option<PathBuf>,
        ) = {
            let ffmpeg = find_ffmpeg(path_env).ok_or_else(|| {
                if cfg!(windows) {
                    "缺少 ffmpeg（请在终端执行 winget install Gyan.FFmpeg 后重启）".to_owned()
                } else if cfg!(target_os = "macos") {
                    "缺少 ffmpeg（请运行 brew install ffmpeg）".to_owned()
                } else {
                    "缺少 ffmpeg（请先通过系统包管理器安装 ffmpeg）".to_owned()
                }
            })?;

            let mut cmd = Command::new(&ffmpeg);
            cmd.args([
                "-loglevel",
                "error",
                "-user_agent",
                "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36",
                "-reconnect",
                "1",
                "-reconnect_streamed",
                "1",
                "-i",
                url,
            ]);

            let mut sync_dir: Option<PathBuf> = None;
            let mut m3u8_path: Option<PathBuf> = None;
            if tee_enabled {
                let dir = std::env::temp_dir()
                    .join(format!("zap-sync-{}-{generation}", std::process::id()));
                std::fs::create_dir_all(&dir)
                    .map_err(|e| format!("无法创建字幕同步目录: {e}"))?;
                let m3u8 = dir.join("live.m3u8");
                let seg_pat = dir.join("seg_%06d.ts");
                cmd.args([
                    "-map",
                    "0:v:0?",
                    "-map",
                    "0:a:0",
                    "-c",
                    "copy",
                    "-muxdelay",
                    "0",
                    "-muxpreload",
                    "0",
                    "-f",
                    "hls",
                    "-hls_time",
                    "1",
                    "-hls_list_size",
                    "300",
                    "-hls_flags",
                    "delete_segments+temp_file",
                    "-hls_segment_filename",
                ]);
                cmd.arg(&seg_pat);
                cmd.arg(&m3u8);
                sync_dir = Some(dir);
                m3u8_path = Some(m3u8);
            }

            cmd.args([
                "-map",
                "0:a:0",
                "-vn",
                "-ac",
                "1",
                "-ar",
                "16000",
                "-f",
                "s16le",
                "pipe:1",
            ])
            .env("PATH", path_env)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                const CREATE_NO_WINDOW: u32 = 0x0800_0000;
                cmd.creation_flags(CREATE_NO_WINDOW);
            }

            let mut child = cmd.spawn().map_err(|e| format!("无法启动 ffmpeg: {e}"))?;
            let stdout = child
                .stdout
                .take()
                .ok_or_else(|| "无法读取 ffmpeg 音频流".to_owned())?;
            (PcmSource::Pipe(stdout), Some(child), sync_dir, m3u8_path)
        };

        let stop = Arc::new(AtomicBool::new(false));
        let asr_active = Arc::new(AtomicBool::new(asr_enabled));
        let cfg = CaptionsConfig::load(self.config_path.as_deref());
        let target_lang = cfg.target_lang.clone();

        let r_stop = Arc::clone(&stop);
        let r_asr = Arc::clone(&asr_active);
        let r_queue = Arc::clone(&self.queue);
        let r_emit = Arc::clone(&self.emit);
        let r_src = source_lang.to_owned();
        let max_q = if tee_enabled && !cfg!(target_os = "android") {
            24
        } else {
            2
        };

        std::thread::Builder::new()
            .name(format!("zap-pcm-vad-{generation}"))
            .spawn(move || {
                pcm_reader_loop(
                    pcm_source,
                    generation,
                    r_src,
                    translate_enabled,
                    target_lang,
                    cfg,
                    m3u8_path,
                    max_q,
                    r_asr,
                    r_stop,
                    r_queue,
                    r_emit,
                );
            })
            .map_err(|e| format!("无法启动 PCM 采集线程: {e}"))?;

        self.active_stream = Some(ActiveStream {
            stop,
            asr_active,
            child,
            sync_dir,
        });
        let _ = &self.live_json_path;
        Ok(())
    }
}

#[allow(clippy::too_many_arguments)]
fn pcm_reader_loop(
    mut source: PcmSource,
    generation: u64,
    source_lang: String,
    translate_enabled: bool,
    target_lang: String,
    cfg: CaptionsConfig,
    m3u8_path: Option<PathBuf>,
    max_q: usize,
    asr_active: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    queue: Arc<JobQueue>,
    emit: Arc<dyn Fn(NativeEvent) + Send + Sync>,
) {
    let mut spectrum = SpectrumAnalyzer::new();
    let mut vad = VadSegmenter::new();
    let mut first_audio = false;
    let mut ready_emitted = false;
    let started_at = Instant::now();

    while !stop.load(Ordering::Relaxed) {
        let Some(frame) = source.next_frame() else {
            break;
        };
        if stop.load(Ordering::Relaxed) {
            break;
        }
        if !first_audio {
            first_audio = true;
            if asr_active.load(Ordering::Relaxed) {
                emit(NativeEvent::Listening { generation });
            }
        }

        let bands = spectrum.compute(&frame);
        emit(NativeEvent::Levels { generation, bands });

        let asr_on = asr_active.load(Ordering::Relaxed);
        if let Some(seg) = vad.push_frame(frame, asr_on) {
            queue.push(
                AsrJob {
                    generation,
                    start_ms: seg.start_ms,
                    end_ms: seg.end_ms,
                    pcm_f32: seg.pcm_f32,
                    source_lang: source_lang.clone(),
                    translate_enabled,
                    target_lang: target_lang.clone(),
                    cfg: cfg.clone(),
                    asr_active: Arc::clone(&asr_active),
                    stop: Arc::clone(&stop),
                },
                max_q,
            );
        }

        // Wait until `live.m3u8` has enough completed HLS duration buffered ahead of mpv
        // so VAD + Metal ASR + translation finish BEFORE mpv reaches `start_ms`.
        if !ready_emitted
            && let Some(ref m3u8) = m3u8_path
            && let Ok(text) = std::fs::read_to_string(m3u8)
            && text.contains(".ts")
        {
            let target_head_ms: i64 = if translate_enabled { 4_500 } else { 3_500 };
            let wall_cap = Duration::from_millis(if translate_enabled { 6_500 } else { 5_500 });
            let buffered_ms = hls_buffered_duration_ms(&text);
            if buffered_ms >= target_head_ms || started_at.elapsed() >= wall_cap {
                ready_emitted = true;
                emit(NativeEvent::Ready {
                    generation,
                    media_path: m3u8.to_string_lossy().into_owned(),
                });
            }
        }
    }

    if !ready_emitted && m3u8_path.is_some() && !stop.load(Ordering::Relaxed) {
        emit(NativeEvent::ReadyFailed { generation });
    }

    if !stop.load(Ordering::Relaxed)
        && let Some(seg) = vad.flush(asr_active.load(Ordering::Relaxed))
    {
        queue.push(
            AsrJob {
                generation,
                start_ms: seg.start_ms,
                end_ms: seg.end_ms,
                pcm_f32: seg.pcm_f32,
                source_lang,
                translate_enabled,
                target_lang,
                cfg,
                asr_active,
                stop,
            },
            max_q,
        );
    }
}

fn asr_worker_main(
    runtime_dir: Option<PathBuf>,
    model_path: Option<PathBuf>,
    queue: Arc<JobQueue>,
    backend_label: Arc<Mutex<String>>,
    emit: Arc<dyn Fn(NativeEvent) + Send + Sync>,
    live_json_path: Option<PathBuf>,
) {
    let mut session = match (runtime_dir, model_path) {
        (Some(rd), Some(mp)) => match NativeAsrSession::load(&rd, &mp) {
            Ok(mut s) => {
                *backend_label
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) =
                    s.backend_name().to_owned();
                // Warm up Metal/CPU graph with 250ms silence once at daemon startup.
                let silence = vec![0.0f32; SAMPLE_RATE / 4];
                let _ = s.transcribe_pcm(&silence, "en");
                Some(s)
            }
            Err(err) => {
                log::error!("Native ASR initialization failed: {err}");
                None
            }
        },
        _ => None,
    };

    let mut translator = CaptionTranslator::new().ok();
    let mut prev_gen: u64 = 0;
    let mut prev_source = String::new();

    while let Some(job) = queue.pop_blocking() {
        if job.stop.load(Ordering::Relaxed) || !job.asr_active.load(Ordering::Relaxed) {
            continue;
        }
        if job.generation != prev_gen {
            prev_gen = job.generation;
            prev_source.clear();
        }

        let asr_result = if job.cfg.has_cloud_asr() {
            if let Some(ref engine) = translator {
                engine.transcribe_cloud_audio(&job.pcm_f32, &job.source_lang, &job.cfg)
            } else {
                Err("Cloud ASR HTTP client unavailable".to_owned())
            }
        } else if let Some(ref mut asr) = session {
            asr.transcribe_pcm(&job.pcm_f32, &job.source_lang)
        } else {
            continue;
        };

        let (text, detected_lang) = match asr_result {
            Ok(pair) => pair,
            Err(err) => {
                if err.contains("output truncated") || err.contains("context/generation cap") {
                    log::debug!("skipping truncated/singing ASR segment: {err}");
                    continue;
                }
                if !job.stop.load(Ordering::Relaxed) {
                    emit(NativeEvent::Error {
                        generation: job.generation,
                        detail: err.chars().take(140).collect(),
                    });
                }
                continue;
            }
        };

        if job.stop.load(Ordering::Relaxed) || is_hallucination(&text) {
            continue;
        }

        // On explicitly foreign channels, drop short CJK music hallucinations.
        if job.translate_enabled
            && !matches!(job.source_lang.as_str(), "" | "auto" | "zh")
            && cjk_ratio(&text) >= 0.45
        {
            continue;
        }

        // Decide whether the spoken utterance is already Chinese from the ACTUAL text
        // (`cjk_ratio`), never blindly from the static channel language hint (e.g. CGTN English).
        let already_chinese = job.target_lang.to_ascii_lowercase().starts_with("zh")
            && (!job.translate_enabled || cjk_ratio(&text) >= 0.45);
        let translated = if already_chinese {
            String::new()
        } else if let Some(ref mut engine) = translator {
            engine.translate(&text, &prev_source, &job.target_lang, &job.cfg)
        } else {
            String::new()
        };

        if job.stop.load(Ordering::Relaxed) {
            continue;
        }
        prev_source = text.clone();

        if let Some(ref json_path) = live_json_path {
            write_live_caption_json(
                json_path,
                job.generation,
                job.start_ms,
                job.end_ms,
                &text,
                &translated,
                &detected_lang,
                &job.target_lang,
            );
        }

        emit(NativeEvent::Live {
            generation: job.generation,
            start_ms: job.start_ms,
            end_ms: job.end_ms,
            source: text,
            target: translated,
            detected_lang,
        });
    }
}

#[allow(clippy::too_many_arguments)]
fn write_live_caption_json(
    path: &Path,
    generation: u64,
    start_ms: i64,
    end_ms: i64,
    source: &str,
    translated: &str,
    detected_lang: &str,
    target_lang: &str,
) {
    let now_unix = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let payload = serde_json::json!({
        "status": "live",
        "gen": generation,
        "sourceText": source,
        "translatedText": translated,
        "detectedLang": detected_lang,
        "targetLang": target_lang,
        "startMs": start_ms,
        "endMs": end_ms,
        "detail": "",
        "updatedAtUnix": now_unix,
    });
    let tmp = path.with_extension("tmp");
    if std::fs::write(&tmp, payload.to_string()).is_ok() {
        let _ = std::fs::rename(&tmp, path);
    }
}

fn hls_buffered_duration_ms(m3u8_text: &str) -> i64 {
    let mut total_secs = 0.0_f64;
    for line in m3u8_text.lines() {
        if let Some(rest) = line.trim().strip_prefix("#EXTINF:")
            && let Some(num) = rest.split(',').next()
            && let Ok(secs) = num.trim().parse::<f64>()
            && secs.is_finite()
            && secs > 0.0
        {
            total_secs += secs;
        }
    }
    (total_secs * 1000.0).round() as i64
}

fn is_usable_ffmpeg(path: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

fn find_ffmpeg_in(exe_dir: Option<&Path>, data_dir: Option<&Path>, path_env: &str) -> Option<PathBuf> {
    let name = if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" };
    if let Some(dir) = exe_dir {
        for cand in [dir.join(name), dir.join("bin").join(name)] {
            if is_usable_ffmpeg(&cand) {
                return Some(cand);
            }
        }
    }
    if let Some(data_dir) = data_dir {
        let bundled = data_dir.join("runtime").join("ffmpeg").join(name);
        if is_usable_ffmpeg(&bundled) {
            return Some(bundled);
        }
    }
    for dir in std::env::split_paths(path_env) {
        let cand = dir.join(name);
        if is_usable_ffmpeg(&cand) {
            return Some(cand);
        }
    }
    None
}

#[allow(dead_code)]
fn find_ffmpeg(path_env: &str) -> Option<PathBuf> {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf));
    let data_dir = super::super::platform_data::resolve_data_dir().ok();
    find_ffmpeg_in(exe_dir.as_deref(), data_dir.as_deref(), path_env)
}

fn cleanup_stale_sync_dirs() {
    let tmp = std::env::temp_dir();
    if let Ok(entries) = std::fs::read_dir(&tmp) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir()
                && p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with("zap-sync-"))
            {
                let _ = std::fs::remove_dir_all(p);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sums_extinf_durations_in_local_sync_playlist() {
        let m3u8 = "\
#EXTM3U
#EXT-X-VERSION:3
#EXT-X-TARGETDURATION:4
#EXTINF:2.000000,
seg_000000.ts
#EXTINF:3.840000,
seg_000001.ts
";
        assert_eq!(hls_buffered_duration_ms(m3u8), 5_840);
        assert_eq!(hls_buffered_duration_ms("#EXTM3U\n"), 0);
    }

    #[test]
    fn find_ffmpeg_prefers_bundled_executable_over_path() {
        let root = tempfile::tempdir().expect("tempdir");
        let exe_dir = root.path().join("MacOS");
        let path_dir = root.path().join("path_bin");
        std::fs::create_dir_all(&exe_dir).expect("exe_dir");
        std::fs::create_dir_all(&path_dir).expect("path_dir");

        let name = if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" };
        let bundled = exe_dir.join(name);
        let sys_bin = path_dir.join(name);
        std::fs::write(&bundled, b"bundled").expect("write bundled");
        std::fs::write(&sys_bin, b"system").expect("write system");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&bundled, std::fs::Permissions::from_mode(0o755))
                .expect("chmod bundled");
            std::fs::set_permissions(&sys_bin, std::fs::Permissions::from_mode(0o755))
                .expect("chmod system");
        }

        let path_env = path_dir.to_string_lossy();
        let found = find_ffmpeg_in(Some(&exe_dir), None, &path_env);
        assert_eq!(found, Some(bundled.clone()));

        // Without PATH at all, the bundled binary is still discovered.
        assert_eq!(find_ffmpeg_in(Some(&exe_dir), None, ""), Some(bundled));
    }
}
