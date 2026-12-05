//! Portable chooser state and the values associated with each rendered row.
use crate::play_bar::Control;
use crate::player_options::Chooser;
use iptv_core::tracks::Kind as Track;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Picture,
    Cast,
    AirPlay,
    CastEnded,
    More,
    Volume,
    Sleep,
    Track(Track),
    AudioDelay,
    /// The recently watched channels.
    History,
    /// No or Yes before leaving the app.
    Leave,
    /// Keep or Remove before removing the favorites missing from their
    /// playlists' latest updates (the removal's value names them).
    RemoveMissing,
}

/// The open chooser.
#[derive(Clone, Debug, PartialEq)]
pub struct Open<W> {
    pub kind: Kind,
    pub labels: Vec<String>,
    /// What each entry sets, for tracks (a track id, `auto`, `off`) and
    /// history (a channel key).
    pub values: Vec<String>,
    /// Snapshot behind both the translated labels and their opaque pick values.
    pub tracks: Option<iptv_core::tracks::Tracks>,
    pub receivers: Vec<iptv_core::cast::Receiver>,
    // Preserve action identity for a press and keep the originating desktop window.
    pub more: Option<More<W>>,
    pub list: Chooser,
}

#[derive(Clone, Debug, PartialEq)]
pub struct More<W> {
    pub controls: Vec<Control>,
    pub window: Option<W>,
}
