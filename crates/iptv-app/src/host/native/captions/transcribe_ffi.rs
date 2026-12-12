// [INPUT]: depends on `libc` (Unix `dlopen`/`dlsym`) or Win32 `kernel32` (`LoadLibraryExW`/`GetProcAddress`), `std::ffi`, `std::path`, and `super::super::platform_data`.
// [OUTPUT]: exports cross-platform dynamic FFI loader for `transcribe.cpp` (`libtranscribe` / `transcribe.dll`), ABI verification, GGUF discovery, and `NativeAsrSession` for Cohere Transcribe 2.0 Nano Q8_0.
// [POS]: pure-Rust zero-Python native ASR backend under `crates/iptv-app/src/host/native/captions`.
// [PROTOCOL]: Update this header on change, then check ../../../../../GEMINI.md

use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::path::{Path, PathBuf};
use std::ptr;

pub(super) const DEFAULT_GGUF_FILENAME: &str = "cohere-transcribe-2.0-nano-Q8_0.gguf";

const TRANSCRIBE_OK: i32 = 0;
const TRANSCRIBE_ERR_BACKEND: i32 = 8;

const TRANSCRIBE_ABI_MODEL_LOAD_PARAMS: i32 = 0;
const TRANSCRIBE_ABI_SESSION_PARAMS: i32 = 1;
const TRANSCRIBE_ABI_RUN_PARAMS: i32 = 2;

const TRANSCRIBE_BACKEND_AUTO: i32 = 0;
const TRANSCRIBE_BACKEND_CPU: i32 = 1;

const TRANSCRIBE_TASK_TRANSCRIBE: i32 = 0;
const TRANSCRIBE_TIMESTAMPS_NONE: i32 = 0;
const TRANSCRIBE_TRANSCRIPT_STYLE_CLEAN: i32 = 2;

#[repr(C)]
struct TranscribeModelLoadParams {
    struct_size: u64,
    backend: i32,
    device: *mut c_void,
    no_mmap: bool,
    metadata_only: bool,
}

#[repr(C)]
struct TranscribeSessionParams {
    struct_size: u64,
    n_threads: c_int,
    kv_type: i32,
    n_ctx: i32,
}

#[repr(C)]
struct TranscribeRunParams {
    struct_size: u64,
    task: i32,
    timestamps: i32,
    pnc: i32,
    itn: i32,
    diarize: i32,
    language: *const c_char,
    target_language: *const c_char,
    keep_special_tags: bool,
    family: *const c_void,
    spec_k_drafts: i32,
    vocabulary: *const *const c_char,
    n_vocabulary: i32,
    prompt: *const c_char,
    prefix: *const c_char,
    transcript_style: i32,
}

type FnVersion = unsafe extern "C" fn() -> *const c_char;
type FnStatusString = unsafe extern "C" fn(c_int) -> *const c_char;
type FnAbiStructSize = unsafe extern "C" fn(i32) -> usize;
type FnLogCallback = unsafe extern "C" fn(i32, *const c_char, *mut c_void);
type FnLogSet = unsafe extern "C" fn(Option<FnLogCallback>, *mut c_void);
type FnInitBackends = unsafe extern "C" fn(*const c_char) -> i32;
type FnModelLoadParamsInit = unsafe extern "C" fn(*mut TranscribeModelLoadParams);
type FnSessionParamsInit = unsafe extern "C" fn(*mut TranscribeSessionParams);
type FnRunParamsInit = unsafe extern "C" fn(*mut TranscribeRunParams);
type FnOpen = unsafe extern "C" fn(
    *const c_char,
    *const TranscribeModelLoadParams,
    *const TranscribeSessionParams,
    *mut *mut c_void,
) -> i32;
type FnSessionFree = unsafe extern "C" fn(*mut c_void);
type FnGetModel = unsafe extern "C" fn(*const c_void) -> *const c_void;
type FnModelBackend = unsafe extern "C" fn(*const c_void) -> *const c_char;
type FnRun =
    unsafe extern "C" fn(*mut c_void, *const f32, c_int, *const TranscribeRunParams) -> i32;
