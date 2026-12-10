// [INPUT]: depends on `crate::model::{HistoryEntry, RadioStation}` and `serde`.
// [OUTPUT]: exports `TasteProfile` with `rank_stations`, `record_play`, `set_liked`, and `record_skip`.
// [POS]: local taste recommendation engine of `iptv-radio`, ported from `qiaomu-radio/plugin-src/taste.ts`.
// [PROTOCOL]: Update this header on change, then check GEMINI.md

use std::collections::{BTreeMap, HashSet};

use serde::{Deserialize, Serialize};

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
        self.history
            .retain(|entry| entry.station.id != station.id);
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
}
