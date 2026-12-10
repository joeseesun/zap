// [INPUT]: depends on `crate::curated` and `crate::model::{RadioMood, RadioStation}`.
// [OUTPUT]: exports `render_m3u` and `render_curated_pack_m3u` to emit `#EXTM3U` radio playlists compatible with `iptv-providers`.
// [POS]: bridge between `iptv-radio` and Zap's universal M3U/Live TV playlist pipeline.
// [PROTOCOL]: Update this header on change, then check GEMINI.md

use std::fmt::Write as _;

use crate::curated::{china_curated_stations, curated_for_mood};
use crate::model::{RadioMood, RadioStation};

fn escape_attr(value: &str) -> String {
    value
        .replace(['"', '\r', '\n'], " ")
        .trim()
        .to_owned()
}

fn clean_display(value: &str) -> String {
    value.replace(['\r', '\n'], " ").trim().to_owned()
}

fn push_station(out: &mut String, station: &RadioStation, group_title: &str) {
    let id = escape_attr(&station.id);
    let name = escape_attr(&station.name);
    let logo = escape_attr(&station.favicon);
    let group = escape_attr(group_title);
    let display = clean_display(&station.name);
    let _ = writeln!(
        out,
        "#EXTINF:-1 tvg-id=\"{id}\" tvg-name=\"{name}\" tvg-logo=\"{logo}\" group-title=\"{group}\" radio=\"true\",{display}"
    );
    let _ = writeln!(out, "{}", station.stream_url.trim());
}

/// Renders a list of radio stations as an `#EXTM3U` playlist under `group_title`.
#[must_use]
pub fn render_m3u(stations: &[RadioStation], group_title: &str) -> String {
    let mut out = String::from("#EXTM3U\n");
    for station in stations {
        if station.stream_url.starts_with("https://") {
            push_station(&mut out, station, group_title);
        }
    }
    out
}

/// Renders Zap Radio's built-in curated Chinese FM + 6 mood channels into one `#EXTM3U` pack.
#[must_use]
pub fn render_curated_pack_m3u() -> String {
    let mut out = String::from("#EXTM3U\n");
    for station in china_curated_stations() {
        push_station(&mut out, &station, "闪电电台 · 中文精选");
    }
    let moods = [
        RadioMood::Focus,
        RadioMood::Unwind,
        RadioMood::Jazz,
        RadioMood::Classical,
        RadioMood::Energy,
        RadioMood::World,
    ];
    for mood in moods {
        let group = format!("闪电电台 · {} ({})", mood.label_zh(), mood.label_en());
        for station in curated_for_mood(mood) {
            if !station.id.starts_with("cn-") {
                push_station(&mut out, &station, &group);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::render_curated_pack_m3u;

    #[test]
    fn curated_pack_parses_cleanly_through_iptv_providers_m3u() {
        let m3u = render_curated_pack_m3u();
        assert!(m3u.starts_with("#EXTM3U\n"));
        let parsed = iptv_providers::m3u::parse_m3u(&m3u);
        assert!(parsed.error.is_none());
        assert!(
            parsed.channels.items.len() >= 15,
            "expected curated pack to yield >= 15 radio channels, got {}",
            parsed.channels.items.len()
        );
        assert!(
            parsed
                .groups
                .iter()
                .any(|g| g.name.contains("中文精选")),
            "expected Chinese curated radio group"
        );
    }
}
