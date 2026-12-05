use nsh_core::prelude::*;
pub fn bind(app: crate::SharedUi) {
    effect(move || {
        app.library.version.get();
        app.data_version.get();
        iptv_runtime::data::refresh_guide_status(&crate::wiring::runtime_owner::runtime());
    });
}
