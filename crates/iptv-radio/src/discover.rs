// [INPUT]: depends on `serde`, `serde_json`, `std::collections`, and `crate::model::RadioStation`.
// [OUTPUT]: exports portable parsers, filters, and `#EXTM3U` exporters (preserving `#EXTVLCOPT` UA/Referer & `tvg-language`) for `iptv-org/api`, `iprd-org/iprd` (with `validation-results.json`), and Radio Browser.
// [POS]: sans-IO global TV & radio directory protocol layer of `iptv-radio` (wasm32-safe).
// [PROTOCOL]: Update this header on change, then check GEMINI.md

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::model::RadioStation;

/// Official public JSON endpoints published by `iptv-org/api`.
pub const IPTV_ORG_CHANNELS_URL: &str = "https://iptv-org.github.io/api/channels.json";
pub const IPTV_ORG_STREAMS_URL: &str = "https://iptv-org.github.io/api/streams.json";
pub const IPTV_ORG_BLOCKLIST_URL: &str = "https://iptv-org.github.io/api/blocklist.json";
pub const IPTV_ORG_LOGOS_URL: &str = "https://iptv-org.github.io/api/logos.json";

/// Official public endpoints published by `iprd-org/iprd`.
pub const IPRD_VALIDATION_URL: &str =
    "https://raw.githubusercontent.com/iprd-org/iprd/main/validation-results.json";

/// Returns the raw GitHub URL for an IPRD country playlist (`cc` is ISO-3166-1 alpha-2, e.g. `"cn"`, `"gb"`, `"us"`, `"jp"`).
#[must_use]
pub fn iprd_country_m3u_url(country_code: &str) -> String {
    let cc = country_code.trim().to_ascii_lowercase();
    format!("https://raw.githubusercontent.com/iprd-org/iprd/main/streams/{cc}/{cc}.m3u")
}

/// Upstream open directory provenance for a discovered live TV or radio stream.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DiscoverSource {
    IptvOrg,
    Iprd,
    RadioBrowser,
}

/// Unified channel or radio entry discovered from any open global directory.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoverItem {
    pub id: String,
    pub name: String,
    pub stream_url: String,
    pub is_radio: bool,
    pub source: DiscoverSource,
    pub country: String,
    pub language: String,
    pub group: String,
    #[serde(default)]
    pub tags: Vec<String>,
    pub quality: Option<String>,
    pub logo_url: Option<String>,
    pub user_agent: Option<String>,
    pub referrer: Option<String>,
    /// Optional upstream health verification flag (e.g. IPRD `validation-results.json` or Radio Browser `lastcheckok`).
    pub verified_ok: Option<bool>,
    #[serde(default)]
    pub votes: u64,
    #[serde(default)]
    pub click_count: u64,
    #[serde(default)]
    pub codec: Option<String>,
    #[serde(default)]
    pub bitrate: u32,
    #[serde(default)]
    pub geo_blocked: bool,
}

/// Filter criteria for querying discovered global TV/radio entries.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DiscoverQuery {
    pub keyword: String,
    pub country: String,
    pub category: String,
    pub language: String,
    pub only_verified: bool,
    pub limit: usize,
}

#[derive(Deserialize)]
struct IptvOrgChannel {
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    country: String,
    #[serde(default)]
    categories: Vec<String>,
    #[serde(default)]
    is_nsfw: bool,
    #[serde(default)]
    closed: Option<String>,
}

#[derive(Deserialize)]
struct IptvOrgStream {
    #[serde(default)]
    channel: Option<String>,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    url: String,
    #[serde(default)]
    quality: Option<String>,
    #[serde(default)]
    user_agent: Option<String>,
    #[serde(default)]
    referrer: Option<String>,
    #[serde(default)]
    labels: Vec<String>,
}

#[derive(Deserialize)]
struct IptvOrgLogo {
    #[serde(default)]
    channel: String,
    #[serde(default)]
    url: String,
    #[serde(default)]
    format: Option<String>,
    #[serde(default)]
    in_use: Option<bool>,
}

