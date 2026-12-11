// [INPUT]: depends on `iptv_import::BodyStream`, `iptv_net::{NetClient, NetConfig}`, `iptv_providers::HttpRequest`, `tokio`, `std::fs`, and `super::transcribe_ffi::DEFAULT_GGUF_FILENAME`.
// [OUTPUT]: exports resumable streaming downloader with `huggingface.co` -> `hf-mirror.com` fallback, progress, cancellation, and GGUF magic validation for `cohere-transcribe-2.0-nano-Q8_0.gguf`.
// [POS]: one-click local ASR model installer under `crates/iptv-app/src/host/native/captions`.
// [PROTOCOL]: Update this header on change, then check ../../../../../GEMINI.md

use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use iptv_import::BodyStream;
use iptv_net::{NetClient, NetConfig};
use iptv_providers::HttpRequest;

use super::transcribe_ffi::DEFAULT_GGUF_FILENAME;

pub(super) const COHERE_Q8_DOWNLOAD_URL: &str = "https://huggingface.co/handy-computer/cohere-transcribe-2.0-nano-gguf/resolve/main/cohere-transcribe-2.0-nano-Q8_0.gguf";
pub(super) const COHERE_Q8_MIRROR_URL: &str = "https://hf-mirror.com/handy-computer/cohere-transcribe-2.0-nano-gguf/resolve/main/cohere-transcribe-2.0-nano-Q8_0.gguf";
const COHERE_Q8_URLS: &[&str] = &[COHERE_Q8_DOWNLOAD_URL, COHERE_Q8_MIRROR_URL];
const EXPECTED_FALLBACK_BYTES: u64 = 527_900_000;
const MIN_VALID_MODEL_BYTES: u64 = 450 * 1024 * 1024;
const GGUF_MAGIC: &[u8; 4] = b"GGUF";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct DownloadProgress {
    pub(super) downloaded_mb: u32,
    pub(super) total_mb: u32,
    pub(super) percent: u8,
}

#[derive(Debug)]
pub(super) enum DownloadError {
    Cancelled,
    Failed(String),
}

/// Resolves the target file path `.../Zap/models/cohere-transcribe-2.0-nano-Q8_0.gguf`.
pub(super) fn target_model_path() -> Result<PathBuf, String> {
    let data_dir = super::super::platform_data::resolve_data_dir()
        .map_err(|e| format!("无法解析应用数据目录: {e}"))?;
    let models_dir = data_dir.join("models");
    std::fs::create_dir_all(&models_dir)
        .map_err(|e| format!("无法创建模型目录: {e}"))?;
    Ok(models_dir.join(DEFAULT_GGUF_FILENAME))
}

