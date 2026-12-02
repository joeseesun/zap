//! A picked playlist file is read again from where it was picked when the
//! user refreshes it (#551), and its channels stay when that file is gone.
#![cfg(feature = "test-support")]

use iptv_providers::{
    SecretUrl,
    model::{M3uSourceConfig, Source, SourceConfig},
};
use iptv_runtime::file_host::documents::{DocumentError, Documents};
use iptv_runtime::{Ports, Runtime, RuntimeEvent, data, model::Activity};
use iptv_settings::{Settings, Value};
use iptv_store_sqlite::{ChannelQuery, DatabaseKey, ImportErrorKind, SourceId, Store};
use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{Arc, Mutex},
    time::Duration,
};

const KEY: [u8; 32] = [0x55; 32];

fn m3u(n: usize) -> String {
    let mut text = String::from("#EXTM3U\n");
    for i in 0..n {
        text.push_str(&format!(
            "#EXTINF:-1 tvg-id=\"syn.{i}\" group-title=\"Synthetic\",Synthetic Channel {i}\n\
             http://stream.example.test/live/{i}.ts\n"
        ));
    }
    text
}

/// A desktop's picked files: paths on this file system. `held` stands in
/// for Android's persisted grants, `released` records what was given back.
#[derive(Default)]
struct LocalFiles {
    held: Mutex<Vec<String>>,
    released: Mutex<Vec<String>>,
}

impl Documents for LocalFiles {
    fn snapshot(&self, origin: &str, destination: &Path) -> Result<u64, DocumentError> {
        let mut input = std::fs::File::open(origin).map_err(|_| DocumentError::Unavailable)?;
        let mut output = std::fs::File::create(destination).map_err(DocumentError::Other)?;
        std::io::copy(&mut input, &mut output).map_err(DocumentError::Other)
    }

    fn release(&self, origin: &str) {
        self.held.lock().unwrap().retain(|held| held != origin);
        self.released.lock().unwrap().push(origin.to_owned());
    }

    fn held(&self) -> Vec<String> {
        self.held.lock().unwrap().clone()
    }
}

struct Host {
    owner: Rc<Runtime>,
    files: Arc<LocalFiles>,
    directory: tempfile::TempDir,
    finished: Rc<RefCell<Vec<(SourceId, Activity)>>>,
}

impl Host {
    fn new() -> Self {
        let directory = tempfile::tempdir().unwrap();
        let mut ports = Ports::new(directory.path().into(), |_| {
            Ok(DatabaseKey::from_bytes(KEY))
        });
        let files = Arc::new(LocalFiles::default());
        ports.documents = Some(files.clone());
        let owner = Rc::new(Runtime::new(ports));
        owner.bind_tasks(
            |task| drop(tokio::task::spawn_local(task)),
            |duration| Box::pin(tokio::time::sleep(duration)),
        );
        let finished = Rc::new(RefCell::new(Vec::new()));
        let seen = finished.clone();
        owner.bind(move |event| {
            if let RuntimeEvent::RefreshProgress(id, Some(activity)) = &event
                && !matches!(activity, Activity::Running(_) | Activity::Checking(_))
            {
                seen.borrow_mut().push((*id, activity.clone()));
            }
        });
        let mut settings = Settings::new();
        settings
            .set("epg.update", Value::choice("on_request"))
            .unwrap();
        std::fs::write(
            directory.path().join("settings.json"),
            settings.to_json_string(),
        )
        .unwrap();
        owner.load_settings();
        owner.start_services();
        Self {
            owner,
            files,
            directory,
            finished,
        }
    }

    /// Adds a file playlist as the wizard does on a desktop: a private copy
    /// of `origin`, linked to it.
    async fn add_linked(&self, origin: &Path) -> SourceId {
        let location = self
            .owner
            .keep_playlist_origin(origin.to_str().unwrap(), "list.m3u")
            .await
            .unwrap();
        assert!(location.starts_with(self.directory.path().join("playlists").to_str().unwrap()));
        let source = Source {
            name: "Synthetic file".into(),
            config: SourceConfig::M3u(M3uSourceConfig {
                location: SecretUrl::new(location),
                user_agent: None,
                referrer: None,
                origin: Some(SecretUrl::new(origin.to_str().unwrap())),
            }),
        };
        let (send, receive) = futures_channel::oneshot::channel();
        let send = RefCell::new(Some(send));
        data::start_import(
            &self.owner,
            data::Job {
                source,
                epg_url: None,
                stored: None,
                purpose: data::Purpose::Add,
                edit: false,
            },
            move |update| {
                if let data::Update::Done(result) = update
                    && let Some(send) = send.borrow_mut().take()
                {
                    let _ = send.send(result);
                }
            },
        );
        let counts = tokio::time::timeout(Duration::from_secs(20), receive)
            .await
            .unwrap()
            .unwrap()
            .expect("the file imported");
        assert_eq!(counts.channels, 2);
        let id = self.store().sources().unwrap()[0].id;
        if let Some(finished) = self.owner.pending_import_completion(id) {
            tokio::time::timeout(Duration::from_secs(20), finished)
                .await
                .unwrap();
        }
        id
    }