#[derive(Deserialize)]
struct IptvOrgBlocked {
    #[serde(default)]
    channel: String,
}

/// Parses `iptv-org/api/logos.json` into a `channel_id -> logo_url` map, preferring active PNG/WebP logos.
pub fn parse_iptv_org_logos(logos_json: &str) -> Result<HashMap<String, String>, serde_json::Error> {
    let logos: Vec<IptvOrgLogo> = serde_json::from_str(logos_json)?;
    let mut best: HashMap<String, (u8, String)> = HashMap::new();
    for logo in logos {
        let ch = logo.channel.trim();
        let url = logo.url.trim();
        if ch.is_empty() || !(url.starts_with("https://") || url.starts_with("http://")) {
            continue;
        }
        if logo.in_use == Some(false) {
            continue;
        }
        let fmt = logo.format.as_deref().unwrap_or("").to_ascii_uppercase();
        let rank: u8 = match fmt.as_str() {
            "PNG" | "WEBP" => 3,
            "SVG" => 2,
            "JPEG" | "JPG" => 1,
            _ => 1,
        } + u8::from(url.starts_with("https://"));
        if best.get(ch).is_none_or(|(prev, _)| rank > *prev) {
            best.insert(ch.to_owned(), (rank, url.to_owned()));
        }
    }
    Ok(best.into_iter().map(|(k, (_, u))| (k, u)).collect())
}

fn stream_quality_score(url: &str, quality: Option<&str>, has_ua: bool, geo_blocked: bool) -> u32 {
    let mut score = if geo_blocked { 0u32 } else { 3u32 };
    if url.starts_with("https://") {
        score += 4;
    }
    if url.contains(".m3u8") {
        score += 2;
    }
    if has_ua {
        score += 1;
    }
    if let Some(q) = quality {
        let ql = q.to_ascii_lowercase();
        if ql.contains("2160") || ql.contains("4k") {
            score += 4;
        } else if ql.contains("1080") {
            score += 3;
        } else if ql.contains("720") {
            score += 2;
        } else if !ql.is_empty() {
            score += 1;
        }
    }
    score
}

/// Parses `iptv-org/api` (`channels.json`, `streams.json`, optional `blocklist.json`).
pub fn parse_iptv_org_catalog(
    channels_json: &str,
    streams_json: &str,
    blocklist_json: Option<&str>,
) -> Result<Vec<DiscoverItem>, serde_json::Error> {
    parse_iptv_org_catalog_with_logos(channels_json, streams_json, blocklist_json, None)
}

