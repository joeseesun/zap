// [INPUT]: depends on `crate::discover::DiscoverItem`, `crate::model::{HistoryEntry, RadioStation}`, and `serde`.
// [OUTPUT]: exports `TasteProfile` with `rank_stations`, `rank_discover_items`, `record_play`, `record_discover_engagement`, `set_liked`, and `record_skip`.
// [POS]: local taste recommendation engine of `iptv-radio`, ported from `qiaomu-radio/plugin-src/taste.ts` and extended for global TV/Radio discovery.
// [PROTOCOL]: Update this header on change, then check GEMINI.md

use std::collections::{BTreeMap, HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::discover::DiscoverItem;
use crate::model::{HistoryEntry, RadioStation};

const MAX_HISTORY: usize = 80;
const MAX_SKIPPED: usize = 40;
const RECENT_PENALTY_WINDOW: usize = 8;

/// Local listening preference profile (never uploaded off-device).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TasteProfile {
    /// Liked station IDs.
    #[serde(default)]
    pub liked_station_ids: Vec<String>,
    /// Recently skipped station IDs (capped at 40).
    #[serde(default)]
    pub skipped_station_ids: Vec<String>,
    /// Learned tag affinity weights in `[-6.0, 8.0]`.
    #[serde(default)]
    pub tag_weights: BTreeMap<String, f64>,
    /// Learned ISO language preference weights in `[-4.0, 6.0]` (e.g. `"zh"` -> 2.4).
    #[serde(default)]
    pub language_weights: BTreeMap<String, f64>,
    /// Learned ISO-2 country preference weights in `[-4.0, 6.0]` (e.g. `"JP"` -> 1.8).
    #[serde(default)]
    pub country_weights: BTreeMap<String, f64>,
    /// Recent listening history (newest first, capped at 80).
    #[serde(default)]
    pub history: Vec<HistoryEntry>,
}

impl TasteProfile {
    /// Ranks candidate stations by local tag affinity, popularity, deterministic/caller jitter,
    /// and a penalty for the 8 most recently played stations while omitting skipped stations.
    #[must_use]
    pub fn rank_stations<F>(&self, stations: &[RadioStation], mut jitter: F) -> Vec<RadioStation>
    where
        F: FnMut() -> f64,
    {
        let skipped: HashSet<&str> = self
            .skipped_station_ids
            .iter()
            .map(String::as_str)
            .collect();
        let recent: HashSet<&str> = self
            .history
            .iter()
            .take(RECENT_PENALTY_WINDOW)
            .map(|entry| entry.station.id.as_str())
            .collect();

        let mut scored: Vec<(f64, usize, RadioStation)> = stations
            .iter()
            .enumerate()
            .filter(|(_, station)| !skipped.contains(station.id.as_str()))
            .map(|(index, station)| {
                let affinity: f64 = station
                    .tags
                    .iter()
                    .map(|tag| self.tag_weights.get(tag).copied().unwrap_or(0.0))
                    .sum();
                let clicks = (station.click_count.max(1) as f64).log10() * 0.12;
                let votes = (station.votes.max(1) as f64).log10() * 0.08;
                let recent_penalty = if recent.contains(station.id.as_str()) {
                    4.0
                } else {
                    0.0
                };
                let score = affinity + clicks + votes + jitter() * 1.6 - recent_penalty;
                (score, index, station.clone())
            })
            .collect();

        scored.sort_by(|left, right| {
            right
                .0
                .total_cmp(&left.0)
                .then_with(|| left.1.cmp(&right.1))
        });

        scored.into_iter().map(|(_, _, station)| station).collect()
    }

    /// Prepends a station playback event to history (deduplicating prior occurrences, capped at 80).
    pub fn record_play(&mut self, station: RadioStation, listened_at_unix: i64) {
        self.history.retain(|entry| entry.station.id != station.id);
        self.history.insert(
            0,
            HistoryEntry {
                station,
                listened_at_unix,
            },
        );
        self.history.truncate(MAX_HISTORY);
    }

    /// Marks or unmarks a station as liked and updates up to 6 of its tag weights in `[-6.0, 8.0]`.
    pub fn set_liked(&mut self, station: &RadioStation, liked: bool) {
        let delta = if liked { 1.0 } else { -1.0 };
        for tag in station.tags.iter().take(6) {
            let entry = self.tag_weights.entry(tag.clone()).or_insert(0.0);
            *entry = (*entry + delta).clamp(-6.0, 8.0);
        }
        if liked {
            if !self.liked_station_ids.contains(&station.id) {
                self.liked_station_ids.push(station.id.clone());
            }
        } else {
            self.liked_station_ids.retain(|id| id != &station.id);
        }
    }

