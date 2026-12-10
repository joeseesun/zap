// [INPUT]: depends on `crate::curated` and `crate::model::{RadioMood, RadioStation}`.
// [OUTPUT]: exports `render_m3u` and `render_curated_pack_m3u` emitting language-tagged `#EXTM3U` playlists (40 verified 4K/1080p/720p live TV channels + 32 live radio stations) compatible with `iptv-providers`.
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

fn station_lang_code(station: &RadioStation) -> &'static str {
    let l = station.language.to_ascii_lowercase();
    if l.contains("中文") || l.contains("普通话") || l.contains("chinese") || station.country_code == "CN" {
        "zh"
    } else if l.contains("french") || l.contains("法") || station.country_code == "FR" {
        "fr"
    } else if l.contains("german") || l.contains("德") || station.country_code == "DE" || station.country_code == "CH" {
        "de"
    } else if l.contains("japanese") || l.contains("日") || station.country_code == "JP" {
        "ja"
    } else if l.contains("korean") || l.contains("韩") || station.country_code == "KR" {
        "ko"
    } else if l.contains("spanish") || l.contains("西") || station.country_code == "ES" {
        "es"
    } else if l.contains("italian") || l.contains("意") || station.country_code == "IT" {
        "it"
    } else {
        "en"
    }
}

fn push_station(out: &mut String, station: &RadioStation, group_title: &str) {
    let id = escape_attr(&station.id);
    let name = escape_attr(&station.name);
    let logo = escape_attr(&station.favicon);
    let group = escape_attr(group_title);
    let lang = station_lang_code(station);
    let display = clean_display(&station.name);
    let _ = writeln!(
        out,
        "#EXTINF:-1 tvg-id=\"{id}\" tvg-name=\"{name}\" tvg-logo=\"{logo}\" tvg-language=\"{lang}\" group-title=\"{group}\" radio=\"true\",{display}"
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
    lang: &str,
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
        "#EXTINF:-1 tvg-id=\"{id}\" tvg-name=\"{escaped_name}\" tvg-logo=\"{logo}\" tvg-language=\"{lang}\" group-title=\"{group}\",{display}"
    );
    let _ = writeln!(out, "{}", url.trim());
}

