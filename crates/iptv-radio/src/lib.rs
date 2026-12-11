// [INPUT]: depends on `serde`, `serde_json`, and `url` (sans-IO, wasm32-safe).
// [OUTPUT]: exports Zap Radio domain types, curated Chinese & Global stations, Radio Browser / `radio.qiaomu.ai` directory protocol, local `TasteProfile` ranking, and `#EXTM3U` playlist export.
// [POS]: portable radio engine crate inside the Zap workspace, ported from Qiaomu Radio (`qiaomu-radio`, GPL-3.0-or-later).
// [PROTOCOL]: Update this header on change, then check GEMINI.md

pub mod curated;
pub mod directory;
pub mod discover;
pub mod m3u;
pub mod model;
pub mod taste;

pub use curated::{
    all_curated_stations, china_curated_stations, curated_for_mood, global_curated_stations,
};
pub use directory::{
    QIAOMU_RADIO_API, RADIO_BROWSER_MIRRORS, deduplicate_stations, parse_qiaomu_fallback_json,
    parse_radio_browser_json, qiaomu_fallback_url, qiaomu_play_url, search_urls,
    select_popular_music,
};
pub use discover::{
    DiscoverItem, DiscoverQuery, DiscoverSource, IPRD_VALIDATION_URL, IPTV_ORG_BLOCKLIST_URL,
    IPTV_ORG_CHANNELS_URL, IPTV_ORG_STREAMS_URL, filter_discover_items,
    from_radio_browser_stations, iprd_country_m3u_url, parse_iprd_m3u, parse_iprd_validation,
    parse_iptv_org_catalog, render_discover_m3u,
};
pub use m3u::{render_curated_pack_m3u, render_m3u};
pub use model::{
    BROWSE_GROUPS, BrowseGroup, DirectoryFilter, HistoryEntry, LANGUAGES, REGIONS, RadioMood,
    RadioStation, country_label_zh, genre_label_zh,
};
pub use taste::TasteProfile;
