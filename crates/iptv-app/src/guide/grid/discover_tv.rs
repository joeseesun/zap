// [INPUT]: depends on `nsh_core::prelude`, `iptv_nav::Action`, `crate::host::{ChannelHealthEntry, DiscoverCatalogSnapshot, DiscoverEntry, HealthProbeSnapshot, HealthStatus}`, `Kit`, `TouchHook`, `super::channel::{monogram_color, monogram_text}`, `crate::kit::content_image`, `crate::kit::fonts::EDITORIAL_SANS`, `crate::kit::i18n::{tr, trf}`, `crate::kit::layout`, and `crate::theme`.
// [OUTPUT]: exports `screen` — 10-foot TV & tablet Discover overlay supporting full D-pad & touch browsing of all open directories (`iptv-org`, `IPRD`, `Radio Browser`), instant fullscreen playback, live health probing, and 1-click subscription import.
// [POS]: TV-mode full-screen Discover browser under `crates/iptv-app/src/guide/grid`, mounted by `guide::grid` when `layout::tv_discover_open()` is true.
// [PROTOCOL]: Update this header on change, then check ../../../../GEMINI.md

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use iptv_nav::Action;
use nsh_core::prelude::*;

use super::channel::{monogram_color, monogram_text};
use crate::host::{
    ChannelHealthEntry, DiscoverCatalogSnapshot, DiscoverEntry, HealthProbeSnapshot, HealthStatus,
};
use crate::kit::facts::{Kit, TouchHook};
use crate::kit::fonts::EDITORIAL_SANS;
use crate::kit::i18n::{tr, trf};
use crate::theme::{BRIGHT_TEXT, RADIO_GREEN, RADIUS_CARD, RADIUS_PILL, RECORDING, ZAP_GOLD};
use crate::tint;

const WHITE: u32 = 0xFFFFFF;
const SOURCES: [&str; 3] = ["iptv_org", "iprd", "radio_browser"];
const HEADER_COLS: usize = 7;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum QuickFilter {
    ForYou,
    All,
    Chinese,
    English,
    News,
    Music,
}

const FILTERS: [QuickFilter; 6] = [
    QuickFilter::ForYou,
    QuickFilter::All,
    QuickFilter::Chinese,
    QuickFilter::English,
    QuickFilter::News,
    QuickFilter::Music,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FocusZone {
    Header(usize),
    Filter(usize),
    List(usize),
}

impl FocusZone {
    fn move_up(self, source_idx: usize, filter_idx: usize) -> Self {
        match self {
            Self::Header(c) => Self::Header(c),
            Self::Filter(_) => Self::Header(source_idx.min(HEADER_COLS - 1)),
            Self::List(0) => Self::Filter(filter_idx),
            Self::List(i) => Self::List(i - 1),
        }
    }

    fn move_down(self, item_count: usize, filter_idx: usize) -> Self {
        match self {
            Self::Header(_) => Self::Filter(filter_idx),
            Self::Filter(_) => {
                if item_count > 0 {
                    Self::List(0)
                } else {
                    self
                }
            }
            Self::List(i) => {
                if item_count == 0 {
                    Self::Filter(filter_idx)
                } else {
                    Self::List((i + 1).min(item_count - 1))
                }
            }
        }
    }

    fn move_left(self, source_idx: usize) -> Self {
        match self {
            Self::Header(c) => Self::Header(c.saturating_sub(1)),
            Self::Filter(c) => Self::Filter(c.saturating_sub(1)),
            Self::List(_) => Self::Header(source_idx.min(2)),
        }
    }

    fn move_right(self, filter_count: usize) -> Self {
        match self {
            Self::Header(c) => Self::Header((c + 1).min(HEADER_COLS - 1)),
            Self::Filter(c) => Self::Filter((c + 1).min(filter_count.saturating_sub(1))),
            Self::List(i) => Self::List(i),
        }
    }

    fn page(self, delta: isize, item_count: usize) -> Self {
        match self {
            Self::List(i) if item_count > 0 => {
                let next = (i as isize + delta).clamp(0, item_count.saturating_sub(1) as isize);
                Self::List(next as usize)
            }
            other => other,
        }
    }
}

fn is_zh_ui() -> bool {
    tr("Discover") == "发现"
}

fn source_label(src: &str) -> &'static str {
    match src {
        "iprd" => tr("Public Radio"),
        "radio_browser" => tr("Top Radio"),
        _ => tr("Global TV"),
    }
}

