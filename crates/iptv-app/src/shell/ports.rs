//! Live implementations of the shared shell service ports and per-store
//! runtime ports.

pub(crate) mod backup;
pub(crate) mod custom_groups;
pub(crate) mod epg_sources;
pub(crate) mod guide_assign;
pub(crate) mod guide_inspect;
pub(crate) mod guide_repair;
pub(crate) mod organization;
pub(crate) mod parental;
pub(crate) mod playlists;
pub(crate) mod recordings;
pub(crate) mod search;
pub(crate) mod vod;
pub(crate) mod wizard;

use crate::kit::i18n::tr;
use crate::stores::ports::{
    BoxFuture, ClipboardPort, KeyboardPort, NoticePort, StoreNotice, TaskPort,
};

/// Spawns tasks on the app's UI task owner.
#[derive(Clone, Copy, Default)]
pub(crate) struct LiveTaskPort;

impl TaskPort for LiveTaskPort {
    fn spawn(&self, task: BoxFuture<()>) {
        crate::wiring::tasks::spawn_in_app(task);
    }
}

/// Delivers transient notices through the shared toast overlay.
#[derive(Clone, Copy, Default)]
pub(crate) struct LiveNoticePort;

impl NoticePort for LiveNoticePort {
    fn notify(&self, notice: StoreNotice) {
        let message = match notice {
            StoreNotice::NoPlaylistOnScreen => tr("No playlist on screen"),
            StoreNotice::NoGuideDataStored => {
                tr("No guide data is stored yet: update the guide first")
            }
            StoreNotice::GuideDataChanged => tr("Guide data changed"),
            StoreNotice::GuideDataDownloading => tr("Saved; the guide is downloading to show it"),
            StoreNotice::GuideDataLater => tr("Saved; it shows after the next guide update"),
            StoreNotice::GuideDataSaveFailed => tr("The choice could not be saved"),
            StoreNotice::ParentalUnavailable => tr("Parental settings are unavailable"),
            StoreNotice::ParentalUnlockSettingsFirst => tr("Unlock parental settings first"),
            StoreNotice::ParentalBlocked => tr("Content blocked"),
            StoreNotice::ParentalUnblocked => tr("Content unblocked"),
            StoreNotice::ParentalBlockFailed => tr("Could not change parental protection"),
            StoreNotice::ParentalLocked => tr("Parental controls locked"),
            StoreNotice::RecentChannelChangesSaveFailed => {
                tr("Recent channel changes could not be saved; try again")
            }
            StoreNotice::BackupWriting => tr("Writing backup…"),
            StoreNotice::BackupSaved => tr("Backup saved"),
            StoreNotice::BackupCanceled => tr("Backup canceled"),
            StoreNotice::BackupChecking => tr("Checking backup…"),
            StoreNotice::BackupRestoreCanceled => tr("Scheduled restore canceled"),
            StoreNotice::BackupRestoreScheduled => {
                tr("Restore scheduled. Close and reopen Patina to apply it")
            }
            StoreNotice::GuideUpdated => tr("Guide updated"),
            StoreNotice::NoGuideSourceSwitchedOn => tr("No guide source is switched on"),
            StoreNotice::GuideDataDeleted => tr("Guide data deleted"),
            StoreNotice::GuideDataDeleteFailed => tr("The guide data could not be deleted"),
            StoreNotice::ImportsUnavailable => tr("This device cannot import playlists yet."),
            StoreNotice::GuideChangesSaveFailed => tr("Guide changes could not be saved"),
            StoreNotice::FinishCurrentGuideChangesFirst => {
                tr("Finish the current guide changes first")
            }
            StoreNotice::ChangeSaveFailed => {
                tr("The change could not be saved. Reopen the list and try again.")
            }
            StoreNotice::ListReloadFailed => {
                tr("The list could not be reloaded. Reopen it and try again.")
            }
            StoreNotice::ChannelBlockedByGroup => tr("This channel is blocked by a group."),
            StoreNotice::EnterGroupName => tr("Enter a group name."),
            StoreNotice::ScheduledRecordingRemoved => {
                tr("Scheduled recording was removed. Open Recordings to see what was canceled.")
            }
            StoreNotice::OnlyProgramOnNowCanRecord => tr("Only a program on now can be recorded"),
            StoreNotice::ChooseAvailableChannel => tr("Choose an available channel"),
            StoreNotice::RecordingStarted => tr("Recording started"),
            StoreNotice::RecordingActionFailed => tr("Recording action failed"),
        };
        crate::kit::toast::notify(message);
    }
}

/// Dismisses the platform keyboard / IME.
#[derive(Clone, Copy, Default)]
pub(crate) struct LiveKeyboardPort;

impl KeyboardPort for LiveKeyboardPort {
    fn dismiss_keyboard(&self) {
        crate::kit::input::dismiss_keyboard();
    }
}

/// Reads plain text from the platform clipboard.
#[derive(Clone, Copy, Default)]
pub(crate) struct LiveClipboardPort;

impl ClipboardPort for LiveClipboardPort {
    fn read_text(&self) -> BoxFuture<String> {
        Box::pin(nsh_core::prelude::clipboard_string())
    }
}
