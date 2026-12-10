// [INPUT]: depends on `crate::model::{RadioMood, RadioStation}`.
// [OUTPUT]: exports broadcaster-owned HTTPS cold-start Chinese FM and Global curated stations from Qiaomu Radio.
// [POS]: offline/cold-start fallback station bank inside `iptv-radio`.
// [PROTOCOL]: Update this header on change, then check GEMINI.md

use crate::model::{RadioMood, RadioStation};

#[allow(clippy::too_many_arguments)]
fn station(
    id: &str,
    name: &str,
    stream_url: &str,
    homepage: &str,
    country: &str,
    country_code: &str,
    language: &str,
    tags: &[&str],
    codec: &str,
    bitrate: u32,
    votes: u64,
    source: &str,
) -> RadioStation {
    RadioStation {
        id: id.to_owned(),
        name: name.to_owned(),
        stream_url: stream_url.to_owned(),
        homepage: homepage.to_owned(),
        favicon: String::new(),
        tags: tags.iter().map(|t| (*t).to_owned()).collect(),
        country: country.to_owned(),
        country_code: country_code.to_owned(),
        language: language.to_owned(),
        codec: codec.to_owned(),
        bitrate,
        votes,
        click_count: votes,
        source: source.to_owned(),
    }
}

/// Broadcaster-owned Chinese public HTTPS live radio streams.
#[must_use]
pub fn china_curated_stations() -> Vec<RadioStation> {
    vec![
        station(
            "cn-cnr-voice-of-china",
            "央广中国之声",
            "https://ngcdn001.cnr.cn/live/zgzs/index.m3u8",
            "https://www.cnr.cn/",
            "中国",
            "CN",
            "普通话",
            &["news", "新闻", "综合", "央广"],
            "HLS",
            0,
            100,
            "china-curated",
        ),
        station(
            "cn-cnr-economy",
            "央广经济之声",
            "https://ngcdn002.cnr.cn/live/jjzs/index.m3u8",
            "https://www.cnr.cn/",
            "中国",
            "CN",
            "普通话",
            &["news", "财经", "新闻", "央广"],
            "HLS",
            0,
            90,
            "china-curated",
        ),
        station(
            "cn-brtv-music",
            "北京音乐广播 FM97.4",
            "https://brtv-radiolive.rbc.cn/alive/fm974.m3u8",
            "https://www.brtv.org.cn/",
            "中国",
            "CN",
            "普通话",
            &["pop", "easy listening", "音乐", "流行", "北京"],
            "HLS",
            0,
            86,
            "china-curated",
        ),
        station(
            "cn-brtv-traffic",
            "北京交通广播 FM103.9",
            "https://brtv-radiolive.rbc.cn/alive/fm1039.m3u8",
            "https://www.brtv.org.cn/",
            "中国",
            "CN",
            "普通话",
            &["talk", "交通", "城市", "北京"],
            "HLS",
            0,
            82,
            "china-curated",
        ),
        station(
            "cn-cri-south-sea",
            "CRI 南海之声",
            "https://sk.cri.cn/nhzs.m3u8",
            "https://news.cri.cn/",
            "中国",
            "CN",
            "普通话",
            &["world", "国际", "资讯", "华语"],
            "HLS",
            0,
            78,
            "china-curated",
        ),
        station(
            "cn-hebei-youth-music",
            "河北青年音乐广播",
            "https://radio.pull.hebtv.com/live/hebqcyy.m3u8",
            "https://www.hebtv.com/",
            "中国",
            "CN",
            "普通话",
            &["pop", "音乐", "青年", "河北"],
            "HLS",
            0,
            74,
            "china-curated",
        ),
    ]
}

