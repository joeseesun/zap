//! Shared layout geometry at the current window width and text scale. The
//! window size class itself is portable (`iptv_presentation::layout`);
//! `crate::wiring::device::window_class` reads the current window's.

use std::rc::Rc;

use nsh_core::prelude::{Signal, Stored, provide_context, signal, stored, use_context};

pub use iptv_presentation::layout::Class;

mod guide_header;
mod list_panel;
pub use guide_header::*;
pub use list_panel::*;

#[derive(Clone, Copy)]
struct UiModeContext(Signal<crate::host::UiMode>);

#[derive(Clone, Copy)]
struct SplitWidthContext(Signal<Option<f32>>);

#[allow(dead_code)]
#[derive(Clone, Copy)]
struct AppIconCrimsonContext(Signal<bool>);

#[allow(dead_code)]
#[derive(Clone, Copy)]
struct LightModeContext(Signal<bool>);

type TvDiscoverKeyHandler = Rc<dyn Fn(iptv_nav::Action) -> bool>;

#[derive(Clone, Copy)]
struct TvDiscoverContext {
    open: Signal<bool>,
    keys: Stored<Option<TvDiscoverKeyHandler>>,
}

/// Provides the reactive UI interaction mode (`Desktop` vs `Tv`), resizable channel-column width,
/// reactive brand logo/accent selection, and reactive Light/Dark theme state.
pub(crate) fn install_ui_mode() {
    let light = crate::host::light_mode();
    provide_context(UiModeContext(signal(crate::host::ui_mode())));
    provide_context(SplitWidthContext(signal(None)));
    provide_context(AppIconCrimsonContext(signal(crate::host::app_icon_crimson())));
    provide_context(LightModeContext(signal(light)));
    provide_context(TvDiscoverContext {
        open: signal(false),
        keys: stored(None),
    });
    #[cfg(not(test))]
    nsh_core::prelude::set_color_scheme(if light {
        nsh_core::platform::Appearance::Light
    } else {
        nsh_core::platform::Appearance::Dark
    });
}

/// Active desktop Light/Dark appearance (`false` = Obsidian Dark, `true` = Vercel Light). Reactive!
pub(crate) fn light_mode() -> bool {
    #[cfg(test)]
    {
        crate::host::light_mode()
    }
    #[cfg(not(test))]
    {
        use_context::<LightModeContext>().map_or_else(crate::host::light_mode, |ctx| ctx.0.get())
    }
}

/// Switches and persists Light/Dark appearance, updating backdrop strips and all mounted views live.
pub(crate) fn set_light_mode(light: bool) -> bool {
    let applied = crate::host::set_light_mode(light);
    #[cfg(not(test))]
    {
        if let Some(ctx) = use_context::<LightModeContext>() {
            ctx.0.set(applied);
        }
        nsh_core::prelude::set_color_scheme(if applied {
            nsh_core::platform::Appearance::Light
        } else {
            nsh_core::platform::Appearance::Dark
        });
    }
    applied
}

/// Active app icon & brand palette (`false` = Ember Bolt, `true` = Crimson Origami). Reactive!
pub(crate) fn app_icon_crimson() -> bool {
    #[cfg(test)]
    {
        crate::host::app_icon_crimson()
    }
    #[cfg(not(test))]
    {
        use_context::<AppIconCrimsonContext>()
            .map_or_else(crate::host::app_icon_crimson, |ctx| ctx.0.get())
    }
}

/// Switches and persists the app icon & brand palette, updating all mounted views & macOS Dock live.
pub(crate) fn set_app_icon_crimson(crimson: bool) -> bool {
    let applied = crate::host::set_app_icon_crimson(crimson);
    #[cfg(not(test))]
    if let Some(ctx) = use_context::<AppIconCrimsonContext>() {
        ctx.0.set(applied);
    }
    applied
}

/// Updates the user-dragged middle channel column width (clamped safely for the active viewport).
pub(crate) fn set_desktop_channel_width(width: f32) {
    if let Some(ctx) = use_context::<SplitWidthContext>() {
        ctx.0.set(Some(width.clamp(240.0, 520.0)));
    }
}

/// Active interaction mode for this window (reactive when `install_ui_mode` is installed).
pub(crate) fn ui_mode() -> crate::host::UiMode {
    use_context::<UiModeContext>().map_or_else(crate::host::ui_mode, |ctx| ctx.0.get())
}

/// Whether the 10-foot TV Discover screen is open (reactive).
pub(crate) fn tv_discover_open() -> bool {
    use_context::<TvDiscoverContext>().is_some_and(|ctx| ctx.open.get())
}

/// Opens or closes the 10-foot TV Discover screen in the current owner.
pub(crate) fn set_tv_discover_open(open: bool) {
    if let Some(ctx) = use_context::<TvDiscoverContext>() {
        ctx.open.set(open);
    }
}

/// Registers or clears the active 10-foot TV Discover remote key handler.
pub(crate) fn register_tv_discover_keys(handler: Option<TvDiscoverKeyHandler>) {
    if let Some(ctx) = use_context::<TvDiscoverContext>() {
        let _ = ctx.keys.try_with(|slot| *slot = handler);
    }
}

/// Routes a remote action to the active 10-foot TV Discover screen if open.
pub(crate) fn dispatch_tv_discover_key(action: iptv_nav::Action) -> bool {
    let Some(ctx) = use_context::<TvDiscoverContext>() else {
        return false;
    };
    if !ctx.open.get_untracked() {
        return false;
    }
    let handler = ctx.keys.try_with(|slot| slot.clone()).flatten();
    handler.is_some_and(|f| f(action))
}

/// Switches and persists the active interaction mode (`Desktop` vs `Tv`), updating all views live.
pub(crate) fn set_ui_mode(mode: crate::host::UiMode) {
    let applied = crate::host::set_ui_mode(mode);
    if let Some(ctx) = use_context::<UiModeContext>() {
        ctx.0.set(applied);
    }
}

/// Shared desktop column geometry for the UI and persistent native player.
pub fn desktop_columns(width: f32) -> (f32, f32) {
    let nav = 164.0;
    let default_ch = (width * 0.24).clamp(260.0, 340.0);
    let max_ch = (width - nav - 380.0).clamp(260.0, 520.0);
    let ch = use_context::<SplitWidthContext>()
        .and_then(|ctx| ctx.0.get())
        .map_or(default_ch, |custom| custom.clamp(240.0, max_ch));
    (nav, ch)
}

pub(crate) fn desktop_browse() -> bool {
    crate::host::DESKTOP
        && !crate::host::is_tui_mode()
        && nsh_core::prelude::idiom() != nsh_core::platform::Idiom::Tv
        && ui_mode() == crate::host::UiMode::Desktop
}

pub fn desktop_preview(width: f32, height: f32) -> (f32, f32, f32, f32) {
    let (nav, channels) = desktop_columns(width);
    let divider = 7.0;
    let available = (width - nav - channels - divider - 48.0).max(0.0);
    let video_w = available.min(((height - 240.0).max(0.0) * 16.0 / 9.0).floor());
    (
        nav + channels + divider + 24.0,
        24.0,
        video_w,
        (video_w * 9.0 / 16.0).round(),
    )
}