/// Downloads `url` into `dest` via a `.part` file with HTTP Range resume, cancellation,
/// progress callback, and GGUF magic/size validation.
pub(super) fn download_gguf_streaming<F>(
    url: &str,
    dest: &Path,
    min_valid_bytes: u64,
    cancel: Arc<AtomicBool>,
    mut on_progress: F,
) -> Result<(), DownloadError>
where
    F: FnMut(DownloadProgress),
{
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| DownloadError::Failed(format!("下载运行时初始化失败: {e}")))?;

    let mut cfg = NetConfig::default();
    cfg.connect_timeout = Duration::from_secs(10);
    cfg.read_timeout = Duration::from_secs(25);
    cfg.request_timeout = Duration::from_secs(45 * 60);
    cfg.max_streamed_bytes = 1024 << 20; // 1 GiB ceiling
    cfg.allow_files = false;
    cfg.user_agent = "Zap/0.2.4".to_owned();
    #[cfg(debug_assertions)]
    {
        cfg.allow_private_fixture = cfg!(test);
    }

    let net = NetClient::new(cfg)
        .map_err(|e| DownloadError::Failed(format!("网络客户端初始化失败: {e}")))?;

    let part_path = dest.with_extension("gguf.part");
    let existing_len = part_path
        .metadata()
        .map(|m| m.len())
        .unwrap_or(0);

    let mut req = HttpRequest::get(url);
    req.timeout = Some(Duration::from_secs(45 * 60));
    if existing_len > 0 {
        req = req.with_header("Range", format!("bytes={existing_len}-"));
    }

    let resp = rt
        .block_on(net.fetch_stream(req))
        .map_err(|e| DownloadError::Failed(format!("网络连接失败: {e}")))?;

    if cancel.load(Ordering::Relaxed) {
        return Err(DownloadError::Cancelled);
    }

    let (mut file, mut written, total_bytes) = if resp.status == 206 && existing_len > 0 {
        let mut f = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&part_path)
            .map_err(|e| DownloadError::Failed(format!("无法续传临时文件: {e}")))?;
        f.seek(SeekFrom::End(0))
            .map_err(|e| DownloadError::Failed(format!("续传定位失败: {e}")))?;
        let total = resp
            .content_length
            .map(|rem| existing_len.saturating_add(rem))
            .unwrap_or(EXPECTED_FALLBACK_BYTES);
        (f, existing_len, total)
    } else if resp.status == 200 {
        let f = File::create(&part_path)
            .map_err(|e| DownloadError::Failed(format!("无法创建临时文件: {e}")))?;
        let total = resp.content_length.unwrap_or(EXPECTED_FALLBACK_BYTES);
        (f, 0u64, total)
    } else {
        return Err(DownloadError::Failed(format!("下载服务器返回 HTTP {}", resp.status)));
    };

    let mut last_reported = DownloadProgress {
        downloaded_mb: u32::MAX,
        total_mb: 0,
        percent: 255,
    };
    let mut emit_if_changed = |done: u64, total: u64| {
        let denom = total.max(1);
        let progress = DownloadProgress {
            downloaded_mb: (done / (1024 * 1024)) as u32,
            total_mb: (denom / (1024 * 1024)).max(1) as u32,
            percent: ((done.saturating_mul(100)) / denom).min(99) as u8,
        };
        if progress != last_reported {
            last_reported = progress;
            on_progress(progress);
        }
    };
    emit_if_changed(written, total_bytes);

    let mut stream = resp.body;
    let mut checked_header = written >= 4;
    let mut header_buf = Vec::with_capacity(4);

    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(DownloadError::Cancelled);
        }
        let next = rt
            .block_on(stream.next_chunk())
            .map_err(|e| DownloadError::Failed(format!("下载中断: {e}")))?;
        let Some(chunk) = next else {
            break;
        };
        if !checked_header {
            let need = 4usize.saturating_sub(header_buf.len());
            let take = need.min(chunk.len());
            header_buf.extend_from_slice(&chunk[..take]);
            if header_buf.len() == 4 {
                if header_buf.as_slice() != GGUF_MAGIC {
                    let _ = std::fs::remove_file(&part_path);
                    return Err(DownloadError::Failed("下载内容不是有效的 GGUF 模型文件".to_owned()));
                }
                checked_header = true;
            }
        }
        file.write_all(&chunk)
            .map_err(|e| DownloadError::Failed(format!("写入磁盘失败: {e}")))?;
        written = written.saturating_add(chunk.len() as u64);
        emit_if_changed(written, total_bytes.max(written));
    }

    file.flush()
        .map_err(|e| DownloadError::Failed(format!("刷新磁盘失败: {e}")))?;
    drop(file);

    if written < min_valid_bytes {
        return Err(DownloadError::Failed(format!(
            "下载不完整（仅 {} MB），请点击重试继续断点续传",
            written / (1024 * 1024)
        )));
    }

    // Final GGUF magic header check (covers resumed files too).
    let mut verify = File::open(&part_path)
        .map_err(|e| DownloadError::Failed(format!("校验模型文件失败: {e}")))?;
    let mut magic = [0u8; 4];
    verify
        .read_exact(&mut magic)
        .map_err(|e| DownloadError::Failed(format!("读取模型头失败: {e}")))?;
    drop(verify);
    if &magic != GGUF_MAGIC {
        let _ = std::fs::remove_file(&part_path);
        return Err(DownloadError::Failed("模型文件校验失败（非 GGUF 格式）".to_owned()));
    }

    std::fs::rename(&part_path, dest)
        .map_err(|e| DownloadError::Failed(format!("保存模型文件失败: {e}")))?;
    Ok(())
}

/// Tries each download URL in order (primary HuggingFace -> `hf-mirror.com`),
/// preserving `.gguf.part` bytes across mirror failover and aborting immediately on cancel.
pub(super) fn download_gguf_with_fallbacks<F>(
    urls: &[&str],
    dest: &Path,
    min_valid_bytes: u64,
    cancel: Arc<AtomicBool>,
    mut on_progress: F,
) -> Result<(), DownloadError>
where
    F: FnMut(DownloadProgress),
{
    let mut last_err = None;
    for (idx, url) in urls.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return Err(DownloadError::Cancelled);
        }
        match download_gguf_streaming(url, dest, min_valid_bytes, Arc::clone(&cancel), &mut on_progress) {
            Ok(()) => return Ok(()),
            Err(DownloadError::Cancelled) => return Err(DownloadError::Cancelled),
            Err(DownloadError::Failed(err)) => {
                if idx + 1 < urls.len() {
                    log::warn!("ASR model download failed on {url} ({err}); falling back to next mirror");
                }
                last_err = Some(err);
            }
        }
    }
    Err(DownloadError::Failed(
        last_err.unwrap_or_else(|| "模型下载源不可用".to_owned()),
    ))
}

