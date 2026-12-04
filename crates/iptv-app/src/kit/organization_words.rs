//! Shared localized labels for organization sort orders.

use iptv_core::organization::Sort;

use crate::kit::i18n::tr;

pub(crate) fn sort_label(sort: Sort) -> &'static str {
    match sort {
        Sort::Provider => tr("Playlist order"),
        Sort::Name => tr("Name (A–Z)"),
        Sort::NameDescending => tr("Name (Z–A)"),
        Sort::LastWatched => tr("Last watched (newest first)"),
        Sort::OldestWatched => tr("Last watched (oldest first)"),
        Sort::MostWatched => tr("Watch time (most first)"),
        Sort::LeastWatched => tr("Watch time (least first)"),
        Sort::Manual => tr("Custom order"),
    }
}
