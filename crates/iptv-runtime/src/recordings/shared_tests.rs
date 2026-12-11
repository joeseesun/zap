use super::{
    tests::{Request, owner, seed},
    *,
};
use std::sync::atomic::AtomicUsize;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const MASTER: &[u8] = b"#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1200000\nlow.m3u8\n#EXT-X-STREAM-INF:BANDWIDTH=2400000\nhigh.m3u8\n";

struct Fixture {
    url: String,
    requests: Arc<AtomicUsize>,
    active: Arc<AtomicUsize>,
    peak: Arc<AtomicUsize>,
    held: Arc<AtomicBool>,
    task: tokio::task::JoinHandle<()>,
}
impl Drop for Fixture {
    fn drop(&mut self) {
        self.task.abort();
    }
}
impl Fixture {
    async fn start() -> Self {
        Self::starting(false).await
    }
    async fn starting(hold: bool) -> Self {
        Self::serving(hold, false).await
    }
    async fn master() -> Self {
        Self::serving(false, true).await
    }
    async fn serving(hold: bool, master: bool) -> Self {
        let held = Arc::new(AtomicBool::new(hold));
        let paused = held.clone();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let path = if master {
            "generated.m3u8"
        } else {
            "generated.ts"
        };
        let url = format!("http://{}/{path}", listener.local_addr().unwrap());
        let requests = Arc::new(AtomicUsize::new(0));
        let active = Arc::new(AtomicUsize::new(0));
        let peak = Arc::new(AtomicUsize::new(0));
        let generation = Arc::new(AtomicUsize::new(0));
        let fail_next = Arc::new(AtomicBool::new(false));
        let seen = requests.clone();
        let count = active.clone();
        let high = peak.clone();
        let current = generation.clone();
        let reject_next = fail_next.clone();
        let task = tokio::spawn(async move {
            let mut tasks = tokio::task::JoinSet::new();
            loop {
                tokio::select! {
                    Some(_) = tasks.join_next(), if !tasks.is_empty() => {},
                    connection = listener.accept() => {
                        let (mut socket, _) = connection.unwrap();
                        let seen = seen.clone(); let count = count.clone(); let high = high.clone(); let current = current.clone(); let paused = paused.clone(); let reject_next = reject_next.clone();
                        tasks.spawn(async move {
                            let mut request = Vec::new();
                            while !request.ends_with(b"\r\n\r\n") { request.push(socket.read_u8().await?); }
                            seen.fetch_add(1, Ordering::SeqCst);
                            high.fetch_max(count.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
                            struct Active(Arc<AtomicUsize>);
                            impl Drop for Active { fn drop(&mut self) { self.0.fetch_sub(1, Ordering::SeqCst); } }
                            let _active = Active(count);
                            let incarnation = current.load(Ordering::SeqCst);
                            if reject_next.load(Ordering::SeqCst) {
                                socket.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: video/mp2t\r\nContent-Length: 6\r\nConnection: close\r\n\r\n\0\0\0\0\0\0").await?;
                                return Ok::<(), std::io::Error>(());
                            }
                            if master && !request.starts_with(b"GET /replacement.ts ") {
                                socket.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: application/vnd.apple.mpegurl\r\nContent-Length: {}\r\n\r\n", MASTER.len()).as_bytes()).await?;
                                socket.write_all(MASTER).await?;
                                let _ = socket.read_u8().await;
                                return Ok::<(), std::io::Error>(());
                            }
                            socket.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: video/mp2t\r\nConnection: close\r\n\r\n").await?;
                            let (mut reader, mut writer) = socket.into_split();
                            let mut packet = [0u8; 188 * 8];
                            for part in packet.as_chunks_mut::<188>().0 { part[..4].copy_from_slice(&[0x47, 0x1f, 0xff, 0x10]); }
                            let mut interval = tokio::time::interval(Duration::from_millis(10));
                            loop {
                                tokio::select! {
                                    byte = reader.read_u8() => { let _ = byte; break; },
                                    _ = interval.tick() => {
                                        if current.load(Ordering::SeqCst) != incarnation { break; }
                                        if !paused.load(Ordering::SeqCst) { writer.write_all(&packet).await?; }
                                    }
                                }
                            }
                            Ok::<(), std::io::Error>(())
                        });
                    }
                }
            }
        });
        Self {
            url,
            requests,
            active,
            peak,
            held,
            task,
        }
    }
}
async fn source(owner: &Runtime, request: &Request) -> PlaySource {
    let id = SourceId(request.source);
    let channel = ContentId::from_stored(request.channel.clone());
    let (config, channel) = owner
        .services()
        .read(move |store| {
            Ok((
                store.source(id)?.unwrap().source.config,
                store.channel(id, &channel)?.unwrap().channel,
            ))
        })
        .await
        .unwrap();
    let context = crate::playback::stored_context(&config).unwrap();
    let iptv_guide::playback::Resolution::Play(source) = iptv_guide::playback::resolve(
        Some(&context),
        &channel,
        None,
        crate::playback::clock(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_secs() as i64,
            None,
        ),
    ) else {
        panic!("generated direct source")
    };
    source
}
// Test callers resolve from this real store snapshot, like an imported context.
impl Runtime {
    fn prepare_current_live_source(
        &self,
        surface: usize,
        id: SourceId,
        key: String,
        source: PlaySource,
    ) -> impl std::future::Future<Output = Result<PlaySource, crate::Error>> + use<> {
        let member = ContentId::from_stored(key.clone());
        let services = self.services();
        // Resolve fixture metadata on a worker before constructing the owned
        // preparation future; Runtime itself intentionally cannot cross threads.
        let authority = std::thread::spawn(move || {
            services.blocking(move |store| {
                let stored = store.source(id)?.unwrap();
                let channel = store.channel(id, &member)?.unwrap().channel;
                Ok(crate::playback::source_authority(&stored).resolve(&channel))
            })
        })
        .join()
        .unwrap()
        .unwrap();
        self.prepare_live_source(surface, id, key, source, authority)
    }
}
async fn open(owner: &Runtime, request: &Request) -> PlaySource {
    refresh_accounts(&owner.services(), owner.recordings.shared())
        .await
        .unwrap();
    assert!(owner.reserve_live_viewing(0, SourceId(request.source), &request.channel));
    owner
        .prepare_current_live_source(
            0,
            SourceId(request.source),
            request.channel.clone(),
            source(owner, request).await,
        )
        .await
        .unwrap()
}
async fn player(source: &PlaySource) -> tokio::net::TcpStream {
    let (address, path) = source
        .url
        .strip_prefix("http://")
        .unwrap()
        .split_once('/')
        .unwrap();
    let mut socket = tokio::net::TcpStream::connect(address).await.unwrap();
    socket
        .write_all(format!("GET /{path} HTTP/1.1\r\nHost: {address}\r\n\r\n").as_bytes())
        .await
        .unwrap();
    let mut header = Vec::new();
    while !header.ends_with(b"\r\n\r\n") {
        header.push(socket.read_u8().await.unwrap());
    }
    assert!(header.starts_with(b"HTTP/1.1 200"));
    let mut packet = [0; 188];
    socket.read_exact(&mut packet).await.unwrap();
    assert_eq!(packet[0], 0x47);
    socket
}
async fn manifest(source: &PlaySource) -> String {
    let (address, path) = source
        .url
        .strip_prefix("http://")
        .unwrap()
        .split_once('/')
        .unwrap();
    let mut socket = tokio::net::TcpStream::connect(address).await.unwrap();
    socket
        .write_all(
            format!("GET /{path} HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n\r\n")
                .as_bytes(),
        )
        .await
        .unwrap();
    let mut response = Vec::new();
    socket.read_to_end(&mut response).await.unwrap();
    String::from_utf8(response).unwrap()
}
async fn wait(mut ready: impl FnMut() -> bool) {
    tokio::time::timeout(Duration::from_secs(5), async {
        while !ready() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
}
#[tokio::test]
async fn immediate_replacement_joins_the_previous_incoming_before_opening() {
    let fixture = Fixture::start().await;
    let dir = tempfile::tempdir().unwrap();
    let owner = owner(dir.path());
    let request = seed(&owner, &fixture.url).await;
    let first = open(&owner, &request).await;
    let playback = player(&first).await;
    // Change only the resolved authentication context, as a portal token refresh
    // can do. The old owner is solely viewing, so it must retire first.
    let mut replacement = source(&owner, &request).await;
    replacement.set_header("X-Generated-Auth", "generated-new-context");
    assert!(owner.reserve_live_viewing(0, SourceId(request.source), &request.channel));
    let second = owner
        .prepare_current_live_source(0, SourceId(request.source), request.channel, replacement)
        .await
        .unwrap();
    assert_ne!(first.url, second.url);
    let next = player(&second).await;
    assert_eq!(fixture.requests.load(Ordering::SeqCst), 2);
    assert_eq!(
        fixture.peak.load(Ordering::SeqCst),
        1,
        "replacement cannot overlap its retiring provider owner"
    );
    drop(playback);
    drop(next);
    owner.release_viewing(0);
    assert!(owner.drain_services());
}

async fn xtream_account(owner: &Runtime, request: &Request, fixture: &Fixture, username: &str) {
    let source = SourceId(request.source);
    let base = fixture.url.trim_end_matches("/generated.ts").to_owned();
    let username = username.to_owned();
    owner
        .services()
        .call(move |store| {
            let mut stored = store.source(source)?.unwrap().source;
            stored.config = SourceConfig::Xtream(iptv_providers::model::XtreamCredentials {
                server_url: base,
                username: iptv_providers::Secret::new(username),
                password: iptv_providers::Secret::new("generated-secret"),
                user_agent: None,
            });
            store.update_source(source, &stored)
        })
        .await
        .unwrap();
}

#[tokio::test]
async fn pending_account_owner_stays_budgeted_when_its_surface_switches_accounts() {
    let a = Fixture::starting(true).await;
    let b = Fixture::start().await;
    let dir = tempfile::tempdir().unwrap();
    let owner = owner(dir.path());
    let old = seed(&owner, &a.url).await;
    xtream_account(&owner, &old, &a, "generated-a").await;
    let sibling = seed(&owner, &a.url).await;
    xtream_account(&owner, &sibling, &a, "generated-a").await;
    let other = seed(&owner, &b.url).await;
    xtream_account(&owner, &other, &b, "generated-b").await;
    refresh_accounts(&owner.services(), owner.recordings.shared())
        .await
        .unwrap();
    assert!(owner.reserve_live_viewing(0, SourceId(old.source), &old.channel));
    let pending = tokio::spawn(owner.prepare_current_live_source(
        0,
        SourceId(old.source),
        old.channel.clone(),
        source(&owner, &old).await,
    ));
    wait(|| a.requests.load(Ordering::SeqCst) == 1).await;
    assert!(owner.reserve_live_viewing(0, SourceId(other.source), &other.channel));
    let switched = tokio::spawn(owner.prepare_current_live_source(
        0,
        SourceId(other.source),
        other.channel.clone(),
        source(&owner, &other).await,
    ));
    assert!(owner.reserve_live_viewing(1, SourceId(sibling.source), &sibling.channel));
    let returning = tokio::spawn(owner.prepare_current_live_source(
        1,
        SourceId(sibling.source),
        sibling.channel.clone(),
        source(&owner, &sibling).await,
    ));
    wait(|| a.requests.load(Ordering::SeqCst) == 2).await;
    a.held.store(false, Ordering::SeqCst);
    assert!(pending.await.unwrap().is_err());
    assert!(switched.await.unwrap().is_ok());
    assert!(returning.await.unwrap().is_ok());
    assert_eq!(
        a.peak.load(Ordering::SeqCst),
        1,
        "the original account's pending request must retire before another surface opens it"
    );
    assert_eq!(b.peak.load(Ordering::SeqCst), 1);
    owner.release_viewing(0);
    owner.release_viewing(1);
    assert!(owner.drain_services());
}

#[tokio::test]
async fn a_new_incarnation_uses_fresh_provider_limit_after_a_stale_view_reservation() {
    let fixture = Fixture::start().await;
    let dir = tempfile::tempdir().unwrap();
    let owner = owner(dir.path());
    super::tests::automatic_streams(&owner);
    let request = seed(&owner, &fixture.url).await;
    let first = open(&owner, &request).await;
    let playback = player(&first).await;
    let source_id = SourceId(request.source);
    owner
        .services()
        .call(move |store| {
            let mut source = store.source(source_id)?.unwrap().source;
            if let SourceConfig::M3u(config) = &mut source.config {
                config.location =
                    iptv_providers::SecretUrl::new("https://example.test/generated-new.m3u");
            }
            store.update_source(source_id, &source)
        })
        .await
        .unwrap();
    assert!(owner.reserve_live_viewing(0, source_id, &request.channel));
    // Model a provisional reservation made before the source-incarnation poll
    // discarded the old provider's observed hard allowance.
    owner
        .recordings
        .shared()
        .lock()
        .viewers
        .get_mut(&0)
        .unwrap()
        .limit = 1;
    let prepared = owner
        .prepare_current_live_source(
            0,
            source_id,
            request.channel.clone(),
            source(&owner, &request).await,
        )
        .await
        .unwrap();
    assert_ne!(first.url, prepared.url);
    owner
        .recordings
        .shared()
        .lock()
        .provider_limits
        .insert(source_id.0, 3);
    refresh_accounts(&owner.services(), owner.recordings.shared())
        .await
        .unwrap();
    assert!(
        owner.recordings.shared().lock().capacity(source_id.0, None),
        "the newly registered owner must not retain the old incarnation's hard allowance"
    );
    assert_eq!(fixture.peak.load(Ordering::SeqCst), 1);
    drop(playback);
    owner.release_viewing(0);
    assert!(owner.drain_services());
}

#[tokio::test]
async fn owned_native_fallback_and_on_demand_retire_before_next_live_probe() {
    for context in [None, Some("vod:generated"), Some("catch-up:generated")] {
        let fixture = Fixture::master().await;
        let dir = tempfile::tempdir().unwrap();
        let owner = owner(dir.path());
        let request = seed(&owner, &fixture.url).await;
        refresh_accounts(&owner.services(), owner.recordings.shared())
            .await
            .unwrap();
        let fallback = if let Some(context) = context {
            assert!(owner.reserve_viewing(0, SourceId(request.source)));
            owner
                .prepare_independent_source(
                    0,
                    Some((SourceId(request.source), context.into())),
                    source(&owner, &request).await,
                    None,
                )
                .await
                .unwrap()
        } else {
            open(&owner, &request).await
        };
        assert!(manifest(&fallback).await.contains("BANDWIDTH=2400000"));
        wait(|| fixture.active.load(Ordering::SeqCst) == 1).await;
        let replacement = fixture.url.replace("generated.m3u8", "replacement.ts");
        let next = seed(&owner, &replacement).await;
        let local = open(&owner, &next).await;
        let playback = player(&local).await;
        assert_eq!(
            fixture.peak.load(Ordering::SeqCst),
            1,
            "the old adaptive/VOD/catch-up HTTP owner must close before probing live"
        );
        assert_eq!(
            fixture.requests.load(Ordering::SeqCst),
            if context.is_none() { 3 } else { 2 }
        );
        drop(playback);
        owner.release_viewing(0);
        assert!(owner.drain_services());
    }
}

#[tokio::test]
async fn unchanged_protected_live_member_reaches_the_app_grant_boundary() {
    let fixture = Fixture::start().await;
    let dir = tempfile::tempdir().unwrap();
    let owner = owner(dir.path());
    let request = seed(&owner, &fixture.url).await;
    let source_id = SourceId(request.source);
    let channel = ContentId::from_stored(request.channel.clone());
    owner
        .services()
        .call(move |store| store.set_blocked(source_id, &channel, true))
        .await
        .unwrap();
    // The runtime preserves authority; the app's final synchronous parental
    // grant check decides whether the native source may be published.
    let local = open(&owner, &request).await;
    let playback = player(&local).await;
    assert_eq!(fixture.requests.load(Ordering::SeqCst), 1);
    drop(playback);
    owner.release_viewing(0);
    assert!(owner.drain_services());
}

#[tokio::test]
async fn resolved_authority_cannot_be_rebound_to_an_edited_account_or_channel() {
    for timing in ["queued", "before-entry"] {
        for mutation in ["account", "channel-headers"] {
            let fixture = Fixture::start().await;
            let dir = tempfile::tempdir().unwrap();
            let owner = owner(dir.path());
            let request = seed(&owner, &fixture.url).await;
            xtream_account(&owner, &request, &fixture, "generated-account-a").await;
            refresh_accounts(&owner.services(), owner.recordings.shared())
                .await
                .unwrap();
            let id = SourceId(request.source);
            let member = ContentId::from_stored(request.channel.clone());
            let expected_member = member.clone();
            let authority = owner
                .services()
                .read(move |store| {
                    let stored = store.source(id)?.unwrap();
                    let row = store.channel(id, &member)?.unwrap();
                    Ok(crate::playback::source_authority(&stored).resolve(&row.channel))
                })
                .await
                .unwrap();
            let stream = source(&owner, &request).await;
            assert!(owner.reserve_live_viewing(0, id, &request.channel));
            let gate = {
                let mut slots = owner.recordings.shared().preparations.lock().unwrap();
                slots
                    .entry(0)
                    .or_insert_with(|| (CancelToken::new(), Arc::default()))
                    .1
                    .clone()
            };
            let held = gate.lock().await;
            let prepare = || {
                owner.prepare_live_source(
                    0,
                    id,
                    request.channel.clone(),
                    stream.clone(),
                    authority.clone(),
                )
            };
            let queued = if timing == "queued" {
                let (arrived, arrival) = tokio::sync::oneshot::channel();
                owner
                    .recordings
                    .shared()
                    .preparation_arrivals
                    .lock()
                    .unwrap()
                    .insert(0, arrived);
                let queued = tokio::spawn(prepare());
                // A spawn alone says nothing about the worker's progress. The
                // actual task must reach the still-held surface gate before
                // the edit, so this differs from the before-entry case.
                tokio::time::timeout(Duration::from_secs(5), arrival)
                    .await
                    .expect("preparation did not reach the held surface gate")
                    .expect("preparation exited before reaching the held surface gate");
                Some(queued)
            } else {
                None
            };
            if mutation == "account" {
                xtream_account(&owner, &request, &fixture, "generated-account-b").await;
            } else {
                owner
                    .services()
                    .call(move |store| {
                        let mut channel = store.channel(id, &expected_member)?.unwrap().channel;
                        if let iptv_providers::model::StreamLocator::Url { headers, .. } =
                            &mut channel.stream
                        {
                            headers
                                .push(("X-Generated-Auth".into(), "generated-new-channel".into()));
                        }
                        store.replace_catalog(id, &[], &[channel], &[], &[])
                    })
                    .await
                    .unwrap();
            }
            let previous_incarnation = authority.incarnation().to_owned();
            let current_incarnation = owner
                .services()
                .read(move |store| store.source_incarnation(id))
                .await
                .unwrap();
            assert_eq!(
                current_incarnation != previous_incarnation,
                mutation == "account"
            );
            // Even an updated account cache cannot relabel the caller's older
            // credentials/channel snapshot while it waits at this surface.
            refresh_accounts(&owner.services(), owner.recordings.shared())
                .await
                .unwrap();
            let prepared = queued.unwrap_or_else(|| tokio::spawn(prepare()));
            drop(held);
            assert!(prepared.await.unwrap().is_err(), "{timing}/{mutation}");
            assert_eq!(fixture.requests.load(Ordering::SeqCst), 0);
            assert!(owner.recordings.shared().lock().inputs.is_empty());
            owner.release_viewing(0);
            // A fresh resolution using the new, supported public store state
            // remains usable; rejection does not poison the numeric source ID.
            let current = open(&owner, &request).await;
            let socket = player(&current).await;
            assert_eq!(fixture.requests.load(Ordering::SeqCst), 1);
            drop(socket);
            owner.release_viewing(0);
            assert!(owner.drain_services());
        }
    }
}

/// A live HLS stream whose first segment starts as TS but loses sync after
/// the player already opened its first packets. Each resolve hands out a
/// new tokenized URL, as Stalker links and expiring M3U URLs do. The player
/// retries as soon as its playback ends: the second failure sends the
/// stream to the provider's own transport, recorded before the player saw
/// the end, whatever its URL's token.
#[tokio::test]
async fn a_first_segment_failing_after_its_first_packets_falls_back_on_retry() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/generated.m3u8", listener.local_addr().unwrap());
    let segments = Arc::new(AtomicUsize::new(0));
    let requested = segments.clone();
    // The player holds its first packet before the segment's lost sync is
    // sent. A delay would not order them: an ingest scheduled late reads the
    // whole segment at once and refuses it before offering any packet.
    let joined = Arc::new(tokio::sync::Notify::new());
    let player_joined = joined.clone();
    let server = tokio::spawn(async move {
        loop {
            let (mut socket, _) = listener.accept().await.unwrap();
            let requested = requested.clone();
            let joined = player_joined.clone();
            tokio::spawn(async move {
                let mut request = Vec::new();
                while !request.ends_with(b"\r\n\r\n") {
                    request.push(socket.read_u8().await?);
                }
                // This fixture handles one request per socket. The manifest
                // must tell the relay to open a new connection for the segment.
                let head = |length| {
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n"
                    )
                };
                if request.starts_with(b"GET /generated.m3u8") {
                    let body = b"#EXTM3U\n#EXT-X-TARGETDURATION:1\n#EXT-X-MEDIA-SEQUENCE:0\n\
                                 #EXTINF:1,\nsegment.ts\n";
                    socket.write_all(head(body.len()).as_bytes()).await?;
                    return socket.write_all(body).await;
                }
                requested.fetch_add(1, Ordering::SeqCst);
                let mut packets = [[0x47u8; 188]; 4];
                packets[0][..4].copy_from_slice(&[0x47, 0x40, 0, 0x10]);
                packets[3][0] = 0;
                let body = packets.concat();
                socket.write_all(head(body.len()).as_bytes()).await?;
                socket.write_all(&body[..2 * 188]).await?;
                socket.flush().await?;
                // The rest, with its lost sync, once the player has joined.
                joined.notified().await;
                socket.write_all(&body[2 * 188..]).await
            });
        }
    });
    let dir = tempfile::tempdir().unwrap();
    let owner = owner(dir.path());
    let request = seed(&owner, &url).await;
    refresh_accounts(&owner.services(), owner.recordings.shared())
        .await
        .unwrap();
    let mut attempt = 0;
    let mut resolve = || {
        attempt += 1;
        let request = request.clone();
        let (owner, url) = (&owner, url.clone());
        async move {
            let mut source = source(owner, &request).await;
            source.url = format!("{url}?token=generated-{attempt}");
            assert!(owner.reserve_live_viewing(0, SourceId(request.source), &request.channel));
            owner
                .prepare_current_live_source(
                    0,
                    SourceId(request.source),
                    request.channel.clone(),
                    source,
                )
                .await
                .unwrap()
        }
    };
    for round in 1..=2 {
        let shared = resolve().await;
        assert!(
            !shared.url.contains("token"),
            "attempt {round} must use the shared input's own address"
        );
        let mut playback = player(&shared).await;
        assert_eq!(
            segments.load(Ordering::SeqCst),
            round,
            "attempt {round} must open a fresh shared segment"
        );
        joined.notify_one();
        let mut rest = Vec::new();
        let _ = playback.read_to_end(&mut rest).await;
    }
    let fallback = resolve().await;
    assert!(
        manifest(&fallback).await.contains("segment.ts"),
        "the third attempt plays the provider's own transport"
    );
    assert_eq!(segments.load(Ordering::SeqCst), 2, "no third shared ingest");
    owner.release_viewing(0);
    assert!(owner.drain_services());
    server.abort();
}

#[tokio::test]
async fn recovery_release_replaces_stalled_sole_viewer_input_within_limit_one() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/generated.ts", listener.local_addr().unwrap());
    let requests = Arc::new(AtomicUsize::new(0));
    let active = Arc::new(AtomicUsize::new(0));
    let peak = Arc::new(AtomicUsize::new(0));
    let req_s = requests.clone();
    let active_s = active.clone();
    let peak_s = peak.clone();
    let server = tokio::spawn(async move {
        loop {
            let (mut socket, _) = listener.accept().await.unwrap();
            let attempt = req_s.fetch_add(1, Ordering::SeqCst) + 1;
            let active_c = active_s.clone();
            let peak_c = peak_s.clone();
            tokio::spawn(async move {
                struct Active(Arc<AtomicUsize>);
                impl Drop for Active {
                    fn drop(&mut self) {
                        self.0.fetch_sub(1, Ordering::SeqCst);
                    }
                }
                let mut head = Vec::new();
                while !head.ends_with(b"\r\n\r\n") {
                    head.push(socket.read_u8().await?);
                }
                let current = active_c.fetch_add(1, Ordering::SeqCst) + 1;
                peak_c.fetch_max(current, Ordering::SeqCst);
                let _guard = Active(active_c);
                socket
                    .write_all(
                        b"HTTP/1.1 200 OK\r\nContent-Type: video/mp2t\r\nConnection: close\r\n\r\n",
                    )
                    .await?;
                let (mut reader, mut writer) = socket.into_split();
                let mut pkt = [attempt as u8; 188];
                pkt[0] = 0x47;
                if attempt == 1 {
                    // Send initial packets so the input becomes ready, then trickle slowly.
                    writer.write_all(&pkt.repeat(8)).await?;
                    let mut slow = tokio::time::interval(Duration::from_millis(250));
                    loop {
                        tokio::select! {
                            _ = reader.read_u8() => break,
                            _ = slow.tick() => {
                                if writer.write_all(&pkt).await.is_err() {
                                    break;
                                }
                            }
                        }
                    }
                } else {
                    let burst = pkt.repeat(8);
                    let mut fast = tokio::time::interval(Duration::from_millis(10));
                    loop {
                        tokio::select! {
                            _ = reader.read_u8() => break,
                            _ = fast.tick() => {
                                if writer.write_all(&burst).await.is_err() {
                                    break;
                                }
                            }
                        }
                    }
                }
                Ok::<(), std::io::Error>(())
            });
        }
    });