/// Parses `iptv-org/api` (`channels.json`, `streams.json`, optional `blocklist.json`, optional `logos.json`),
/// joins stream metadata with channel taxonomy & official logos, drops closed/blocked/NSFW/non-HTTP entries,
/// preserves every stream's `user_agent` and `referrer`, and deduplicates mirror URLs per channel.
pub fn parse_iptv_org_catalog_with_logos(
    channels_json: &str,
    streams_json: &str,
    blocklist_json: Option<&str>,
    logos_json: Option<&str>,
) -> Result<Vec<DiscoverItem>, serde_json::Error> {
    let channels: Vec<IptvOrgChannel> = serde_json::from_str(channels_json)?;
    let streams: Vec<IptvOrgStream> = serde_json::from_str(streams_json)?;
    let blocked: HashSet<String> = match blocklist_json {
        Some(raw) if !raw.trim().is_empty() => serde_json::from_str::<Vec<IptvOrgBlocked>>(raw)?
            .into_iter()
            .map(|b| b.channel)
            .collect(),
        _ => HashSet::new(),
    };
    let logos: HashMap<String, String> = match logos_json {
        Some(raw) if !raw.trim().is_empty() => parse_iptv_org_logos(raw).unwrap_or_default(),
        _ => HashMap::new(),
    };

    let channel_map: HashMap<String, IptvOrgChannel> = channels
        .into_iter()
        .filter(|c| {
            !c.id.is_empty()
                && !c.is_nsfw
                && c.closed.as_deref().unwrap_or("").trim().is_empty()
                && !blocked.contains(&c.id)
        })
        .map(|c| (c.id.clone(), c))
        .collect();

    let mut seen_urls = HashSet::new();
    let mut best_by_key: HashMap<String, (u32, usize)> = HashMap::new();
    let mut out: Vec<DiscoverItem> = Vec::new();
    for (idx, st) in streams.into_iter().enumerate() {
        let url = st.url.trim().to_owned();
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            continue;
        }
        if !seen_urls.insert(url.clone()) {
            continue;
        }
        let ch = st.channel.as_deref().and_then(|id| channel_map.get(id));
        if st.channel.as_deref().is_some_and(|id| blocked.contains(id)) {
            continue;
        }
        let name = ch
            .map(|c| c.name.trim())
            .filter(|n| !n.is_empty())
            .or_else(|| st.title.as_deref().map(str::trim).filter(|n| !n.is_empty()))
            .unwrap_or("")
            .to_owned();
        if name.is_empty() {
            continue;
        }
        let country = ch.map_or_else(String::new, |c| c.country.to_ascii_uppercase());
        let language = infer_language_from_country(&country).to_owned();
        let tags: Vec<String> = ch
            .map(|c| {
                c.categories
                    .iter()
                    .map(|t| t.trim().to_ascii_lowercase())
                    .filter(|t| !t.is_empty())
                    .take(6)
                    .collect()
            })
            .unwrap_or_default();
        let group = tags
            .first()
            .cloned()
            .unwrap_or_else(|| "general".to_owned());
        let logo_url = st
            .channel
            .as_deref()
            .and_then(|cid| logos.get(cid))
            .cloned();
        let id = st
            .channel
            .unwrap_or_else(|| format!("iptv-org-{idx}"));
        let quality = st.quality.filter(|q| !q.trim().is_empty());
        let user_agent = st
            .user_agent
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty());
        let referrer = st
            .referrer
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty());
        let geo_blocked = st
            .labels
            .iter()
            .any(|l| l.to_ascii_lowercase().contains("geo-blocked"));
        let score = stream_quality_score(&url, quality.as_deref(), user_agent.is_some(), geo_blocked);
        let dedup_key = format!("{}:{}", country, name.to_ascii_lowercase());

        let item = DiscoverItem {
            id,
            name,
            stream_url: url,
            is_radio: false,
            source: DiscoverSource::IptvOrg,
            country,
            language,
            group,
            tags,
            quality,
            logo_url,
            user_agent,
            referrer,
            verified_ok: None,
            votes: 0,
            click_count: 0,
            codec: None,
            bitrate: 0,
            geo_blocked,
        };
        if let Some(&(prev_score, prev_idx)) = best_by_key.get(&dedup_key) {
            if score > prev_score {
                out[prev_idx] = item;
                best_by_key.insert(dedup_key, (score, prev_idx));
            }
        } else {
            let slot = out.len();
            out.push(item);
            best_by_key.insert(dedup_key, (score, slot));
        }
    }
    Ok(out)
}

#[derive(Deserialize)]
struct IprdValidationDoc {
    #[serde(default)]
    stations: HashMap<String, String>,
}

/// Parses `iprd-org/iprd` `validation-results.json` into a URL -> `is_ok` map.
pub fn parse_iprd_validation(json: &str) -> Result<HashMap<String, bool>, serde_json::Error> {
    let doc: IprdValidationDoc = serde_json::from_str(json)?;
    Ok(doc
        .stations
        .into_iter()
        .map(|(url, status)| (url, status.eq_ignore_ascii_case("ok")))
        .collect())
}

