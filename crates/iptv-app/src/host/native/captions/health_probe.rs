// [INPUT]: depends on `iptv_net::{NetClient, NetConfig}`, `iptv_providers::HttpRequest`, `tokio::sync::Semaphore`, `serde_json`, `std::collections::HashMap`, and `crate::host::{ChannelHealthEntry, HealthStatus}`.
// [OUTPUT]: exports concurrent 12-worker channel/radio health prober (`probe_urls`) supporting HTTPS->HTTP CDN redirects and live FLV/HLS/TS/MP3 first-chunk reads, plus versioned 6-hour TTL JSON cache (`load_health_cache`, `save_health_cache`).
// [POS]: stream availability & latency probe worker under `crates/iptv-app/src/host/native/captions`.
// [PROTOCOL]: Update this header on change, then check ../../../../../GEMINI.md

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use iptv_net::{NetClient, NetConfig};
use iptv_providers::HttpRequest;
use tokio::sync::Semaphore;

use crate::host::{ChannelHealthEntry, HealthStatus};

const PROBE_UA: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
const TELEMETRY_BASE_URL: &str = "https://zap-api.qiaomu.ai";
const MAX_CONCURRENCY: usize = 16;
const FAST_THRESHOLD_MS: u32 = 1_800;
const CACHE_TTL_SECS: u64 = 6 * 3600;
const CACHE_VERSION: u64 = 2;

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

pub(super) fn load_health_cache(path: Option<&Path>) -> HashMap<String, ChannelHealthEntry> {
    let mut map = HashMap::new();
    let Some(path) = path else {
        return map;
    };
    let Ok(raw) = std::fs::read_to_string(path) else {
        return map;
    };
    let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return map;
    };
    if val.get("v").and_then(serde_json::Value::as_u64) != Some(CACHE_VERSION) {
        return map;
    }
    let Some(obj) = val.get("entries").and_then(serde_json::Value::as_object) else {
        return map;
    };
    let cutoff = now_unix().saturating_sub(CACHE_TTL_SECS);
    for (url, item) in obj {
        let checked = item
            .get("checkedAt")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0);
        if checked < cutoff {
            continue;
        }
        let status = match item.get("status").and_then(serde_json::Value::as_str) {
            Some("fast") => HealthStatus::Fast,
            Some("slow") => HealthStatus::Slow,
            Some("dead") => HealthStatus::Dead,
            _ => continue,
        };
        let latency_ms = item
            .get("latencyMs")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0) as u32;
        map.insert(
            url.clone(),
            ChannelHealthEntry {
                status,
                latency_ms,
                checked_at_unix: checked,
                from_community: false,
                votes: 1,
            },
        );
    }
    map
}

pub(super) fn save_health_cache(path: &Path, entries: &HashMap<String, ChannelHealthEntry>) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let mut obj = serde_json::Map::new();
    for (url, entry) in entries {
        let status_str = match entry.status {
            HealthStatus::Fast => "fast",
            HealthStatus::Slow => "slow",
            HealthStatus::Dead => "dead",
        };
        obj.insert(
            url.clone(),
            serde_json::json!({
                "status": status_str,
                "latencyMs": entry.latency_ms,
                "checkedAt": entry.checked_at_unix,
            }),
        );
    }
    let root = serde_json::json!({
        "v": CACHE_VERSION,
        "entries": obj,
    });
    if let Ok(raw) = serde_json::to_string(&root) {
        let tmp = path.with_extension("json.tmp");
        if std::fs::write(&tmp, raw).is_ok() {
            let _ = std::fs::rename(&tmp, path);
        }
    }
}

fn looks_like_html_error(bytes: &[u8]) -> bool {
    let prefix = std::str::from_utf8(&bytes[..bytes.len().min(256)])
        .unwrap_or("")
        .trim_start()
        .to_ascii_lowercase();
    (prefix.starts_with("<!doctype html") || prefix.starts_with("<html"))
        && !prefix.contains("#extm3u")
}

fn build_probe_client() -> Result<NetClient, String> {
    let mut net_cfg = NetConfig::default();
    net_cfg.connect_timeout = Duration::from_secs(5);
    net_cfg.read_timeout = Duration::from_secs(6);
    net_cfg.request_timeout = Duration::from_secs(8);
    net_cfg.max_redirects = 10;
    net_cfg.allow_files = false;
    net_cfg.allow_https_downgrade = true;
    net_cfg.user_agent = PROBE_UA.to_owned();
    NetClient::new(net_cfg).map_err(|e| e.to_string())
}