type FnFullText = unsafe extern "C" fn(*const c_void) -> *const c_char;
type FnDetectedLanguage = unsafe extern "C" fn(*const c_void) -> *const c_char;

struct TranscribeApi {
    #[cfg(any(unix, windows))]
    _handle: *mut c_void,
    version: FnVersion,
    status_string: FnStatusString,
    abi_struct_size: FnAbiStructSize,
    init_backends: FnInitBackends,
    model_load_params_init: FnModelLoadParamsInit,
    session_params_init: FnSessionParamsInit,
    run_params_init: FnRunParamsInit,
    open: FnOpen,
    session_free: FnSessionFree,
    get_model: FnGetModel,
    model_backend: FnModelBackend,
    run: FnRun,
    full_text: FnFullText,
    detected_language: FnDetectedLanguage,
}

// SAFETY: `TranscribeApi` stores only immutable function pointers resolved from a process-lifetime
// shared library handle; the owning `NativeAsrSession` serializes all C session calls on one thread.
unsafe impl Send for TranscribeApi {}

/// Persistent warm `transcribe.cpp` session bound to a single loaded GGUF model.
pub(super) struct NativeAsrSession {
    api: TranscribeApi,
    session: *mut c_void,
    backend_name: String,
    model_name: String,
}

// SAFETY: `transcribe_session` is single-threaded and may be moved between threads as long as it
// is never accessed concurrently (documented in `transcribe.h`); `NativeAsrSession` owns it exclusively.
unsafe impl Send for NativeAsrSession {}

impl Drop for NativeAsrSession {
    fn drop(&mut self) {
        if !self.session.is_null() {
            // SAFETY: `self.session` was returned by `transcribe_open` and is freed once on drop.
            unsafe { (self.api.session_free)(self.session) };
            self.session = ptr::null_mut();
        }
    }
}

/// Normalizes a language hint into the 14 ISO-639-1 codes accepted by Cohere Transcribe 2 Nano.
pub(super) fn normalize_cohere_lang(raw: &str) -> Option<&'static str> {
    let trimmed = raw.trim().to_ascii_lowercase();
    let code = trimmed
        .split(['-', '_'])
        .next()
        .unwrap_or("")
        .trim();
    match code {
        "en" | "english" => Some("en"),
        "fr" | "french" => Some("fr"),
        "de" | "german" => Some("de"),
        "it" | "italian" => Some("it"),
        "es" | "spanish" => Some("es"),
        "pt" | "portuguese" => Some("pt"),
        "el" | "greek" => Some("el"),
        "nl" | "dutch" => Some("nl"),
        "pl" | "polish" => Some("pl"),
        "zh" | "chinese" | "mandarin" | "cantonese" | "yue" => Some("zh"),
        "ja" | "jp" | "japanese" => Some("ja"),
        "ko" | "kr" | "korean" => Some("ko"),
        "vi" | "vietnamese" => Some("vi"),
        "ar" | "arabic" => Some("ar"),
        _ => None,
    }
}

/// Returns true when Cohere Transcribe 2 Nano natively covers `source_lang` (or `"auto"`).
pub(super) fn is_cohere_supported_lang(source_lang: &str) -> bool {
    let lower = source_lang.trim().to_ascii_lowercase();
    lower.is_empty() || lower == "auto" || normalize_cohere_lang(&lower).is_some()
}

/// Locates the directory containing `libtranscribe.dylib` (macOS) or `libtranscribe.so` (Linux).
pub(super) fn find_runtime_dir() -> Option<PathBuf> {
    let lib_name = library_filename()?;
    let mut candidates = Vec::new();
    if let Ok(env_dir) = std::env::var("ZAP_TRANSCRIBE_LIB_DIR")
        && !env_dir.trim().is_empty()
    {
        candidates.push(PathBuf::from(env_dir.trim()));
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        candidates.push(dir.join("../Frameworks/transcribe"));
        candidates.push(dir.join("transcribe"));
        candidates.push(dir.to_path_buf());
    }
    if let Ok(data_dir) = super::super::platform_data::resolve_data_dir() {
        candidates.push(data_dir.join("runtime/transcribe"));
    }
    candidates.into_iter().find(|dir| dir.join(lib_name).is_file())
}

