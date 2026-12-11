// [INPUT]: depends on `iptv_net::{NetClient, NetConfig}`, `iptv_providers::HttpRequest`, `iptv_runtime::radio::discover`, `iptv_runtime::radio::m3u::DEFAULT_PUBLIC_EPG_URL`, `serde_json`, `crate::host::DiscoverEntry`, and `std::path::{Path, PathBuf}`.
// [OUTPUT]: exports browsable global directory fetcher (`fetch_catalog_items`) with 24h local cache for `iptv_org` / `iprd` / `radio_browser`, plus per-channel subscription persistence (`load_subscribed_entries`, `save_subscribed_entries`) emitting `#EXTM3U` with per-channel UA/Referer & public `url-tvg`.
// [POS]: native network fetcher & subscription store for the Discover page under `crates/iptv-app/src/host/native/captions`.
// [PROTOCOL]: Update this header on change, then check ../../../../../GEMINI.md

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use iptv_net::{NetClient, NetConfig};
use iptv_providers::HttpRequest;
use iptv_runtime::radio::discover::{
    DiscoverItem, DiscoverSource, from_radio_browser_stations, parse_iprd_m3u,
    parse_iprd_validation, parse_iptv_org_catalog_with_logos,
};
use iptv_runtime::radio::m3u::DEFAULT_PUBLIC_EPG_URL;
use iptv_runtime::radio::TasteProfile;

use crate::host::DiscoverEntry;

const FETCH_UA: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn entry_from_item(item: DiscoverItem) -> DiscoverEntry {
    let source = match item.source {
        DiscoverSource::IptvOrg => "iptv_org",
        DiscoverSource::Iprd => "iprd",
        DiscoverSource::RadioBrowser => "radio_browser",
    }
    .to_owned();
    DiscoverEntry {
        id: item.id,
        name: item.name,
        stream_url: item.stream_url,
        is_radio: item.is_radio,
        source,
        country: item.country,
        language: item.language,
        group: item.group,
        tags: item.tags,
        quality: item.quality.unwrap_or_default(),
        logo_url: item.logo_url.unwrap_or_default(),
        user_agent: item.user_agent.unwrap_or_default(),
        referrer: item.referrer.unwrap_or_default(),
        votes: item.votes,
        click_count: item.click_count,
        codec: item.codec.unwrap_or_default(),
        bitrate: item.bitrate,
        geo_blocked: item.geo_blocked,
    }
}

pub(super) fn item_from_entry(e: &DiscoverEntry) -> DiscoverItem {
    let source = match e.source.as_str() {
        "iprd" => DiscoverSource::Iprd,
        "radio_browser" => DiscoverSource::RadioBrowser,
        _ => DiscoverSource::IptvOrg,
    };
    DiscoverItem {
        id: e.id.clone(),
        name: e.name.clone(),
        stream_url: e.stream_url.clone(),
        is_radio: e.is_radio,
        source,
        country: e.country.clone(),
        language: e.language.clone(),
        group: e.group.clone(),
        tags: e.tags.clone(),
        quality: (!e.quality.is_empty()).then(|| e.quality.clone()),
        logo_url: (!e.logo_url.is_empty()).then(|| e.logo_url.clone()),
        user_agent: (!e.user_agent.is_empty()).then(|| e.user_agent.clone()),
        referrer: (!e.referrer.is_empty()).then(|| e.referrer.clone()),
        verified_ok: None,
        votes: e.votes,
        click_count: e.click_count,
        codec: (!e.codec.is_empty()).then(|| e.codec.clone()),
        bitrate: e.bitrate,
        geo_blocked: e.geo_blocked,
    }
}

fn entry_to_json(e: &DiscoverEntry) -> serde_json::Value {
    serde_json::json!({
        "id": e.id,
        "name": e.name,
        "url": e.stream_url,
        "isRadio": e.is_radio,
        "source": e.source,
        "country": e.country,
        "lang": e.language,
        "group": e.group,
        "tags": e.tags,
        "quality": e.quality,
        "logo": e.logo_url,
        "ua": e.user_agent,
        "ref": e.referrer,
        "votes": e.votes,
        "clicks": e.click_count,
        "codec": e.codec,
        "bitrate": e.bitrate,
        "geoBlocked": e.geo_blocked,
    })
}

