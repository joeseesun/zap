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

fn push_video_channel(out: &mut String, id: &str, name: &str, group_title: &str, url: &str) {
    let id = escape_attr(id);
    let escaped_name = escape_attr(name);
    let group = escape_attr(group_title);
    let display = clean_display(name);
    let _ = writeln!(
        out,
        "#EXTINF:-1 tvg-id=\"{id}\" tvg-name=\"{escaped_name}\" group-title=\"{group}\",{display}"
    );
    let _ = writeln!(out, "{}", url.trim());
}

/// Verified open-access broadcaster HD live video HLS channels (720p/1080p H.264).
const CURATED_HD_TV: [(&str, &str, &str); 8] = [
    (
        "tv-cgtn-doc",
        "CGTN Documentary 纪录片 HD",
        "https://english-livetx.cgtn.com/hls/yypdjlctzb_hd.m3u8",
    ),
    (
        "tv-bbc-news",
        "BBC News Live HD",
        "https://vs-hls-push-ww-live.akamaized.net/x=4/i=urn:bbc:pips:service:bbc_news_channel_hd/t=3840/v=pv14/b=5070016/main.m3u8",
    ),
    (
        "tv-cna-sg",
        "CNA 新加坡亚洲新闻台 HD",
        "https://d2e1asnsl7br7b.cloudfront.net/7782e205e72f43aeb4a48ec97f66ebbe/index_4.m3u8",
    ),
    (
        "tv-france24-en",
        "France 24 English 1080p",
        "https://live.france24.com/hls/live/2037218-b/F24_EN_HI_HLS/master_5000.m3u8",
    ),
    (
        "tv-cgtn-en",
        "CGTN English 国际新闻 HD",
        "https://english-livetx.cgtn.com/hls/yypdyyctzb_hd.m3u8",
    ),
    (
        "tv-trt-world",
        "TRT World 国际高清新闻 HD",
        "https://tv-trtworld.medya.trt.com.tr/master_720.m3u8",
    ),
    (
        "tv-france24-fr",
        "France 24 Français 1080p",
        "https://live.france24.com/hls/live/2037179-b/F24_FR_HI_HLS/master_5000.m3u8",
    ),
    (
        "tv-france24-es",
        "France 24 Español 1080p",
        "https://live.france24.com/hls/live/2037220-b/F24_ES_HI_HLS/master_5000.m3u8",
    ),
];

/// Renders Zap's built-in curated HD Live TV + Chinese FM & 6 mood radio channels into one `#EXTM3U` pack.
#[must_use]
pub fn render_curated_pack_m3u() -> String {
    let mut out = String::from("#EXTM3U\n");
    for (id, name, url) in CURATED_HD_TV {
        push_video_channel(&mut out, id, name, "闪电精选 · 高清电视 HD", url);
    }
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
