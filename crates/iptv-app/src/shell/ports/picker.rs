//! Runtime data needed by playback's picture picker.

use std::rc::Rc;

use iptv_runtime::Runtime;

use crate::stores::player::PicturePickerPort;

#[derive(Clone)]
pub(crate) struct LivePickerPort(pub(crate) Rc<Runtime>);

impl PicturePickerPort for LivePickerPort {
    fn channel_identity_json(&self, key: &str) -> Option<String> {
        let schedule = self.0.schedule();
        let channel = schedule.find_channel(key)?;
        let identity = self.0.search_channel_identity(&*schedule, channel)?;
        Some(
            serde_json::json!([identity.source, identity.incarnation(), identity.content])
                .to_string(),
        )
    }
}