    let dir = tempfile::tempdir().unwrap();
    let mut settings = iptv_settings::Settings::new();
    settings
        .set("playlists.max_connections", iptv_settings::Value::Int(1))
        .unwrap();
    std::fs::write(dir.path().join("settings.json"), settings.to_json_string()).unwrap();
    let owner = owner(dir.path());
    crate::settings::load(&owner);
    let request = seed(&owner, &url).await;
    let first = open(&owner, &request).await;
    let _p1 = player(&first).await;
    assert_eq!(requests.load(Ordering::SeqCst), 1);

    // Recovery unconditionally marks the surface's own input for replacement
    // while keeping its lease intact for replacement admission accounting.
    let started = std::time::Instant::now();
    owner.begin_viewing_recovery(0);
    let second = open(&owner, &request).await;
    assert_ne!(
        first.url, second.url,
        "sole viewer recovery must replace the stalled LiveInput"
    );
    let mut p2 = player(&second).await;
    let mut buf = [0u8; 188 * 4];
    p2.read_exact(&mut buf).await.unwrap();
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "sole viewer recovery took {:?}",
        started.elapsed()
    );
    assert_eq!(
        peak.load(Ordering::SeqCst),
        1,
        "limit 1: second connection must open only after first closes"
    );
    assert_eq!(requests.load(Ordering::SeqCst), 2);
    drop(p2);
    owner.release_viewing(0);
    assert!(owner.drain_services());
    server.abort();
}

