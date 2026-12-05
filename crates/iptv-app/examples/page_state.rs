//! Open a native window on one synthetic page state.
//! cargo run -p iptv-app --features test-support --example page_state -- vod-loaded

#[cfg(target_os = "linux")]
use nsh_platform_linux as platform;
#[cfg(target_os = "macos")]
use nsh_platform_macos as platform;
#[cfg(target_os = "windows")]
use nsh_platform_windows as platform;

#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
fn main() -> impl std::process::Termination {
    let state = std::env::args().nth(1).unwrap_or_default();
    let root = match iptv_app::mount_page_state(&state) {
        Ok(root) => root,
        Err(error) => {
            eprintln!("{error}; supply a page state such as vod-loaded");
            std::process::exit(2);
        }
    };
    platform::run_app(
        platform::AppSource::Rust(root),
        platform::AppOptions {
            title: format!("Patina page state — {state}"),
            app_id: "org.example.patina.page-state".into(),
            size: (1280, 720),
            ..Default::default()
        },
    )
}

#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
fn main() {
    eprintln!("page_state opens a window on Linux, macOS, or Windows");
}