/// Locates the Cohere Transcribe 2.0 Nano Q8_0 GGUF file (or an explicit `.gguf` override).
pub(super) fn find_gguf_model_path(override_model: Option<&str>) -> Option<PathBuf> {
    if let Ok(env_model) = std::env::var("ZAP_ASR_MODEL") {
        let p = PathBuf::from(env_model.trim());
        if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("gguf")) && p.is_file() {
            return Some(p);
        }
    }
    if let Some(ov) = override_model.map(str::trim).filter(|s| !s.is_empty()) {
        let p = PathBuf::from(ov);
        if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("gguf")) && p.is_file() {
            return Some(p);
        }
        // If user explicitly configured a non-GGUF engine (e.g. "qwen" or "whisper"), do not hijack it.
        let low = ov.to_ascii_lowercase();
        if low.contains("qwen") || low.contains("whisper") {
            return None;
        }
    }
    if let Ok(data_dir) = super::super::platform_data::resolve_data_dir() {
        let primary = data_dir.join("models").join(DEFAULT_GGUF_FILENAME);
        if primary.is_file() {
            return Some(primary);
        }
        if let Ok(entries) = std::fs::read_dir(data_dir.join("models")) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with("cohere-transcribe-2.0-nano") && n.ends_with(".gguf"))
                {
                    return Some(path);
                }
            }
        }
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        let bundled = dir.join("../Resources/models").join(DEFAULT_GGUF_FILENAME);
        if bundled.is_file() {
            return Some(bundled);
        }
    }
    None
}

/// Fast existence check for both `libtranscribe` runtime and the GGUF model file.
pub(super) fn is_native_available(override_model: Option<&str>) -> bool {
    find_runtime_dir().is_some() && find_gguf_model_path(override_model).is_some()
}

fn library_filename() -> Option<&'static str> {
    #[cfg(target_os = "macos")]
    {
        Some("libtranscribe.dylib")
    }
    #[cfg(target_os = "linux")]
    {
        Some("libtranscribe.so")
    }
    #[cfg(target_os = "windows")]
    {
        Some("transcribe.dll")
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    {
        None
    }
}

fn verify_and_init_api(api: TranscribeApi, runtime_dir: &Path) -> Result<TranscribeApi, String> {
    // Runtime ABI struct size verification before any struct crosses FFI.
    let checks = [
        (
            "model_load_params",
            TRANSCRIBE_ABI_MODEL_LOAD_PARAMS,
            std::mem::size_of::<TranscribeModelLoadParams>(),
        ),
        (
            "session_params",
            TRANSCRIBE_ABI_SESSION_PARAMS,
            std::mem::size_of::<TranscribeSessionParams>(),
        ),
        (
            "run_params",
            TRANSCRIBE_ABI_RUN_PARAMS,
            std::mem::size_of::<TranscribeRunParams>(),
        ),
    ];
    for (label, which, rust_size) in checks {
        // SAFETY: `abi_struct_size` takes a plain enum id and returns a `size_t`.
        let c_size = unsafe { (api.abi_struct_size)(which) };
        if c_size != rust_size {
            return Err(format!(
                "libtranscribe ABI mismatch on {label}: library={c_size} != rust={rust_size}"
            ));
        }
    }

    let c_dir = CString::new(runtime_dir.to_string_lossy().as_bytes())
        .map_err(|_| "invalid runtime dir".to_owned())?;
    // SAFETY: `c_dir` is NUL-terminated; registers dynamic ggml backends (`ggml-vulkan`/`ggml-metal`/`ggml-cpu`).
    let init_rc = unsafe { (api.init_backends)(c_dir.as_ptr()) };
    if init_rc != TRANSCRIBE_OK {
        return Err(format!(
            "transcribe_init_backends failed: {}",
            api.status_msg(init_rc)
        ));
    }

    Ok(api)
}