#[tokio::test]
async fn multiview_tile_sharing_keeps_input_alive_while_surface_zero_recovers() {
    let fixture = Fixture::start().await;
    let dir = tempfile::tempdir().unwrap();
    let mut settings = iptv_settings::Settings::new();
    settings
        .set("playlists.max_connections", iptv_settings::Value::Int(1))
        .unwrap();
    std::fs::write(dir.path().join("settings.json"), settings.to_json_string()).unwrap();
    let owner = owner(dir.path());
    crate::settings::load(&owner);
    let request = seed(&owner, &fixture.url).await;

    let first = open(&owner, &request).await;
    let _p0 = player(&first).await;
    // Surface 1 (multiview tile) shares the same live input under limit 1.
    assert!(owner.reserve_live_viewing(1, SourceId(request.source), &request.channel));
    let tile_src = source(&owner, &request).await;
    let tile = owner
        .prepare_current_live_source(
            1,
            SourceId(request.source),
            request.channel.clone(),
            tile_src,
        )
        .await
        .unwrap();
    assert_eq!(tile.url, first.url);
    let _p1 = player(&tile).await;

    // Surface 0 recovers: marking recovery must not tear down surface 1's shared input.
    owner.begin_viewing_recovery(0);
    let reopened = open(&owner, &request).await;
    assert_eq!(reopened.url, first.url);
    assert_eq!(fixture.peak.load(Ordering::SeqCst), 1);
    assert_eq!(fixture.requests.load(Ordering::SeqCst), 1);

    owner.release_viewing(0);
    owner.release_viewing(1);
    assert!(owner.drain_services());
}
