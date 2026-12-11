//! Pure view module for the settings screen (`SettingsStore`).

mod about_card;
mod ai_models_card;
mod desktop;
mod desktop_cards;
mod editors;
mod view;

use nsh_core::prelude::{Rgba, rgb};

pub(crate) use view::layer;

use crate::theme::{BRIGHT_TEXT, RADIO_GREEN, RESTING_ALPHA, SURFACE_BORDER_ALPHA, ZAP_CRIMSON, ZAP_CYAN};
use crate::tint;

const WHITE: u32 = 0xFFFFFF;
/// Titles of rows the app does not act on.
const DIM_ALPHA: u8 = 0x80;
const PANEL_ALPHA: u8 = 0xE0;

pub(super) fn is_light() -> bool {
    crate::kit::layout::light_mode()
}

pub(super) fn win_bg() -> Rgba {
    rgb(if is_light() { 0xFAFAFA } else { 0x0B0A0D })
}

pub(super) fn sidebar_bg() -> Rgba {
    rgb(if is_light() { 0xF5F5F5 } else { 0x100F13 })
}

pub(super) fn panel_bg() -> Rgba {
    rgb(if is_light() { 0xFFFFFF } else { 0x131217 })
}

pub(super) fn subtle_bg() -> Rgba {
    if is_light() {
        rgb(0xF4F4F5)
    } else {
        tint(WHITE, 0x06)
    }
}

pub(super) fn resting_bg() -> Rgba {
    if is_light() {
        tint(0x000000, 0x07)
    } else {
        tint(WHITE, RESTING_ALPHA)
    }
}

pub(super) fn border_col() -> Rgba {
    if is_light() {
        tint(0x000000, 0x16)
    } else {
        tint(WHITE, SURFACE_BORDER_ALPHA)
    }
}

pub(super) fn divider_col() -> Rgba {
    if is_light() {
        tint(0x000000, 0x12)
    } else {
        tint(WHITE, 0x10)
    }
}

pub(super) fn ink_col() -> Rgba {
    rgb(if is_light() { 0x171717 } else { BRIGHT_TEXT })
}

pub(super) fn muted_col() -> Rgba {
    rgb(if is_light() { 0x666666 } else { 0x9C97A1 })
}

pub(super) fn dim_col() -> Rgba {
    if is_light() {
        tint(0x171717, 0x66)
    } else {
        tint(WHITE, DIM_ALPHA)
    }
}

pub(super) fn accent_rgb() -> u32 {
    let crimson = crate::kit::layout::app_icon_crimson();
    if is_light() {
        if crimson { 0xD92D20 } else { 0xD44D00 }
    } else if crimson {
        ZAP_CRIMSON
    } else {
        ZAP_CYAN
    }
}

pub(super) fn green_rgb() -> u32 {
    if is_light() { 0x15803D } else { RADIO_GREEN }
}

pub(super) fn active_pill_bg() -> Rgba {
    if is_light() {
        rgb(0x171717)
    } else {
        tint(accent_rgb(), 0x34)
    }
}

pub(super) fn active_pill_border() -> Rgba {
    if is_light() {
        rgb(0x171717)
    } else {
        tint(accent_rgb(), 0x99)
    }
}

pub(super) fn active_pill_text() -> Rgba {
    rgb(WHITE)
}
