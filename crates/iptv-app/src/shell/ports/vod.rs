//! Live runtime adapter for [`VodPort`].
//!
//! Holds only `Rc<Runtime>` — no `Ui`, no ambient calls, and no sibling
//! feature imports.

use std::rc::Rc;

use iptv_core::parental::Target;
use iptv_core::playback::PlaySource;
use iptv_core::vod::{Details, DiscoveryPage, DiscoveryQuery, Key, Playing, Query, Shelf, Sort};
use iptv_runtime::Runtime;
use iptv_runtime::model::SourceId;

use crate::stores::ports::BoxFuture;
use crate::stores::vod::{CatalogResult, VodPort};

pub(crate) struct LiveVodPort {
    runtime: Rc<Runtime>,
}

impl LiveVodPort {
    pub(crate) fn new(runtime: Rc<Runtime>) -> Self {
        Self { runtime }
    }
}

fn sort_of(choice: &str) -> Sort {
    match choice {
        "year" => Sort::Year,
        "rating" => Sort::Rating,
        "date_added" => Sort::Newest,
        _ => Sort::Name,
    }
}

fn choice_of(sort: Sort) -> &'static str {
    match sort {
        Sort::Name => "name",
        Sort::Newest => "date_added",
        Sort::Year => "year",
        Sort::Rating => "rating",
    }
}

impl VodPort for LiveVodPort {
    fn sort_choice(&self) -> Sort {
        let choice = self.runtime.settings().choice(
            iptv_settings::keys::VOD_SORT,
            &iptv_settings::Target::Global,
        );
        sort_of(choice)
    }

    fn set_sort_choice(&self, sort: Sort) {
        if let Err(error) = self.runtime.set_setting(
            iptv_settings::keys::VOD_SORT.as_str(),
            iptv_settings::Value::choice(choice_of(sort)),
        ) {
            log::warn!("iptv vod: the catalog order was not kept: {error}");
        }
    }

    fn autoplay_next_episode(&self) -> bool {
        self.runtime.settings().bool(
            iptv_settings::keys::VOD_AUTOPLAY_NEXT_EPISODE,
            &iptv_settings::Target::Global,
        )
    }

    fn discovery_cancel(&self) {
        self.runtime.vod_discovery_cancel();
    }

    fn parental_content_closed(&self) {
        self.runtime.parental_content_closed();
    }

    fn parental_allowed(&self, key: &Key) -> bool {
        self.runtime.parental_allowed(&Runtime::vod_target(key))
    }

    fn parental_explicitly_blocked(&self, key: &Key) -> bool {
        self.runtime
            .parental_explicitly_blocked(&Runtime::vod_target(key))
    }

    fn parental_check(&self, key: Key) -> BoxFuture<bool> {
        let runtime = Rc::clone(&self.runtime);
        Box::pin(async move {
            runtime
                .parental_check(&Runtime::vod_target(&key))
                .await
                .is_ok()
        })
    }

    fn reserve_viewing(&self, surface: usize, source: SourceId) -> bool {
        self.runtime.reserve_viewing(surface, source)
    }

    fn vod_discovery_around(&self, shelf: Shelf, key: Key) -> BoxFuture<Result<DiscoveryPage, ()>> {
        let runtime = Rc::clone(&self.runtime);
        Box::pin(async move {
            runtime
                .vod_discovery_around(shelf, key)
                .await
                .map_err(|_| ())
        })
    }

    fn vod_discovery(&self, query: DiscoveryQuery) -> BoxFuture<Result<DiscoveryPage, ()>> {
        let runtime = Rc::clone(&self.runtime);
        Box::pin(async move { runtime.vod_discovery(query).await.map_err(|_| ()) })
    }

    fn vod_catalog_through(
        &self,
        query: Query,
        through: u32,
    ) -> BoxFuture<Result<CatalogResult, ()>> {
        let runtime = Rc::clone(&self.runtime);
        Box::pin(async move {
            runtime
                .vod_catalog_through(query, through)
                .await
                .map_err(|_| ())
        })
    }

    fn vod_catalog(&self, query: Query, offset: u32) -> BoxFuture<Result<CatalogResult, ()>> {
        let runtime = Rc::clone(&self.runtime);
        Box::pin(async move { runtime.vod_catalog(query, offset).await.map_err(|_| ()) })
    }

    fn vod_details(&self, key: Key) -> BoxFuture<Result<Details, ()>> {
        let runtime = Rc::clone(&self.runtime);
        Box::pin(async move { runtime.vod_details(key).await.map_err(|_| ()) })
    }

    fn vod_preview(
        &self,
        key: Key,
        cancel: iptv_import::CancelToken,
    ) -> BoxFuture<Result<Details, ()>> {
        let runtime = Rc::clone(&self.runtime);
        Box::pin(async move { runtime.vod_preview(key, cancel).await.map_err(|_| ()) })
    }

    fn vod_is_incarnation(&self, source: i64, incarnation: String) -> BoxFuture<Result<bool, ()>> {
        let runtime = Rc::clone(&self.runtime);
        Box::pin(async move {
            runtime
                .vod_is_incarnation(source, incarnation)
                .await
                .map_err(|_| ())
        })
    }

    fn vod_retry_details(&self, key: Key, incarnation: String) -> BoxFuture<Result<Details, ()>> {
        let runtime = Rc::clone(&self.runtime);
        Box::pin(async move {
            runtime
                .vod_retry_details(key, incarnation)
                .await
                .map_err(|_| ())
        })
    }

    fn vod_play(
        &self,
        details: Details,
        key: Key,
        restart: bool,
    ) -> BoxFuture<Result<(Playing, PlaySource), ()>> {
        let runtime = Rc::clone(&self.runtime);
        Box::pin(async move {
            runtime
                .vod_play(details, key, restart)
                .await
                .map_err(|_| ())
        })
    }

    fn vod_target(&self, key: &Key) -> Target {
        Runtime::vod_target(key)
    }

    fn refresh_playlist(&self, source: SourceId) {
        iptv_runtime::data::refresh(&self.runtime, source);
    }
}
