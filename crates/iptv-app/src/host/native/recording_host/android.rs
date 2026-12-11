//! Live-viewing lifecycle JNI kept separate from retired recording alarms.
use jni::{
    JNIEnv,
    objects::{JClass, JString},
};

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_hantekllc_iptvrs_host_RecordingHost_suspendViewing(
    mut env: JNIEnv,
    _class: JClass,
    path: JString,
) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if let Ok(path) = env.get_string(&path) {
            iptv_runtime::recordings::host::suspend_viewing(std::path::Path::new(&String::from(
                path,
            )));
        }
    }));
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_hantekllc_iptvrs_host_RecordingHost_resumeViewing(
    mut env: JNIEnv,
    _class: JClass,
    path: JString,
) -> jni::sys::jboolean {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let Ok(path) = env.get_string(&path) else {
            return false;
        };
        iptv_runtime::recordings::host::resume_viewing(std::path::Path::new(&String::from(path)))
    }))
    .unwrap_or(false) as u8
}
