// [INPUT]: depends on `crate::model::{DirectoryFilter, RadioMood, RadioStation}`, `serde`, `serde_json`, and `url`.
// [OUTPUT]: exports Radio Browser & `radio.qiaomu.ai` request URL builders, JSON response parsers, deduplication, and music diversity selector.
// [POS]: sans-IO directory protocol layer of `iptv-radio`, mirroring `qiaomu-radio/plugin-src/radio-service.ts` and `serverPolicy.mjs`.
// [PROTOCOL]: Update this header on change, then check GEMINI.md

use std::collections::{HashMap, HashSet};

use serde::Deserialize;
use url::Url;

use crate::model::{DirectoryFilter, RadioMood, RadioStation};

/// Public Qiaomu Radio fallback directory origin.
pub const QIAOMU_RADIO_API: &str = "https://radio.qiaomu.ai";

/// Public Radio Browser JSON API mirrors tried in order.
pub const RADIO_BROWSER_MIRRORS: &[&str] = &[
    "https://de1.api.radio-browser.info/json",
    "https://nl1.api.radio-browser.info/json",
    "https://fi1.api.radio-browser.info/json",
];

/// Builds ordered Radio Browser search URLs across all configured mirrors.
#[must_use]
pub fn search_urls(mood: RadioMood, query: &str, filter: &DirectoryFilter) -> Vec<String> {
    let effective = mood.effective_query_mood();
    let trimmed_query = query.trim();
    RADIO_BROWSER_MIRRORS
        .iter()
        .filter_map(|base| {
            let mut url = Url::parse(&format!("{base}/stations/search")).ok()?;
            {
                let mut pairs = url.query_pairs_mut();
                pairs.append_pair("hidebroken", "true");
                pairs.append_pair("limit", "60");
                pairs.append_pair("order", "clickcount");
                pairs.append_pair("tagExact", "true");
                pairs.append_pair("languageExact", "true");
                pairs.append_pair("reverse", "true");

                if !trimmed_query.is_empty() {
                    let capped: String = trimmed_query.chars().take(80).collect();
                    pairs.append_pair("name", &capped);
                } else if let Some(tag) = filter.tag.as_deref().filter(|s| !s.is_empty()) {
                    pairs.append_pair("tag", tag);
                } else if filter.country.as_deref().unwrap_or("").is_empty()
                    && filter.language.as_deref().unwrap_or("").is_empty()
                {
                    let default_tag = effective.tags().first().copied().unwrap_or("music");
                    pairs.append_pair("tag", default_tag);
                }

                if let Some(country) = filter.country.as_deref().filter(|s| !s.is_empty()) {
                    pairs.append_pair("countrycode", country);
                }
                if let Some(language) = filter.language.as_deref().filter(|s| !s.is_empty()) {
                    pairs.append_pair("language", language);
                }
            }
            Some(url.into())
        })
        .collect()
}

/// Builds the `radio.qiaomu.ai` fallback stations URL when no extra directory filter is active.
#[must_use]
pub fn qiaomu_fallback_url(mood: RadioMood, query: &str) -> String {
    let effective = mood.effective_query_mood();
    let mut url =
        Url::parse(&format!("{QIAOMU_RADIO_API}/api/stations")).expect("valid static API base");
    {
        let mut pairs = url.query_pairs_mut();
        pairs.append_pair("mood", effective.slug());
        pairs.append_pair("q", query.trim());
    }
    url.into()
}

/// Builds the `radio.qiaomu.ai` stream resolver URL for curated `cn-*` / `global-*` IDs.
#[must_use]
pub fn qiaomu_play_url(station_id: &str) -> Option<String> {
    if !(station_id.starts_with("cn-") || station_id.starts_with("global-")) {
        return None;
    }
    let mut url = Url::parse(QIAOMU_RADIO_API).ok()?;
    url.path_segments_mut()
        .ok()?
        .push("api")
        .push("play")
        .push(station_id);
    Some(url.into())
}