fn entry_from_json(v: &serde_json::Value) -> Option<DiscoverEntry> {
    let obj = v.as_object()?;
    let s = |k: &str| {
        obj.get(k)
            .and_then(serde_json::Value::as_str)
            .unwrap_or("")
            .to_owned()
    };
    let stream_url = s("url");
    let name = s("name");
    if stream_url.is_empty() || name.is_empty() {
        return None;
    }
    let tags = obj
        .get("tags")
        .and_then(serde_json::Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(serde_json::Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    Some(DiscoverEntry {
        id: s("id"),
        name,
        stream_url,
        is_radio: obj
            .get("isRadio")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false),
        source: s("source"),
        country: s("country"),
        language: s("lang"),
        group: s("group"),
        tags,
        quality: s("quality"),
        logo_url: s("logo"),
        user_agent: s("ua"),
        referrer: s("ref"),
        votes: obj
            .get("votes")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0),
        click_count: obj
            .get("clicks")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0),
        codec: s("codec"),
        bitrate: obj
            .get("bitrate")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0) as u32,
        geo_blocked: obj
            .get("geoBlocked")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false),
    })
}

pub(super) fn load_taste_profile(data_dir: Option<&Path>) -> TasteProfile {
    let Some(dir) = data_dir else {
        return TasteProfile::default();
    };
    std::fs::read_to_string(dir.join("taste-profile.json"))
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

pub(super) fn save_taste_profile(data_dir: &Path, profile: &TasteProfile) {
    let _ = std::fs::create_dir_all(data_dir);
    if let Ok(raw) = serde_json::to_string_pretty(profile) {
        let tmp = data_dir.join("taste-profile.json.tmp");
        if std::fs::write(&tmp, raw).is_ok() {
            let _ = std::fs::rename(&tmp, data_dir.join("taste-profile.json"));
        }
    }
}

fn load_cached_catalog(path: &Path, ttl_secs: Option<u64>) -> Option<Vec<DiscoverEntry>> {
    let raw = std::fs::read_to_string(path).ok()?;
    let val: serde_json::Value = serde_json::from_str(&raw).ok()?;
    let fetched = val.get("fetchedAt")?.as_u64()?;
    if let Some(max_age) = ttl_secs
        && now_unix().saturating_sub(fetched) > max_age
    {
        return None;
    }
    let arr = val.get("items")?.as_array()?;
    let items: Vec<DiscoverEntry> = arr.iter().filter_map(entry_from_json).collect();
    (!items.is_empty()).then_some(items)
}

fn save_cached_catalog(path: &Path, items: &[DiscoverEntry]) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let payload = serde_json::json!({
        "fetchedAt": now_unix(),
        "items": items.iter().map(entry_to_json).collect::<Vec<_>>(),
    });
    if let Ok(raw) = serde_json::to_string(&payload) {
        let tmp = path.with_extension("json.tmp");
        if std::fs::write(&tmp, raw).is_ok() {
            let _ = std::fs::rename(&tmp, path);
        }
    }
}

pub(super) fn load_subscribed_entries(data_dir: Option<&Path>) -> Vec<DiscoverEntry> {
    let Some(dir) = data_dir else {
        return Vec::new();
    };
    let Ok(raw) = std::fs::read_to_string(dir.join("discover-subscribed.json")) else {
        return Vec::new();
    };
    let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return Vec::new();
    };
    val.as_array()
        .map(|arr| arr.iter().filter_map(entry_from_json).collect())
        .unwrap_or_default()
}

fn escape_attr(value: &str) -> String {
    value.replace(['"', '\r', '\n'], " ").trim().to_owned()
}