fn filter_label(f: QuickFilter) -> &'static str {
    match f {
        QuickFilter::ForYou => tr("For You"),
        QuickFilter::All => tr("All"),
        QuickFilter::Chinese => tr("Chinese"),
        QuickFilter::English => tr("English"),
        QuickFilter::News => tr("News"),
        QuickFilter::Music => tr("Music"),
    }
}

fn matches_filter(item: &DiscoverEntry, filter: QuickFilter) -> bool {
    match filter {
        QuickFilter::ForYou | QuickFilter::All => true,
        QuickFilter::Chinese => {
            item.language == "zh" || matches!(item.country.as_str(), "CN" | "HK" | "TW" | "SG")
        }
        QuickFilter::English => {
            item.language == "en" || matches!(item.country.as_str(), "US" | "GB" | "CA" | "AU")
        }
        QuickFilter::News => {
            let hay = format!("{} {} {}", item.name, item.group, item.tags.join(" "))
                .to_ascii_lowercase();
            hay.contains("news")
                || hay.contains("新闻")
                || hay.contains("info")
                || hay.contains("资讯")
        }
        QuickFilter::Music => {
            let hay = format!("{} {} {}", item.name, item.group, item.tags.join(" "))
                .to_ascii_lowercase();
            hay.contains("music")
                || hay.contains("jazz")
                || hay.contains("classic")
                || hay.contains("pop")
                || hay.contains("rock")
                || hay.contains("音乐")
        }
    }
}

fn health_rank_key(entry: Option<&ChannelHealthEntry>) -> (u8, u32) {
    match entry {
        Some(e) if e.status == HealthStatus::Fast => (0, e.latency_ms),
        Some(e) if e.status == HealthStatus::Slow => (1, e.latency_ms),
        None => (2, u32::MAX),
        Some(_) => (3, u32::MAX),
    }
}

fn poll_catalog(
    alive: Rc<Cell<bool>>,
    source: Signal<&'static str>,
    snap: Signal<DiscoverCatalogSnapshot>,
) {
    let _t = set_timeout(Duration::from_millis(260), move || {
        if !alive.get() {
            return;
        }
        let src = source.get_untracked();
        let next = crate::host::discover_catalog_snapshot(src);
        let still_loading = next.loading;
        snap.set(next);
        if still_loading {
            poll_catalog(alive, source, snap);
        }
    });
}

fn poll_health(alive: Rc<Cell<bool>>, health: Signal<HealthProbeSnapshot>) {
    let _t = set_timeout(Duration::from_millis(320), move || {
        if !alive.get() {
            return;
        }
        let next = crate::host::health_probe_snapshot();
        let running = next.running;
        health.set(next);
        if running {
            poll_health(alive, health);
        }
    });
}

fn format_entry_subtitle(e: &DiscoverEntry) -> String {
    let mut parts = Vec::new();
    if !e.country.trim().is_empty() {
        parts.push(e.country.trim().to_owned());
    }
    if !e.group.trim().is_empty() {
        parts.push(e.group.trim().to_owned());
    } else if let Some(tag) = e.tags.first().map(|s| s.trim()).filter(|s| !s.is_empty()) {
        parts.push(tag.to_owned());
    }
    if !e.quality.trim().is_empty() {
        parts.push(e.quality.trim().to_owned());
    }
    parts.join(" · ")
}