    /// Records a skipped station (capped at 40) and nudges up to 6 of its tag weights down by `0.5`.
    pub fn record_skip(&mut self, station: &RadioStation) {
        self.skipped_station_ids.retain(|id| id != &station.id);
        self.skipped_station_ids.insert(0, station.id.clone());
        self.skipped_station_ids.truncate(MAX_SKIPPED);
        for tag in station.tags.iter().take(6) {
            let entry = self.tag_weights.entry(tag.clone()).or_insert(0.0);
            *entry = (*entry - 0.5).max(-6.0);
        }
    }

    /// Returns `true` if `station_id` is currently liked.
    #[must_use]
    pub fn is_liked(&self, station_id: &str) -> bool {
        self.liked_station_ids.iter().any(|id| id == station_id)
    }

    /// Records positive or negative engagement (`weight` > 0 for play/subscribe/favorite, < 0 for skip)
    /// from any global TV/radio `DiscoverItem`, updating tag, language, and country affinity locally.
    pub fn record_discover_engagement(&mut self, item: &DiscoverItem, weight: f64) {
        for tag in item.tags.iter().take(6) {
            let key = tag.trim().to_ascii_lowercase();
            if !key.is_empty() {
                let entry = self.tag_weights.entry(key).or_insert(0.0);
                *entry = (*entry + weight).clamp(-6.0, 8.0);
            }
        }
        if item.tags.is_empty() {
            for piece in item.group.split([';', ',', '|']).take(4) {
                let key = piece.trim().to_ascii_lowercase();
                if !key.is_empty() {
                    let entry = self.tag_weights.entry(key).or_insert(0.0);
                    *entry = (*entry + weight * 0.7).clamp(-6.0, 8.0);
                }
            }
        }
        let lang = item.language.trim().to_ascii_lowercase();
        if !lang.is_empty() && lang != "auto" {
            let entry = self.language_weights.entry(lang).or_insert(0.0);
            *entry = (*entry + weight * 0.6).clamp(-4.0, 6.0);
        }
        let cc = item.country.trim().to_ascii_uppercase();
        if !cc.is_empty() {
            let entry = self.country_weights.entry(cc).or_insert(0.0);
            *entry = (*entry + weight * 0.4).clamp(-4.0, 6.0);
        }
    }

    /// Scores and ranks global `DiscoverItem` candidates using local taste affinity (tags, language,
    /// country), community popularity (`click_count`, `votes`), stream health (`health_scores` in
    /// `[0.0, 1.0]`, keyed by `stream_url`), quality/artwork, and cold-start country diversity.
    #[must_use]
    pub fn rank_discover_items(
        &self,
        items: &[DiscoverItem],
        health_scores: &HashMap<String, f64>,
        preferred_lang: &str,
    ) -> Vec<DiscoverItem> {
        let cold_start = self.tag_weights.is_empty() && self.language_weights.is_empty();
        let pref_lang = preferred_lang.trim().to_ascii_lowercase();
        let mut scored: Vec<(f64, usize, DiscoverItem)> = items
            .iter()
            .enumerate()
            .map(|(idx, item)| {
                let mut tag_score = 0.0_f64;
                if !item.tags.is_empty() {
                    for tag in item.tags.iter().take(6) {
                        let key = tag.trim().to_ascii_lowercase();
                        tag_score += self.tag_weights.get(&key).copied().unwrap_or(0.0);
                    }
                } else {
                    for piece in item.group.split([';', ',', '|']).take(4) {
                        let key = piece.trim().to_ascii_lowercase();
                        tag_score += self.tag_weights.get(&key).copied().unwrap_or(0.0);
                    }
                }
                let lang = item.language.trim().to_ascii_lowercase();
                let lang_score = self.language_weights.get(&lang).copied().unwrap_or(0.0) * 0.65
                    + if !pref_lang.is_empty() && lang == pref_lang {
                        if cold_start { 1.4 } else { 0.5 }
                    } else {
                        0.0
                    };
                let cc = item.country.trim().to_ascii_uppercase();
                let country_score = self.country_weights.get(&cc).copied().unwrap_or(0.0) * 0.45;
                let popularity = ((item.click_count + 1) as f64).log10() * 0.25
                    + ((item.votes + 1) as f64).log10() * 0.18;
                let health_bonus = match health_scores.get(&item.stream_url).copied() {
                    Some(h) if h < 0.25 => -4.0,
                    Some(h) => (h - 0.4) * 3.0,
                    None => match item.verified_ok {
                        Some(true) => 0.4,
                        Some(false) => -2.5,
                        None => 0.0,
                    },
                };
                let quality_bonus = (if item.logo_url.as_deref().is_some_and(|u| !u.is_empty()) {
                    0.2
                } else {
                    0.0
                }) + (if item.bitrate >= 128 { 0.25 } else { 0.0 })
                    + (if item
                        .quality
                        .as_deref()
                        .is_some_and(|q| q.contains("1080") || q.contains("2160") || q.contains("4K"))
                    {
                        0.3
                    } else {
                        0.0
                    })
                    - if item.geo_blocked { 1.4 } else { 0.0 };

                let total =
                    tag_score + lang_score + country_score + popularity + health_bonus + quality_bonus;
                (total, idx, item.clone())
            })
            .collect();

        scored.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));

        if !cold_start {
            return scored.into_iter().map(|(_, _, item)| item).collect();
        }
        // Cold-start diversity: cap each country to at most 4 slots in the first 24 items
        let mut head = Vec::with_capacity(items.len());
        let mut deferred = Vec::new();
        let mut counts: HashMap<String, usize> = HashMap::new();
        for (_, _, item) in scored {
            if head.len() < 24 {
                let c = counts.entry(item.country.clone()).or_insert(0);
                if *c >= 4 {
                    deferred.push(item);
                    continue;
                }
                *c += 1;
            }
            head.push(item);
        }
        head.extend(deferred);
        head
    }
}

