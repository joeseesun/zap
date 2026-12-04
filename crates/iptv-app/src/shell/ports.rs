//! Live implementations of the shared shell service ports and per-store
//! runtime ports.

pub(crate) mod guide_assign;

use crate::kit::i18n::tr;
use crate::stores::ports::{BoxFuture, KeyboardPort, NoticePort, StoreNotice, TaskPort};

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