#[cfg(unix)]
unsafe fn load_symbol<T: Copy>(handle: *mut c_void, name: &CStr) -> Result<T, String> {
    // SAFETY: Caller passes a valid `dlopen` handle and a NUL-terminated symbol name.
    let ptr = unsafe { libc::dlsym(handle, name.as_ptr()) };
    if ptr.is_null() {
        return Err(format!("missing symbol {}", name.to_string_lossy()));
    }
    // SAFETY: Caller specifies the exact C ABI function pointer type matching `transcribe.h`.
    Ok(unsafe { std::mem::transmute_copy(&ptr) })
}

#[cfg(unix)]
fn open_library(runtime_dir: &Path) -> Result<TranscribeApi, String> {
    let lib_name = library_filename().ok_or_else(|| "unsupported OS for libtranscribe".to_owned())?;
    let lib_path = runtime_dir.join(lib_name);
    let c_path = CString::new(lib_path.to_string_lossy().as_bytes())
        .map_err(|_| "invalid library path".to_owned())?;

    // SAFETY: `c_path` is a valid NUL-terminated path; RTLD_NOW | RTLD_LOCAL resolves sibling
    // `@loader_path/libggml*.dylib` without polluting process global symbols.
    let handle = unsafe { libc::dlopen(c_path.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL) };
    if handle.is_null() {
        // SAFETY: `dlerror` returns a thread-local C string describing the last dlopen failure.
        let err_ptr = unsafe { libc::dlerror() };
        let msg = if err_ptr.is_null() {
            "unknown dlopen error".to_owned()
        } else {
            // SAFETY: non-null pointer returned by `dlerror`.
            unsafe { CStr::from_ptr(err_ptr) }
                .to_string_lossy()
                .into_owned()
        };
        return Err(format!("failed to load {}: {msg}", lib_path.display()));
    }

    // SAFETY: All symbol names and signatures match `include/transcribe.h` v0.6.0.
    let api = unsafe {
        if let Ok(log_set) = load_symbol::<FnLogSet>(handle, c"transcribe_log_set") {
            log_set(Some(quiet_transcribe_log), ptr::null_mut());
        }
        TranscribeApi {
            _handle: handle,
            version: load_symbol(handle, c"transcribe_version")?,
            status_string: load_symbol(handle, c"transcribe_status_string")?,
            abi_struct_size: load_symbol(handle, c"transcribe_abi_struct_size")?,
            init_backends: load_symbol(handle, c"transcribe_init_backends")?,
            model_load_params_init: load_symbol(handle, c"transcribe_model_load_params_init")?,
            session_params_init: load_symbol(handle, c"transcribe_session_params_init")?,
            run_params_init: load_symbol(handle, c"transcribe_run_params_init")?,
            open: load_symbol(handle, c"transcribe_open")?,
            session_free: load_symbol(handle, c"transcribe_session_free")?,
            get_model: load_symbol(handle, c"transcribe_get_model")?,
            model_backend: load_symbol(handle, c"transcribe_model_backend")?,
            run: load_symbol(handle, c"transcribe_run")?,
            full_text: load_symbol(handle, c"transcribe_full_text")?,
            detected_language: load_symbol(handle, c"transcribe_detected_language")?,
        }
    };
    verify_and_init_api(api, runtime_dir)
}

#[cfg(windows)]
unsafe extern "system" {
    fn LoadLibraryExW(
        lp_lib_file_name: *const u16,
        h_file: *mut c_void,
        dw_flags: u32,
    ) -> *mut c_void;
    fn GetProcAddress(h_module: *mut c_void, lp_proc_name: *const c_char) -> *mut c_void;
    fn GetLastError() -> u32;
}

