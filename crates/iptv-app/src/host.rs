//! Host glue: what differs by platform, behind one facade the screens call.
//! Platform `cfg` belongs here; the few files outside that still have one
//! are listed, to shrink, in `tests/app/architecture.rs`.
//!
//! Each host builds the runtime's [`Ports`](iptv_runtime::Ports) for its
//! platform (private directory, key broker, network, execution, entropy,
//! backup exclusion, recording schedule) and answers the platform questions
//! the screens ask: where storage lives, how background work runs, the
//! local time zone, the process clock.
//!
//! - `native`: the desktops, the iPad and Android, over `iptv-net`,
//!   threads, the OS key stores and the OS schedulers.
//! - `web`: a browser TV, over `iptv-web`'s adapters and the cooperative
//!   executor.
pub(crate) mod backup_documents;
pub(crate) mod diagnostics;
pub(crate) mod library_key;
#[cfg(not(target_family = "wasm"))]
mod native;
pub(crate) mod playlist_files;
pub(crate) mod qr_scan;
pub(crate) mod updates;
#[cfg(not(target_family = "wasm"))]
pub(crate) use native::*;

#[cfg(target_family = "wasm")]
mod web;
#[cfg(target_family = "wasm")]
pub(crate) use web::*;

use iptv_core::capabilities::{Host, Platform};

/// Ergonomic interaction paradigm: pointer-first desktop workspace or 10-foot TV remote layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum UiMode {
    Desktop,
    Tv,
}

/// Display mode for Earshot real-time bilingual captions.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum CaptionMode {
    #[default]
    Bilingual,
    ChineseOnly,
    OriginalOnly,
}

/// Lifecycle state of the managed live caption worker.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum CaptionStatus {
    #[default]
    Off,
    Starting,
    Listening,
    Live,
    Error(String),
}

/// Lifecycle state of the on-demand local Cohere Transcribe 2.0 Nano Q8_0 GGUF model download.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum AsrModelDownloadState {
    #[default]
    NotInstalled,
    Downloading {
        downloaded_mb: u32,
        total_mb: u32,
        percent: u8,
    },
    Ready,
    Failed(String),
}

/// Live connection-test status for the AI model settings panel (proximity feedback).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum ModelTestStatus {
    #[default]
    Idle,
    Testing,
    Ok(String),
    Err(String),
}

/// Async discovery status for fetching available models from `GET {endpoint}/models`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum ModelListState {
    #[default]
    Idle,
    Loading,
    Loaded(Vec<String>),
    Err(String),
}

/// A concrete `(provider, model)` binding assigned to a product scene (e.g. live subtitle translation).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ModelSlot {
    pub(crate) provider: String,
    pub(crate) model: String,
}

/// Reachability & latency grade from one-click concurrent stream health probing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HealthStatus {
    Fast,
    Slow,
    Dead,
}

/// Cached probe verdict for a single stream URL (local probe or anonymized community aggregate).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ChannelHealthEntry {
    pub(crate) status: HealthStatus,
    pub(crate) latency_ms: u32,
    pub(crate) checked_at_unix: u64,
    pub(crate) from_community: bool,
    pub(crate) votes: u32,
}

/// Live snapshot of the concurrent channel/radio health prober + community telemetry cache.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct HealthProbeSnapshot {
    pub(crate) running: bool,
    pub(crate) done: usize,
    pub(crate) total: usize,
    pub(crate) fast: usize,
    pub(crate) slow: usize,
    pub(crate) dead: usize,
    /// Local probe verdicts keyed by raw stream URL (always take precedence over community stats).
    pub(crate) entries: std::collections::HashMap<String, ChannelHealthEntry>,
    /// Anonymized crowdsourced verdicts keyed by lowercase SHA-256 of normalized stream URL.
    pub(crate) community_by_hash: std::collections::HashMap<String, ChannelHealthEntry>,
}

