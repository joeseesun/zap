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

fn push_video_channel(
    out: &mut String,
    id: &str,
    name: &str,
    group_title: &str,
    url: &str,
    logo: &str,
) {
    let id = escape_attr(id);
    let escaped_name = escape_attr(name);
    let group = escape_attr(group_title);
    let logo = escape_attr(logo);
    let display = clean_display(name);
    let _ = writeln!(
        out,
        "#EXTINF:-1 tvg-id=\"{id}\" tvg-name=\"{escaped_name}\" tvg-logo=\"{logo}\" group-title=\"{group}\",{display}"
    );
    let _ = writeln!(out, "{}", url.trim());
}

/// Verified open-access broadcaster 4K/1080p/720p live video HLS channels merged from
/// `qiaomu-iptv` & Zap curated bank, strictly separated into `电视 · ...` groups.
const CURATED_HD_TV: [(&str, &str, &str, &str, &str); 24] = [
    // ── 电视 · 中文高清 ──
    (
        "tv-hebei-4k",
        "河北卫视 4K",
        "电视 · 中文高清",
        "https://event.pull.hebtv.com/live/live101.m3u8",
        "https://i.imgur.com/Z5Ppzbi.png",
    ),
    (
        "tv-cctv4-eu",
        "CCTV-4 中文国际 HD",
        "电视 · 中文高清",
        "https://dash2.antik.sk/live/test_cctv_tizen/playlist.m3u8",
        "",
    ),
    (
        "tv-guangdong-hd",
        "广东卫视 HD",
        "电视 · 中文高清",
        "https://h5cul1yar48um3t.wcetv.com/hls/gdsatellite.m3u8",
        "https://parco-zh.github.io/demo/guangdong.jpg",
    ),
    (
        "tv-hakka-hd",
        "客家卫视 HD",
        "电视 · 中文高清",
        "https://h5cul1yar48um3t.wcetv.com/hls/hakkatv.m3u8",
        "https://i.imgur.com/1CdGSbU.png",
    ),
    (
        "tv-dongguan-hd",
        "东莞新闻综合 HD",
        "电视 · 中文高清",
        "https://stream.sun0769.com/dgrtv1/mp4tv1_800/index.m3u8",
        "https://www.tvchinese.net/uploads/tv/dgtv1.jpg",
    ),
    (
        "tv-harbin-movie",
        "哈尔滨影视频道",
        "电视 · 中文高清",
        "https://stream.hrbtv.net/yspd/playlist.m3u8",
        "https://www.tvchinese.net/uploads/tv/haerbin.jpg",
    ),
    (
        "tv-cctv-plus",
        "CCTV+ 国际新闻",
        "电视 · 中文高清",
        "https://cd-live-stream.news.cctvplus.com/live/smil:CHANNEL2.smil/playlist.m3u8",
        "https://i.imgur.com/qSg862A.png",
    ),
    // ── 电视 · 国际新闻 ──
    (
        "tv-bbc-news",
        "BBC News Live HD",
        "电视 · 国际新闻",
        "https://vs-hls-push-ww-live.akamaized.net/x=4/i=urn:bbc:pips:service:bbc_news_channel_hd/t=3840/v=pv14/b=5070016/main.m3u8",
        "",
    ),
    (
        "tv-cna-sg",
        "CNA 新加坡亚洲新闻台 HD",
        "电视 · 国际新闻",
        "https://d2e1asnsl7br7b.cloudfront.net/7782e205e72f43aeb4a48ec97f66ebbe/index_4.m3u8",
        "",
    ),
    (
        "tv-cgtn-en",
        "CGTN 国际新闻 HD",
        "电视 · 国际新闻",
        "https://english-livebkali.cgtn.com/live/encgtn.m3u8",
        "https://upload.wikimedia.org/wikipedia/commons/thumb/8/81/CGTN.svg/512px-CGTN.svg.png",
    ),
    (
        "tv-cgtn-biz",
        "CGTN Global Biz 财经 1080p",
        "电视 · 国际新闻",
        "https://fastlive.cctvplus.com/out/v1/2b3d8a0c805d437f9dc85b764c2ac599/index.m3u8",
        "https://i.imgur.com/qBmomnF.png",
    ),
    (
        "tv-france24-en",
        "France 24 English 1080p",
        "电视 · 国际新闻",
        "https://live.france24.com/hls/live/2037218-b/F24_EN_HI_HLS/master_5000.m3u8",
        "",
    ),
    (
        "tv-trt-world",
        "TRT World 国际新闻 1080p",
        "电视 · 国际新闻",
        "https://dash2.antik.sk/live/test_trt_world_atktv/playlist.m3u8",
        "",
    ),
    (
        "tv-wion-hd",
        "WION 国际英语新闻 1080p",
        "电视 · 国际新闻",
        "https://d7x8z4yuq42qn.cloudfront.net/index_7.m3u8",
        "https://dtil.tmsimg.com/assets/s144087_ld_h15_aa.png",
    ),
    (
        "tv-arirang-hd",
        "Arirang TV 韩国阿里郎 HD",
        "电视 · 国际新闻",
        "https://dash3.antik.sk/live/test_arirang/playlist.m3u8",
        "https://i.imgur.com/kk2MdNC.png",
    ),
    (
        "tv-rt-hd",
        "RT 国际英语新闻 1080p",
        "电视 · 国际新闻",
        "https://wisewatchoott.wiseplayout.com/RT/master.m3u8",
        "https://dtil.tmsimg.com/assets/s142401_ld_h15_aa.png",
    ),
    (
        "tv-france24-fr",
        "France 24 Français 1080p",
        "电视 · 国际新闻",
        "https://live.france24.com/hls/live/2037179-b/F24_FR_HI_HLS/master_5000.m3u8",
        "",
    ),
    (
        "tv-france24-es",
        "France 24 Español 1080p",
        "电视 · 国际新闻",
        "https://live.france24.com/hls/live/2037220-b/F24_ES_HI_HLS/master_5000.m3u8",
        "",
    ),
    // ── 电视 · 纪录片与旅行 ──
    (
        "tv-cgtn-doc",
        "CGTN Documentary 纪录片 1080p",
        "电视 · 纪录片与旅行",
        "https://english-livebkali.cgtn.com/live/doccgtn.m3u8",
        "https://i.imgur.com/JHv0WxM.png",
    ),
    (
        "tv-discovering-china",
        "Discovering China 发现中国 1080p",
        "电视 · 纪录片与旅行",
        "https://fastlive.cctvplus.com/out/v1/8442c3bfd4c64a3984389328f6087879/index.m3u8",
        "https://i.imgur.com/wr2bLaA.png",
    ),
    (
        "tv-china-travel",
        "China Travel 游历中国 1080p",
        "电视 · 纪录片与旅行",
        "https://fastlive.cctvplus.com/out/v1/ca6f9297b7314a63959435028af287fc/index.m3u8",
        "https://i.imgur.com/vSgY3CD.png",
    ),
    (
        "tv-closeup-china",
        "Close-Up China 聚焦中国 1080p",
        "电视 · 纪录片与旅行",
        "https://fastlive.cctvplus.com/out/v1/8b4721e0e55f41c0b6dc1f62a79f4a2d/index.m3u8",
        "https://i.imgur.com/Erol9gj.png",
    ),
    (
        "tv-chine-merveille",
        "Chine Merveille 魅力中国 1080p",
        "电视 · 纪录片与旅行",
        "https://fastlive.cctvplus.com/out/v1/a0730029752d4af7b1e5cc03d4e9c361/index.m3u8",
        "https://i.imgur.com/FlbLRC4.png",
    ),
    (
        "tv-china-en-vivo",
        "China en Vivo 活力中国 1080p",
        "电视 · 纪录片与旅行",
        "https://fastlive.cctvplus.com/out/v1/e5288609a5e946c2882c797ef969b826/index.m3u8",
        "https://i.imgur.com/xN3thUv.png",
    ),
];

/// Renders Zap's built-in curated 4K/HD Live TV + Chinese FM & 6 mood radio channels into one `#EXTM3U` pack.
#[must_use]
pub fn render_curated_pack_m3u() -> String {
    let mut out = String::from("#EXTM3U\n");
    for (id, name, group, url, logo) in CURATED_HD_TV {
        push_video_channel(&mut out, id, name, group, url, logo);
    }
    for station in china_curated_stations() {
        push_station(&mut out, &station, "电台 · 中文精选");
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
        let group = format!("电台 · {} ({})", mood.label_zh(), mood.label_en());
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
