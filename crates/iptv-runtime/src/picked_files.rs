//! Picked playlist files, copied again from where they were picked (#551).
//!
//! A file playlist's `location` is its private, sealed copy under
//! `playlists/` (what imports read and backups carry). When the host can
//! reach the file again ([`crate::Ports::documents`]), the playlist also
//! keeps its `origin`, and a refresh copies the origin over the private
//! copy before importing it.

use crate::file_host::documents::DocumentError;
use crate::store_service::Services;
use std::path::{Path, PathBuf};

/// Makes a new private copy of `origin` (named after `name`) and answers
/// its path: the playlist's `location`.
pub(crate) async fn keep_origin(
    services: &Services,
    origin: &str,
    name: &str,
) -> Result<String, DocumentError> {
    let path = new_document_path(services, name)?;
    let dir = path
        .parent()
        .ok_or_else(|| other("invalid private document path"))?
        .to_owned();
    services
        .call(move |_| crate::private_files::create_document_dir(&dir))
        .await
        .map_err(|_| other("private document directory cannot be created"))?;
    copy_over(services, origin, &path).await?;
    Ok(path.to_string_lossy().into_owned())
}

/// Copies `origin` over the private copy at `location`, sealed and
/// replaced atomically: what was there stays when the copy fails.
pub(crate) async fn refresh_copy(
    services: &Services,
    location: &str,
    origin: &str,
) -> Result<(), DocumentError> {
    let path = iptv_providers::content_url::local_path(location)
        .ok()
        .flatten()
        .filter(|path| path.starts_with(services.directory().join("playlists")))
        .ok_or_else(|| other("the playlist's copy is not a private document"))?;
    copy_over(services, origin, &path).await
}

async fn copy_over(services: &Services, origin: &str, path: &Path) -> Result<(), DocumentError> {
    let documents = services
        .ports()
        .documents
        .clone()
        .ok_or(DocumentError::Unavailable)?;
    // The host writes plain bytes beside the copy, under the sealing
    // prefix: a crash leaves nothing the next open does not clean up.
    let plain = path.with_file_name(format!(
        ".iptv-sealing-origin-{}",
        path.file_name().unwrap_or_default().to_string_lossy()
    ));
    let origin = origin.to_owned();
    let into = plain.clone();
    services
        .spawn_blocking(move || documents.snapshot(&origin, &into))
        .await
        .map_err(|_| other("the copy stopped"))??;
    let target = path.to_owned();
    let sealed = services
        .call(move |store| crate::private_files::seal_plain_file(store, &plain, &target))
        .await;
    sealed.map_err(|_| other("the copy could not be saved"))
}

/// `playlists/<random>/<name>` in the private directory, not yet created.
pub(crate) fn new_document_path(services: &Services, name: &str) -> Result<PathBuf, DocumentError> {
    let name = crate::imports::kept_file_name(name);
    let mut random = [0u8; 8];
    (services.ports().entropy)(&mut random).map_err(DocumentError::Other)?;
    Ok(services
        .directory()
        .join("playlists")
        .join(format!("{:016x}", u64::from_le_bytes(random)))
        .join(name))
}

fn other(message: &'static str) -> DocumentError {
    DocumentError::Other(std::io::Error::other(message))
}

/// The origin of a file playlist's config, if it has one.
pub(crate) fn origin_of(config: &iptv_providers::model::SourceConfig) -> Option<String> {
    match config {
        iptv_providers::model::SourceConfig::M3u(config) => {
            config.origin.as_ref().map(|o| o.expose().to_owned())
        }
        _ => None,
    }
}

/// Gives back the host's lasting access (Android's persisted read grants)
/// to each of `origins` that no stored playlist uses any more: after a
/// delete, a file changed or one that did not import. Best effort, in the
/// background.
pub(crate) fn release_unused(
    owner: &std::rc::Rc<crate::Runtime>,
    origins: impl IntoIterator<Item = Option<String>>,
) {
    let mut origins: Vec<String> = origins.into_iter().flatten().collect();
    origins.dedup();
    let services = owner.services();
    let Some(documents) = services.ports().documents.clone() else {
        return;
    };
    if origins.is_empty() {
        return;
    }
    owner.spawn(async move {
        let Some(used) = stored_origins(&services).await else {
            return;
        };
        origins.retain(|origin| !used.contains(origin));
        release(&services, documents, origins).await;
    });
}

/// Gives back the host's lasting access to every origin no stored playlist
/// uses (#561): a restore replaces the library without its origins, and a
/// pick can be left unsaved. Once per library start, in the background.
pub(crate) fn release_stale(owner: &std::rc::Rc<crate::Runtime>) {
    let services = owner.services();
    let Some(documents) = services.ports().documents.clone() else {
        return;
    };
    owner.spawn(async move {
        let held = {
            let documents = documents.clone();
            services.spawn_blocking(move || documents.held()).await
        };
        let Ok(mut held) = held else {
            return;
        };
        if held.is_empty() {
            return;
        }
        let Some(used) = stored_origins(&services).await else {
            return;
        };
        held.retain(|origin| !used.contains(origin));
        if !held.is_empty() {
            log::info!(
                "iptv playlist files: releasing {} unused file grants",
                held.len()
            );
        }
        release(&services, documents, held).await;
    });
}

/// The origins of the stored playlists; `None` when the store cannot say.
async fn stored_origins(services: &Services) -> Option<Vec<String>> {
    services
        .call(|store| {
            let mut used = Vec::new();
            for summary in store.sources()? {
                if let Some(origin) = store
                    .source(summary.id)?
                    .and_then(|stored| origin_of(&stored.source.config))
                {
                    used.push(origin);
                }
            }
            Ok(used)
        })
        .await
        .ok()
}

async fn release(
    services: &Services,
    documents: std::sync::Arc<dyn crate::file_host::documents::Documents>,
    origins: Vec<String>,
) {
    if origins.is_empty() {
        return;
    }
    let _ = services
        .spawn_blocking(move || {
            for origin in origins {
                documents.release(&origin);
            }
        })
        .await;
}