#[cfg(windows)]
unsafe fn load_symbol_win<T: Copy>(handle: *mut c_void, name: &CStr) -> Result<T, String> {
    // SAFETY: Caller passes a valid HMODULE from `LoadLibraryExW` and a NUL-terminated ASCII symbol name.
    let ptr = unsafe { GetProcAddress(handle, name.as_ptr()) };
    if ptr.is_null() {
        return Err(format!("missing symbol {}", name.to_string_lossy()));
    }
    // SAFETY: Caller specifies the exact C ABI function pointer type matching `transcribe.h`.
    Ok(unsafe { std::mem::transmute_copy(&ptr) })
}

#[cfg(windows)]
fn open_library(runtime_dir: &Path) -> Result<TranscribeApi, String> {
    use std::os::windows::ffi::OsStrExt;
    const LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR: u32 = 0x0000_0100;
    const LOAD_LIBRARY_SEARCH_DEFAULT_DIRS: u32 = 0x0000_1000;

    let lib_name = library_filename().ok_or_else(|| "unsupported OS for libtranscribe".to_owned())?;
    let lib_path = runtime_dir.join(lib_name);
    let wide: Vec<u16> = lib_path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    // SAFETY: `wide` is NUL-terminated UTF-16; search flags resolve sibling `ggml*.dll` in `runtime_dir`.
    let handle = unsafe {
        LoadLibraryExW(
            wide.as_ptr(),
            ptr::null_mut(),
            LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_DEFAULT_DIRS,
        )
    };
    if handle.is_null() {
        // SAFETY: `GetLastError` reads thread-local Win32 error code.
        let code = unsafe { GetLastError() };
        return Err(format!(
            "failed to load {} (win32 error {code})",
            lib_path.display()
        ));
    }

    // SAFETY: All symbol names and signatures match `include/transcribe.h` v0.6.0.
    let api = unsafe {
        if let Ok(log_set) = load_symbol_win::<FnLogSet>(handle, c"transcribe_log_set") {
            log_set(Some(quiet_transcribe_log), ptr::null_mut());
        }
        TranscribeApi {
            _handle: handle,
            version: load_symbol_win(handle, c"transcribe_version")?,
            status_string: load_symbol_win(handle, c"transcribe_status_string")?,
            abi_struct_size: load_symbol_win(handle, c"transcribe_abi_struct_size")?,
            init_backends: load_symbol_win(handle, c"transcribe_init_backends")?,
            model_load_params_init: load_symbol_win(handle, c"transcribe_model_load_params_init")?,
            session_params_init: load_symbol_win(handle, c"transcribe_session_params_init")?,
            run_params_init: load_symbol_win(handle, c"transcribe_run_params_init")?,
            open: load_symbol_win(handle, c"transcribe_open")?,
            session_free: load_symbol_win(handle, c"transcribe_session_free")?,
            get_model: load_symbol_win(handle, c"transcribe_get_model")?,
            model_backend: load_symbol_win(handle, c"transcribe_model_backend")?,
            run: load_symbol_win(handle, c"transcribe_run")?,
            full_text: load_symbol_win(handle, c"transcribe_full_text")?,
            detected_language: load_symbol_win(handle, c"transcribe_detected_language")?,
        }
    };
    verify_and_init_api(api, runtime_dir)
}

#[cfg(not(any(unix, windows)))]
fn open_library(_runtime_dir: &Path) -> Result<TranscribeApi, String> {
    Err("native libtranscribe dynamic loader is not enabled on this target".to_owned())
}

impl TranscribeApi {
    fn status_msg(&self, code: i32) -> String {
        // SAFETY: `transcribe_status_string` returns a static NUL-terminated string for any int.
        let ptr = unsafe { (self.status_string)(code) };
        if ptr.is_null() {
            format!("status({code})")
        } else {
            // SAFETY: non-null static C string from `libtranscribe`.
            unsafe { CStr::from_ptr(ptr) }.to_string_lossy().into_owned()
        }
    }

