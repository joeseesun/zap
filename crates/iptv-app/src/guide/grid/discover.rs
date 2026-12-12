// [INPUT]: depends on `nsh_core::prelude`, `nsh_base::input`, `crate::host::{ChannelHealthEntry, DiscoverCatalogSnapshot, DiscoverEntry, HealthProbeSnapshot, HealthStatus}`, `Kit`, `TouchHook`, `super::cards::search_icon_svg`, `super::channel::{monogram_color, monogram_text, no_logo}`, `super::radio_stage::{RadioStageModel, render_stage}`, `crate::kit::content_image`, `crate::kit::fonts::EDITORIAL_SANS`, `crate::kit::i18n::{tr, trf}`, and `crate::theme`.
// [OUTPUT]: exports `DiscoverSession`, `DiscoverStageHooks`, `column`, and `stage` — refined borderless 3-column Discover workspace with unified audio radio stage (shared with Zap Radio) and live video stage with prev/next stepping, For You taste ranking, icon-only batch health probing, official logos, normalized tags, and quiet icon-only subscriptions.
// [POS]: desktop Discover browse column & unified live preview stage under `crates/iptv-app/src/guide/grid`.
// [PROTOCOL]: Update this header on change, then check ../../../../GEMINI.md

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use nsh_base::input;
use nsh_core::prelude::*;

use super::cards::search_icon_svg;
use super::channel::{monogram_color, monogram_text, no_logo};
use super::radio_stage::{RadioStageModel, render_stage};
use crate::host::{
    ChannelHealthEntry, DiscoverCatalogSnapshot, DiscoverEntry, HealthProbeSnapshot, HealthStatus,
};
use crate::kit::facts::{Kit, TouchHook};
use crate::kit::fonts::EDITORIAL_SANS;
use crate::kit::i18n::{tr, trf};
use crate::theme::{
    BRIGHT_TEXT, RADIO_GREEN, RADIUS_CARD, RADIUS_PILL, RECORDING, ZAP_CYAN, ZAP_GOLD,
};
use crate::tint;

const WHITE: u32 = 0xFFFFFF;

#[derive(Clone, Copy, PartialEq, Eq)]
enum QuickFilter {
    ForYou,
    All,
    Chinese,
    English,
    News,
    Music,
}

fn refresh_icon_svg(light: bool) -> nsh_core::element::ImageSrc {
    let s = if light { "#5E5852" } else { "#C5C0C9" };
    let m = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="{s}" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M21 12a9 9 0 0 0-9-9 9.75 9.75 0 0 0-6.74 2.74L3 8"/><path d="M3 3v5h5"/><path d="M3 12a9 9 0 0 0 9 9 9.75 9.75 0 0 0 6.74-2.74L21 16"/><path d="M16 16h5v5"/></svg>"##
    );
    nsh_core::element::ImageSrc::svg_markup(&m)
}

fn activity_icon_svg(active: bool, light: bool) -> nsh_core::element::ImageSrc {
    if active {
        let s = if light { "#D44D00" } else { "#FF832B" };
        let m = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="{s}" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="6" y="6" width="12" height="12" rx="2" fill="{s}"/></svg>"##
        );
        nsh_core::element::ImageSrc::svg_markup(&m)
    } else {
        let s = if light { "#5E5852" } else { "#C5C0C9" };
        let m = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="{s}" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="22 12 18 12 15 21 9 3 6 12 2 12"/></svg>"##
        );
        nsh_core::element::ImageSrc::svg_markup(&m)
    }
}

fn check_circle_icon_svg(active: bool, light: bool) -> nsh_core::element::ImageSrc {
    let s = if active {
        if light { "#15803D" } else { "#22C55E" }
    } else if light {
        "#5E5852"
    } else {
        "#9C97A1"
    };
    let m = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="{s}" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="9"/><path d="m9 12 2 2 4-4"/></svg>"##
    );
    nsh_core::element::ImageSrc::svg_markup(&m)
}

fn sub_icon_svg(subscribed: bool, light: bool) -> nsh_core::element::ImageSrc {
    if subscribed {
        let s = if light { "#15803D" } else { "#22C55E" };
        let m = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="{s}" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><polyline points="20 6 9 17 4 12"/></svg>"##
        );
        nsh_core::element::ImageSrc::svg_markup(&m)
    } else {
        let s = if light { "#5E5852" } else { "#C5C0C9" };
        let m = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="{s}" stroke-width="2.1" stroke-linecap="round"><line x1="12" y1="6" x2="12" y2="18"/><line x1="6" y1="12" x2="18" y2="12"/></svg>"##
        );
        nsh_core::element::ImageSrc::svg_markup(&m)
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