/// Parses an IPRD country `.m3u` playlist (e.g. `streams/cn/cn.m3u`), annotating each station with
/// upstream `validation-results.json` status when supplied.
#[must_use]
pub fn parse_iprd_m3u(
    m3u: &str,
    country_code: &str,
    validation: Option<&HashMap<String, bool>>,
) -> Vec<DiscoverItem> {
    let cc = country_code.trim().to_ascii_uppercase();
    let lang = infer_language_from_country(&cc).to_owned();
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut pending_name: Option<String> = None;
    let mut pending_group: Option<String> = None;
    let mut pending_logo: Option<String> = None;

    for raw_line in m3u.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with("#EXTINF:") {
            pending_group = extract_m3u_attr(line, "group-title");
            pending_logo = extract_m3u_attr(line, "tvg-logo");
            if let Some((_, title)) = line.rsplit_once(',') {
                let t = title.trim();
                if !t.is_empty() {
                    pending_name = Some(t.to_owned());
                }
            }
            continue;
        }
        if line.starts_with('#') {
            continue;
        }
        if !(line.starts_with("http://") || line.starts_with("https://")) {
            pending_name = None;
            continue;
        }
        let Some(name) = pending_name.take() else {
            continue;
        };
        if !seen.insert(line.to_owned()) {
            continue;
        }
        let verified_ok = validation.and_then(|map| map.get(line).copied());
        let name_key = format!("name:{}", name.to_ascii_lowercase());
        if !seen.insert(name_key) {
            continue;
        }
        let raw_group = pending_group
            .take()
            .unwrap_or_else(|| format!("Public Radio · {cc}"));
        let tags: Vec<String> = raw_group
            .split([';', ',', '|'])
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .map(|t| t.to_ascii_lowercase())
            .take(6)
            .collect();
        out.push(DiscoverItem {
            id: format!("iprd-{}-{}", cc.to_ascii_lowercase(), out.len()),
            name,
            stream_url: line.to_owned(),
            is_radio: true,
            source: DiscoverSource::Iprd,
            country: cc.clone(),
            language: lang.clone(),
            group: raw_group,
            tags,
            quality: None,
            logo_url: pending_logo.take(),
            user_agent: None,
            referrer: None,
            verified_ok,
            votes: 0,
            click_count: 0,
            codec: None,
            bitrate: 0,
            geo_blocked: false,
        });
    }
    out
}

/// Converts `RadioStation` records parsed from `api.radio-browser.info` into unified `DiscoverItem`s,
/// deduplicating same-name stations per country by keeping the highest-bitrate stream.
#[must_use]
pub fn from_radio_browser_stations(stations: Vec<RadioStation>) -> Vec<DiscoverItem> {
    let mut best: HashMap<String, (u32, usize)> = HashMap::new();
    let mut out = Vec::new();
    for s in stations {
        let country = s.country_code.to_ascii_uppercase();
        let key = format!("{}:{}", country, s.name.trim().to_ascii_lowercase());
        let score = s.bitrate + if s.stream_url.starts_with("https://") { 1000 } else { 0 };
        let quality = if s.bitrate > 0 {
            Some(format!("{} kbps", s.bitrate))
        } else {
            None
        };
        let group = s
            .tags
            .first()
            .cloned()
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| "Radio".to_owned());
        let lang = normalize_radio_lang(&s.language, &s.country_code);
        let codec = (!s.codec.trim().is_empty() && !s.codec.eq_ignore_ascii_case("live"))
            .then(|| s.codec.trim().to_ascii_uppercase());
        let item = DiscoverItem {
            id: format!("rb-{}", s.id),
            name: s.name,
            stream_url: s.stream_url,
            is_radio: true,
            source: DiscoverSource::RadioBrowser,
            country,
            language: lang,
            group,
            tags: s.tags.into_iter().take(8).collect(),
            quality,
            logo_url: (!s.favicon.trim().is_empty()).then_some(s.favicon),
            user_agent: None,
            referrer: None,
            verified_ok: Some(true),
            votes: s.votes,
            click_count: s.click_count,
            codec,
            bitrate: s.bitrate,
            geo_blocked: false,
        };
        if let Some(&(prev_score, prev_idx)) = best.get(&key) {
            if score > prev_score {
                out[prev_idx] = item;
                best.insert(key, (score, prev_idx));
            }
        } else {
            let slot = out.len();
            out.push(item);
            best.insert(key, (score, slot));
        }
    }
    out
}