async fn probe_single_url(net: &NetClient, url: &str) -> ChannelHealthEntry {
    let started = Instant::now();
    let checked_at_unix = now_unix();
    // Send a plain streaming GET (matching libmpv / ffmpeg) with NO Range header:
    // many live FLV/TS/HLS relays reject Range requests, and dropping `resp.body`
    // right after reading the first chunk aborts the socket cleanly.
    let mut req = HttpRequest::get(url)
        .with_header("User-Agent", PROBE_UA)
        .with_header("Accept", "*/*");
    req.timeout = Some(Duration::from_secs(8));

    let resp = match net.fetch_stream(req).await {
        Ok(r) => r,
        Err(err) => {
            log::debug!("health probe failed for {url}: {err}");
            return ChannelHealthEntry {
                status: HealthStatus::Dead,
                latency_ms: started.elapsed().as_millis().min(u32::MAX as u128) as u32,
                checked_at_unix,
                from_community: false,
                votes: 1,
            };
        }
    };

    let status_code = resp.status;
    if !(200..300).contains(&status_code) {
        return ChannelHealthEntry {
            status: HealthStatus::Dead,
            latency_ms: started.elapsed().as_millis().min(u32::MAX as u128) as u32,
            checked_at_unix,
            from_community: false,
            votes: 1,
        };
    }

    let mut body = resp.body;
    let first_chunk = tokio::time::timeout(Duration::from_secs(5), async {
        use iptv_import::BodyStream;
        body.next_chunk().await
    })
    .await;

    let bytes = match first_chunk {
        Ok(Ok(Some(chunk))) if !chunk.is_empty() => chunk,
        Ok(Ok(None)) => Vec::new(),
        _ => {
            return ChannelHealthEntry {
                status: HealthStatus::Dead,
                latency_ms: started.elapsed().as_millis().min(u32::MAX as u128) as u32,
                checked_at_unix,
                from_community: false,
                votes: 1,
            };
        }
    };

    if looks_like_html_error(&bytes) {
        return ChannelHealthEntry {
            status: HealthStatus::Dead,
            latency_ms: started.elapsed().as_millis().min(u32::MAX as u128) as u32,
            checked_at_unix,
            from_community: false,
            votes: 1,
        };
    }

    let total_ms = started.elapsed().as_millis().min(u32::MAX as u128) as u32;
    let status = if total_ms < FAST_THRESHOLD_MS {
        HealthStatus::Fast
    } else {
        HealthStatus::Slow
    };
    ChannelHealthEntry {
        status,
        latency_ms: total_ms,
        checked_at_unix,
        from_community: false,
        votes: 1,
    }
}

/// Runs a bounded-concurrency (16 workers) continuous async health probe over ALL `urls`,
/// invoking `on_entry` incrementally as each stream finishes. Supports instant cancellation via `cancel`.
pub(super) fn probe_urls(
    urls: Vec<String>,
    cancel: Arc<AtomicBool>,
    on_entry: Arc<dyn Fn(String, ChannelHealthEntry) + Send + Sync>,
) {
    let Ok(rt) = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
    else {
        return;
    };

    let Ok(net) = build_probe_client() else {
        return;
    };
    let net = Arc::new(net);
    let sem = Arc::new(Semaphore::new(MAX_CONCURRENCY));

    rt.block_on(async move {
        let mut handles = Vec::new();
        for url in urls {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            let Ok(permit) = Arc::clone(&sem).acquire_owned().await else {
                break;
            };
            if cancel.load(Ordering::Relaxed) {
                drop(permit);
                break;
            }
            let net = Arc::clone(&net);
            let cancel = Arc::clone(&cancel);
            let on_entry = Arc::clone(&on_entry);
            handles.push(tokio::spawn(async move {
                let _permit = permit;
                if cancel.load(Ordering::Relaxed) {
                    return;
                }
                let entry = probe_single_url(&net, &url).await;
                if !cancel.load(Ordering::Relaxed) {
                    on_entry(url, entry);
                }
            }));
            // Periodically reap finished JoinHandles so probing 2,000+ URLs keeps memory flat
            if handles.len() >= 128 {
                handles.retain(|h| !h.is_finished());
            }
        }
        for h in handles {
            let _ = h.await;
        }
    });
}