pub(super) fn save_subscribed_entries(
    data_dir: &Path,
    entries: &[DiscoverEntry],
) -> Result<PathBuf, String> {
    std::fs::create_dir_all(data_dir).map_err(|e| e.to_string())?;
    let json_path = data_dir.join("discover-subscribed.json");
    let json_val = serde_json::Value::Array(entries.iter().map(entry_to_json).collect());
    let json_raw = serde_json::to_string_pretty(&json_val).map_err(|e| e.to_string())?;
    let json_tmp = data_dir.join("discover-subscribed.json.tmp");
    std::fs::write(&json_tmp, json_raw).map_err(|e| e.to_string())?;
    std::fs::rename(&json_tmp, &json_path).map_err(|e| e.to_string())?;

    let mut m3u = format!("#EXTM3U url-tvg=\"{DEFAULT_PUBLIC_EPG_URL}\"\n");
    for item in entries {
        let id = escape_attr(&item.id);
        let name = escape_attr(&item.name);
        let logo = escape_attr(&item.logo_url);
        let lang = if item.language.is_empty() {
            "en"
        } else {
            item.language.as_str()
        };
        let grp = if item.is_radio {
            "电台 · 发现订阅"
        } else {
            "电视 · 发现订阅"
        };
        let radio_attr = if item.is_radio { " radio=\"true\"" } else { "" };
        let _ = writeln!(
            m3u,
            "#EXTINF:-1 tvg-id=\"{id}\" tvg-name=\"{name}\" tvg-logo=\"{logo}\" tvg-language=\"{lang}\" group-title=\"{grp}\"{radio_attr},{name}"
        );
        if !item.user_agent.is_empty() {
            let _ = writeln!(m3u, "#EXTVLCOPT:http-user-agent={}", item.user_agent.trim());
        }
        if !item.referrer.is_empty() {
            let _ = writeln!(m3u, "#EXTVLCOPT:http-referrer={}", item.referrer.trim());
        }
        let _ = writeln!(m3u, "{}", item.stream_url.trim());
    }
    let m3u_path = data_dir.join("discover-subscribed.m3u");
    let m3u_tmp = data_dir.join("discover-subscribed.m3u.tmp");
    std::fs::write(&m3u_tmp, m3u).map_err(|e| e.to_string())?;
    std::fs::rename(&m3u_tmp, &m3u_path).map_err(|e| e.to_string())?;
    Ok(m3u_path)
}

async fn get_text(net: &NetClient, url: &str, timeout_secs: u64) -> Result<String, String> {
    let mut req = HttpRequest::get(url)
        .with_header("User-Agent", FETCH_UA)
        .with_header("Accept", "application/json, text/plain, */*");
    req.timeout = Some(Duration::from_secs(timeout_secs));
    let resp = net
        .fetch(req)
        .await
        .map_err(|e| format!("Fetch {url} failed: {e}"))?;
    if !(200..300).contains(&resp.status) {
        return Err(format!("HTTP {} from {url}", resp.status));
    }
    String::from_utf8(resp.body).map_err(|e| format!("Invalid UTF-8 from {url}: {e}"))
}

async fn fetch_iptv_org(net: &NetClient) -> Result<Vec<DiscoverEntry>, String> {
    let (channels_res, streams_res, blocklist_res, logos_res) = tokio::join!(
        get_text(net, "https://iptv-org.github.io/api/channels.json", 20),
        get_text(net, "https://iptv-org.github.io/api/streams.json", 20),
        get_text(net, "https://iptv-org.github.io/api/blocklist.json", 15),
        get_text(net, "https://iptv-org.github.io/api/logos.json", 18),
    );
    let channels_json = channels_res?;
    let streams_json = streams_res?;
    let blocklist_json = blocklist_res.unwrap_or_else(|_| "[]".to_owned());
    let logos_json = logos_res.ok();

    let mut all = parse_iptv_org_catalog_with_logos(
        &channels_json,
        &streams_json,
        Some(&blocklist_json),
        logos_json.as_deref(),
    )
    .map_err(|e| format!("Invalid iptv-org JSON: {e}"))?;
    all.sort_by(|a, b| {
        let rank = |cc: &str| match cc {
            "CN" => 0,
            "HK" | "TW" | "SG" => 1,
            "US" | "GB" => 2,
            "JP" | "KR" => 3,
            "FR" | "DE" | "IT" | "ES" | "CA" | "AU" => 4,
            _ => 5,
        };
        rank(&a.country)
            .cmp(&rank(&b.country))
            .then_with(|| a.name.cmp(&b.name))
    });
    all.truncate(2_400);
    if all.is_empty() {
        return Err("No channels returned from iptv-org".to_owned());
    }
    Ok(all.into_iter().map(entry_from_item).collect())
}