#[derive(Deserialize)]
struct RawRadioBrowserStation {
    #[serde(default)]
    stationuuid: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    url: String,
    #[serde(default)]
    url_resolved: String,
    #[serde(default)]
    homepage: String,
    #[serde(default)]
    favicon: String,
    #[serde(default)]
    tags: String,
    #[serde(default)]
    country: String,
    #[serde(default)]
    countrycode: String,
    #[serde(default)]
    language: String,
    #[serde(default)]
    codec: String,
    #[serde(default)]
    bitrate: u32,
    #[serde(default)]
    votes: u64,
    #[serde(default)]
    clickcount: u64,
    #[serde(default)]
    lastcheckok: i32,
}

#[derive(Deserialize)]
struct RawQiaomuFallback {
    #[serde(default)]
    stations: Vec<RadioStation>,
    #[serde(default)]
    warning: Option<String>,
}

/// Parses a Radio Browser JSON array response, retaining verified HTTPS live streams and deduplicating.
pub fn parse_radio_browser_json(body: &str) -> Result<Vec<RadioStation>, serde_json::Error> {
    let raw: Vec<RawRadioBrowserStation> = serde_json::from_str(body)?;
    let cleaned = raw.into_iter().filter_map(|item| {
        let id = item.stationuuid.trim().to_owned();
        let name = item.name.trim().to_owned();
        let resolved = item.url_resolved.trim();
        let stream_url = if !resolved.is_empty() {
            resolved.to_owned()
        } else {
            item.url.trim().to_owned()
        };
        if id.is_empty()
            || name.is_empty()
            || !stream_url.starts_with("https://")
            || item.lastcheckok != 1
        {
            return None;
        }
        let tags = item
            .tags
            .split(',')
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .take(10)
            .map(str::to_owned)
            .collect();
        let country = item.country.trim();
        let codec = item.codec.trim();
        Some(RadioStation {
            id,
            name,
            stream_url,
            homepage: item.homepage.trim().to_owned(),
            favicon: item.favicon.trim().to_owned(),
            tags,
            country: if country.is_empty() {
                "未知地区".to_owned()
            } else {
                country.to_owned()
            },
            country_code: item.countrycode.trim().to_ascii_uppercase(),
            language: item.language.trim().to_owned(),
            codec: if codec.is_empty() {
                "LIVE".to_owned()
            } else {
                codec.to_owned()
            },
            bitrate: item.bitrate,
            votes: item.votes,
            click_count: item.clickcount,
            source: "radio-browser".to_owned(),
        })
    });
    Ok(deduplicate_stations(cleaned))
}

/// Parses a `radio.qiaomu.ai/api/stations` fallback JSON payload.
pub fn parse_qiaomu_fallback_json(
    body: &str,
) -> Result<(Vec<RadioStation>, Option<String>), serde_json::Error> {
    let payload: RawQiaomuFallback = serde_json::from_str(body)?;
    let stations = deduplicate_stations(
        payload
            .stations
            .into_iter()
            .filter(|s| s.stream_url.starts_with("https://")),
    );
    Ok((stations, payload.warning))
}

/// Removes stations with empty required fields or duplicate IDs/stream URLs.
#[must_use]
pub fn deduplicate_stations(stations: impl IntoIterator<Item = RadioStation>) -> Vec<RadioStation> {
    let mut ids = HashSet::new();
    let mut streams = HashSet::new();
    stations
        .into_iter()
        .filter(|station| {
            !station.id.is_empty()
                && !station.name.is_empty()
                && !station.stream_url.is_empty()
                && ids.insert(station.id.clone())
                && streams.insert(station.stream_url.clone())
        })
        .collect()
}

const MUSIC_KEYWORDS: &[&str] = &[
    "music",
    "jazz",
    "rock",
    "pop",
    "classical",
    "dance",
    "electronic",
    "ambient",
    "indie",
    "soul",
    "blues",
    "folk",
    "latin",
    "hits",
];

const NON_MUSIC_KEYWORDS: &[&str] = &[
    "news", "talk", "sport", "religion", "politic", "weather", "traffic",
];