/// Verified open-access broadcaster 4K/1080p/720p live video HLS channels merged from
/// `qiaomu-iptv`, `fanmingming/live`, `Free-TV/IPTV`, and `iptv-org`, explicitly tagged
/// with ISO language (`zh`, `en`, `ja`, `ko`, `fr`, `es`) and cleanly grouped under `电视 · ...`.
const CURATED_HD_TV: [(&str, &str, &str, &str, &str, &str); 39] = [
    // ── 电视 · 中文高清 (zh — 不需要双语字幕) ──
    (
        "tv-hebei-4k",
        "河北卫视 4K",
        "zh",
        "电视 · 中文高清",
        "https://event.pull.hebtv.com/live/live101.m3u8",
        "https://i.imgur.com/Z5Ppzbi.png",
    ),
    (
        "tv-zhejiang-hd",
        "浙江卫视 1080p",
        "zh",
        "电视 · 中文高清",
        "https://ali-m-l.cztv.com/channels/lantian/channel001/1080p.m3u8",
        "https://live.fanmingming.cn/tv/浙江卫视.png",
    ),
    (
        "tv-cctv4-eu",
        "CCTV-4 中文国际 HD",
        "zh",
        "电视 · 中文高清",
        "https://dash2.antik.sk/live/test_cctv_tizen/playlist.m3u8",
        "https://i.imgur.com/kx8metk.png",
    ),
    (
        "tv-guangdong-hd",
        "广东卫视 HD",
        "zh",
        "电视 · 中文高清",
        "https://h5cul1yar48um3t.wcetv.com/hls/gdsatellite.m3u8",
        "https://parco-zh.github.io/demo/guangdong.jpg",
    ),
    (
        "tv-zhijiang-doc",
        "之江纪录 1080p",
        "zh",
        "电视 · 中文高清",
        "https://ali-m-l.cztv.com/channels/lantian/channel012/1080p.m3u8",
        "https://live.fanmingming.cn/tv/之江纪录.png",
    ),
    (
        "tv-zj-movie",
        "浙江影视娱乐 1080p",
        "zh",
        "电视 · 中文高清",
        "https://ali-m-l.cztv.com/channels/lantian/channel005/1080p.m3u8",
        "https://live.fanmingming.cn/tv/浙江影视娱乐.png",
    ),
    (
        "tv-zj-news",
        "浙江新闻 1080p",
        "zh",
        "电视 · 中文高清",
        "https://ali-m-l.cztv.com/channels/lantian/channel007/1080p.m3u8",
        "https://live.fanmingming.cn/tv/浙江新闻.png",
    ),
    (
        "tv-zj-econ",
        "浙江经济生活 1080p",
        "zh",
        "电视 · 中文高清",
        "https://ali-m-l.cztv.com/channels/lantian/channel003/1080p.m3u8",
        "https://live.fanmingming.cn/tv/浙江经济生活.png",
    ),
    (
        "tv-zj-qianjiang",
        "浙江钱江都市 1080p",
        "zh",
        "电视 · 中文高清",
        "https://ali-m-l.cztv.com/channels/lantian/channel002/1080p.m3u8",
        "https://live.fanmingming.cn/tv/钱江都市.png",
    ),
    (
        "tv-zj-edu",
        "浙江教科影视 1080p",
        "zh",
        "电视 · 中文高清",
        "https://ali-m-l.cztv.com/channels/lantian/channel004/1080p.m3u8",
        "https://live.fanmingming.cn/tv/浙江教科影视.png",
    ),
    (
        "tv-zj-life",
        "浙江民生休闲 1080p",
        "zh",
        "电视 · 中文高清",
        "https://ali-m-l.cztv.com/channels/lantian/channel006/1080p.m3u8",
        "https://live.fanmingming.cn/tv/浙江民生休闲.png",
    ),
    (
        "tv-zj-intl",
        "浙江国际 1080p",
        "zh",
        "电视 · 中文高清",
        "https://ali-m-l.cztv.com/channels/lantian/channel010/1080p.m3u8",
        "https://live.fanmingming.cn/tv/浙江国际.png",
    ),
    (
        "tv-zj-kids",
        "浙江少儿 1080p",
        "zh",
        "电视 · 中文高清",
        "https://ali-m-l.cztv.com/channels/lantian/channel008/1080p.m3u8",
        "https://live.fanmingming.cn/tv/浙江少儿.png",
    ),
    (
        "tv-hakka-hd",
        "客家卫视 HD",
        "zh",
        "电视 · 中文高清",
        "https://h5cul1yar48um3t.wcetv.com/hls/hakkatv.m3u8",
        "https://i.imgur.com/1CdGSbU.png",
    ),
    (
        "tv-dongguan-hd",
        "东莞新闻综合 HD",
        "zh",
        "电视 · 中文高清",
        "https://stream.sun0769.com/dgrtv1/mp4tv1_800/index.m3u8",
        "https://www.tvchinese.net/uploads/tv/dgtv1.jpg",
    ),
    (
        "tv-harbin-movie",
        "哈尔滨影视频道",
        "zh",
        "电视 · 中文高清",
        "https://stream.hrbtv.net/yspd/playlist.m3u8",
        "https://www.tvchinese.net/uploads/tv/haerbin.jpg",
    ),
    (
        "tv-cctv-plus",
        "CCTV+ 国际新闻",
        "zh",
        "电视 · 中文高清",
        "https://cd-live-stream.news.cctvplus.com/live/smil:CHANNEL2.smil/playlist.m3u8",
        "https://i.imgur.com/qSg862A.png",
    ),
    // ── 电视 · 国际新闻（英/日/韩/法/西 — 自动开启实时双语中文字幕） ──
    (
        "tv-bbc-news",
        "BBC News Live HD",
        "en",
        "电视 · 国际新闻",
        "https://vs-hls-push-ww-live.akamaized.net/x=4/i=urn:bbc:pips:service:bbc_news_channel_hd/t=3840/v=pv14/b=5070016/main.m3u8",
        "",
    ),
    (
        "tv-cna-sg",
        "CNA 新加坡亚洲新闻台 HD",
        "en",
        "电视 · 国际新闻",
        "https://d2e1asnsl7br7b.cloudfront.net/7782e205e72f43aeb4a48ec97f66ebbe/index_4.m3u8",
        "",
    ),
    (
        "tv-cgtn-en",
        "CGTN 国际新闻 HD",
        "en",
        "电视 · 国际新闻",
        "https://english-livebkali.cgtn.com/live/encgtn.m3u8",
        "https://live.fanmingming.cn/tv/CGTN.png",
    ),
    (
        "tv-cgtn-biz",
        "CGTN Global Biz 财经 1080p",
        "en",
        "电视 · 国际新闻",
        "https://fastlive.cctvplus.com/out/v1/2b3d8a0c805d437f9dc85b764c2ac599/index.m3u8",
        "https://i.imgur.com/qBmomnF.png",
    ),
    (
        "tv-france24-en",
        "France 24 English 1080p",
        "en",
        "电视 · 国际新闻",
        "https://live.france24.com/hls/live/2037218-b/F24_EN_HI_HLS/master_5000.m3u8",
        "",
    ),
    (
        "tv-trt-world",
        "TRT World 国际新闻 1080p",
        "en",
        "电视 · 国际新闻",
        "https://dash2.antik.sk/live/test_trt_world_atktv/playlist.m3u8",
        "",
    ),
    (
        "tv-wion-hd",
        "WION 国际英语新闻 1080p",
        "en",
        "电视 · 国际新闻",
        "https://d7x8z4yuq42qn.cloudfront.net/index_7.m3u8",
        "https://dtil.tmsimg.com/assets/s144087_ld_h15_aa.png",
    ),
    (
        "tv-arirang-hd",
        "Arirang TV 韩国阿里郎 HD",
        "en",
        "电视 · 国际新闻",
        "https://dash3.antik.sk/live/test_arirang/playlist.m3u8",
        "https://i.imgur.com/kk2MdNC.png",
    ),
    (
        "tv-rt-hd",
        "RT 国际英语新闻 1080p",
        "en",
        "电视 · 国际新闻",
        "https://wisewatchoott.wiseplayout.com/RT/master.m3u8",
        "https://dtil.tmsimg.com/assets/s142401_ld_h15_aa.png",
    ),
    (
        "tv-qvc-jp",
        "QVC Japan 日本直播 1080p",
        "ja",
        "电视 · 国际新闻",
        "https://d1flvb4iqlercm.cloudfront.net/live/live_1080p_2nd.m3u8",
        "https://i.imgur.com/6TWUVrh.png",
    ),
    (
        "tv-della-jp",
        "DellaTV Japan 日本频道 HD",
        "ja",
        "电视 · 国际新闻",
        "https://183.giatvcdn.com/giatvplayout7/giatv-211474/playlist.m3u8",
        "https://i.imgur.com/6lvQ3Xz.png",
    ),
    (
        "tv-mbc-kr",
        "MBC America 韩国频道 HD",
        "ko",
        "电视 · 国际新闻",
        "https://cdn-us-east-prod-ingest-infra-dacast-com.akamaized.net/624ff8f9-db18-da92-4d42-896fa2ff3eb3/source/index.m3u8",
        "",
    ),
    (
        "tv-abn-kr",
        "ABN Korea 韩国综合 HD",
        "ko",
        "电视 · 国际新闻",
        "https://vod2.abn.co.kr/IPHONE/abn.m3u8",
        "",
    ),
    (
        "tv-france24-fr",
        "France 24 Français 1080p",
        "fr",
        "电视 · 国际新闻",
        "https://live.france24.com/hls/live/2037179-b/F24_FR_HI_HLS/master_5000.m3u8",
        "",
    ),
    (
        "tv-7info-fr",
        "7 Info 法国新闻 HD",
        "fr",
        "电视 · 国际新闻",
        "https://video1.getstreamhosting.com:1936/8042/8042/playlist.m3u8",
        "https://i.imgur.com/jcl1nNR.png",
    ),
    (
        "tv-france24-es",
        "France 24 Español 1080p",
        "es",
        "电视 · 国际新闻",
        "https://live.france24.com/hls/live/2037220-b/F24_ES_HI_HLS/master_5000.m3u8",
        "",
    ),
    (
        "tv-canaria-es",
        "Televisión Canaria 西语 1080p",
        "es",
        "电视 · 国际新闻",
        "https://rtvclive.flumotion.cloud/rtvc1live/smil:channel1PRG.smil/playlist.m3u8",
        "https://i.imgur.com/68LNS8e.png",
    ),
    // ── 电视 · 纪录片与旅行 ──
    (
        "tv-cgtn-doc",
        "CGTN Documentary 纪录片 1080p",
        "en",
        "电视 · 纪录片与旅行",
        "https://english-livebkali.cgtn.com/live/doccgtn.m3u8",
        "https://live.fanmingming.cn/tv/CGTN纪录.png",
    ),
    (
        "tv-discovering-china",
        "Discovering China 发现中国 1080p",
        "en",
        "电视 · 纪录片与旅行",
        "https://fastlive.cctvplus.com/out/v1/8442c3bfd4c64a3984389328f6087879/index.m3u8",
        "https://i.imgur.com/wr2bLaA.png",
    ),
    (
        "tv-china-travel",
        "China Travel 游历中国 1080p",
        "en",
        "电视 · 纪录片与旅行",
        "https://fastlive.cctvplus.com/out/v1/ca6f9297b7314a63959435028af287fc/index.m3u8",
        "https://i.imgur.com/vSgY3CD.png",
    ),
    (
        "tv-closeup-china",
        "Close-Up China 聚焦中国 1080p",
        "en",
        "电视 · 纪录片与旅行",
        "https://fastlive.cctvplus.com/out/v1/8b4721e0e55f41c0b6dc1f62a79f4a2d/index.m3u8",
        "https://i.imgur.com/Erol9gj.png",
    ),
    (
        "tv-chine-merveille",
        "Chine Merveille 魅力中国 1080p",
        "fr",
        "电视 · 纪录片与旅行",
        "https://fastlive.cctvplus.com/out/v1/a0730029752d4af7b1e5cc03d4e9c361/index.m3u8",
        "https://i.imgur.com/FlbLRC4.png",
    ),
];

/// Renders Zap's built-in curated 4K/HD Live TV + Chinese FM & 6 mood radio channels into one `#EXTM3U` pack.
#[must_use]
pub fn render_curated_pack_m3u() -> String {
    let mut out = String::from("#EXTM3U\n");
    for (id, name, lang, group, url, logo) in CURATED_HD_TV {
        push_video_channel(&mut out, id, name, lang, group, url, logo);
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
        assert!(m3u.contains("tvg-language=\"zh\""));
        assert!(m3u.contains("tvg-language=\"en\""));
        assert!(m3u.contains("tvg-language=\"ja\""));
        assert!(m3u.contains("tvg-language=\"ko\""));
        let parsed = iptv_providers::m3u::parse_m3u(&m3u);
        assert!(parsed.error.is_none());
        assert!(
            parsed.channels.items.len() >= 60,
            "expected curated pack to yield >= 60 channels, got {}",
            parsed.channels.items.len()
        );
        assert!(
            parsed.groups.iter().any(|g| g.name.contains("中文高清")),
            "expected Chinese HD TV group"
        );
        assert!(
            parsed.groups.iter().any(|g| g.name.contains("中文精选")),
            "expected Chinese curated radio group"
        );
    }
}