fn matches_filter(item: &DiscoverEntry, filter: QuickFilter, query: &str) -> bool {
    let q = query.trim().to_ascii_lowercase();
    if !q.is_empty() {
        let hay = format!(
            "{} {} {} {} {} {}",
            item.name,
            item.country,
            item.language,
            item.group,
            item.tags.join(" "),
            item.quality
        )
        .to_ascii_lowercase();
        if !hay.contains(&q) {
            return false;
        }
    }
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

fn is_zh_ui() -> bool {
    tr("Discover") == "发现"
}

/// Shared reactive state connecting the Discover browse column and live playback stage.
#[derive(Clone, Copy)]
pub(super) struct DiscoverSession {
    pub(super) source: Signal<&'static str>,
    pub(super) previewing: Signal<Option<DiscoverEntry>>,
    pub(super) visible_items: Signal<Vec<DiscoverEntry>>,
    pub(super) sub_tick: Signal<u64>,
}

impl DiscoverSession {
    pub(super) fn new() -> Self {
        let active = crate::host::active_discover_preview();
        let initial_source = if active.as_ref().is_some_and(|e| e.is_radio) {
            "iprd"
        } else {
            "iptv_org"
        };
        Self {
            source: signal(initial_source),
            previewing: signal(active),
            visible_items: signal(Vec::new()),
            sub_tick: signal(0u64),
        }
    }
}

fn step_discover_entry_in(
    items: &[DiscoverEntry],
    current_url: Option<&str>,
    prefer_radio: Option<bool>,
    delta: isize,
) -> Option<DiscoverEntry> {
    if items.is_empty() {
        return None;
    }
    let filtered_pool: Vec<&DiscoverEntry> = match prefer_radio {
        Some(want_radio) => items
            .iter()
            .filter(|entry| entry.is_radio == want_radio)
            .collect(),
        None => Vec::new(),
    };
    let pool: Vec<&DiscoverEntry> = if filtered_pool.is_empty() {
        items.iter().collect()
    } else {
        filtered_pool
    };
    let len = pool.len();
    let next_idx = match current_url.and_then(|url| pool.iter().position(|e| e.stream_url == url)) {
        Some(cur_idx) => (cur_idx as isize + delta).rem_euclid(len as isize) as usize,
        None if delta < 0 => len - 1,
        None => 0,
    };
    Some(pool[next_idx].clone())
}

/// Middle column of the 3-column desktop Discover workspace: For You recommendation,
/// borderless icon health probing with non-jarring post-probe sorting, real station artwork,
/// normalized tags, and quiet icon-only subscriptions.
pub(super) fn column(
    on_play: impl Fn() + Copy + 'static,
    kit: Kit,
    touch: TouchHook,
    session: DiscoverSession,
    light_mode: Signal<bool>,
) -> impl IntoElement {
    let pal = move || kit.with_theme(|t| t.desktop_palette(light_mode.get()));
    let source = session.source;
    let previewing = session.previewing;
    let sub_tick = session.sub_tick;
    let query = signal(String::new());
    let editing = signal(false);
    let filter = signal(QuickFilter::ForYou);
    let playable_only = signal(false);
    let scroll_y = signal(0.0_f32);
    let sort_applied = signal(0u64);
    let sort_pending_banner = signal(false);
    let initial_src = source.get_untracked();
    let snap = signal(crate::host::discover_catalog_snapshot(initial_src));
    let health = signal(crate::host::health_probe_snapshot());

    let alive = Rc::new(Cell::new(true));
    let cleanup_alive = Rc::clone(&alive);
    cleanup(move || cleanup_alive.set(false));

    fn poll_catalog(
        alive: Rc<Cell<bool>>,
        source: Signal<&'static str>,
        snap: Signal<DiscoverCatalogSnapshot>,
    ) {
        let _task = set_timeout(Duration::from_millis(240), move || {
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

    fn poll_health(
        alive: Rc<Cell<bool>>,
        health: Signal<HealthProbeSnapshot>,
        scroll_y: Signal<f32>,
        sort_applied: Signal<u64>,
        sort_pending_banner: Signal<bool>,
    ) {
        let _task = set_timeout(Duration::from_millis(260), move || {
            if !alive.get() {
                return;
            }
            let was_running = health.with_untracked(|h| h.running);
            let next = crate::host::health_probe_snapshot();
            let still_running = next.running;
            health.set(next);
            if was_running && !still_running {
                if scroll_y.get_untracked() <= 16.0 {
                    sort_applied.set(sort_applied.get_untracked().wrapping_add(1));
                    sort_pending_banner.set(false);
                } else {
                    sort_pending_banner.set(true);
                }
            }
            if still_running {
                poll_health(alive, health, scroll_y, sort_applied, sort_pending_banner);
            }
        });
    }

    crate::host::refresh_community_health();
    crate::host::load_discover_catalog(initial_src, false);
    snap.set(crate::host::discover_catalog_snapshot(initial_src));
    if snap.with_untracked(|s| s.loading) {
        poll_catalog(Rc::clone(&alive), source, snap);
    }
    if health.with_untracked(|h| h.running) {
        poll_health(
            Rc::clone(&alive),
            health,
            scroll_y,
            sort_applied,
            sort_pending_banner,
        );
    }

    effect(move || {
        let _ = sub_tick.get();
        let src = source.get_untracked();
        snap.set(crate::host::discover_catalog_snapshot(src));
    });

    let filtered = computed(move || {
        let f = filter.get();
        let q = query.get();
        let only_playable = playable_only.get();
        let _sort_v = sort_applied.get();
        let h_snap = health.with_untracked(Clone::clone);
        let items: Vec<DiscoverEntry> = snap.with(|s| {
            s.items
                .iter()
                .filter(|item| matches_filter(item, f, &q))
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
        let mut ranked = if f == QuickFilter::ForYou && q.trim().is_empty() {
            let pref = if is_zh_ui() { "zh" } else { "en" };
            crate::host::rank_discover_for_you(items, pref)
        } else {
            items
        };
        // Non-jarring post-probe stable sort (never jumps mid-probe!)
        if !h_snap.running && (!h_snap.entries.is_empty() || !h_snap.community_by_hash.is_empty()) {
            ranked.sort_by_key(|it| health_rank_key(h_snap.lookup(&it.stream_url)));
        }
        ranked
    });

    effect(move || {
        session.visible_items.set(filtered.get());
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

    let alive_refresh = Rc::clone(&alive);
    let alive_probe = Rc::clone(&alive);

    let source_tab = move |src: &'static str, label: fn() -> &'static str| {
        let alive_tab = Rc::clone(&alive);
        let active = move || source.get() == src;
        view()
            .role(AccessibilityRole::Tab)
            .accessible(true)
            .label(move || label().to_owned())
            .cursor(Cursor::Pointer)
            .flex_1()
            .py(px(5.5))
            .rounded(px(7.0))
            .bg(move || {
                let p = pal();
                if active() {
                    if p.light {
                        rgb(p.card)
                    } else {
                        tint(WHITE, 0x16)
                    }
                } else {
                    rgba(0)
                }
            })
            .items_center()
            .justify_center()
            .hover(|s| s.bg(tint(WHITE, 0x0E)))
            .on_press(move || {
                touch.notify();
                source.set(src);
                sort_pending_banner.set(false);
                crate::host::load_discover_catalog(src, false);
                snap.set(crate::host::discover_catalog_snapshot(src));
                if snap.with_untracked(|s| s.loading) {
                    poll_catalog(Rc::clone(&alive_tab), source, snap);
                }
            })
            .child(
                text(label)
                    .number_of_lines(1)
                    .font_family(EDITORIAL_SANS)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(11.5))
                    .text_color(move || {
                        let p = pal();
                        if active() {
                            rgb(p.text_primary)
                        } else {
                            rgb(p.text_secondary)
                        }
                    }),
            )
    };

    let filter_chip = move |target: QuickFilter, label: fn() -> &'static str| {
        let active = move || filter.get() == target;
        view()
            .role(AccessibilityRole::Button)
            .accessible(true)
            .label(move || label().to_owned())
            .cursor(Cursor::Pointer)
            .px(px(8.5))
            .py(px(4.0))
            .rounded(px(RADIUS_PILL))
            .bg(move || {
                let p = pal();
                if active() {
                    rgb(p.focused_bg)
                } else {
                    tint(p.resting_rgb, p.resting_alpha)
                }
            })
            .hover(|s| s.bg(tint(WHITE, 0x16)))
            .on_press(move || {
                touch.notify();
                filter.set(target);
            })
            .child(
                text(label)
                    .font_family(EDITORIAL_SANS)
                    .font_weight(FontWeight::MEDIUM)
                    .text_size(px(10.5))
                    .text_color(move || {
                        let p = pal();
                        rgb(if active() {
                            p.focused_text
                        } else {
                            p.text_secondary
                        })
                    }),
            )
    };

    view()
        .test_id("desktop-discover-page")
        .w(move || px(crate::kit::layout::desktop_columns(crate::kit::viewport::size().width.0).1))
        .flex_shrink_0()
        .min_h(px(0.0))
        .bg(move || rgb(pal().panel))
        .child(
            view()
                .px(px(14.0))
                .pt(px(if crate::host::MACOS && !cfg!(feature = "test-support") {
                    18.0
                } else {
                    14.0
                }))
                .pb(px(10.0))
                .gap(px(8.0))
                // Header: Discover title + count + progress + borderless Activity / Playable / Refresh icons
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(5.0))
                        .window_drag(true)
                        .child(
                            text(move || tr("Discover"))
                                .font_family(EDITORIAL_SANS)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(px(16.0))
                                .text_color(move || rgb(pal().text_primary)),
                        )
                        .child(
                            text(move || filtered.with(Vec::len).to_string())
                                .font_family(EDITORIAL_SANS)
                                .font_weight(FontWeight::MEDIUM)
                                .text_size(px(11.0))
                                .text_color(move || rgb(pal().text_secondary)),
                        )
                        .child(view().flex_1())
                        .child(when(
                            move || health.with(|h| h.running),
                            move || {
                                view()
                                    .h(px(28.0))
                                    .px(px(7.0))
                                    .rounded(px(7.0))
                                    .bg(move || tint(pal().accent_cyan, 0x1A))
                                    .items_center()
                                    .justify_center()
                                    .child(
                                        text(move || {
                                            health.with(|h| format!("{}/{}", h.done, h.total))
                                        })
                                        .font_family(EDITORIAL_SANS)
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_size(px(10.5))
                                        .text_color(move || rgb(pal().accent_cyan)),
                                    )
                            },
                        ))
                        .child(when(
                            move || {
                                !health.with(|h| h.running)
                                    && scope_counts.with(|(ok, dead)| ok + dead > 0)
                            },
                            move || {
                                view()
                                    .h(px(28.0))
                                    .px(px(7.0))
                                    .rounded(px(7.0))
                                    .bg(move || {
                                        let p = pal();
                                        tint(p.resting_rgb, p.resting_alpha)
                                    })
                                    .flex_row()
                                    .items_center()
                                    .gap(px(7.0))
                                    .child(
                                        view()
                                            .flex_row()
                                            .items_center()
                                            .gap(px(4.0))
                                            .child(
                                                view()
                                                    .w(px(6.0))
                                                    .h(px(6.0))
                                                    .rounded(px(3.0))
                                                    .bg(rgb(RADIO_GREEN)),
                                            )
                                            .child(
                                                text(move || {
                                                    scope_counts.with(|(ok, _)| ok.to_string())
                                                })
                                                .font_family(EDITORIAL_SANS)
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_size(px(10.5))
                                                .text_color(rgb(RADIO_GREEN)),
                                            ),
                                    )
                                    .child(when(
                                        move || scope_counts.with(|(_, dead)| *dead > 0),
                                        move || {
                                            view()
                                                .flex_row()
                                                .items_center()
                                                .gap(px(4.0))
                                                .child(
                                                    view()
                                                        .w(px(6.0))
                                                        .h(px(6.0))
                                                        .rounded(px(3.0))
                                                        .bg(rgb(RECORDING)),
                                                )
                                                .child(
                                                    text(move || {
                                                        scope_counts
                                                            .with(|(_, dead)| dead.to_string())
                                                    })
                                                    .font_family(EDITORIAL_SANS)
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_size(px(10.5))
                                                    .text_color(rgb(RECORDING)),
                                                )
                                        },
                                    ))
                            },
                        ))
                        // Icon-only Playable filter toggle (borderless)
                        .child(when(
                            move || scope_counts.with(|(_, dead)| *dead > 0),
                            move || {
                                let active = move || playable_only.get();
                                view()
                                    .test_id("discover-health-playable-filter")
                                    .window_drag(false)
                                    .role(AccessibilityRole::Button)
                                    .accessible(true)
                                    .label(move || tr("Playable only").to_owned())
                                    .cursor(Cursor::Pointer)
                                    .w(px(28.0))
                                    .h(px(28.0))
                                    .rounded(px(7.0))
                                    .bg(move || {
                                        let p = pal();
                                        if active() {
                                            tint(p.accent_green, 0x24)
                                        } else {
                                            tint(p.resting_rgb, p.resting_alpha)
                                        }
                                    })
                                    .items_center()
                                    .justify_center()
                                    .hover(|s| s.bg(tint(RADIO_GREEN, 0x20)))
                                    .on_press(move || {
                                        touch.notify();
                                        playable_only.set(!playable_only.get_untracked());
                                    })
                                    .child(
                                        image(move || {
                                            check_circle_icon_svg(active(), light_mode.get())
                                        })
                                        .w(px(14.0))
                                        .h(px(14.0)),
                                    )
                            },
                        ))
                        // Icon-only Batch Health Probe button (replaces "Subscribe top 20")
                        .child(
                            view()
                                .test_id("discover-health-probe-btn")
                                .window_drag(false)
                                .role(AccessibilityRole::Button)
                                .accessible(true)
                                .label(move || tr("Check live").to_owned())
                                .cursor(Cursor::Pointer)
                                .w(px(28.0))
                                .h(px(28.0))
                                .rounded(px(7.0))
                                .bg(move || {
                                    let p = pal();
                                    if health.with(|h| h.running) {
                                        tint(p.accent_cyan, 0x28)
                                    } else {
                                        tint(p.resting_rgb, p.resting_alpha)
                                    }
                                })
                                .items_center()
                                .justify_center()
                                .hover(|s| s.bg(tint(ZAP_CYAN, 0x22)))
                                .on_press(move || {
                                    touch.notify();
                                    if health.with_untracked(|h| h.running) {
                                        crate::host::cancel_health_probe();
                                        health.set(crate::host::health_probe_snapshot());
                                    } else {
                                        let urls: Vec<String> = filtered.with_untracked(|v| {
                                            v.iter().map(|e| e.stream_url.clone()).collect()
                                        });
                                        crate::host::start_health_probe(urls);
                                        health.set(crate::host::health_probe_snapshot());
                                        poll_health(
                                            Rc::clone(&alive_probe),
                                            health,
                                            scroll_y,
                                            sort_applied,
                                            sort_pending_banner,
                                        );
                                    }
                                })
                                .child(
                                    image(move || {
                                        activity_icon_svg(
                                            health.with(|h| h.running),
                                            light_mode.get(),
                                        )
                                    })
                                    .w(px(14.0))
                                    .h(px(14.0)),
                                ),
                        )
                        // Borderless Refresh icon
                        .child(
                            view()
                                .window_drag(false)
                                .role(AccessibilityRole::Button)
                                .accessible(true)
                                .label(move || tr("Refresh").to_owned())
                                .cursor(Cursor::Pointer)
                                .w(px(28.0))
                                .h(px(28.0))
                                .rounded(px(7.0))
                                .bg(move || {
                                    let p = pal();
                                    tint(p.resting_rgb, p.resting_alpha)
                                })
                                .items_center()
                                .justify_center()
                                .hover(|s| s.bg(tint(WHITE, 0x16)))
                                .on_press(move || {
                                    touch.notify();
                                    let src = source.get_untracked();
                                    crate::host::load_discover_catalog(src, true);
                                    snap.set(crate::host::discover_catalog_snapshot(src));
                                    poll_catalog(Rc::clone(&alive_refresh), source, snap);
                                })
                                .child(
                                    image(move || refresh_icon_svg(light_mode.get()))
                                        .w(px(13.0))
                                        .h(px(13.0)),
                                ),
                        ),
                )
                // Borderless segmented source switcher
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(2.0))
                        .p(px(2.5))
                        .rounded(px(9.0))
                        .bg(move || rgb(pal().input_bg))
                        .child(source_tab("iptv_org", || tr("Global TV")))
                        .child(source_tab("iprd", || tr("Public Radio")))
                        .child(source_tab("radio_browser", || tr("Top Radio"))),
                )
                // Borderless inset search input (focus ring appears only while typing)
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .px(px(10.0))
                        .h(px(33.0))
                        .rounded(px(9.0))
                        .border(px(1.0))
                        .border_color(move || {
                            let p = pal();
                            if editing.get() {
                                tint(p.accent_cyan, 0xB8)
                            } else {
                                rgba(0)
                            }
                        })
                        .bg(move || rgb(pal().input_bg))
                        .child(image(search_icon_svg).w(px(13.5)).h(px(13.5)))
                        .child(
                            input()
                                .test_id("discover-search-field")
                                .flex_1()
                                .min_w(px(0.0))
                                .h_full()
                                .font_family(EDITORIAL_SANS)
                                .text_size(px(12.5))
                                .text_color(move || rgb(pal().text_primary))
                                .label(move || tr("Search global channels or stations").to_owned())
                                .placeholder(move || {
                                    tr("Search global channels or stations").to_owned()
                                })
                                .value(move || query.get())
                                .auto_capitalize(AutoCapitalize::None)
                                .auto_correct(false)
                                .on_focus(move || editing.set(true))
                                .on_blur(move || editing.set(false))
                                .on_change(move |v: &str| query.set(v.to_owned())),
                        )
                        .child(when(
                            move || !query.with(String::is_empty),
                            move || {
                                view()
                                    .role(AccessibilityRole::Button)
                                    .accessible(true)
                                    .label(move || tr("Clear").to_owned())
                                    .cursor(Cursor::Pointer)
                                    .px(px(6.0))
                                    .py(px(2.0))
                                    .on_press(move || {
                                        touch.notify();
                                        query.set(String::new());
                                    })
                                    .child(
                                        text("×")
                                            .text_size(px(14.0))
                                            .text_color(move || rgb(pal().text_secondary)),
                                    )
                            },
                        )),
                )
                // Single crisp non-wrapping row of 6 high-signal chips (zero horizontal scroll!)
                .child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .gap(px(4.5))
                        .child(filter_chip(QuickFilter::ForYou, || tr("For You")))
                        .child(filter_chip(QuickFilter::All, || tr("All")))
                        .child(filter_chip(QuickFilter::Chinese, || tr("Chinese")))
                        .child(filter_chip(QuickFilter::English, || tr("English")))
                        .child(filter_chip(QuickFilter::News, || tr("News")))
                        .child(filter_chip(QuickFilter::Music, || tr("Music"))),
                ),
        )
        // Brand Zap signal-pulse SVG loader
        .child(when(
            move || snap.with(|s| s.loading),
            move || {
                view()
                    .py(px(28.0))
                    .items_center()
                    .justify_center()
                    .child(crate::kit::ui_kit::zap_loader(
                        || tr("Fetching…").to_owned(),
                        move || light_mode.get(),
                    ))
            },
        ))
        .child(when(
            move || snap.with(|s| s.error.is_some() && !s.loading),
            move || {
                view()
                    .px(px(14.0))
                    .py(px(8.0))
                    .child(
                        text(move || snap.with(|s| s.error.clone().unwrap_or_default()))
                            .font_family(EDITORIAL_SANS)
                            .text_size(px(11.5))
                            .text_color(rgb(RECORDING)),
                    )
            },
        ))
        // Virtualized list: real official logos, normalized tags, health badge, and quiet 28x28 icon subscribe
        .child(
            list(
                move || filtered.with(Vec::len),
                move |at| {
                    let item = move || filtered.with(|v| v.get(at.index()).cloned());
                    let is_playing = move || {
                        let url = item().map(|e| e.stream_url);
                        previewing
                            .with(|p| p.as_ref().map(|e| &e.stream_url) == url.as_ref())
                            && url.is_some()
                    };
                    let is_sub = move || {
                        item().is_some_and(|e| {
                            snap.with(|s| s.subscribed_urls.contains(&e.stream_url))
                        })
                    };
                    let has_logo = move || {
                        item().is_some_and(|e| !e.logo_url.is_empty())
                    };
                    let logo_url = move || {
                        item()
                            .map(|e| e.logo_url)
                            .filter(|u| !u.is_empty())
                            .unwrap_or_else(super::channel::no_logo)
                    };
                    let probe_entry = move || -> Option<ChannelHealthEntry> {
                        let entry = item()?;
                        let h = health.with(|snap| snap.lookup(&entry.stream_url).cloned())?;
                        if is_playing() && h.status == HealthStatus::Dead {
                            return None;
                        }
                        Some(h)
                    };
                    let is_dead = move || {
                        probe_entry().is_some_and(|e| e.status == HealthStatus::Dead)
                    };
                    view()
                        .mx(px(8.0))
                        .my(px(1.5))
                        .px(px(8.0))
                        .py(px(7.0))
                        .rounded(px(9.0))
                        .opacity(move || if is_dead() && !is_playing() { 0.44_f32 } else { 1.0 })
                        .bg(move || {
                            let p = pal();
                            if is_playing() {
                                tint(p.accent_cyan, if p.light { 0x1A } else { 0x20 })
                            } else {
                                rgba(0)
                            }
                        })
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .hover(|s| s.bg(tint(0x888888, 0x16)))
                        // Left clickable playback zone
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
                                .gap(px(9.0))
                                .on_press(move || {
                                    touch.notify();
                                    if let Some(entry) = item() {
                                        previewing.set(Some(entry.clone()));
                                        crate::host::stage_discover_preview(entry);
                                        on_play();
                                    }
                                })
                                .child(
                                    view()
                                        .w(px(34.0))
                                        .h(px(34.0))
                                        .rounded(px(8.0))
                                        .flex_shrink_0()
                                        .bg(move || {
                                            let name = item().map(|e| e.name).unwrap_or_default();
                                            tint(
                                                monogram_color(&name),
                                                if light_mode.get() { 0x3A } else { 0x32 },
                                            )
                                        })
                                        .items_center()
                                        .justify_center()
                                        .child(
                                            text(move || {
                                                let name =
                                                    item().map(|e| e.name).unwrap_or_default();
                                                monogram_text(&name)
                                            })
                                            .font_family(EDITORIAL_SANS)
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_size(px(11.0))
                                            .text_color(rgb(BRIGHT_TEXT)),
                                        )
                                        .child(when(has_logo, move || {
                                            image(crate::kit::content_image::source(logo_url))
                                                .absolute()
                                                .w(px(26.0))
                                                .h(px(26.0))
                                                .object_fit(ResizeMode::Contain)
                                        })),
                                )
                                .child(
                                    view()
                                        .flex_1()
                                        .min_w(px(0.0))
                                        .gap(px(2.0))
                                        .child(
                                            text(move || item().map(|e| e.name).unwrap_or_default())
                                                .number_of_lines(1)
                                                .text_overflow(nsh_core::EllipsizeMode::Tail)
                                                .font_family(EDITORIAL_SANS)
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_size(px(12.5))
                                                .text_color(move || {
                                                    let p = pal();
                                                    if is_playing() {
                                                        rgb(p.accent_cyan)
                                                    } else {
                                                        rgb(p.text_primary)
                                                    }
                                                }),
                                        )
                                        .child(
                                            text(move || {
                                                if is_playing() {
                                                    return format!("● {}", tr("Previewing"));
                                                }
                                                item()
                                                    .map(|e| {
                                                        iptv_runtime::radio::discover::format_discover_subtitle(
                                                            &e.country,
                                                            &e.group,
                                                            &e.tags,
                                                            (!e.quality.is_empty()).then_some(e.quality.as_str()),
                                                            is_zh_ui(),
                                                        )
                                                    })
                                                    .unwrap_or_default()
                                            })
                                            .number_of_lines(1)
                                            .text_overflow(nsh_core::EllipsizeMode::Tail)
                                            .font_family(EDITORIAL_SANS)
                                            .text_size(px(10.5))
                                            .text_color(move || {
                                                let p = pal();
                                                if is_playing() {
                                                    rgb(p.accent_green)
                                                } else {
                                                    rgb(p.text_secondary)
                                                }
                                            }),
                                        ),
                                ),
                        )
                        // Compact health latency badge (when probed or in community snapshot)
                        .child(when(
                            move || probe_entry().is_some(),
                            move || {
                                view()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(3.5))
                                    .px(px(5.0))
                                    .py(px(1.5))
                                    .rounded(px(4.0))
                                    .bg(move || match probe_entry().map(|e| e.status) {
                                        Some(HealthStatus::Fast) => tint(RADIO_GREEN, 0x1C),
                                        Some(HealthStatus::Slow) => tint(ZAP_GOLD, 0x1C),
                                        _ => tint(RECORDING, 0x1C),
                                    })
                                    .child(
                                        view()
                                            .w(px(5.5))
                                            .h(px(5.5))
                                            .rounded(px(3.0))
                                            .bg(move || match probe_entry().map(|e| e.status) {
                                                Some(HealthStatus::Fast) => rgb(RADIO_GREEN),
                                                Some(HealthStatus::Slow) => rgb(ZAP_GOLD),
                                                _ => rgb(RECORDING),
                                            }),
                                    )
                                    .child(when(
                                        move || {
                                            probe_entry().is_some_and(|e| {
                                                e.status != HealthStatus::Dead && e.latency_ms > 0
                                            })
                                        },
                                        move || {
                                            text(move || match probe_entry() {
                                                Some(e) if e.status == HealthStatus::Fast => {
                                                    format!("{}ms", e.latency_ms)
                                                }
                                                Some(e) if e.status == HealthStatus::Slow => {
                                                    format!("{:.1}s", e.latency_ms as f32 / 1000.0)
                                                }
                                                _ => String::new(),
                                            })
                                            .font_family(EDITORIAL_SANS)
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_size(px(9.5))
                                            .text_color(move || match probe_entry().map(|e| e.status) {
                                                Some(HealthStatus::Fast) => rgb(RADIO_GREEN),
                                                _ => rgb(ZAP_GOLD),
                                            })
                                        },
                                    ))
                            },
                        ))
                        // Quiet fixed-slot 28x28 icon-only Subscribe toggle (zero border, zero hover jitter!)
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
                                .flex_shrink_0()
                                .w(px(28.0))
                                .h(px(28.0))
                                .rounded(px(14.0))
                                .items_center()
                                .justify_center()
                                .opacity(move || if is_sub() { 1.0_f32 } else { 0.56_f32 })
                                .bg(move || {
                                    let p = pal();
                                    if is_sub() {
                                        tint(p.accent_green, 0x22)
                                    } else {
                                        rgba(0)
                                    }
                                })
                                .hover(|s| s.opacity(1.0).bg(tint(WHITE, 0x14)))
                                .on_press(move || {
                                    touch.notify();
                                    if let Some(entry) = item() {
                                        crate::host::toggle_discover_subscribe(entry);
                                        sub_tick.set(sub_tick.get_untracked().wrapping_add(1));
                                    }
                                })
                                .child(
                                    image(move || sub_icon_svg(is_sub(), light_mode.get()))
                                        .w(px(13.5))
                                        .h(px(13.5)),
                                ),
                        )
                },
            )
            .estimated_item_size(px(52.0))
            .on_scroll(move |ev: &ScrollEvent| scroll_y.set(ev.offset.y.0))
            .flex_1()
            .min_h(px(0.0)),
        )
        // Non-jarring bottom sort prompt when user was scrolled during probe completion
        .child(when(
            move || sort_pending_banner.get(),
            move || {
                view()
                    .px(px(12.0))
                    .py(px(8.0))
                    .items_center()
                    .child(
                        view()
                            .role(AccessibilityRole::Button)
                            .accessible(true)
                            .label(move || tr("Sort unavailable to bottom").to_owned())
                            .cursor(Cursor::Pointer)
                            .px(px(12.0))
                            .py(px(6.0))
                            .rounded(px(RADIUS_PILL))
                            .bg(move || tint(pal().accent_cyan, 0x26))
                            .hover(|s| s.bg(tint(ZAP_CYAN, 0x38)))
                            .on_press(move || {
                                touch.notify();
                                sort_applied.set(sort_applied.get_untracked().wrapping_add(1));
                                sort_pending_banner.set(false);
                            })
                            .child(
                                text(move || format!("↓ {}", tr("Sort unavailable to bottom")))
                                    .font_family(EDITORIAL_SANS)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_size(px(11.0))
                                    .text_color(move || rgb(pal().accent_cyan)),
                            ),
                    )
            },
        ))
}