/// Full-bleed 10-foot TV & tablet Discover overlay (`iptv-org`, `IPRD`, `Radio Browser`).
pub(super) fn screen(
    on_play: impl Fn() + Copy + 'static,
    on_sync_import: impl Fn() + Copy + 'static,
    kit: Kit,
    touch: TouchHook,
) -> impl IntoElement {
    let light_mode = computed(crate::kit::layout::light_mode);
    let pal = move || kit.with_theme(|t| t.desktop_palette(light_mode.get()));

    let source = signal::<&'static str>("iptv_org");
    let filter = signal(QuickFilter::ForYou);
    let playable_only = signal(false);
    let snap = signal(crate::host::discover_catalog_snapshot("iptv_org"));
    let health = signal(crate::host::health_probe_snapshot());
    let sub_tick = signal(0u64);
    let focus = signal(FocusZone::Header(0));
    let rows_ref = element_ref();

    let alive = Rc::new(Cell::new(true));
    let alive_cleanup = Rc::clone(&alive);
    cleanup(move || {
        alive_cleanup.set(false);
        crate::kit::layout::register_tv_discover_keys(None);
    });

    crate::host::load_discover_catalog("iptv_org", false);
    snap.set(crate::host::discover_catalog_snapshot("iptv_org"));
    if snap.with_untracked(|s| s.loading) {
        poll_catalog(Rc::clone(&alive), source, snap);
    }
    if health.with_untracked(|h| h.running) {
        poll_health(Rc::clone(&alive), health);
    }

    effect(move || {
        let _ = sub_tick.get();
        let src = source.get_untracked();
        snap.set(crate::host::discover_catalog_snapshot(src));
    });

    let filtered = computed(move || {
        let f = filter.get();
        let only_playable = playable_only.get();
        let h_snap = health.get();
        let items: Vec<DiscoverEntry> = snap.with(|s| {
            s.items
                .iter()
                .filter(|item| matches_filter(item, f))
                .filter(|item| {
                    if !only_playable {
                        return true;
                    }
                    !h_snap
                        .lookup(&item.stream_url)
                        .is_some_and(|e| e.status == HealthStatus::Dead)
                })
                .cloned()
                .collect()
        });
        let mut ranked = if f == QuickFilter::ForYou {
            let pref = if is_zh_ui() { "zh" } else { "en" };
            crate::host::rank_discover_for_you(items, pref)
        } else {
            items
        };
        if !h_snap.running && (!h_snap.entries.is_empty() || !h_snap.community_by_hash.is_empty()) {
            ranked.sort_by_key(|it| health_rank_key(h_snap.lookup(&it.stream_url)));
        }
        ranked
    });

    let scope_counts = computed(move || {
        let h = health.get();
        let mut ok = 0usize;
        let mut dead = 0usize;
        filtered.with(|items| {
            for item in items {
                if let Some(e) = h.lookup(&item.stream_url) {
                    if e.status == HealthStatus::Dead {
                        dead += 1;
                    } else {
                        ok += 1;
                    }
                }
            }
        });
        (ok, dead)
    });

    // Keep list focus clamped when filters/source change.
    effect(move || {
        let len = filtered.with(Vec::len);
        if let FocusZone::List(i) = focus.get_untracked() {
            if len == 0 {
                focus.set(FocusZone::Header(0));
            } else if i >= len {
                focus.set(FocusZone::List(len - 1));
            }
        }
    });

    let play_entry = move |entry: DiscoverEntry| {
        crate::host::stage_discover_preview(entry);
        on_play();
    };

    let toggle_sub = move |entry: DiscoverEntry| {
        let name = entry.name.clone();
        let was_sub = snap.with_untracked(|s| s.subscribed_urls.contains(&entry.stream_url));
        crate::host::toggle_discover_subscribe(entry);
        sub_tick.set(sub_tick.get_untracked().wrapping_add(1));
        if was_sub {
            crate::kit::toast::notify(&format!("{} · {name}", tr("Subscribe")));
        } else {
            crate::kit::toast::notify(&format!("✓ {} · {name}", tr("Subscribed")));
        }
    };

    let alive_src = Rc::clone(&alive);
    let switch_source = move |src: &'static str| {
        source.set(src);
        crate::host::load_discover_catalog(src, false);
        snap.set(crate::host::discover_catalog_snapshot(src));
        if snap.with_untracked(|s| s.loading) {
            poll_catalog(Rc::clone(&alive_src), source, snap);
        }
    };

    let alive_refresh = Rc::clone(&alive);
    let refresh_source = move || {
        let src = source.get_untracked();
        crate::host::load_discover_catalog(src, true);
        snap.set(crate::host::discover_catalog_snapshot(src));
        poll_catalog(Rc::clone(&alive_refresh), source, snap);
    };

    let alive_probe = Rc::clone(&alive);
    let toggle_probe = move || {
        if health.with_untracked(|h| h.running) {
            crate::host::cancel_health_probe();
            health.set(crate::host::health_probe_snapshot());
        } else {
            let urls: Vec<String> =
                filtered.with_untracked(|v| v.iter().map(|e| e.stream_url.clone()).collect());
            crate::host::start_health_probe(urls);
            health.set(crate::host::health_probe_snapshot());
            poll_health(Rc::clone(&alive_probe), health);
        }
    };

    let trigger_import = move || {
        let sub_count = snap.with_untracked(|s| s.subscribed_count);
        if sub_count == 0 {
            let batch: Vec<DiscoverEntry> =
                filtered.with_untracked(|v| v.iter().take(30).cloned().collect());
            if !batch.is_empty() {
                crate::host::subscribe_discover_batch(batch);
                sub_tick.set(sub_tick.get_untracked().wrapping_add(1));
            }
        }
        if crate::host::stage_discover_subscriptions_for_import() {
            crate::kit::layout::set_tv_discover_open(false);
            on_sync_import();
        }
    };

    // Register D-pad remote key handler while TV Discover is mounted.
    let key_switch = switch_source.clone();
    let key_refresh = refresh_source.clone();
    let key_probe = toggle_probe.clone();
    let key_handler: Rc<dyn Fn(Action) -> bool> = Rc::new(move |action: Action| {
        let item_count = filtered.with_untracked(Vec::len);
        let src_idx = SOURCES
            .iter()
            .position(|&s| s == source.get_untracked())
            .unwrap_or(0);
        let filter_idx = FILTERS
            .iter()
            .position(|&f| f == filter.get_untracked())
            .unwrap_or(0);
        let has_dead = scope_counts.with_untracked(|(_, d)| *d > 0);
        let filter_count = FILTERS.len() + usize::from(has_dead);
        let current = focus.get_untracked();

        match action {
            Action::MoveUp => {
                let next = current.move_up(src_idx, filter_idx);
                focus.set(next);
                if let FocusZone::List(row) = next {
                    rows_ref.scroll_to_index(row as u32, percentage(0.38), px(0.0), false);
                }
                true
            }
            Action::MoveDown => {
                let next = current.move_down(item_count, filter_idx);
                focus.set(next);
                if let FocusZone::List(row) = next {
                    rows_ref.scroll_to_index(row as u32, percentage(0.38), px(0.0), false);
                }
                true
            }
            Action::MoveLeft => {
                focus.set(current.move_left(src_idx));
                true
            }
            Action::MoveRight => {
                match current {
                    FocusZone::List(row) => {
                        if let Some(entry) =
                            filtered.with_untracked(|items| items.get(row).cloned())
                        {
                            toggle_sub(entry);
                        }
                    }
                    other => focus.set(other.move_right(filter_count)),
                }
                true
            }
            Action::PageUp => {
                let next = current.page(-8, item_count);
                focus.set(next);
                if let FocusZone::List(row) = next {
                    rows_ref.scroll_to_index(row as u32, percentage(0.38), px(0.0), false);
                }
                true
            }
            Action::PageDown => {
                let next = current.page(8, item_count);
                focus.set(next);
                if let FocusZone::List(row) = next {
                    rows_ref.scroll_to_index(row as u32, percentage(0.38), px(0.0), false);
                }
                true
            }
            Action::ShowMenu | Action::ToggleFavorite => {
                if let FocusZone::List(row) = current
                    && let Some(entry) = filtered.with_untracked(|items| items.get(row).cloned())
                {
                    toggle_sub(entry);
                }
                true
            }
            Action::Select => {
                match current {
                    FocusZone::Header(0) => key_switch("iptv_org"),
                    FocusZone::Header(1) => key_switch("iprd"),
                    FocusZone::Header(2) => key_switch("radio_browser"),
                    FocusZone::Header(3) => key_probe(),
                    FocusZone::Header(4) => trigger_import(),
                    FocusZone::Header(5) => key_refresh(),
                    FocusZone::Header(6) => crate::kit::layout::set_tv_discover_open(false),
                    FocusZone::Header(_) => {}
                    FocusZone::Filter(idx) if idx < FILTERS.len() => {
                        filter.set(FILTERS[idx]);
                    }
                    FocusZone::Filter(_) => {
                        playable_only.set(!playable_only.get_untracked());
                    }
                    FocusZone::List(row) => {
                        if let Some(entry) =
                            filtered.with_untracked(|items| items.get(row).cloned())
                        {
                            play_entry(entry);
                        }
                    }
                }
                true
            }
            _ => false,
        }
    });
    crate::kit::layout::register_tv_discover_keys(Some(key_handler));

    let make_header_btn = move |col: usize,
                                active: Box<dyn Fn() -> bool>,
                                title: Box<dyn Fn() -> String>,
                                on_activate: Rc<dyn Fn()>| {
        let focused = move || focus.get() == FocusZone::Header(col);
        let active = Rc::new(active);
        let active_bg = Rc::clone(&active);
        let active_fg = Rc::clone(&active);
        let title = Rc::new(title);
        let title_lbl = Rc::clone(&title);
        view()
            .role(AccessibilityRole::Button)
            .accessible(true)
            .label(move || title_lbl())
            .cursor(Cursor::Pointer)
            .px(px(14.0))
            .py(px(8.0))
            .rounded(px(RADIUS_PILL))
            .bg(move || {
                let p = pal();
                if focused() {
                    rgb(p.focused_bg)
                } else if active_bg() {
                    tint(p.accent_cyan, 0x2A)
                } else {
                    tint(p.resting_rgb, p.resting_alpha)
                }
            })
            .hover(|s| s.bg(tint(WHITE, 0x18)))
            .on_press(move || {
                touch.notify();
                focus.set(FocusZone::Header(col));
                on_activate();
            })
            .child(
                text(move || title())
                    .number_of_lines(1)
                    .font_family(EDITORIAL_SANS)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(13.5))
                    .text_color(move || {
                        let p = pal();
                        if focused() {
                            rgb(p.focused_text)
                        } else if active_fg() {
                            rgb(p.accent_cyan)
                        } else {
                            rgb(p.text_primary)
                        }
                    }),
            )
    };

    let make_filter_btn = move |col: usize, target: QuickFilter| {
        let focused = move || focus.get() == FocusZone::Filter(col);
        let active = move || filter.get() == target;
        view()
            .role(AccessibilityRole::Button)
            .accessible(true)
            .label(move || filter_label(target).to_owned())
            .cursor(Cursor::Pointer)
            .px(px(13.0))
            .py(px(6.5))
            .rounded(px(RADIUS_PILL))
            .bg(move || {
                let p = pal();
                if focused() {
                    rgb(p.focused_bg)
                } else if active() {
                    tint(p.accent_cyan, 0x26)
                } else {
                    tint(p.resting_rgb, p.resting_alpha)
                }
            })
            .hover(|s| s.bg(tint(WHITE, 0x18)))
            .on_press(move || {
                touch.notify();
                focus.set(FocusZone::Filter(col));
                filter.set(target);
            })
            .child(
                text(move || filter_label(target))
                    .number_of_lines(1)
                    .font_family(EDITORIAL_SANS)
                    .font_weight(FontWeight::MEDIUM)
                    .text_size(px(12.5))
                    .text_color(move || {
                        let p = pal();
                        if focused() {
                            rgb(p.focused_text)
                        } else if active() {
                            rgb(p.accent_cyan)
                        } else {
                            rgb(p.text_secondary)
                        }
                    }),
            )
    };

    let switch_tv = switch_source.clone();
    let switch_iprd = switch_source.clone();
    let switch_rb = switch_source;

    view()
        .test_id("tv-discover-screen")
        .flex_1()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .pt_safe_area()
        .pb_safe_area()
        .px(px(36.0))
        .py(px(22.0))
        .gap(px(12.0))
        .bg(move || rgb(pal().window))
        // Row 0: Title + Source switcher + Actions
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(10.0))
                .child(
                    text(move || tr("Discover"))
                        .font_family(EDITORIAL_SANS)
                        .font_weight(FontWeight::BOLD)
                        .text_size(px(22.0))
                        .text_color(move || rgb(pal().text_primary)),
                )
                .child(
                    text(move || {
                        let count = filtered.with(Vec::len);
                        if snap.with(|s| s.loading) {
                            tr("Fetching…").to_owned()
                        } else {
                            count.to_string()
                        }
                    })
                    .font_family(EDITORIAL_SANS)
                    .font_weight(FontWeight::MEDIUM)
                    .text_size(px(13.0))
                    .text_color(move || rgb(pal().text_secondary)),
                )
                .child(view().w(px(6.0)))
                .child(make_header_btn(
                    0,
                    Box::new(move || source.get() == "iptv_org"),
                    Box::new(|| source_label("iptv_org").to_owned()),
                    Rc::new(move || switch_tv("iptv_org")),
                ))
                .child(make_header_btn(
                    1,
                    Box::new(move || source.get() == "iprd"),
                    Box::new(|| source_label("iprd").to_owned()),
                    Rc::new(move || switch_iprd("iprd")),
                ))
                .child(make_header_btn(
                    2,
                    Box::new(move || source.get() == "radio_browser"),
                    Box::new(|| source_label("radio_browser").to_owned()),
                    Rc::new(move || switch_rb("radio_browser")),
                ))
                .child(view().flex_1())
                .child(make_header_btn(
                    3,
                    Box::new(move || health.with(|h| h.running)),
                    Box::new(move || {
                        health.with(|h| {
                            if h.running {
                                format!("{} {}/{}", tr("Check live"), h.done, h.total)
                            } else {
                                tr("Check live").to_owned()
                            }
                        })
                    }),
                    Rc::new(toggle_probe),
                ))
                .child(make_header_btn(
                    4,
                    Box::new(move || snap.with(|s| s.subscribed_count > 0)),
                    Box::new(move || {
                        let n = snap.with(|s| s.subscribed_count);
                        if n > 0 {
                            trf("Import subscribed ({count})", &[("count", (&n.to_string()).into())])
                        } else {
                            format!("+ {}", tr("Import subscribed"))
                        }
                    }),
                    Rc::new(trigger_import),
                ))
                .child(make_header_btn(
                    5,
                    Box::new(|| false),
                    Box::new(|| tr("Refresh").to_owned()),
                    Rc::new(refresh_source),
                ))
                .child(make_header_btn(
                    6,
                    Box::new(|| false),
                    Box::new(|| tr("Back").to_owned()),
                    Rc::new(|| crate::kit::layout::set_tv_discover_open(false)),
                )),
        )
        // Row 1: Filter chips + live health summary
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(8.0))
                .child(make_filter_btn(0, QuickFilter::ForYou))
                .child(make_filter_btn(1, QuickFilter::All))
                .child(make_filter_btn(2, QuickFilter::Chinese))
                .child(make_filter_btn(3, QuickFilter::English))
                .child(make_filter_btn(4, QuickFilter::News))
                .child(make_filter_btn(5, QuickFilter::Music))
                .child(when(
                    move || scope_counts.with(|(_, dead)| *dead > 0),
                    move || {
                        let focused = move || focus.get() == FocusZone::Filter(6);
                        let active = move || playable_only.get();
                        view()
                            .role(AccessibilityRole::Button)
                            .accessible(true)
                            .label(move || tr("Playable only").to_owned())
                            .cursor(Cursor::Pointer)
                            .px(px(13.0))
                            .py(px(6.5))
                            .rounded(px(RADIUS_PILL))
                            .bg(move || {
                                let p = pal();
                                if focused() {
                                    rgb(p.focused_bg)
                                } else if active() {
                                    tint(p.accent_green, 0x26)
                                } else {
                                    tint(p.resting_rgb, p.resting_alpha)
                                }
                            })
                            .hover(|s| s.bg(tint(RADIO_GREEN, 0x20)))
                            .on_press(move || {
                                touch.notify();
                                focus.set(FocusZone::Filter(6));
                                playable_only.set(!playable_only.get_untracked());
                            })
                            .child(
                                text(move || tr("Playable only"))
                                    .font_family(EDITORIAL_SANS)
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_size(px(12.5))
                                    .text_color(move || {
                                        let p = pal();
                                        if focused() {
                                            rgb(p.focused_text)
                                        } else if active() {
                                            rgb(p.accent_green)
                                        } else {
                                            rgb(p.text_secondary)
                                        }
                                    }),
                            )
                    },
                ))
                .child(view().flex_1())
                .child(when(
                    move || scope_counts.with(|(ok, dead)| *ok + *dead > 0),
                    move || {
                        view()
                            .flex_row()
                            .items_center()
                            .gap(px(10.0))
                            .child(
                                text(move || format!("● {}", scope_counts.with(|(ok, _)| *ok)))
                                    .font_family(EDITORIAL_SANS)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_size(px(12.0))
                                    .text_color(rgb(RADIO_GREEN)),
                            )
                            .child(
                                text(move || format!("● {}", scope_counts.with(|(_, dead)| *dead)))
                                    .font_family(EDITORIAL_SANS)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_size(px(12.0))
                                    .text_color(rgb(RECORDING)),
                            )
                    },
                )),
        )
        // Error banner (if any)
        .child(when(
            move || snap.with(|s| s.error.is_some()),
            move || {
                view()
                    .px(px(14.0))
                    .py(px(10.0))
                    .rounded(px(RADIUS_CARD))
                    .bg(tint(RECORDING, 0x1E))
                    .child(
                        text(move || snap.with(|s| s.error.clone().unwrap_or_default()))
                            .font_family(EDITORIAL_SANS)
                            .text_size(px(12.5))
                            .text_color(rgb(RECORDING)),
                    )
            },
        ))
        // Row 2: Virtualized 10-foot channel list
        .child(
            list(
                move || filtered.with(Vec::len),
                move |at| {
                    let item = move || filtered.with(|v| v.get(at.index()).cloned());
                    let is_focused = move || focus.get() == FocusZone::List(at.index());
                    let is_sub = move || {
                        item().is_some_and(|e| snap.with(|s| s.subscribed_urls.contains(&e.stream_url)))
                    };
                    let has_logo = move || {
                        item().is_some_and(|e| {
                            !e.logo_url.is_empty() && crate::kit::content_image::is_loaded(&e.logo_url)
                        })
                    };
                    let logo_url = move || {
                        item()
                            .map(|e| e.logo_url)
                            .filter(|u| !u.is_empty())
                            .unwrap_or_else(super::channel::no_logo)
                    };
                    let probe_entry = move || -> Option<ChannelHealthEntry> {
                        let entry = item()?;
                        health.with(|snap| snap.lookup(&entry.stream_url).cloned())
                    };
                    let is_dead = move || {
                        probe_entry().is_some_and(|e| e.status == HealthStatus::Dead)
                    };
                    view()
                        .my(px(2.5))
                        .px(px(16.0))
                        .py(px(11.0))
                        .rounded(px(11.0))
                        .opacity(move || if is_dead() && !is_focused() { 0.45_f32 } else { 1.0 })
                        .bg(move || {
                            let p = pal();
                            if is_focused() {
                                rgb(p.focused_bg)
                            } else {
                                rgb(p.card)
                            }
                        })
                        .flex_row()
                        .items_center()
                        .gap(px(14.0))
                        .hover(|s| s.bg(tint(WHITE, 0x16)))
                        // Main playback hit target
                        .child(
                            view()
                                .role(AccessibilityRole::Button)
                                .accessible(true)
                                .label(move || item().map(|e| e.name).unwrap_or_default())
                                .cursor(Cursor::Pointer)
                                .flex_1()
                                .min_w(px(0.0))
                                .flex_row()
                                .items_center()
                                .gap(px(14.0))
                                .on_press(move || {
                                    touch.notify();
                                    focus.set(FocusZone::List(at.index()));
                                    if let Some(entry) = item() {
                                        play_entry(entry);
                                    }
                                })
                                .child(
                                    view()
                                        .w(px(42.0))
                                        .h(px(42.0))
                                        .rounded(px(9.0))
                                        .flex_shrink_0()
                                        .bg(move || {
                                            let name = item().map(|e| e.name).unwrap_or_default();
                                            tint(monogram_color(&name), 0x38)
                                        })
                                        .items_center()
                                        .justify_center()
                                        .child(when(
                                            move || !has_logo(),
                                            move || {
                                                text(move || {
                                                    let name =
                                                        item().map(|e| e.name).unwrap_or_default();
                                                    monogram_text(&name)
                                                })
                                                .font_family(EDITORIAL_SANS)
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_size(px(13.0))
                                                .text_color(rgb(BRIGHT_TEXT))
                                            },
                                        ))
                                        .child(when(
                                            move || item().is_some_and(|e| !e.logo_url.is_empty()),
                                            move || {
                                                image(crate::kit::content_image::source(logo_url))
                                                    .absolute()
                                                    .w(px(32.0))
                                                    .h(px(32.0))
                                                    .object_fit(ResizeMode::Contain)
                                            },
                                        )),
                                )
                                .child(
                                    view()
                                        .flex_1()
                                        .min_w(px(0.0))
                                        .gap(px(3.0))
                                        .child(
                                            text(move || {
                                                item().map(|e| e.name).unwrap_or_default()
                                            })
                                            .number_of_lines(1)
                                            .text_overflow(nsh_core::EllipsizeMode::Tail)
                                            .font_family(EDITORIAL_SANS)
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_size(px(16.0))
                                            .text_color(move || {
                                                let p = pal();
                                                rgb(if is_focused() {
                                                    p.focused_text
                                                } else {
                                                    p.text_primary
                                                })
                                            }),
                                        )
                                        .child(
                                            text(move || {
                                                item()
                                                    .map(|e| format_entry_subtitle(&e))
                                                    .unwrap_or_default()
                                            })
                                            .number_of_lines(1)
                                            .text_overflow(nsh_core::EllipsizeMode::Tail)
                                            .font_family(EDITORIAL_SANS)
                                            .text_size(px(12.5))
                                            .text_color(move || {
                                                let p = pal();
                                                if is_focused() {
                                                    tint(p.focused_text, 0xB8)
                                                } else {
                                                    rgb(p.text_secondary)
                                                }
                                            }),
                                        ),
                                ),
                        )
                        // Latency badge (when probed)
                        .child(when(
                            move || {
                                probe_entry().is_some_and(|e| {
                                    matches!(e.status, HealthStatus::Fast | HealthStatus::Slow)
                                })
                            },
                            move || {
                                text(move || {
                                    let ms = probe_entry().map_or(0, |e| e.latency_ms);
                                    if ms >= 1000 {
                                        format!("{:.1}s", ms as f32 / 1000.0)
                                    } else {
                                        format!("{ms}ms")
                                    }
                                })
                                .font_family(EDITORIAL_SANS)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(12.0))
                                .text_color(move || match probe_entry().map(|e| e.status) {
                                    Some(HealthStatus::Fast) => rgb(RADIO_GREEN),
                                    _ => rgb(ZAP_GOLD),
                                })
                            },
                        ))
                        // Subscribe toggle pill
                        .child(
                            view()
                                .role(AccessibilityRole::Button)
                                .accessible(true)
                                .label(move || {
                                    if is_sub() {
                                        tr("Subscribed").to_owned()
                                    } else {
                                        tr("Subscribe").to_owned()
                                    }
                                })
                                .cursor(Cursor::Pointer)
                                .px(px(12.0))
                                .py(px(6.0))
                                .rounded(px(RADIUS_PILL))
                                .bg(move || {
                                    let p = pal();
                                    if is_sub() {
                                        tint(p.accent_green, 0x26)
                                    } else if is_focused() {
                                        tint(p.focused_text, 0x1A)
                                    } else {
                                        tint(p.resting_rgb, p.resting_alpha)
                                    }
                                })
                                .on_press(move || {
                                    touch.notify();
                                    focus.set(FocusZone::List(at.index()));
                                    if let Some(entry) = item() {
                                        toggle_sub(entry);
                                    }
                                })
                                .child(
                                    text(move || {
                                        if is_sub() {
                                            format!("✓ {}", tr("Subscribed"))
                                        } else {
                                            format!("+ {}", tr("Subscribe"))
                                        }
                                    })
                                    .font_family(EDITORIAL_SANS)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_size(px(12.0))
                                    .text_color(move || {
                                        let p = pal();
                                        if is_sub() {
                                            rgb(p.accent_green)
                                        } else if is_focused() {
                                            rgb(p.focused_text)
                                        } else {
                                            rgb(p.text_secondary)
                                        }
                                    }),
                                ),
                        )
                },
            )
            .estimated_item_size(px(68.0))
            .element_ref(&rows_ref)
            .flex_1()
            .min_h(px(0.0)),
        )
        // Remote control footer legend
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .pt(px(4.0))
                .child(
                    text(move || {
                        format!("{}  ·  {}  ·  {}", tr("Play"), tr("Subscribe"), tr("Back"))
                    })
                    .font_family(EDITORIAL_SANS)
                    .text_size(px(12.0))
                    .text_color(move || rgb(pal().text_secondary)),
                ),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tv_discover_dpad_navigates_header_filter_and_list_cleanly() {
        let mut z = FocusZone::Header(0);
        z = z.move_right(6);
        assert_eq!(z, FocusZone::Header(1));
        z = z.move_down(25, 0);
        assert_eq!(z, FocusZone::Filter(0));
        z = z.move_right(6);
        assert_eq!(z, FocusZone::Filter(1));
        z = z.move_down(25, 1);
        assert_eq!(z, FocusZone::List(0));
        z = z.move_down(25, 1);
        assert_eq!(z, FocusZone::List(1));
        z = z.page(8, 25);
        assert_eq!(z, FocusZone::List(9));
        z = z.move_left(1);
        assert_eq!(z, FocusZone::Header(1));
    }

    #[test]
    fn tv_discover_dpad_handles_empty_list_without_panicking() {
        let z = FocusZone::Filter(2).move_down(0, 2);
        assert_eq!(z, FocusZone::Filter(2));
        let z = FocusZone::List(0).move_up(0, 2);
        assert_eq!(z, FocusZone::Filter(2));
        let z = FocusZone::Filter(2).move_up(1, 2);
        assert_eq!(z, FocusZone::Header(1));
    }
}