/// Filters a slice of `DiscoverItem`s by keyword, country, category, language, and verification state.
#[must_use]
pub fn filter_discover_items(items: &[DiscoverItem], q: &DiscoverQuery) -> Vec<DiscoverItem> {
    let kw = q.keyword.trim().to_ascii_lowercase();
    let cc = q.country.trim().to_ascii_uppercase();
    let cat = q.category.trim().to_ascii_lowercase();
    let lang = q.language.trim().to_ascii_lowercase();
    let limit = if q.limit == 0 { 200 } else { q.limit };

    items
        .iter()
        .filter(|item| {
            if q.only_verified && item.verified_ok == Some(false) {
                return false;
            }
            if !cc.is_empty() && item.country != cc {
                return false;
            }
            if !cat.is_empty() && !item.group.to_ascii_lowercase().contains(&cat) {
                return false;
            }
            if !lang.is_empty() && item.language != lang {
                return false;
            }
            if !kw.is_empty() {
                let hay = format!(
                    "{} {} {} {}",
                    item.name, item.group, item.country, item.language
                )
                .to_ascii_lowercase();
                if !hay.contains(&kw) {
                    return false;
                }
            }
            true
        })
        .take(limit)
        .cloned()
        .collect()
}

/// Renders discovered items into a standards-compliant `#EXTM3U` playlist, emitting
/// `#EXTVLCOPT:http-user-agent` and `#EXTVLCOPT:http-referrer` whenever an upstream stream specifies them.
#[must_use]
pub fn render_discover_m3u(items: &[DiscoverItem], group_override: Option<&str>) -> String {
    let mut out = String::from("#EXTM3U\n");
    for item in items {
        let group = group_override.unwrap_or(&item.group);
        out.push_str("#EXTINF:-1");
        out.push_str(&format!(" tvg-id=\"{}\"", escape_attr(&item.id)));
        out.push_str(&format!(" tvg-name=\"{}\"", escape_attr(&item.name)));
        if !item.language.is_empty() {
            out.push_str(&format!(" tvg-language=\"{}\"", escape_attr(&item.language)));
        }
        if let Some(ref logo) = item.logo_url
            && !logo.is_empty()
        {
            out.push_str(&format!(" tvg-logo=\"{}\"", escape_attr(logo)));
        }
        if item.is_radio {
            out.push_str(" radio=\"true\"");
        }
        out.push_str(&format!(" group-title=\"{}\"", escape_attr(group)));
        out.push_str(&format!(",{}\n", item.name.replace(['\r', '\n'], " ")));

        if let Some(ref ua) = item.user_agent
            && !ua.is_empty()
        {
            out.push_str(&format!(
                "#EXTVLCOPT:http-user-agent={}\n",
                ua.replace(['\r', '\n'], "")
            ));
        }
        if let Some(ref referrer) = item.referrer
            && !referrer.is_empty()
        {
            out.push_str(&format!(
                "#EXTVLCOPT:http-referrer={}\n",
                referrer.replace(['\r', '\n'], "")
            ));
        }
        out.push_str(&item.stream_url);
        out.push('\n');
    }
    out
}

