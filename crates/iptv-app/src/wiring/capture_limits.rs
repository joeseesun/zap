//! Reactive network cost report for phone multiview admission.

use std::cell::Cell;

use iptv_presentation::capabilities::CaptureLimits;
use nsh_core::prelude::*;

thread_local! {
    static REPORTED: Cell<Option<Signal<CaptureLimits>>> = const { Cell::new(None) };
}

/// Own the reactive report in the main window's device bridge.
pub(crate) fn init() {
    REPORTED.with(|reported| reported.set(Some(signal(CaptureLimits::default()))));
}

/// The host's report of `data`: `{"metered": bool, "standbyStops": bool,
/// "backgroundHours": bool}`; a field missing keeps what was reported.
pub(crate) fn report(data: &nsh_core::JsonValue) {
    REPORTED.with(|reported| {
        let Some(reported) = reported.get() else {
            return;
        };
        let limits = parse(data, reported.get_untracked());
        if limits != reported.get_untracked() {
            reported.set(limits);
        }
    });
}

/// Partial reports update only the fields the host could read.
fn parse(data: &nsh_core::JsonValue, mut limits: CaptureLimits) -> CaptureLimits {
    if let Some(metered) = data["metered"].as_bool() {
        limits.metered = Some(metered);
    }
    limits
}

/// The limits now (reactive), with the desktop's sleep report.
pub(crate) fn now() -> CaptureLimits {
    REPORTED
        .with(Cell::get)
        .map(|s| s.get())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_report_replaces_what_it_names() {
        let json = |text: &str| -> nsh_core::JsonValue { serde_json::from_str(text).unwrap() };
        let first = parse(
            &json(r#"{"metered":true,"standbyStops":true}"#),
            CaptureLimits::default(),
        );
        assert_eq!(first.metered, Some(true));
        let limits = parse(&json(r#"{"metered":false}"#), first);
        assert_eq!(limits.metered, Some(false));
        assert_eq!(
            parse(&json(r#"{}"#), limits),
            limits,
            "missing field is kept"
        );
    }
}