    fn store(&self) -> Store {
        Store::open_encrypted(
            self.directory.path().join("iptv.sqlite"),
            &DatabaseKey::from_bytes(KEY),
        )
        .unwrap()
    }

    fn channels(&self, id: SourceId) -> usize {
        self.store()
            .load_channels(id, &ChannelQuery::default())
            .unwrap()
            .len()
    }

    /// "Refresh now", until it finished.
    async fn refresh(&self, id: SourceId) -> Activity {
        let before = self.finished.borrow().len();
        data::refresh(&self.owner, id);
        tokio::time::timeout(Duration::from_secs(20), async {
            while self.finished.borrow().len() <= before {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .expect("the refresh finished");
        if let Some(finished) = self.owner.pending_import_completion(id) {
            tokio::time::timeout(Duration::from_secs(20), finished)
                .await
                .unwrap();
        }
        self.finished.borrow().last().unwrap().1.clone()
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        let drained = self.owner.drain_services();
        if !std::thread::panicking() {
            assert!(drained);
        }
    }
}

fn run(test: impl AsyncFnOnce()) {
    let executor = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    tokio::task::LocalSet::new().block_on(&executor, test());
}

fn original(files: &tempfile::TempDir) -> PathBuf {
    let path = files.path().join("list.m3u");
    std::fs::write(&path, m3u(2)).unwrap();
    path
}

#[test]
fn a_refresh_reads_the_picked_file_again() {
    run(async || {
        let files = tempfile::tempdir().unwrap();
        let path = original(&files);
        let host = Host::new();
        let id = host.add_linked(&path).await;
        std::fs::write(&path, m3u(3)).unwrap();
        let done = host.refresh(id).await;
        assert!(
            matches!(&done, Activity::Done(Ok(counts)) if counts.channels == 3),
            "{done:?}"
        );
        assert_eq!(host.channels(id), 3, "the added channel is stored");
        assert_eq!(host.owner.schedule().channel_count(), 3, "and shown");
    });
}

#[test]
fn a_missing_picked_file_keeps_the_channels_and_says_why() {
    run(async || {
        let files = tempfile::tempdir().unwrap();
        let path = original(&files);
        let host = Host::new();
        let id = host.add_linked(&path).await;
        std::fs::remove_file(&path).unwrap();
        let done = host.refresh(id).await;
        assert!(
            matches!(
                &done,
                Activity::Done(Err(failure))
                    if failure.kind == iptv_core::add_playlist::FailureKind::FileUnavailable
            ),
            "{done:?}"
        );
        assert_eq!(host.channels(id), 2, "the stored channels stay");
        assert_eq!(
            host.store().import_status(id).unwrap().last_error,
            Some(ImportErrorKind::FileUnavailable)
        );
        let playlist = host
            .owner
            .playlists()
            .unwrap()
            .into_iter()
            .find(|p| p.id == id)
            .unwrap();
        assert!(playlist.from_file && playlist.linked);
    });
}

#[test]
fn a_library_start_gives_back_file_access_no_playlist_uses() {
    run(async || {
        let files = tempfile::tempdir().unwrap();
        let path = original(&files);
        let kept = path.to_str().unwrap().to_owned();
        let host = Host::new();
        host.add_linked(&path).await;
        // What a replaced library's playlists, or an unsaved pick, held.
        let stale = files.path().join("restored-away.m3u");
        let stale = stale.to_str().unwrap().to_owned();
        *host.files.held.lock().unwrap() = vec![kept.clone(), stale.clone()];
        data::start(&host.owner);
        tokio::time::timeout(Duration::from_secs(20), async {
            while host.files.released.lock().unwrap().is_empty() {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .expect("the stale access was given back");
        assert_eq!(*host.files.released.lock().unwrap(), vec![stale]);
        assert_eq!(
            *host.files.held.lock().unwrap(),
            vec![kept],
            "the playlist keeps its file"
        );
    });
}