impl HealthProbeSnapshot {
    /// Resolves health for `url`: local probe verdict first, falling back to community aggregate.
    pub(crate) fn lookup(&self, url: &str) -> Option<&ChannelHealthEntry> {
        let trimmed = url.trim();
        if let Some(local) = self.entries.get(trimmed) {
            return Some(local);
        }
        if self.community_by_hash.is_empty() {
            return None;
        }
        let hash = url_sha256_hex(trimmed);
        self.community_by_hash.get(&hash)
    }
}

/// Pure-Rust FIPS 180-4 SHA-256 hex digest of a normalized stream URL (for zero-PII health keys).
pub(crate) fn url_sha256_hex(url: &str) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let normalized = url.trim().as_bytes();
    let bit_len = (normalized.len() as u64) * 8;
    let mut msg = normalized.to_vec();
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        for (slot, delta) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *slot = slot.wrapping_add(delta);
        }
    }
    let mut hex = String::with_capacity(64);
    for word in h {
        use std::fmt::Write as _;
        let _ = write!(hex, "{word:08x}");
    }
    hex
}

/// Staged ready-to-import local M3U pack from the Discover page.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum DiscoverPackState {
    #[default]
    Idle,
    Ready {
        path: String,
        name: String,
    },
}

/// Browsable channel/station entry shown on the Discover page (`iptv-org`, `IPRD`, `Radio Browser`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DiscoverEntry {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) stream_url: String,
    pub(crate) is_radio: bool,
    pub(crate) source: String,
    pub(crate) country: String,
    pub(crate) language: String,
    pub(crate) group: String,
    pub(crate) tags: Vec<String>,
    pub(crate) quality: String,
    pub(crate) logo_url: String,
    pub(crate) user_agent: String,
    pub(crate) referrer: String,
    pub(crate) votes: u64,
    pub(crate) click_count: u64,
    pub(crate) codec: String,
    pub(crate) bitrate: u32,
    pub(crate) geo_blocked: bool,
}

/// Live catalog + subscription snapshot for the Discover page.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct DiscoverCatalogSnapshot {
    pub(crate) loading: bool,
    pub(crate) source: String,
    pub(crate) items: Vec<DiscoverEntry>,
    pub(crate) subscribed_urls: std::collections::HashSet<String>,
    pub(crate) subscribed_count: usize,
    pub(crate) error: Option<String>,
}

/// Independent saved credentials & model parameters for a single AI provider profile.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ProviderProfile {
    pub(crate) endpoint: String,
    pub(crate) api_key: String,
    pub(crate) model: String,
    pub(crate) models: Vec<String>,
    pub(crate) voice: String,
}

/// SubCast-inspired unified AI model configuration (ASR + LLM + TTS, Local + Cloud),
/// decoupling per-provider saved `profiles` from active preferred & scene-routed models.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct AiModelConfig {
    pub(crate) asr_mode: String,
    pub(crate) asr_provider: String,
    pub(crate) asr_endpoint: String,
    pub(crate) asr_api_key: String,
    pub(crate) asr_model: String,
    pub(crate) llm_mode: String,
    pub(crate) llm_provider: String,
    pub(crate) llm_endpoint: String,
    pub(crate) llm_api_key: String,
    pub(crate) llm_model: String,
    pub(crate) tts_mode: String,
    pub(crate) tts_provider: String,
    pub(crate) tts_endpoint: String,
    pub(crate) tts_api_key: String,
    pub(crate) tts_model: String,
    pub(crate) tts_voice: String,
    pub(crate) tts_enabled: bool,
    pub(crate) target_lang: String,
    pub(crate) profiles: std::collections::HashMap<String, ProviderProfile>,
    pub(crate) scene_routes: std::collections::HashMap<String, ModelSlot>,
}