    fn version_str(&self) -> String {
        // SAFETY: `transcribe_version` returns a static NUL-terminated version string.
        let ptr = unsafe { (self.version)() };
        if ptr.is_null() {
            "unknown".to_owned()
        } else {
            // SAFETY: non-null static C string from `libtranscribe`.
            unsafe { CStr::from_ptr(ptr) }.to_string_lossy().into_owned()
        }
    }
}

impl NativeAsrSession {
    /// Loads `libtranscribe` and opens a persistent warm session for `model_path` (Metal/Auto with CPU fallback).
    pub(super) fn load(runtime_dir: &Path, model_path: &Path) -> Result<Self, String> {
        let api = open_library(runtime_dir)?;
        let c_model = CString::new(model_path.to_string_lossy().as_bytes())
            .map_err(|_| "invalid GGUF model path".to_owned())?;

        let mut load_params = TranscribeModelLoadParams {
            struct_size: 0,
            backend: TRANSCRIBE_BACKEND_AUTO,
            device: ptr::null_mut(),
            no_mmap: false,
            metadata_only: false,
        };
        // SAFETY: `load_params` is valid writable memory matching `transcribe_model_load_params`.
        unsafe { (api.model_load_params_init)(&mut load_params) };

        let mut session_params = TranscribeSessionParams {
            struct_size: 0,
            n_threads: 4,
            kv_type: 0,
            n_ctx: 0,
        };
        // SAFETY: `session_params` is valid writable memory matching `transcribe_session_params`.
        unsafe { (api.session_params_init)(&mut session_params) };
        session_params.n_threads = std::thread::available_parallelism()
            .map(|n| (n.get().min(6)).max(2) as c_int)
            .unwrap_or(4);

        let mut session: *mut c_void = ptr::null_mut();
        // SAFETY: All pointers are valid; `session` receives the newly allocated handle on OK.
        let mut rc = unsafe {
            (api.open)(
                c_model.as_ptr(),
                &load_params,
                &session_params,
                &mut session,
            )
        };
        if rc == TRANSCRIBE_ERR_BACKEND {
            load_params.backend = TRANSCRIBE_BACKEND_CPU;
            // SAFETY: Retry once on CPU backend when GPU/Metal backend fails to initialize.
            rc = unsafe {
                (api.open)(
                    c_model.as_ptr(),
                    &load_params,
                    &session_params,
                    &mut session,
                )
            };
        }
        if rc != TRANSCRIBE_OK || session.is_null() {
            return Err(format!(
                "transcribe_open({}) failed: {}",
                model_path.display(),
                api.status_msg(rc)
            ));
        }

        // SAFETY: `session` is valid and non-null.
        let model_ptr = unsafe { (api.get_model)(session) };
        let backend_name = if model_ptr.is_null() {
            "Auto".to_owned()
        } else {
            // SAFETY: `model_ptr` is owned by `session` and alive for this call.
            let b_ptr = unsafe { (api.model_backend)(model_ptr) };
            if b_ptr.is_null() {
                "Auto".to_owned()
            } else {
                // SAFETY: non-null static/model-owned C string.
                let raw = unsafe { CStr::from_ptr(b_ptr) }.to_string_lossy();
                if raw.starts_with("MTL") || raw.eq_ignore_ascii_case("metal") {
                    "Metal".to_owned()
                } else {
                    raw.into_owned()
                }
            }
        };

        let model_name = model_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(DEFAULT_GGUF_FILENAME)
            .to_owned();
        log::info!(
            "Loaded native transcribe.cpp v{} ({}) with {} on {}",
            api.version_str(),
            runtime_dir.display(),
            model_name,
            backend_name
        );

        Ok(Self {
            api,
            session,
            backend_name,
            model_name,
        })
    }

    pub(super) fn backend_name(&self) -> &str {
        &self.backend_name
    }

    #[allow(dead_code)]
    pub(super) fn model_name(&self) -> &str {
        &self.model_name
    }

