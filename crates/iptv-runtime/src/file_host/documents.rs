//! Reading a playlist file the user picked again, on the host's terms
//! (#551).
//!
//! A picked file playlist keeps two things: its private copy under
//! `playlists/` in [`crate::Ports::directory`] (what imports read and what
//! backups carry), and its *origin*, where that copy came from on this
//! device: a desktop path, or an Android document URI the app holds a
//! lasting read grant for. A refresh asks the host to copy the origin over
//! the private copy, then imports the copy as before.
//!
//! An origin belongs to the device that picked it. Backups never carry
//! one, and a restore drops any it finds: an archive must not grant access
//! to local files.

use std::path::Path;

/// Why an origin could not be copied.
#[derive(Debug)]
pub enum DocumentError {
    /// The file is gone, was moved, or the app's access to it was revoked:
    /// the user has to locate it again.
    Unavailable,
    /// Anything else (a full disk, an I/O error while copying).
    Other(std::io::Error),
}

impl std::fmt::Display for DocumentError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unavailable => f.write_str("the playlist file is unavailable"),
            Self::Other(error) => write!(f, "the playlist file could not be copied: {error}"),
        }
    }
}

impl std::error::Error for DocumentError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Unavailable => None,
            Self::Other(error) => Some(error),
        }
    }
}

/// The host's access to picked playlist files. Supplied in
/// [`crate::Ports::documents`]; without it, file playlists are saved copies
/// only.
pub trait Documents: Send + Sync {
    /// Streams the file `origin` names into `destination`, a new private
    /// file the caller then moves into place. Returns the bytes copied.
    /// Blocking: the runtime calls it on a worker.
    fn snapshot(&self, origin: &str, destination: &Path) -> Result<u64, DocumentError>;

    /// Gives back any lasting access held for `origin` (Android's
    /// persisted read grant), once no playlist uses it. Best effort.
    fn release(&self, origin: &str);

    /// Every origin the host holds lasting access to (Android's persisted
    /// read grants), so access no stored playlist uses can be given back:
    /// after a restore replaced the library, or a pick that was never
    /// saved. Blocking. Hosts that hold nothing answer none.
    fn held(&self) -> Vec<String> {
        Vec::new()
    }
}