/// Runs the production Cohere Transcribe 2.0 Nano Q8_0 download (HuggingFace with `hf-mirror.com` fallback).
pub(super) fn download_default_cohere_q8<F>(
    cancel: Arc<AtomicBool>,
    on_progress: F,
) -> Result<PathBuf, DownloadError>
where
    F: FnMut(DownloadProgress),
{
    let dest = target_model_path().map_err(DownloadError::Failed)?;
    download_gguf_with_fallbacks(
        COHERE_Q8_URLS,
        &dest,
        MIN_VALID_MODEL_BYTES,
        cancel,
        on_progress,
    )?;
    Ok(dest)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;

    #[test]
    fn streaming_download_verifies_gguf_magic_and_reports_progress() {
        let mut payload = Vec::with_capacity(64 * 1024);
        payload.extend_from_slice(b"GGUF");
        payload.resize(64 * 1024, 0xAB);

        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let addr = listener.local_addr().expect("addr");
        let body = payload.clone();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept");
            let mut reader = BufReader::new(stream.try_clone().expect("clone"));
            let mut line = String::new();
            loop {
                line.clear();
                let n = reader.read_line(&mut line).expect("read");
                if n == 0 || line == "\r\n" {
                    break;
                }
            }
            let header = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            stream.write_all(header.as_bytes()).expect("hdr");
            stream.write_all(&body).expect("body");
        });

        let dir = tempfile::tempdir().expect("tmp");
        let dest = dir.path().join("test.gguf");
        let url = format!("http://{addr}/cohere.gguf");
        let mut seen = Vec::new();
        download_gguf_streaming(&url, &dest, 1024, Arc::new(AtomicBool::new(false)), |p| {
            seen.push(p);
        })
        .expect("download ok");
        server.join().expect("server");

        assert!(!seen.is_empty());
        assert_eq!(std::fs::read(&dest).expect("read"), payload);
    }

    #[test]
    fn rejects_non_gguf_html_payload_immediately() {
        let body = b"<html>error page</html>".to_vec();
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let addr = listener.local_addr().expect("addr");
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept");
            let mut reader = BufReader::new(stream.try_clone().expect("clone"));
            let mut line = String::new();
            loop {
                line.clear();
                let n = reader.read_line(&mut line).expect("read");
                if n == 0 || line == "\r\n" {
                    break;
                }
            }
            let header = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            stream.write_all(header.as_bytes()).expect("hdr");
            stream.write_all(&body).expect("body");
        });

        let dir = tempfile::tempdir().expect("tmp");
        let dest = dir.path().join("bad.gguf");
        let url = format!("http://{addr}/bad.gguf");
        let err = download_gguf_streaming(&url, &dest, 8, Arc::new(AtomicBool::new(false)), |_| {})
            .expect_err("must reject non-gguf");
        server.join().expect("server");
        assert!(matches!(err, DownloadError::Failed(_)));
        assert!(!dest.exists());
    }

    #[test]
    fn falls_back_to_mirror_when_primary_fails() {
        let mut payload = Vec::with_capacity(16 * 1024);
        payload.extend_from_slice(b"GGUF");
        payload.resize(16 * 1024, 0xCD);
        let body = payload.clone();

        let bad_listener = TcpListener::bind("127.0.0.1:0").expect("bind bad");
        let bad_addr = bad_listener.local_addr().expect("bad addr");
        let bad_server = std::thread::spawn(move || {
            let (mut stream, _) = bad_listener.accept().expect("accept bad");
            let mut reader = BufReader::new(stream.try_clone().expect("clone"));
            let mut line = String::new();
            loop {
                line.clear();
                let n = reader.read_line(&mut line).expect("read");
                if n == 0 || line == "\r\n" {
                    break;
                }
            }
            let _ = stream.write_all(b"HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        });

        let ok_listener = TcpListener::bind("127.0.0.1:0").expect("bind ok");
        let ok_addr = ok_listener.local_addr().expect("ok addr");
        let ok_server = std::thread::spawn(move || {
            let (mut stream, _) = ok_listener.accept().expect("accept ok");
            let mut reader = BufReader::new(stream.try_clone().expect("clone"));
            let mut line = String::new();
            loop {
                line.clear();
                let n = reader.read_line(&mut line).expect("read");
                if n == 0 || line == "\r\n" {
                    break;
                }
            }
            let header = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            stream.write_all(header.as_bytes()).expect("hdr");
            stream.write_all(&body).expect("body");
        });

        let dir = tempfile::tempdir().expect("tmp");
        let dest = dir.path().join("mirror.gguf");
        let primary = format!("http://{bad_addr}/cohere.gguf");
        let mirror = format!("http://{ok_addr}/cohere.gguf");
        let urls = [primary.as_str(), mirror.as_str()];
        download_gguf_with_fallbacks(&urls, &dest, 1024, Arc::new(AtomicBool::new(false)), |_| {})
            .expect("mirror fallback ok");
        bad_server.join().expect("bad server");
        ok_server.join().expect("ok server");

        assert_eq!(std::fs::read(&dest).expect("read"), payload);
    }
}