    /// Transcribes 16 kHz mono `f32` PCM directly in memory (zero temp WAV I/O).
    pub(super) fn transcribe_pcm(
        &mut self,
        pcm: &[f32],
        source_lang: &str,
    ) -> Result<(String, String), String> {
        if pcm.len() < 320 {
            return Ok((String::new(), source_lang.to_owned()));
        }

        let mut run_params = TranscribeRunParams {
            struct_size: 0,
            task: TRANSCRIBE_TASK_TRANSCRIBE,
            timestamps: TRANSCRIBE_TIMESTAMPS_NONE,
            pnc: 0,
            itn: 0,
            diarize: 0,
            language: ptr::null(),
            target_language: ptr::null(),
            keep_special_tags: false,
            family: ptr::null(),
            spec_k_drafts: -1,
            vocabulary: ptr::null(),
            n_vocabulary: 0,
            prompt: ptr::null(),
            prefix: ptr::null(),
            transcript_style: TRANSCRIBE_TRANSCRIPT_STYLE_CLEAN,
        };
        // SAFETY: `run_params` is valid writable memory matching `transcribe_run_params`.
        unsafe { (self.api.run_params_init)(&mut run_params) };
        run_params.task = TRANSCRIBE_TASK_TRANSCRIBE;
        run_params.timestamps = TRANSCRIBE_TIMESTAMPS_NONE;
        run_params.transcript_style = TRANSCRIBE_TRANSCRIPT_STYLE_CLEAN;

        let explicit_lang = normalize_cohere_lang(source_lang);
        let c_lang = explicit_lang.and_then(|code| CString::new(code).ok());
        if let Some(ref lang_cstr) = c_lang {
            run_params.language = lang_cstr.as_ptr();
        }

        // SAFETY: `self.session` is exclusively owned, `pcm` stays alive for the call,
        // `c_lang` (when present) stays alive for the call.
        let rc = unsafe {
            (self.api.run)(
                self.session,
                pcm.as_ptr(),
                pcm.len().min(c_int::MAX as usize) as c_int,
                &run_params,
            )
        };
        if rc != TRANSCRIBE_OK {
            return Err(format!("transcribe_run failed: {}", self.api.status_msg(rc)));
        }

        // SAFETY: `transcribe_full_text` returns a session-owned NUL-terminated UTF-8 string.
        let text_ptr = unsafe { (self.api.full_text)(self.session) };
        let raw_text = if text_ptr.is_null() {
            String::new()
        } else {
            // SAFETY: non-null string owned by `self.session`, copied out immediately.
            unsafe { CStr::from_ptr(text_ptr) }.to_string_lossy().into_owned()
        };
        let cleaned = raw_text.split_whitespace().collect::<Vec<_>>().join(" ");

        // SAFETY: `transcribe_detected_language` returns a session-owned NUL-terminated string.
        let det_ptr = unsafe { (self.api.detected_language)(self.session) };
        let detected = if det_ptr.is_null() {
            String::new()
        } else {
            // SAFETY: non-null string owned by `self.session`, copied out immediately.
            unsafe { CStr::from_ptr(det_ptr) }.to_string_lossy().into_owned()
        };
        let effective_lang = if !detected.trim().is_empty() {
            detected.trim().to_ascii_lowercase()
        } else if let Some(code) = explicit_lang {
            code.to_owned()
        } else {
            source_lang.to_owned()
        };

        Ok((cleaned, effective_lang))
    }
}