/// Playback callbacks injected from `desktop.rs` so `discover.rs` stays decoupled from `GuideStore`.
#[derive(Clone)]
pub(super) struct DiscoverStageHooks {
    pub(super) is_discover_playing: Rc<dyn Fn() -> bool>,
    pub(super) paused: Rc<dyn Fn() -> bool>,
    pub(super) play_pause: Rc<dyn Fn()>,
    pub(super) mute: Rc<dyn Fn()>,
}

/// Right-hand live player stage for Discover:
/// - Radio sources reuse the exact full-stage `radio_stage::render_stage` (GPU ambient visualizer,
///   rotating vinyl + tonearm, live rolling bilingual transcript, and Prev / Play·Pause / Next /
///   Captions / Visualizer / Mute transport dock) with Discover Subscribe & Import actions.
/// - Video sources reuse `header::preview_stage` with Prev / Next channel stepping, Subscribe,
///   and 1-click Import directly underneath.
pub(super) fn stage<P: IntoElement>(
    render_preview: impl Fn() -> P + Copy + 'static,
    hooks: DiscoverStageHooks,
    on_play: impl Fn() + Copy + 'static,
    on_sync_import: impl Fn() + Copy + 'static,
    kit: Kit,
    touch: TouchHook,
    session: DiscoverSession,
    light_mode: Signal<bool>,
) -> impl IntoElement {
    let pal = move || kit.with_theme(|t| t.desktop_palette(light_mode.get()));
    let previewing = session.previewing;
    let sub_tick = session.sub_tick;

    let sub_info = computed(move || {
        let _ = sub_tick.get();
        let snap = crate::host::discover_catalog_snapshot("iptv_org");
        (snap.subscribed_count, snap.subscribed_urls)
    });

    let show_radio_stage = computed(move || {
        previewing.with(|p| match p {
            Some(entry) => entry.is_radio,
            None => session.source.get() != "iptv_org",
        })
    });

    let active_radio_entry = computed(move || {
        previewing
            .with(|p| p.clone().filter(|e| e.is_radio))
            .or_else(|| {
                session
                    .visible_items
                    .with(|items| items.iter().find(|e| e.is_radio).cloned())
            })
    });

    let play_entry = move |entry: DiscoverEntry| {
        previewing.set(Some(entry.clone()));
        crate::host::stage_discover_preview(entry);
        on_play();
    };

    let step_entry = move |prefer_radio: Option<bool>, delta: isize| {
        let current_url = previewing.with_untracked(|p| p.as_ref().map(|e| e.stream_url.clone()));
        let next = session.visible_items.with_untracked(|items| {
            step_discover_entry_in(items, current_url.as_deref(), prefer_radio, delta)
        });
        if let Some(entry) = next {
            play_entry(entry);
        }
    };

    let import_button = move || {
        when(
            move || sub_info.with(|(n, _)| *n > 0),
            move || {
                view()
                    .test_id("discover-sync-library-btn")
                    .role(AccessibilityRole::Button)
                    .accessible(true)
                    .label(move || tr("Import subscribed").to_owned())
                    .cursor(Cursor::Pointer)
                    .px(px(12.0))
                    .h(px(30.0))
                    .rounded(px(RADIUS_PILL))
                    .items_center()
                    .justify_center()
                    .bg(move || tint(pal().accent_green, 0x22))
                    .hover(|s| s.bg(tint(RADIO_GREEN, 0x32)))
                    .on_press(move || {
                        touch.notify();
                        if crate::host::stage_discover_subscriptions_for_import() {
                            on_sync_import();
                        }
                    })
                    .child(
                        text(move || {
                            let n = sub_info.with(|(n, _)| *n);
                            trf(
                                "Import subscribed ({count})",
                                &[("count", (&n.to_string()).into())],
                            )
                        })
                        .font_family(EDITORIAL_SANS)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(11.5))
                        .text_color(move || rgb(pal().accent_green)),
                    )
            },
        )
    };

    view()
        .test_id("discover-live-stage")
        .flex_1()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .child(
            when(
                move || show_radio_stage.get(),
                move || {
                    let is_discover_playing = Rc::clone(&hooks.is_discover_playing);
                    let is_playing_radio: Rc<dyn Fn() -> bool> = Rc::new(move || {
                        (is_discover_playing)()
                            && previewing.with(|p| p.as_ref().is_some_and(|e| e.is_radio))
                    });
                    let radio_is_sub = move || {
                        active_radio_entry.with(|e| {
                            e.as_ref().is_some_and(|entry| {
                                sub_info.with(|(_, set)| set.contains(&entry.stream_url))
                            })
                        })
                    };
                    let subscribe_dock_btn = view()
                        .test_id("discover-stage-subscribe-btn")
                        .role(AccessibilityRole::Button)
                        .accessible(true)
                        .label(move || {
                            if radio_is_sub() {
                                tr("Subscribed").to_owned()
                            } else {
                                tr("Subscribe").to_owned()
                            }
                        })
                        .cursor(Cursor::Pointer)
                        .h(px(32.0))
                        .px(px(12.0))
                        .rounded(px(RADIUS_PILL))
                        .items_center()
                        .justify_center()
                        .bg(move || {
                            let p = pal();
                            if radio_is_sub() {
                                tint(p.accent_green, 0x24)
                            } else {
                                rgb(p.accent_cyan)
                            }
                        })
                        .hover(|s| s.opacity(0.9))
                        .on_press(move || {
                            touch.notify();
                            if let Some(entry) = active_radio_entry.get_untracked() {
                                crate::host::toggle_discover_subscribe(entry);
                                sub_tick.set(sub_tick.get_untracked().wrapping_add(1));
                            }
                        })
                        .child(
                            text(move || {
                                if radio_is_sub() {
                                    format!("✓ {}", tr("Subscribed"))
                                } else {
                                    format!("+ {}", tr("Subscribe"))
                                }
                            })
                            .font_family(EDITORIAL_SANS)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(11.5))
                            .text_color(move || {
                                if radio_is_sub() {
                                    rgb(pal().accent_green)
                                } else {
                                    rgb(WHITE)
                                }
                            }),
                        );

                    let toggle_playing = Rc::clone(&is_playing_radio);
                    let play_pause = Rc::clone(&hooks.play_pause);
                    render_stage(
                        kit,
                        touch,
                        light_mode,
                        RadioStageModel {
                            test_id: "discover-radio-stage",
                            station_name: Rc::new(move || {
                                active_radio_entry
                                    .with(|e| e.as_ref().map(|entry| entry.name.clone()))
                                    .unwrap_or_else(|| tr("Zap Radio").to_owned())
                            }),
                            station_subtitle: Rc::new(move || {
                                active_radio_entry
                                    .with(|e| {
                                        e.as_ref().map(|entry| {
                                            iptv_runtime::radio::discover::format_discover_subtitle(
                                                &entry.country,
                                                &entry.group,
                                                &entry.tags,
                                                (!entry.quality.is_empty())
                                                    .then_some(entry.quality.as_str()),
                                                is_zh_ui(),
                                            )
                                        })
                                    })
                                    .filter(|s| !s.is_empty())
                                    .unwrap_or_else(|| tr("Zap Radio").to_owned())
                            }),
                            has_logo: Rc::new(move || {
                                active_radio_entry
                                    .with(|e| e.as_ref().is_some_and(|entry| !entry.logo_url.is_empty()))
                            }),
                            logo_url: Rc::new(move || {
                                active_radio_entry
                                    .with(|e| {
                                        e.as_ref()
                                            .map(|entry| entry.logo_url.clone())
                                            .filter(|u| !u.is_empty())
                                    })
                                    .unwrap_or_else(no_logo)
                            }),
                            is_playing_this: is_playing_radio,
                            is_paused: Rc::clone(&hooks.paused),
                            on_play_pause: Rc::new(move || {
                                if (toggle_playing)() {
                                    (play_pause)();
                                } else if let Some(entry) = active_radio_entry.get_untracked() {
                                    play_entry(entry);
                                }
                            }),
                            on_prev: Rc::new(move || step_entry(Some(true), -1)),
                            on_next: Rc::new(move || step_entry(Some(true), 1)),
                            on_mute: Rc::clone(&hooks.mute),
                        },
                        import_button(),
                        subscribe_dock_btn,
                    )
                },
            )
            .otherwise(move || {
                let active_is_sub = move || {
                    previewing.with(|p| {
                        p.as_ref().is_some_and(|e| {
                            sub_info.with(|(_, set)| set.contains(&e.stream_url))
                        })
                    })
                };
                view()
                    .flex_1()
                    .min_w(px(0.0))
                    .p(px(24.0))
                    .gap(px(16.0))
                    .child(render_preview())
                    .child(
                        when(
                            move || previewing.with(Option::is_some),
                            move || {
                                view()
                                    .rounded(px(RADIUS_CARD))
                                    .bg(move || rgb(pal().card))
                                    .px(px(18.0))
                                    .py(px(14.0))
                                    .gap(px(8.0))
                                    .child(
                                        view()
                                            .flex_row()
                                            .flex_wrap()
                                            .items_center()
                                            .gap(px(8.0))
                                            .child(
                                                view()
                                                    .px(px(7.0))
                                                    .py(px(2.5))
                                                    .rounded(px(5.0))
                                                    .bg(rgb(RECORDING))
                                                    .child(
                                                        text("LIVE")
                                                            .font_family(EDITORIAL_SANS)
                                                            .font_weight(FontWeight::BOLD)
                                                            .text_size(px(10.0))
                                                            .text_color(rgb(WHITE)),
                                                    ),
                                            )
                                            .child(
                                                text(move || {
                                                    previewing
                                                        .with(|p| p.as_ref().map(|e| e.name.clone()))
                                                        .unwrap_or_default()
                                                })
                                                .flex_1()
                                                .min_w(px(0.0))
                                                .number_of_lines(1)
                                                .font_family(EDITORIAL_SANS)
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_size(px(17.5))
                                                .text_color(move || rgb(pal().text_primary)),
                                            )
                                            .child(when(
                                                move || session.visible_items.with(|v| !v.is_empty()),
                                                move || {
                                                    view()
                                                        .flex_row()
                                                        .items_center()
                                                        .gap(px(5.0))
                                                        .child(
                                                            view()
                                                                .test_id("discover-video-prev")
                                                                .role(AccessibilityRole::Button)
                                                                .accessible(true)
                                                                .label(move || {
                                                                    tr("Previous channel").to_owned()
                                                                })
                                                                .cursor(Cursor::Pointer)
                                                                .w(px(30.0))
                                                                .h(px(30.0))
                                                                .rounded(px(15.0))
                                                                .bg(move || {
                                                                    let p = pal();
                                                                    tint(
                                                                        p.resting_rgb,
                                                                        p.resting_alpha,
                                                                    )
                                                                })
                                                                .hover(|s| {
                                                                    s.bg(tint(0x888888, 0x1A))
                                                                })
                                                                .items_center()
                                                                .justify_center()
                                                                .on_press(move || {
                                                                    touch.notify();
                                                                    step_entry(Some(false), -1);
                                                                })
                                                                .child(
                                                                    text("⏮")
                                                                        .font_family(EDITORIAL_SANS)
                                                                        .text_size(px(11.5))
                                                                        .text_color(move || {
                                                                            rgb(pal().text_primary)
                                                                        }),
                                                                ),
                                                        )
                                                        .child(
                                                            view()
                                                                .test_id("discover-video-next")
                                                                .role(AccessibilityRole::Button)
                                                                .accessible(true)
                                                                .label(move || {
                                                                    tr("Next channel").to_owned()
                                                                })
                                                                .cursor(Cursor::Pointer)
                                                                .w(px(30.0))
                                                                .h(px(30.0))
                                                                .rounded(px(15.0))
                                                                .bg(move || {
                                                                    let p = pal();
                                                                    tint(
                                                                        p.resting_rgb,
                                                                        p.resting_alpha,
                                                                    )
                                                                })
                                                                .hover(|s| {
                                                                    s.bg(tint(0x888888, 0x1A))
                                                                })
                                                                .items_center()
                                                                .justify_center()
                                                                .on_press(move || {
                                                                    touch.notify();
                                                                    step_entry(Some(false), 1);
                                                                })
                                                                .child(
                                                                    text("⏭")
                                                                        .font_family(EDITORIAL_SANS)
                                                                        .text_size(px(11.5))
                                                                        .text_color(move || {
                                                                            rgb(pal().text_primary)
                                                                        }),
                                                                ),
                                                        )
                                                },
                                            ))
                                            .child(
                                                view()
                                                    .test_id("discover-stage-subscribe-btn")
                                                    .role(AccessibilityRole::Button)
                                                    .accessible(true)
                                                    .label(move || {
                                                        if active_is_sub() {
                                                            tr("Subscribed").to_owned()
                                                        } else {
                                                            tr("Subscribe").to_owned()
                                                        }
                                                    })
                                                    .cursor(Cursor::Pointer)
                                                    .px(px(14.0))
                                                    .h(px(30.0))
                                                    .rounded(px(9.0))
                                                    .items_center()
                                                    .justify_center()
                                                    .bg(move || {
                                                        let p = pal();
                                                        if active_is_sub() {
                                                            tint(p.accent_green, 0x24)
                                                        } else {
                                                            rgb(p.accent_cyan)
                                                        }
                                                    })
                                                    .hover(|s| s.opacity(0.9))
                                                    .on_press(move || {
                                                        touch.notify();
                                                        if let Some(entry) =
                                                            previewing.get_untracked()
                                                        {
                                                            crate::host::toggle_discover_subscribe(
                                                                entry,
                                                            );
                                                            sub_tick.set(
                                                                sub_tick
                                                                    .get_untracked()
                                                                    .wrapping_add(1),
                                                            );
                                                        }
                                                    })
                                                    .child(
                                                        text(move || {
                                                            if active_is_sub() {
                                                                format!("✓ {}", tr("Subscribed"))
                                                            } else {
                                                                format!("+ {}", tr("Subscribe"))
                                                            }
                                                        })
                                                        .font_family(EDITORIAL_SANS)
                                                        .font_weight(FontWeight::SEMIBOLD)
                                                        .text_size(px(12.0))
                                                        .text_color(move || {
                                                            if active_is_sub() {
                                                                rgb(pal().accent_green)
                                                            } else {
                                                                rgb(WHITE)
                                                            }
                                                        }),
                                                    ),
                                            )
                                            .child(import_button()),
                                    )
                                    .child(
                                        text(move || {
                                            previewing
                                                .with(|p| {
                                                    p.as_ref().map(|e| {
                                                        iptv_runtime::radio::discover::format_discover_subtitle(
                                                            &e.country,
                                                            &e.group,
                                                            &e.tags,
                                                            (!e.quality.is_empty())
                                                                .then_some(e.quality.as_str()),
                                                            is_zh_ui(),
                                                        )
                                                    })
                                                })
                                                .unwrap_or_default()
                                        })
                                        .number_of_lines(1)
                                        .font_family(EDITORIAL_SANS)
                                        .text_size(px(12.0))
                                        .text_color(move || rgb(pal().text_secondary)),
                                    )
                            },
                        )
                        .otherwise(move || {
                            view()
                                .rounded(px(RADIUS_CARD))
                                .bg(move || rgb(pal().card))
                                .px(px(18.0))
                                .py(px(14.0))
                                .flex_row()
                                .flex_wrap()
                                .items_center()
                                .gap(px(12.0))
                                .child(
                                    text(move || {
                                        tr("Click any channel or station on the left to watch or listen live before subscribing.")
                                    })
                                    .flex_1()
                                    .min_w(px(200.0))
                                    .font_family(EDITORIAL_SANS)
                                    .text_size(px(13.0))
                                    .text_color(move || rgb(pal().text_secondary)),
                                )
                                .child(import_button())
                        }),
                    )
            }),
        )
}

