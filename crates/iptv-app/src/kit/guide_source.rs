//! Shared display formatting for guide source links and titles.
//!
//! Used by both `epg_sources_view` and the Guide Assign live port so neither
//! imports a sibling feature page.

use iptv_library::GuideSource;
use iptv_library::inspection::InspectionError;
use iptv_presentation::wizard::FieldError;

use crate::kit::i18n::{tr, trf};

/// Shared validation message for URL, port, and MAC input fields.
pub(crate) fn field_error(error: FieldError) -> &'static str {
    match error {
        FieldError::Required => tr("Fill this in"),
        FieldError::ContainsWhitespace => tr("Remove the spaces"),
        FieldError::MissingScheme => tr("Start with http:// or https://"),
        FieldError::UnsupportedScheme => tr("Only http:// and https:// links work"),
        FieldError::InvalidHost => tr("Check the server name"),
        FieldError::InvalidPort => tr("The port is a number from 1 to 65535"),
        FieldError::InvalidMac => tr("A MAC address has 12 hexadecimal digits"),
    }
}

/// Shared user-facing text for guide inspection failures.
pub(crate) fn inspection_error_text(error: InspectionError) -> &'static str {
    match error {
        InspectionError::Canceled => tr("Canceled"),
        InspectionError::Deadline => tr("The request timed out"),
        InspectionError::PermissionDenied => tr("Channel is blocked"),
        InspectionError::StaleCursor | InspectionError::StaleEvidence => {
            tr("Guide evidence changed; inspect again")
        }
        InspectionError::InvalidFeed => tr("The source is not a complete XMLTV guide"),
        InspectionError::LimitExceeded | InspectionError::Busy => {
            tr("Guide inspection limit reached")
        }
        _ => tr("Guide inspection failed"),
    }
}

/// A guide link for display: the address without user info, query values
/// hidden (accounts and tokens go there).
pub(crate) fn masked_link(link: &str) -> String {
    let (scheme, rest) = link.split_once("://").unwrap_or(("", link));
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, tail) = rest.split_at(end);
    let host = authority.rsplit('@').next().unwrap_or("");
    let (path, query) = tail.split_once('?').unwrap_or((tail, ""));
    let path = path.split('#').next().unwrap_or("");
    let mut shown = if scheme.is_empty() {
        format!("{host}{path}")
    } else {
        format!("{scheme}://{host}{path}")
    };
    if !query.is_empty() {
        let query = query.split('#').next().unwrap_or("");
        let keys: Vec<String> = query
            .split('&')
            .filter(|p| !p.is_empty())
            .map(|p| match p.split_once('=') {
                Some((k, _)) => format!("{k}=•••"),
                None => "•••".to_owned(),
            })
            .collect();
        shown.push('?');
        shown.push_str(&keys.join("&"));
    }
    shown
}

/// A guide source's title: its name, else where it comes from.
pub(crate) fn title(s: &GuideSource) -> String {
    match (&s.name, s.provider_index) {
        (Some(name), _) => name.clone(),
        (None, Some(0)) => tr("The provider's guide").to_owned(),
        (None, Some(n)) => trf(
            "The provider's guide {number}",
            &[("number", (n + 1).into())],
        ),
        (None, None) => masked_link(s.url.expose()),
    }
}
