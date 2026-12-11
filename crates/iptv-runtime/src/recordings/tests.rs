use super::*;
use iptv_providers::{
    SecretUrl,
    model::{M3uSourceConfig, Source},
};
#[derive(Clone)]
pub(super) struct Request {
    pub source: i64,
    pub channel: String,
}

#[test]
fn an_idle_unknown_playlist_does_not_lower_a_known_accounts_allowance() {
    let mut data = Data::default();
    data.accounts.insert(
        1,
        Account::Xtream("https://example.test".into(), "generated".into()),
    );
    data.provider_limits.insert(1, 2);
    data.limits.insert(1, 2);
    data.accounts.insert(2, Account::Unknown);
    data.limits.insert(2, 1);
    data.viewers.insert(0, data.lease(1));
    assert!(
        data.capacity(1, None),
        "an idle M3U playlist is not a one-stream cap on Xtream"
    );
    data.viewers.insert(1, data.lease(1));
    assert!(
        !data.capacity(1, None),
        "the known two-stream allowance still applies"
    );
    data.viewers.remove(&1);
    data.viewers.insert(1, data.lease(2));
    assert!(
        !data.capacity(1, Some(0)),
        "an active unknown-account stream still shares the conservative budget"
    );
}

#[test]
fn registered_unknown_inputs_keep_their_limit_without_a_viewer() {
    for closing in [false, true] {
        let mut data = Data::default();
        data.accounts.insert(
            1,
            Account::Xtream("https://example.test".into(), "generated".into()),
        );
        data.provider_limits.insert(1, 2);
        data.limits.insert(1, 2);
        data.accounts.insert(2, Account::Unknown);
        data.limits.insert(2, 1);
        let mut lease = data.lease(2);
        lease.pending = Some(7);
        data.inputs.insert(7, shared::Registered { lease, closing });
        assert!(
            !data.capacity(1, None),
            "a pending or closing input still owns its upstream slot"
        );
        data.inputs.clear();
        assert!(
            data.capacity(1, None),
            "capacity returns after acknowledged retirement"
        );
    }
}

#[test]
fn an_idle_known_account_does_not_lower_an_unknown_playlists_configured_limit() {
    let mut data = Data::default();
    data.accounts.insert(
        1,
        Account::Xtream("https://example.test".into(), "generated".into()),
    );
    data.provider_limits.insert(1, 1);
    data.limits.insert(1, 1);
    data.accounts.insert(2, Account::Unknown);
    data.limits.insert(2, 2);
    data.viewers.insert(0, data.lease(2));
    assert!(
        data.capacity(2, None),
        "an idle known account does not prove an alias for M3U"
    );
    data.viewers.insert(1, data.lease(1));
    assert!(
        !data.capacity(2, Some(0)),
        "an occupied known account still shares the conservative budget"
    );
}

#[test]
fn a_reported_connection_allowance_is_not_masked_by_the_default() {
    let mut settings = iptv_settings::Settings::new();
    // Automatic: the provider's allowance, else two streams (#482).
    assert_eq!(connection_limit(&settings, Some(3)), 3);
    assert_eq!(connection_limit(&settings, None), 2);
    assert_eq!(connection_limit(&settings, Some(0)), 2);
    assert_eq!(connection_limit(&settings, Some(1)), 1);
    // A number in Settings applies to every playlist.
    settings
        .set("playlists.max_connections", iptv_settings::Value::Int(1))
        .unwrap();
    assert_eq!(connection_limit(&settings, Some(3)), 1);
    assert_eq!(connection_limit(&settings, None), 1);
    // A manual value cannot override the provider's lower hard limit.
    let mut data = Data::default();
    data.accounts.insert(1, Account::Unknown);
    data.provider_limits.insert(1, 1);
    data.limits.insert(1, 3);
    data.viewers.insert(0, data.lease(1));
    assert!(!data.capacity(1, None));
}

pub(super) fn owner(directory: &Path) -> Runtime {
    let owner = Runtime::new(crate::Ports::new(directory.to_owned(), |_| {
        Ok(iptv_store_sqlite::DatabaseKey::from_bytes([17; 32]))
    }));
    owner.start_services();
    one_stream(&owner);
    owner
}

/// These scenarios count connections against one stream at once, the
/// default before #482 (Automatic gives an unreported provider two). A
/// scenario that wrote its own settings keeps them.
pub(super) fn one_stream(owner: &Runtime) {
    streams_at_once(owner, 1, false);
}

/// Streams at once left Automatic, so a provider's reported allowance
/// applies (#482).
pub(super) fn automatic_streams(owner: &Runtime) {
    streams_at_once(owner, 0, true);
}

fn streams_at_once(owner: &Runtime, value: i64, replace: bool) {
    let path = owner.services().directory().join("settings.json");
    if replace || !path.exists() {
        let mut settings = iptv_settings::Settings::new();
        settings
            .set(
                "playlists.max_connections",
                iptv_settings::Value::Int(value),
            )
            .unwrap();
        std::fs::create_dir_all(owner.services().directory()).unwrap();
        std::fs::write(&path, settings.to_json_string()).unwrap();
    }
    crate::settings::load(owner);
}
pub(super) async fn seed(owner: &Runtime, url: &str) -> Request {
    let url = url.to_owned();
    owner
        .services()
        .call(move |store| {
            let source = store.add_source(&Source {
                name: "Synthetic live source".into(),
                config: SourceConfig::M3u(M3uSourceConfig {
                    location: SecretUrl::new("https://example.test/generated.m3u"),
                    user_agent: None,
                    referrer: None,
                    origin: None,
                }),
            })?;
            let parsed = iptv_providers::m3u::parse_m3u(&format!(
                "#EXTM3U\n#EXTINF:-1 tvg-id=\"generated\",Generated channel\n{url}\n"
            ));
            let channels = parsed.channels.items;
            store.replace_catalog(source, &parsed.groups, &channels, &[], &[])?;
            Ok(Request {
                source: source.0,
                channel: channels[0].id.as_str().into(),
            })
        })
        .await
        .unwrap()
}

#[test]
fn cast_claim_replaces_main_viewer_and_counts_until_release() {
    let owner = Runtime::new(crate::Ports::for_tests());
    let source = SourceId(9);
    assert!(owner.reserve_viewing(0, source));
    let claim = owner
        .reserve_cast_viewing(source)
        .expect("replace the local viewer");
    owner.release_viewing(0);
    assert!(!owner.reserve_viewing(0, source));
    assert!(owner.reserve_cast_viewing(source).is_none());
    drop(claim);
    assert!(owner.reserve_viewing(0, source));
}