/// Selects up to `limit` HTTPS music stations while capping initial country representation at 2.
#[must_use]
pub fn select_popular_music(stations: &[RadioStation], limit: usize) -> Vec<RadioStation> {
    let eligible = stations.iter().filter(|station| {
        if !station.stream_url.starts_with("https://") {
            return false;
        }
        let joined = station
            .tags
            .iter()
            .map(|t| t.to_ascii_lowercase())
            .collect::<Vec<_>>()
            .join(",");
        let has_music = MUSIC_KEYWORDS.iter().any(|k| joined.contains(k));
        let has_non_music = NON_MUSIC_KEYWORDS.iter().any(|k| joined.contains(k));
        has_music && !has_non_music
    });

    let mut result = Vec::with_capacity(limit);
    let mut deferred = Vec::new();
    let mut country_counts: HashMap<String, usize> = HashMap::new();

    for station in eligible {
        let cc = station.country_code.to_ascii_uppercase();
        let count = country_counts.entry(cc).or_insert(0);
        if *count >= 2 {
            deferred.push(station.clone());
        } else {
            *count += 1;
            result.push(station.clone());
            if result.len() == limit {
                return result;
            }
        }
    }

    for station in deferred {
        if result.len() >= limit {
            break;
        }
        result.push(station);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::{
        parse_radio_browser_json, qiaomu_fallback_url, qiaomu_play_url, search_urls,
        select_popular_music,
    };
    use crate::curated::global_curated_stations;
    use crate::model::{DirectoryFilter, RadioMood};

    #[test]
    fn search_urls_encode_mood_and_filters() {
        let urls = search_urls(
            RadioMood::Jazz,
            "",
            &DirectoryFilter {
                tag: None,
                country: Some("JP".into()),
                language: None,
            },
        );
        assert_eq!(urls.len(), 3);
        assert!(urls[0].contains("countrycode=JP"));
        assert!(!urls[0].contains("tag=jazz"));

        let mood_urls = search_urls(RadioMood::Jazz, "", &DirectoryFilter::default());
        assert!(mood_urls[0].contains("tag=jazz"));
        assert!(qiaomu_fallback_url(RadioMood::Recommend, "fip").contains("mood=focus&q=fip"));
        assert_eq!(
            qiaomu_play_url("cn-cnr-voice-of-china").as_deref(),
            Some("https://radio.qiaomu.ai/api/play/cn-cnr-voice-of-china")
        );
        assert_eq!(qiaomu_play_url("uuid-1234"), None);
    }

    #[test]
    fn parser_filters_insecure_broken_and_duplicate_stations() {
        let json = r#"[
            {"stationuuid":"a","name":"Good FM","url_resolved":"https://example.invalid/live.mp3","tags":"jazz, soul","country":"France","countrycode":"fr","codec":"MP3","bitrate":192,"votes":12,"clickcount":40,"lastcheckok":1},
            {"stationuuid":"a","name":"Dup ID","url_resolved":"https://example.invalid/other.mp3","lastcheckok":1},
            {"stationuuid":"b","name":"Dup Stream","url_resolved":"https://example.invalid/live.mp3","lastcheckok":1},
            {"stationuuid":"c","name":"HTTP Only","url_resolved":"http://example.invalid/insecure.mp3","lastcheckok":1},
            {"stationuuid":"d","name":"Broken","url_resolved":"https://example.invalid/broken.mp3","lastcheckok":0}
        ]"#;
        let parsed = parse_radio_browser_json(json).expect("valid json");
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].name, "Good FM");
        assert_eq!(parsed[0].country_code, "FR");
        assert_eq!(parsed[0].tags, vec!["jazz", "soul"]);
    }

    #[test]
    fn popular_music_selector_caps_initial_country_share() {
        let stations = global_curated_stations();
        let selected = select_popular_music(&stations, 8);
        assert_eq!(selected.len(), 8);
        let us_count = selected.iter().filter(|s| s.country_code == "US").count();
        assert!(us_count <= 2);
    }
}