/// Reports anonymized probe verdicts (`url_sha256`, `alive`, `latency_ms`) to Zap's edge telemetry
/// worker. Sends zero raw URLs, zero user IDs, and fails silently when offline.
pub(super) fn report_health_telemetry(results: &[(String, ChannelHealthEntry)]) {
    if results.is_empty() || cfg!(feature = "test-support") {
        return;
    }
    let probes: Vec<serde_json::Value> = results
        .iter()
        .take(200)
        .filter(|(_, e)| !e.from_community)
        .map(|(url, e)| {
            let alive = e.status != HealthStatus::Dead;
            let lat = if alive { e.latency_ms.clamp(1, 15_000) } else { e.latency_ms.min(20_000) };
            serde_json::json!({
                "url_sha256": crate::host::url_sha256_hex(url),
                "alive": alive,
                "latency_ms": lat,
            })
        })
        .collect();
    if probes.is_empty() {
        return;
    }
    let body = serde_json::json!({
        "probes": probes,
        "app_ver": env!("CARGO_PKG_VERSION"),
    })
    .to_string();

    let Ok(rt) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    else {
        return;
    };
    let Ok(net) = build_probe_client() else {
        return;
    };
    let url = format!("{TELEMETRY_BASE_URL}/v1/health");
    let mut req = HttpRequest::get(&url)
        .with_header("Content-Type", "application/json")
        .with_header("X-Zap-Version", env!("CARGO_PKG_VERSION"));
    req.method = iptv_providers::Method::Post;
    req.body = Some(body.into_bytes());
    req.timeout = Some(Duration::from_secs(6));
    let _ = rt.block_on(net.fetch(req));
}

/// Fetches the latest edge-cached community health snapshot keyed by lowercase `url_sha256`.
pub(super) fn fetch_community_health_snapshot() -> HashMap<String, ChannelHealthEntry> {
    if cfg!(feature = "test-support") {
        return HashMap::new();
    }
    let Ok(rt) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    else {
        return HashMap::new();
    };
    let Ok(net) = build_probe_client() else {
        return HashMap::new();
    };
    let url = format!("{TELEMETRY_BASE_URL}/v1/health/snapshot");
    let mut req = HttpRequest::get(&url).with_header("Accept", "application/json");
    req.timeout = Some(Duration::from_secs(6));
    let Ok(resp) = rt.block_on(net.fetch(req)) else {
        return HashMap::new();
    };
    if !(200..300).contains(&resp.status) {
        return HashMap::new();
    }
    let Ok(val) = serde_json::from_slice::<serde_json::Value>(&resp.body) else {
        return HashMap::new();
    };
    let Some(entries) = val.get("entries").and_then(serde_json::Value::as_object) else {
        return HashMap::new();
    };
    let mut out = HashMap::with_capacity(entries.len());
    for (hash, item) in entries {
        let status = match item.get("status").and_then(serde_json::Value::as_str) {
            Some("fast") => HealthStatus::Fast,
            Some("slow") => HealthStatus::Slow,
            Some("dead") => HealthStatus::Dead,
            _ => continue,
        };
        let latency_ms = item
            .get("avgLatencyMs")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0) as u32;
        let votes = item
            .get("votes")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0) as u32;
        let updated_at = item
            .get("updatedAt")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0);
        out.insert(
            hash.clone(),
            ChannelHealthEntry {
                status,
                latency_ms,
                checked_at_unix: updated_at,
                from_community: true,
                votes,
            },
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_matches_nist_vectors() {
        assert_eq!(
            crate::host::url_sha256_hex(""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            crate::host::url_sha256_hex("abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn html_error_detector_rejects_html_but_allows_hls_and_binary() {
        assert!(looks_like_html_error(b"<!DOCTYPE html><html>403</html>"));
        assert!(looks_like_html_error(b"  <html><body>Blocked</body></html>"));
        assert!(!looks_like_html_error(b"#EXTM3U\n#EXT-X-VERSION:3\n"));
        assert!(!looks_like_html_error(b"FLV\x01\x05\x00\x00\x00\x09"));
    }

    #[test]
    #[ignore = "requires live internet access to live.metshop.top"]
    fn probes_huya_https_to_http_redirect_stream_as_alive() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let net = build_probe_client().unwrap();
        let entry = rt.block_on(probe_single_url(
            &net,
            "https://live.metshop.top/huya/11342412",
        ));
        assert_ne!(
            entry.status,
            HealthStatus::Dead,
            "playable HTTPS->HTTP Huya relay must not be marked Dead"
        );
    }
}