#[cfg(test)]
mod stage_stepping_tests {
    use super::*;

    fn sample(url: &str, is_radio: bool) -> DiscoverEntry {
        DiscoverEntry {
            id: url.to_owned(),
            name: url.to_owned(),
            stream_url: url.to_owned(),
            logo_url: String::new(),
            country: "CN".to_owned(),
            language: "zh".to_owned(),
            group: "News".to_owned(),
            tags: Vec::new(),
            quality: String::new(),
            user_agent: String::new(),
            referrer: String::new(),
            is_radio,
            source: if is_radio { "iprd" } else { "iptv_org" }.to_owned(),
            votes: 0,
            click_count: 0,
            codec: String::new(),
            bitrate: 0,
            geo_blocked: false,
        }
    }

    #[test]
    fn steps_forward_backward_and_wraps_within_matching_media_kind() {
        let items = vec![
            sample("https://a.fm/1", true),
            sample("https://a.fm/2", true),
            sample("https://a.fm/3", true),
        ];
        assert_eq!(
            step_discover_entry_in(&items, Some("https://a.fm/1"), Some(true), 1)
                .map(|e| e.stream_url),
            Some("https://a.fm/2".to_owned())
        );
        assert_eq!(
            step_discover_entry_in(&items, Some("https://a.fm/3"), Some(true), 1)
                .map(|e| e.stream_url),
            Some("https://a.fm/1".to_owned())
        );
        assert_eq!(
            step_discover_entry_in(&items, Some("https://a.fm/1"), Some(true), -1)
                .map(|e| e.stream_url),
            Some("https://a.fm/3".to_owned())
        );
        assert_eq!(
            step_discover_entry_in(&items, None, Some(true), 1).map(|e| e.stream_url),
            Some("https://a.fm/1".to_owned())
        );
        assert_eq!(
            step_discover_entry_in(&items, None, Some(true), -1).map(|e| e.stream_url),
            Some("https://a.fm/3".to_owned())
        );
    }

    #[test]
    fn falls_back_to_visible_list_when_source_tab_changed_kind() {
        let tv_items = vec![
            sample("https://tv.example/1.m3u8", false),
            sample("https://tv.example/2.m3u8", false),
        ];
        assert_eq!(
            step_discover_entry_in(&tv_items, Some("https://old.fm/1"), Some(true), 1)
                .map(|e| e.stream_url),
            Some("https://tv.example/1.m3u8".to_owned())
        );
        assert!(step_discover_entry_in(&[], None, Some(true), 1).is_none());
    }
}