impl Default for AiModelConfig {
    fn default() -> Self {
        let mut scene_routes = std::collections::HashMap::new();
        scene_routes.insert(
            "live_caption".to_owned(),
            ModelSlot {
                provider: "google".to_owned(),
                model: "google-translate".to_owned(),
            },
        );
        Self {
            asr_mode: "local".to_owned(),
            asr_provider: "cohere_q8".to_owned(),
            asr_endpoint: String::new(),
            asr_api_key: String::new(),
            asr_model: "cohere-transcribe-2.0-nano-Q8_0.gguf".to_owned(),
            llm_mode: "free".to_owned(),
            llm_provider: "google".to_owned(),
            llm_endpoint: "https://api.deepseek.com/v1".to_owned(),
            llm_api_key: String::new(),
            llm_model: "deepseek-flash".to_owned(),
            tts_mode: "local".to_owned(),
            tts_provider: "system".to_owned(),
            tts_endpoint: "https://api.openai.com/v1".to_owned(),
            tts_api_key: String::new(),
            tts_model: "tts-1".to_owned(),
            tts_voice: "Tingting".to_owned(),
            tts_enabled: false,
            target_lang: "zh".to_owned(),
            profiles: std::collections::HashMap::new(),
            scene_routes,
        }
    }
}

/// Snapshot of live bilingual caption state pushed to UI surfaces.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct CaptionSnapshot {
    pub(crate) enabled: bool,
    pub(crate) mode: CaptionMode,
    pub(crate) font_scale: u8,
    pub(crate) position: u8,
    pub(crate) sync_offset_ms: i64,
    pub(crate) status: CaptionStatus,
    pub(crate) source: String,
    pub(crate) target: String,
    pub(crate) prev_target: String,
    pub(crate) next_target: String,
    pub(crate) detected_lang: String,
    /// Active channel ISO source language hint (`"zh"`, `"en"`, `"ja"`, `"ko"`, `"fr"`, `"de"`, `"es"`, `"it"`, `"auto"`).
    pub(crate) source_lang: String,
    /// Real-time 24-band CAVA-style logarithmic FFT audio spectrum (0..=100 per band).
    pub(crate) audio_levels: [u8; 24],
    /// Local Cohere Transcribe 2.0 Nano Q8_0 GGUF installation & download progress state.
    pub(crate) model_download: AsrModelDownloadState,
    /// Proximity status for the latest AI model connection test.
    pub(crate) llm_test: ModelTestStatus,
}

/// The firewall CLI detected on Linux desktops for AirPlay setup hints.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LinuxFirewall {
    Ufw,
    #[cfg_attr(
        not(target_os = "linux"),
        expect(dead_code, reason = "constructed only on Linux hosts")
    )]
    Firewalld,
    /// Neither CLI was found; the dialog names the ports instead of a command.
    #[cfg_attr(
        not(target_os = "linux"),
        expect(dead_code, reason = "constructed only on Linux hosts")
    )]
    Unknown,
}

/// The host as its build describes it, before the device reports its form
/// factor and input: for the facilities that follow the operating system
/// alone (background recording, login registration, the alarm
/// permission), and for work off the UI thread or before the root mounts.
pub(crate) const BUILT: Host = Host::of(PLATFORM);

/// What an image's header says about its size, before anything decodes it.
pub(crate) enum Extent {
    /// A raster of this many pixels across and down.
    Pixels(u32, u32),
    /// A vector image (SVG), drawn by NSH's bounded rasterizer.
    Vector,
    /// Not an image this host decodes.
    Unknown,
}

const fn on(platform: Platform) -> bool {
    PLATFORM as u8 == platform as u8
}

/// Android (a TV box or a tablet).
pub(crate) const ANDROID: bool = on(Platform::Android);
/// An iPad.
pub(crate) const IPAD: bool = on(Platform::Ipad);
/// The Linux desktop.
pub(crate) const LINUX: bool = on(Platform::Linux);
/// The macOS desktop.
pub(crate) const MACOS: bool = on(Platform::Macos);
/// The Windows desktop.
pub(crate) const WINDOWS: bool = on(Platform::Windows);
/// The desktop backends, where the app owns the window and the sound:
/// Linux, macOS and Windows.
pub(crate) const DESKTOP: bool = LINUX || MACOS || WINDOWS;

/// The video plane is under the whole page (a browser TV package: Tizen's
/// AVPlay), not a view among the app's layers: everything over a playing
/// video, the backdrops below the video layer included, must stay
/// transparent for the picture to show.
pub(crate) fn video_under_page() -> bool {
    #[cfg(all(not(target_family = "wasm"), feature = "test-support"))]
    {
        // Let an isolated native test render the browser host's backdrop.
        std::env::var_os("IPTV_TEST_VIDEO_UNDER_PAGE").as_deref() == Some("1".as_ref())
    }
    #[cfg(not(all(not(target_family = "wasm"), feature = "test-support")))]
    {
        cfg!(all(target_family = "wasm", feature = "browser-package"))
    }
}