/// Broadcaster-owned global HTTPS live radio streams checked at release time.
#[must_use]
pub fn global_curated_stations() -> Vec<RadioStation> {
    let g = |id, name, url, country, cc, lang, tags: &[&str], codec, bitrate| {
        station(
            id,
            name,
            url,
            "",
            country,
            cc,
            lang,
            tags,
            codec,
            bitrate,
            100,
            "global-curated",
        )
    };
    vec![
        g(
            "global-ambient-sleeping-pill",
            "Ambient Sleeping Pill",
            "https://radio.stereoscenic.com/asp-h",
            "United States",
            "US",
            "English",
            &["ambient", "chillout", "relax"],
            "MP3",
            128,
        ),
        g(
            "global-radio-paradise-mellow",
            "Radio Paradise Mellow Mix",
            "https://stream.radioparadise.com/mellow-320",
            "United States",
            "US",
            "English",
            &["chillout", "lounge", "easy listening"],
            "AAC",
            320,
        ),
        g(
            "global-radio-paradise",
            "Radio Paradise Main Mix",
            "https://stream.radioparadise.com/aac-320",
            "United States",
            "US",
            "English",
            &["rock", "eclectic", "world"],
            "AAC",
            320,
        ),
        g(
            "global-radio-paradise-rock",
            "Radio Paradise Rock Mix",
            "https://stream.radioparadise.com/rock-320",
            "United States",
            "US",
            "English",
            &["rock", "alternative"],
            "AAC",
            320,
        ),
        g(
            "global-fip",
            "FIP",
            "https://icecast.radiofrance.fr/fip-hifi.aac",
            "France",
            "FR",
            "Français",
            &["jazz", "world", "eclectic"],
            "AAC",
            192,
        ),
        g(
            "global-radio-swiss-jazz",
            "Radio Swiss Jazz",
            "https://stream.srg-ssr.ch/m/rsj/mp3_128",
            "Switzerland",
            "CH",
            "Deutsch",
            &["jazz", "soul"],
            "MP3",
            128,
        ),
        g(
            "global-jazz-radio-blues",
            "Jazz Radio Blues",
            "https://jazzblues.ice.infomaniak.ch/jazzblues-high.mp3",
            "France",
            "FR",
            "Français",
            &["jazz", "blues", "soul"],
            "MP3",
            128,
        ),
        g(
            "global-classic-fm",
            "Classic FM",
            "https://media-ice.musicradio.com/ClassicFMMP3",
            "United Kingdom",
            "GB",
            "English",
            &["classical", "instrumental"],
            "MP3",
            128,
        ),
        g(
            "global-wqxr",
            "WQXR",
            "https://stream.wqxr.org/wqxr",
            "United States",
            "US",
            "English",
            &["classical", "instrumental"],
            "MP3",
            128,
        ),
        g(
            "global-kexp",
            "KEXP 90.3 FM",
            "https://kexp-mp3-128.streamguys1.com/kexp128.mp3",
            "United States",
            "US",
            "English",
            &["rock", "indie", "alternative"],
            "MP3",
            128,
        ),
        g(
            "global-bbc-6music",
            "BBC Radio 6 Music",
            "https://stream.live.vc.bbcmedia.co.uk/bbc_6music",
            "United Kingdom",
            "GB",
            "English",
            &["rock", "alternative", "indie"],
            "MP3",
            128,
        ),
        g(
            "global-nts-1",
            "NTS Radio 1",
            "https://stream-relay-geo.ntslive.net/stream",
            "United Kingdom",
            "GB",
            "English",
            &["electronic", "underground", "world"],
            "MP3",
            128,
        ),
        g(
            "global-nts-2",
            "NTS Radio 2",
            "https://stream-relay-geo.ntslive.net/stream2",
            "United Kingdom",
            "GB",
            "English",
            &["electronic", "ambient", "experimental"],
            "MP3",
            128,
        ),
        g(
            "global-frisky",
            "Frisky Radio",
            "https://stream2.friskyradio.com/frisky_mp3_hi",
            "United States",
            "US",
            "English",
            &["electronic", "dance", "progressive"],
            "MP3",
            128,
        ),
        g(
            "global-fluxfm",
            "FluxFM",
            "https://streams.fluxfm.de/live/mp3-320/streams.fluxfm.de/",
            "Germany",
            "DE",
            "Deutsch",
            &["rock", "indie", "alternative"],
            "MP3",
            320,
        ),
        g(
            "global-dance-wave",
            "Dance Wave!",
            "https://dancewave.online/dance.mp3",
            "Hungary",
            "HU",
            "Magyar",
            &["dance", "electronic", "house"],
            "MP3",
            128,
        ),
        g(
            "global-reyfm",
            "REYFM Original",
            "https://listen.reyfm.de/original_192kbps.mp3",
            "Germany",
            "DE",
            "Deutsch",
            &["pop", "electronic"],
            "MP3",
            192,
        ),
        g(
            "global-mangoradio",
            "MANGORADIO",
            "https://mangoradio.stream.laut.fm/mangoradio",
            "Germany",
            "DE",
            "Deutsch",
            &["world", "variety", "music"],
            "MP3",
            128,
        ),
    ]
}

/// Returns all curated Chinese and global stations combined.
#[must_use]
pub fn all_curated_stations() -> Vec<RadioStation> {
    let mut all = china_curated_stations();
    all.extend(global_curated_stations());
    all
}

/// Returns curated stations matching `mood` (falling back to all curated stations for `Recommend`).
#[must_use]
pub fn curated_for_mood(mood: RadioMood) -> Vec<RadioStation> {
    let all = all_curated_stations();
    if mood == RadioMood::Recommend {
        return all;
    }
    let mood_tags = mood.tags();
    let matched: Vec<_> = all
        .iter()
        .filter(|s| {
            s.tags
                .iter()
                .any(|t| mood_tags.iter().any(|mt| t.eq_ignore_ascii_case(mt)))
        })
        .cloned()
        .collect();
    if matched.is_empty() { all } else { matched }
}