unsafe extern "C" fn quiet_transcribe_log(level: i32, msg: *const c_char, _userdata: *mut c_void) {
    // TRANSCRIBE_LOG_ERROR = 1, TRANSCRIBE_LOG_WARN = 2; suppress noisy Metal kernel INFO/DEBUG logs.
    if level > 2 || msg.is_null() {
        return;
    }
    // SAFETY: `msg` is a valid NUL-terminated log string from `libtranscribe`.
    let text = unsafe { CStr::from_ptr(msg) }.to_string_lossy();
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return;
    }
    if level == 1 {
        log::error!("transcribe.cpp: {trimmed}");
    } else {
        log::warn!("transcribe.cpp: {trimmed}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn c_abi_struct_layouts_match_transcribe_h_v060() {
        assert_eq!(std::mem::size_of::<TranscribeModelLoadParams>(), 32);
        assert_eq!(std::mem::align_of::<TranscribeModelLoadParams>(), 8);
        assert_eq!(std::mem::size_of::<TranscribeSessionParams>(), 24);
        assert_eq!(std::mem::align_of::<TranscribeSessionParams>(), 8);
        assert_eq!(std::mem::size_of::<TranscribeRunParams>(), 112);
        assert_eq!(std::mem::align_of::<TranscribeRunParams>(), 8);
        assert_eq!(std::mem::offset_of!(TranscribeRunParams, language), 32);
        assert_eq!(std::mem::offset_of!(TranscribeRunParams, keep_special_tags), 48);
        assert_eq!(std::mem::offset_of!(TranscribeRunParams, transcript_style), 104);
    }

    #[test]
    fn cohere_language_support_covers_14_languages_and_rejects_russian() {
        for lang in ["en", "zh-CN", "ja", "ko", "fr", "de", "es", "it", "pt", "nl", "pl", "el", "vi", "ar", "auto", ""] {
            assert!(is_cohere_supported_lang(lang), "expected {lang} to be supported");
        }
        assert!(!is_cohere_supported_lang("ru"));
        assert!(!is_cohere_supported_lang("tr"));
    }

    #[test]
    fn real_cohere_q8_0_transcribes_speech_when_runtime_and_model_present() {
        let Some(runtime_dir) = find_runtime_dir() else {
            return;
        };
        let Some(model_path) = find_gguf_model_path(None) else {
            return;
        };
        let aiff = std::env::temp_dir().join("zap-cohere-test.aiff");
        let pcm_path = std::env::temp_dir().join("zap-cohere-test.pcm");
        let say_ok = std::process::Command::new("say")
            .args([
                "-v",
                "Samantha",
                "-o",
                &aiff.to_string_lossy(),
                "Welcome to Zap live television. Breaking news from London.",
            ])
            .status()
            .is_ok_and(|s| s.success());
        if !say_ok {
            return;
        }
        let ff_ok = std::process::Command::new("ffmpeg")
            .args([
                "-y",
                "-loglevel",
                "error",
                "-i",
                &aiff.to_string_lossy(),
                "-ac",
                "1",
                "-ar",
                "16000",
                "-f",
                "f32le",
                &pcm_path.to_string_lossy(),
            ])
            .status()
            .is_ok_and(|s| s.success());
        let _ = std::fs::remove_file(&aiff);
        if !ff_ok {
            return;
        }
        let raw = std::fs::read(&pcm_path).expect("read test pcm");
        let _ = std::fs::remove_file(&pcm_path);
        let pcm: Vec<f32> = raw
            .chunks_exact(4)
            .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
            .collect();

        let t_load = std::time::Instant::now();
        let mut session = NativeAsrSession::load(&runtime_dir, &model_path).expect("load cohere q8_0");
        let load_ms = t_load.elapsed().as_millis();
        // Warmup (first run compiles Metal pipelines for real speech shapes)
        let _ = session.transcribe_pcm(&pcm, "en").expect("warmup");
        let t_run = std::time::Instant::now();
        let (text, lang) = session.transcribe_pcm(&pcm, "en").expect("transcribe");
        let run_ms = t_run.elapsed().as_millis();
        let audio_ms = (pcm.len() as f64 / 16.0).round() as u64;
        eprintln!(
            "[REAL COHERE Q8_0 WARM] backend={} load={}ms audio={}ms infer={}ms ({:.1}x RT) lang={} text={:?}",
            session.backend_name(),
            load_ms,
            audio_ms,
            run_ms,
            audio_ms as f64 / run_ms.max(1) as f64,
            lang,
            text
        );
        let low = text.to_ascii_lowercase();
        assert!(low.contains("zap") || low.contains("television"), "unexpected transcript: {text:?}");
        assert!(low.contains("london"), "unexpected transcript: {text:?}");
    }
}