/// A first AirPlay cast shows this computer's firewall commands before it
/// connects: on the Linux desktop. Windows asks with its own firewall prompt.
pub(crate) fn airplay_firewall_notice() -> bool {
    #[cfg(all(not(target_family = "wasm"), feature = "test-support"))]
    {
        // Let an isolated native test see the notice on any desktop.
        std::env::var_os("IPTV_TEST_AIRPLAY_FIREWALL").as_deref() == Some("1".as_ref())
    }
    #[cfg(not(all(not(target_family = "wasm"), feature = "test-support")))]
    {
        LINUX
    }
}

/// Keys come from a TV remote that reports each key's press and release
/// (Android's, and a browser TV's through its NSH platform), not from a
/// keyboard whose bindings NSH's keymap fires.
pub(crate) const REMOTE_KEYS: bool = ANDROID || REMOTE_ONLY;

/// The font files the app registers itself, WOFF2. A browser package's
/// page loads them instead (feature `browser-package`, `hosts/tizen-nsh`),
/// which keeps them out of the module.
#[cfg(not(all(target_family = "wasm", feature = "browser-package")))]
pub(crate) const FONT_FILES: &[(&str, &[u8])] = &[
    (
        "Roboto",
        include_bytes!("../fonts/Roboto-Regular.woff2").as_slice(),
    ),
    (
        "Roboto",
        include_bytes!("../fonts/Roboto-Medium.woff2").as_slice(),
    ),
    (
        "Roboto Condensed",
        include_bytes!("../fonts/RobotoCondensed-Regular.woff2").as_slice(),
    ),
];
/// The font files the app registers itself: none, the page loads them.
#[cfg(all(target_family = "wasm", feature = "browser-package"))]
pub(crate) const FONT_FILES: &[(&str, &[u8])] = &[];

/// The startup splash's artwork: Zap's TV wordmark (`art/icon/splash.svg`),
/// a vector drawn on the window's own background, embedded so startup needs
/// no file or network access.
pub(crate) fn splash_artwork() -> nsh_core::element::ImageSrc {
    nsh_core::element::ImageSrc::svg_markup(include_str!("../../../art/icon/splash.svg"))
}

/// Compact Zap lightning-TV emblem (`art/icon/glyph.svg`) for headers and brand marks.
pub(crate) fn glyph_artwork() -> nsh_core::element::ImageSrc {
    nsh_core::element::ImageSrc::svg_markup(include_str!("../../../art/icon/glyph.svg"))
}

/// The host's public entry points, re-exported at the crate root (a
/// platform's native components).
#[cfg(not(target_family = "wasm"))]
pub use native::exports;
#[cfg(target_family = "wasm")]
pub use web::exports;

static TUI_MODE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Enables TUI-host layout adjustments (such as bypassing desktop horizontal
/// `StickyCells` wrappers that `nsh-platform-tui` does not implement).
pub fn set_tui_mode(enabled: bool) {
    TUI_MODE.store(enabled, std::sync::atomic::Ordering::Relaxed);
}

pub(crate) fn is_tui_mode() -> bool {
    TUI_MODE.load(std::sync::atomic::Ordering::Relaxed)
}

/// The local mock server (`tools/mock-server.py`) as the player reaches it:
/// through the Android emulator's host alias, or on this machine. Debug
/// builds only: the synthetic guide's channels have no streams in a release.
#[cfg(all(debug_assertions, target_os = "android"))]
pub(crate) const MOCK_SERVER: &str = "http://10.0.2.2:8089";
#[cfg(all(debug_assertions, not(target_os = "android")))]
pub(crate) const MOCK_SERVER: &str = "http://127.0.0.1:8089";

/// Native players on these desktops can be routed to auxiliary windows.
pub(crate) const PLAYER_POPUPS: bool = LINUX || MACOS || WINDOWS;
