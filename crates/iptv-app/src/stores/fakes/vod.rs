//! Scriptable in-memory catalog used by VOD's store and page tests.

use std::{cell::RefCell, rc::Rc};

use iptv_core::parental::Target;
use iptv_core::playback::PlaySource;
use iptv_core::vod::{
    Card, Details, DiscoveryPage, DiscoveryQuery, Key, Kind, Playing, Progress, Query, Shelf, Sort,
};
use iptv_library::SourceId;

use crate::stores::{
    ports::BoxFuture,
    vod::{CatalogResult, VodPort},
};

#[derive(Default)]
pub(crate) struct FakeVodState {
    pub(crate) sort: Sort,
    pub(crate) cancels: usize,
    pub(crate) closed_parental: usize,
    pub(crate) fail_catalog: bool,
    pub(crate) fail_next_catalog: bool,
    pub(crate) cards: Vec<Card>,
}

#[derive(Clone)]
pub(crate) struct FakeVodPort(pub(crate) Rc<RefCell<FakeVodState>>);
impl VodPort for FakeVodPort {
    fn sort_choice(&self) -> Sort {
        self.0.borrow().sort
    }
    fn set_sort_choice(&self, sort: Sort) {
        self.0.borrow_mut().sort = sort;
    }
    fn autoplay_next_episode(&self) -> bool {
        false
    }
    fn discovery_cancel(&self) {
        self.0.borrow_mut().cancels += 1;
    }
    fn parental_content_closed(&self) {
        self.0.borrow_mut().closed_parental += 1;
    }
    fn parental_allowed(&self, _key: &Key) -> bool {
        true
    }
    fn parental_explicitly_blocked(&self, _key: &Key) -> bool {
        false
    }
    fn parental_check(&self, _key: Key) -> BoxFuture<bool> {
        Box::pin(async { true })
    }
    fn reserve_viewing(&self, _surface: usize, _source: SourceId) -> bool {
        true
    }
    fn vod_discovery_around(
        &self,
        _shelf: Shelf,
        _key: Key,
    ) -> BoxFuture<Result<DiscoveryPage, ()>> {
        Box::pin(async { Err(()) })
    }
    fn vod_discovery(&self, _query: DiscoveryQuery) -> BoxFuture<Result<DiscoveryPage, ()>> {
        Box::pin(async { Err(()) })
    }
    fn vod_catalog_through(
        &self,
        query: Query,
        _through: u32,
    ) -> BoxFuture<Result<CatalogResult, ()>> {
        self.vod_catalog(query, 0)
    }
    fn vod_catalog(&self, _query: Query, _offset: u32) -> BoxFuture<Result<CatalogResult, ()>> {
        let mut state = self.0.borrow_mut();
        let fail = state.fail_catalog || std::mem::take(&mut state.fail_next_catalog);
        let cards = state.cards.clone();
        Box::pin(async move {
            if fail {
                Err(())
            } else {
                Ok((cards, false, Vec::new(), Vec::new()))
            }
        })
    }
    fn vod_details(&self, key: Key) -> BoxFuture<Result<Details, ()>> {
        let item = self
            .0
            .borrow()
            .cards
            .iter()
            .find(|card| card.key == key)
            .cloned();
        Box::pin(async move {
            item.map(|item| Details {
                incarnation: "synthetic".into(),
                item,
                episodes: Vec::new(),
                resume_episode: None,
            })
            .ok_or(())
        })
    }
    fn vod_preview(
        &self,
        key: Key,
        _cancel: iptv_import::CancelToken,
    ) -> BoxFuture<Result<Details, ()>> {
        self.vod_details(key)
    }
    fn vod_is_incarnation(
        &self,
        _source: i64,
        _incarnation: String,
    ) -> BoxFuture<Result<bool, ()>> {
        Box::pin(async { Ok(true) })
    }
    fn vod_retry_details(&self, _key: Key, _incarnation: String) -> BoxFuture<Result<Details, ()>> {
        Box::pin(async { Err(()) })
    }
    fn vod_play(
        &self,
        _details: Details,
        _key: Key,
        _restart: bool,
    ) -> BoxFuture<Result<(Playing, PlaySource), ()>> {
        Box::pin(async { Err(()) })
    }
    fn vod_target(&self, key: &Key) -> Target {
        Target::live(key.source, key.id.as_str())
    }
    fn refresh_playlist(&self, _source: SourceId) {}
}

pub(crate) fn card(id: &str) -> Card {
    Card {
        key: Key {
            source: 1,
            kind: Kind::Movie,
            id: id.into(),
        },
        name: format!("Title {id}"),
        source_name: "Generated".into(),
        year: Some(2024),
        rating_x10: None,
        duration_secs: None,
        poster: Some("poster".into()),
        plot: Some("plot".into()),
        categories: Vec::new(),
        progress: Progress::default(),
    }
}