fn title_case_tag(raw: &str) -> String {
    raw.split_whitespace()
        .map(|w| {
            let mut chars = w.chars();
            match chars.next() {
                None => String::new(),
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Cleans raw upstream group/tag metadata (e.g. `"80's;soft;rock"`, `"classic rock;hits"`) into
/// at most `max_tags` crisp display labels (localized to Chinese when `zh_ui` is true).
#[must_use]
pub fn normalize_display_tags(
    group: &str,
    tags: &[String],
    zh_ui: bool,
    max_tags: usize,
) -> Vec<String> {
    let mut raw_parts: Vec<&str> = Vec::new();
    for t in tags {
        for piece in t.split([';', ',', '|']) {
            let p = piece.trim();
            if !p.is_empty() {
                raw_parts.push(p);
            }
        }
    }
    if raw_parts.is_empty() {
        let stripped = group.split_once(" · ").map_or(group, |(_, rest)| rest);
        for piece in stripped.split([';', ',', '|']) {
            let p = piece.trim();
            if !p.is_empty() {
                raw_parts.push(p);
            }
        }
    }
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for part in raw_parts {
        let low = part.to_ascii_lowercase();
        if low.len() <= 1 || low == "radio" || low == "public radio" || low == "undefined" {
            continue;
        }
        let cleaned = if zh_ui {
            let zh = crate::model::genre_label_zh(part);
            if zh == part.trim() {
                title_case_tag(part)
            } else {
                zh.to_owned()
            }
        } else {
            title_case_tag(part)
        };
        if seen.insert(cleaned.to_ascii_lowercase()) {
            out.push(cleaned);
            if out.len() >= max_tags {
                break;
            }
        }
    }
    out
}

/// Formats a refined, human-readable subtitle for a discovered channel or radio station:
/// e.g. `"美国 · 经典摇滚 · 热歌"` or `"日本 · 1080p · 新闻"`.
#[must_use]
pub fn format_discover_subtitle(
    country: &str,
    group: &str,
    tags: &[String],
    quality: Option<&str>,
    zh_ui: bool,
) -> String {
    let mut parts: Vec<String> = Vec::new();
    let cc = country.trim();
    if !cc.is_empty() {
        let label = if zh_ui {
            crate::model::country_label_zh(cc, cc).to_owned()
        } else {
            cc.to_ascii_uppercase()
        };
        parts.push(label);
    }
    if let Some(q) = quality.map(str::trim).filter(|s| !s.is_empty()) {
        parts.push(q.to_owned());
    }
    let max_tags = if parts.len() >= 2 { 1 } else { 2 };
    parts.extend(normalize_display_tags(group, tags, zh_ui, max_tags));
    parts.join(" · ")
}

fn escape_attr(s: &str) -> String {
    s.replace(['"', '\r', '\n'], " ")
}

fn extract_m3u_attr(line: &str, key: &str) -> Option<String> {
    let needle = format!("{key}=\"");
    let start = line.find(&needle)? + needle.len();
    let rest = &line[start..];
    let end = rest.find('"')?;
    let val = rest[..end].trim();
    (!val.is_empty()).then(|| val.to_owned())
}

fn infer_language_from_country(cc: &str) -> &'static str {
    match cc {
        "CN" | "HK" | "TW" | "MO" | "SG" => "zh",
        "US" | "GB" | "UK" | "AU" | "CA" | "NZ" | "IE" => "en",
        "JP" => "ja",
        "KR" => "ko",
        "FR" | "BE" | "CH" => "fr",
        "DE" | "AT" => "de",
        "ES" | "MX" | "AR" | "CO" | "CL" => "es",
        "IT" => "it",
        "PT" | "BR" => "pt",
        "NL" => "nl",
        "PL" => "pl",
        "GR" => "el",
        "VN" => "vi",
        "SA" | "AE" | "EG" | "QA" => "ar",
        "RU" => "ru",
        _ => "auto",
    }
}

fn normalize_radio_lang(raw: &str, cc: &str) -> String {
    let first = raw
        .split([',', ';', '/'])
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    match first.as_str() {
        "chinese" | "mandarin" | "cantonese" | "zh" => "zh".to_owned(),
        "english" | "en" => "en".to_owned(),
        "japanese" | "ja" => "ja".to_owned(),
        "korean" | "ko" => "ko".to_owned(),
        "french" | "fr" => "fr".to_owned(),
        "german" | "de" => "de".to_owned(),
        "spanish" | "es" => "es".to_owned(),
        "italian" | "it" => "it".to_owned(),
        "portuguese" | "pt" => "pt".to_owned(),
        "dutch" | "nl" => "nl".to_owned(),
        "polish" | "pl" => "pl".to_owned(),
        "greek" | "el" => "el".to_owned(),
        "vietnamese" | "vi" => "vi".to_owned(),
        "arabic" | "ar" => "ar".to_owned(),
        "russian" | "ru" => "ru".to_owned(),
        _ => infer_language_from_country(&cc.to_ascii_uppercase()).to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_iptv_org_streams_preserves_ua_referrer_and_filters_blocklist() {
        let channels = r#"[
            {"id":"BBCNews.uk","name":"BBC News","country":"GB","categories":["news"],"is_nsfw":false},
            {"id":"Blocked.us","name":"Blocked TV","country":"US","categories":["news"],"is_nsfw":false},
            {"id":"Adult.us","name":"Adult","country":"US","categories":["xxx"],"is_nsfw":true}
        ]"#;
        let streams = r#"[
            {"channel":"BBCNews.uk","url":"https://bbc.example/live.m3u8","quality":"1080p","user_agent":"CustomUA/2.0","referrer":"https://bbc.co.uk/"},
            {"channel":"Blocked.us","url":"https://blocked.example/live.m3u8","quality":"720p","user_agent":null,"referrer":null},
            {"channel":"Adult.us","url":"https://adult.example/live.m3u8","quality":"720p","user_agent":null,"referrer":null}
        ]"#;
        let blocklist = r#"[{"channel":"Blocked.us"}]"#;

        let items = parse_iptv_org_catalog(channels, streams, Some(blocklist)).expect("parse");
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].name, "BBC News");
        assert_eq!(items[0].language, "en");
        assert_eq!(items[0].user_agent.as_deref(), Some("CustomUA/2.0"));
        assert_eq!(items[0].referrer.as_deref(), Some("https://bbc.co.uk/"));

        let m3u = render_discover_m3u(&items, None);
        assert!(m3u.contains("#EXTVLCOPT:http-user-agent=CustomUA/2.0"));
        assert!(m3u.contains("#EXTVLCOPT:http-referrer=https://bbc.co.uk/"));
        assert!(m3u.contains("tvg-language=\"en\""));
    }

    #[test]
    fn parses_iprd_m3u_and_filters_by_validation_results() {
        let val = parse_iprd_validation(
            r#"{"stations":{"https://ok.radio/stream":"ok","https://dead.radio/stream":"failed"}}"#,
        )
        .expect("val");
        let m3u = "#EXTM3U\n\
#EXTINF:-1 group-title=\"BBC\",BBC Radio 4\n\
https://ok.radio/stream\n\
#EXTINF:-1 group-title=\"Old\",Dead FM\n\
https://dead.radio/stream\n";
        let items = parse_iprd_m3u(m3u, "gb", Some(&val));
        assert_eq!(items.len(), 2);
        let ok_only = filter_discover_items(
            &items,
            &DiscoverQuery {
                only_verified: true,
                ..Default::default()
            },
        );
        assert_eq!(ok_only.len(), 1);
        assert_eq!(ok_only[0].name, "BBC Radio 4");
        assert_eq!(ok_only[0].language, "en");
    }

    #[test]
    fn parses_iptv_org_logos_and_normalizes_semicolon_tags() {
        let logos = r#"[
            {"channel":"BBCNews.uk","url":"https://img.example/bbc.png","format":"PNG","in_use":true},
            {"channel":"BBCNews.uk","url":"http://img.example/bbc-old.jpg","format":"JPEG","in_use":true},
            {"channel":"Dead.uk","url":"https://img.example/dead.png","format":"PNG","in_use":false}
        ]"#;
        let map = parse_iptv_org_logos(logos).expect("logos");
        assert_eq!(map.get("BBCNews.uk").map(String::as_str), Some("https://img.example/bbc.png"));
        assert!(!map.contains_key("Dead.uk"));

        let sub_zh = format_discover_subtitle(
            "US",
            "classic rock;hits;80s",
            &[],
            None,
            true,
        );
        assert_eq!(sub_zh, "美国 · 经典摇滚 · 热歌");

        let sub_en = format_discover_subtitle(
            "US",
            "80's;soft rock;hits",
            &[],
            None,
            false,
        );
        assert_eq!(sub_en, "US · 80's · Soft Rock");
    }
}