async fn fetch_iprd(net: &NetClient) -> Result<Vec<DiscoverEntry>, String> {
    let val_json = get_text(
        net,
        "https://raw.githubusercontent.com/iprd-org/iprd/main/validation-results.json",
        20,
    )
    .await
    .unwrap_or_else(|_| "{}".to_owned());
    let validation = parse_iprd_validation(&val_json).ok();

    let countries = [
        "cn", "hk", "tw", "sg", "us", "gb", "jp", "kr", "fr", "de", "ca", "au",
    ];
    let mut items = Vec::new();
    for cc in countries {
        let url = format!("https://raw.githubusercontent.com/iprd-org/iprd/main/streams/{cc}/{cc}.m3u");
        if let Ok(m3u_text) = get_text(net, &url, 12).await {
            let parsed: Vec<DiscoverItem> = parse_iprd_m3u(&m3u_text, cc, validation.as_ref())
                .into_iter()
                .filter(|it| it.verified_ok != Some(false))
                .take(120)
                .collect();
            items.extend(parsed);
        }
    }
    if items.is_empty() {
        return Err("No verified radio stations returned from IPRD".to_owned());
    }
    Ok(items.into_iter().map(entry_from_item).collect())
}

async fn fetch_radio_browser(net: &NetClient) -> Result<Vec<DiscoverEntry>, String> {
    let endpoints = [
        "https://de1.api.radio-browser.info/json/stations/topvote/500?hidebroken=true",
        "https://at1.api.radio-browser.info/json/stations/topvote/500?hidebroken=true",
        "https://nl1.api.radio-browser.info/json/stations/topvote/500?hidebroken=true",
    ];
    let mut raw = None;
    let mut last_err = String::new();
    for url in endpoints {
        match get_text(net, url, 15).await {
            Ok(body) => {
                raw = Some(body);
                break;
            }
            Err(e) => last_err = e,
        }
    }
    let body = raw.ok_or_else(|| {
        if last_err.is_empty() {
            "Radio Browser unavailable".to_owned()
        } else {
            last_err
        }
    })?;
    let stations = iptv_runtime::radio::parse_radio_browser_json(&body)
        .map_err(|e| format!("Invalid Radio Browser JSON: {e}"))?;
    let items = from_radio_browser_stations(stations);
    if items.is_empty() {
        return Err("No active stations returned from Radio Browser".to_owned());
    }
    Ok(items.into_iter().map(entry_from_item).collect())
}

/// Fetches a browsable global open directory (`iptv_org`, `iprd`, `radio_browser`),
/// using a configurable local disk cache (default 24h) unless `force_refresh` is true,
/// and falling back to any stale disk cache if the network is temporarily unreachable.
pub(super) fn fetch_catalog_items(
    source_id: &str,
    data_dir: &Path,
    force_refresh: bool,
    ttl_hours: u32,
) -> Result<Vec<DiscoverEntry>, String> {
    let cache_path = data_dir.join(format!("discover-catalog-v2-{source_id}.json"));
    let ttl_secs = u64::from(ttl_hours.clamp(1, 168)) * 3600;
    if !force_refresh && let Some(cached) = load_cached_catalog(&cache_path, Some(ttl_secs)) {
        return Ok(cached);
    }

    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    let mut net_cfg = NetConfig::default();
    net_cfg.connect_timeout = Duration::from_secs(8);
    net_cfg.read_timeout = Duration::from_secs(20);
    net_cfg.request_timeout = Duration::from_secs(28);
    net_cfg.max_buffered_bytes = 32 * 1024 * 1024;
    net_cfg.allow_files = false;
    net_cfg.user_agent = FETCH_UA.to_owned();
    let net = NetClient::new(net_cfg).map_err(|e| e.to_string())?;

    let fetched = rt.block_on(async {
        match source_id {
            "iptv_org" => fetch_iptv_org(&net).await,
            "iprd" => fetch_iprd(&net).await,
            "radio_browser" => fetch_radio_browser(&net).await,
            other => Err(format!("Unknown directory source: {other}")),
        }
    });
    match fetched {
        Ok(items) => {
            save_cached_catalog(&cache_path, &items);
            Ok(items)
        }
        Err(err) => {
            if let Some(stale) = load_cached_catalog(&cache_path, None) {
                log::warn!("Discover fetch failed ({err}); serving stale cache for {source_id}");
                Ok(stale)
            } else {
                Err(err)
            }
        }
    }
}