#[cfg(test)]
mod tests {
    use super::TasteProfile;
    use crate::curated::global_curated_stations;

    #[test]
    fn liking_boosts_matching_tags_and_skipping_filters_out_station() {
        let stations = global_curated_stations();
        let jazz = stations
            .iter()
            .find(|s| s.id == "global-radio-swiss-jazz")
            .expect("jazz station present")
            .clone();
        let dance = stations
            .iter()
            .find(|s| s.id == "global-dance-wave")
            .expect("dance station present")
            .clone();

        let mut profile = TasteProfile::default();
        profile.set_liked(&jazz, true);
        profile.record_skip(&dance);

        let ranked = profile.rank_stations(&stations, || 0.0);
        assert!(!ranked.iter().any(|s| s.id == dance.id));
        assert!(ranked[0].tags.iter().any(|t| t == "jazz" || t == "soul"));
    }

    #[test]
    fn recently_played_station_is_penalized_below_fresh_peers() {
        let stations = global_curated_stations();
        let first = stations[0].clone();
        let mut profile = TasteProfile::default();
        profile.record_play(first.clone(), 1_700_000_000);

        let ranked = profile.rank_stations(&stations, || 0.0);
        assert_ne!(ranked[0].id, first.id);
    }

    #[test]
    fn discover_ranking_prefers_engaged_tags_and_penalizes_dead_streams() {
        use crate::discover::{DiscoverItem, DiscoverSource};
        use std::collections::HashMap;

        let mk = |id: &str, url: &str, lang: &str, cc: &str, tag: &str| DiscoverItem {
            id: id.into(),
            name: id.into(),
            stream_url: url.into(),
            is_radio: true,
            source: DiscoverSource::RadioBrowser,
            country: cc.into(),
            language: lang.into(),
            group: tag.into(),
            tags: vec![tag.into()],
            quality: Some("128 kbps".into()),
            logo_url: Some("https://img.example/a.png".into()),
            user_agent: None,
            referrer: None,
            verified_ok: Some(true),
            votes: 100,
            click_count: 500,
            codec: Some("MP3".into()),
            bitrate: 128,
            geo_blocked: false,
        };
        let jazz = mk("jazz-live", "https://a/jazz", "en", "US", "jazz");
        let dead_jazz = mk("jazz-dead", "https://a/dead", "en", "US", "jazz");
        let rock = mk("rock-live", "https://a/rock", "en", "US", "rock");

        let mut profile = TasteProfile::default();
        profile.record_discover_engagement(&jazz, 1.5);

        let mut health = HashMap::new();
        health.insert(jazz.stream_url.clone(), 0.92);
        health.insert(dead_jazz.stream_url.clone(), 0.05);
        health.insert(rock.stream_url.clone(), 0.90);

        let ranked = profile.rank_discover_items(&[dead_jazz.clone(), rock.clone(), jazz.clone()], &health, "zh");
        assert_eq!(ranked[0].id, "jazz-live");
        assert_eq!(ranked.last().unwrap().id, "jazz-dead");
    }
}
