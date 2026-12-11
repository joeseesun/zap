//! Pure view module for the settings screen (`SettingsStore`).

mod about_card;
mod ai_models_card;
mod desktop;
mod desktop_cards;
mod editors;
mod view;

pub(crate) use view::layer;

const WHITE: u32 = 0xFFFFFF;
/// Titles of rows the app does not act on.
const DIM_ALPHA: u8 = 0x80;
const PANEL_ALPHA: u8 = 0xE0;
