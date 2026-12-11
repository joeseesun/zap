//! Synthetic durable VOD fixture, kept outside the shell's store-free source tree.
use iptv_core::{
    playback::PlaySource,
    vod::{Key, Kind, Playing},
};
use iptv_providers::model::{M3uSourceConfig, Source, SourceConfig, StreamLocator, VodItem};

pub(crate) async fn playable_vod(
    runtime: &iptv_runtime::Runtime,
    title: &str,
) -> (Playing, PlaySource) {
    let source = {
        let mut store = iptv_store_sqlite::Store::open_encrypted(
            runtime.data_dir().join("iptv.sqlite"),
            &iptv_runtime::model::DatabaseKey::from_bytes([0x57; 32]),
        )
        .unwrap();
        let source = store
            .add_source(&Source {
                name: "Generated movies".into(),
                config: SourceConfig::M3u(M3uSourceConfig {
                    location: iptv_providers::SecretUrl::new("http://127.0.0.1:8089/movies.m3u"),
                    user_agent: None,
                    referrer: None,
                    origin: None,
                }),
            })
            .unwrap();
        let movie = VodItem {
            id: iptv_providers::id::ContentId::from_stored("m-1"),
            provider_id: None,
            name: title.into(),
            groups: vec![],
            poster: None,
            plot: None,
            year: None,
            rating_x10: None,
            added: None,
            duration_secs: None,
            stream: StreamLocator::Url {
                url: "http://127.0.0.1:8089/movie.mp4".into(),
                headers: vec![],
                properties: vec![],
            },
            is_series: false,
            episode_numbers: vec![],
        };
        store
            .replace_catalog(source, &[], &[], &[movie], &[])
            .unwrap();
        source
    };
    let key = Key {
        source: source.0,
        kind: Kind::Movie,
        id: "m-1".into(),
    };
    let details = runtime.vod_details(key.clone()).await.unwrap();
    let result = runtime.vod_play(details, key, false).await.unwrap();
    assert!(runtime.reserve_viewing(0, source));
    result
}
