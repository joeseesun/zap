//! Desktop live TV: navigation, searchable channels, and one persistent player.
use std::cell::Cell;
use std::collections::BTreeSet;
use std::rc::Rc;
use std::time::Duration;

use iptv_search::{ChannelIndex, ChannelSearchOptions};
use nsh_base::input;
use nsh_core::prelude::*;

use crate::host::{ChannelHealthEntry, HealthProbeSnapshot, HealthStatus};
use crate::kit::facts::{Kit, TouchHook};
use crate::kit::fonts::EDITORIAL_SANS;
use crate::kit::i18n::tr;
use crate::kit::layout;
use crate::stores::guide::{GuideCommand, GuideStore};
use crate::theme::{RADIO_GREEN, RECORDING, ZAP_CYAN, ZAP_GOLD};
use crate::tint;

use super::{BrowseMode, cards};

fn activity_icon_svg(active: bool) -> nsh_core::element::ImageSrc {
    if active {
        nsh_core::element::ImageSrc::svg_markup(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#FF832B" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="6" y="6" width="12" height="12" rx="2" fill="#FF832B"/></svg>"##,
        )
    } else {
        nsh_core::element::ImageSrc::svg_markup(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#C5C0C9" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="22 12 18 12 15 21 9 3 6 12 2 12"/></svg>"##,
        )
    }
}

fn check_circle_icon_svg(active: bool) -> nsh_core::element::ImageSrc {
    if active {
        nsh_core::element::ImageSrc::svg_markup(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#22C55E" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="9"/><path d="m9 12 2 2 4-4"/></svg>"##,
        )
    } else {
        nsh_core::element::ImageSrc::svg_markup(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#9C97A1" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="9"/><path d="m9 12 2 2 4-4"/></svg>"##,
        )
    }
}

fn layers_icon_svg() -> nsh_core::element::ImageSrc {
    nsh_core::element::ImageSrc::svg_markup(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#9C97A1" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polygon points="12 2 2 7 12 12 22 7 12 2"/><polyline points="2 17 12 22 22 17"/><polyline points="2 12 12 17 22 12"/></svg>"##,
    )
}

#[derive(Clone, Copy)]
struct RankSignals<'a> {
    name: &'a str,
    group: &'a str,
    lang: &'a str,
    has_logo: bool,
    has_live_epg: bool,
    favorite: bool,
    health: Option<&'a ChannelHealthEntry>,
    prefer_zh: bool,
    original_pos: usize,
}

fn resolution_score(name: &str) -> i32 {
    let upper = name.to_ascii_uppercase();
    if upper.contains("4K")
        || upper.contains("2160P")
        || upper.contains("UHD")
        || name.contains("超高清")
    {
        260
    } else if upper.contains("1080P") || upper.contains("FHD") || name.contains("全高清") {
        140
    } else if upper.contains("HD") || upper.contains("720P") || name.contains("高清") {
        65
    } else {
        0
    }
}

fn flagship_score(name: &str, group: &str) -> i32 {
    let upper = name.to_ascii_uppercase();
    if upper.contains("CCTV")
        || name.contains("卫视")
        || name.contains("凤凰")
        || name.contains("央广")
        || name.contains("第一财经")
        || upper.contains("BBC")
        || upper.contains("NHK")
        || upper.contains("CNN")
        || upper.contains("BLOOMBERG")
        || upper.contains("HBO")
        || upper.contains("RADIO PARADISE")
        || upper.contains("CLASSIC FM")
        || group.contains("央视")
        || group.contains("中文精选")
    {
        45
    } else {
        0
    }
}

/// Multi-dimensional channel ranking key (smaller sorts earlier):
/// 1. Availability & speed tier (Verified Fast > Unprobed > Verified Slow > Dead)
/// 2. Composite quality score (Resolution 4K/1080p/HD + Latency speed + Favorites + Locale language + Logo/EPG/Flagship)
/// 3. Measured latency ascending
/// 4. Original curated order (never cold A-Z alphabetical)
fn smart_channel_rank_key(s: RankSignals<'_>) -> (u8, i32, u32, usize) {
    let (tier, speed_bonus, latency) = match s.health {
        Some(e) if e.status == HealthStatus::Fast => {
            let bonus = if e.latency_ms < 150 {
                180
            } else if e.latency_ms < 400 {
                140
            } else if e.latency_ms < 800 {
                95
            } else {
                50
            };
            (0u8, bonus, e.latency_ms)
        }
        None => (1u8, 0, u32::MAX),
        Some(e) if e.status == HealthStatus::Slow => {
            let bonus = if e.latency_ms < 3000 { 20 } else { 0 };
            (2u8, bonus, e.latency_ms)
        }
        Some(_) => (3u8, -500, u32::MAX),
    };

    let mut score = speed_bonus + resolution_score(s.name) + flagship_score(s.name, s.group);
    if s.favorite {
        score += 220;
    }
    if (s.prefer_zh && s.lang == "zh") || (!s.prefer_zh && s.lang == "en") {
        score += 120;
    }
    if s.has_logo {
        score += 35;
    }
    if s.has_live_epg {
        score += 30;
    }
    (tier, -score, latency, s.original_pos)
}

/// Draggable 7px vertical split-pane handle between the channel list and right stage.
/// Zero hover jitter: fixed outer slot and fixed inner 2px line, transitioning color only.
pub(super) fn split_divider(kit: Kit, light_mode: Signal<bool>) -> impl IntoElement {
    let dragging = signal(false);
    let drag_origin = stored(None::<(f32, f32)>);
    let pal = move || kit.with_theme(|t| t.desktop_palette(light_mode.get()));
    view()
        .test_id("desktop-split-divider")
        .w(px(7.0))
        .flex_shrink_0()
        .bg(move || rgb(pal().window))
        .cursor(Cursor::ColResize)
        .items_center()
        .justify_center()
        .on_touch(move |event: &nsh_core::TouchEvent| {
            let Some(point) = event.points.iter().find(|p| p.changed).or_else(|| event.points.first()) else {
                return;
            };
            match event.phase {
                nsh_core::TouchPhase::Start => {
                    let cur_w =
                        layout::desktop_columns(crate::kit::viewport::size().width.0).1;
                    drag_origin.with(|o| *o = Some((point.page.x.0, cur_w)));
                    dragging.set(true);
                }
                nsh_core::TouchPhase::Move => {
                    let origin = drag_origin.with(|o| *o);
                    if let Some((start_x, start_w)) = origin {
                        let next_w = start_w + (point.page.x.0 - start_x);
                        layout::set_desktop_channel_width(next_w);
                    }
                }
                nsh_core::TouchPhase::End | nsh_core::TouchPhase::Cancel => {
                    drag_origin.with(|o| *o = None);
                    dragging.set(false);
                }
            }
        })
        .child(
            view()
                .w(px(2.0))
                .h_full()
                .bg(move || {
                    let p = pal();
                    if dragging.get() {
                        tint(p.accent_cyan, 0xCC)
                    } else {
                        tint(p.border_rgb, p.border_alpha)
                    }
                })
                .hover(|s| s.bg(tint(ZAP_CYAN, 0x88))),
        )
}

pub(super) fn browse(
    store: GuideStore,
    kit: Kit,
    touch: TouchHook,
    mode: Signal<BrowseMode>,
    render_schedule: impl Fn() -> View + Copy + 'static,
) -> impl IntoElement {
    let query = signal(String::new());
    let field = element_ref();
    let editing = signal(false);
    let cat_open = signal(false);
    let playable_only = signal(false);
    let scroll_y = signal(0.0_f32);
    let sort_tick = signal(0u64);
    let sort_banner = signal(false);
    let light_mode = signal(crate::kit::layout::light_mode());
    effect(move || {
        let cur = crate::kit::layout::light_mode();
        if light_mode.get_untracked() != cur {
            light_mode.set(cur);
        }
    });
    let pal = move || kit.with_theme(|t| t.desktop_palette(light_mode.get()));
    crate::host::refresh_community_health();
    let health = signal(crate::host::health_probe_snapshot());
    let alive = Rc::new(Cell::new(true));
    let cleanup_alive = Rc::clone(&alive);
    cleanup(move || cleanup_alive.set(false));

    fn poll_health(
        alive: Rc<Cell<bool>>,
        health: Signal<HealthProbeSnapshot>,
        scroll_y: Signal<f32>,
        sort_tick: Signal<u64>,
        sort_banner: Signal<bool>,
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
                    sort_tick.set(sort_tick.get_untracked().wrapping_add(1));
                    sort_banner.set(false);
                } else {
                    sort_banner.set(true);
                }
            }
            if still_running {
                poll_health(alive, health, scroll_y, sort_tick, sort_banner);
            }
        });
    }
    if health.with_untracked(|h| h.running) {
        poll_health(Rc::clone(&alive), health, scroll_y, sort_tick, sort_banner);
    }
    let alive_probe = Rc::clone(&alive);

    effect(move || {
        mode.get();
        query.set(String::new());
        cat_open.set(false);
    });
    effect(move || {
        let entry = store.list_entry();
        if entry != iptv_presentation::lists::ALL {
            query.set(String::new());
        }
    });
    let index = computed(move || {
        (store.hooks().guide_data)();
        let catalog = (store.hooks().catalog)();
        let mut index = ChannelIndex::from_schedule(&*catalog);
        let now = store.focus_now();
        for ch in 0..catalog.channel_count() {
            if catalog.channel_hidden(ch) {
                continue;
            }
            index.add_key(ch, &catalog.channel_number(ch).to_string());
            let program = catalog.program_at(ch, now);
            if let Some(listing) = catalog.listing(ch, program) {
                index.add_key(ch, &crate::kit::listing_labels::listing(Some(listing)));
            }
        }
        index
    });
    let channels = computed(move || {
        (store.hooks().guide_data)();
        let q = query.get();
        let catalog = (store.hooks().catalog)();
        let radio = mode.get() == BrowseMode::RadioStage;
        let only_playable = playable_only.get();
        let _st = sort_tick.get();
        let health_snap = health.with_untracked(Clone::clone);
        let visible = |ch: usize| {
            let group = catalog
                .channel_group_label(ch)
                .map(crate::kit::listing_labels::group)
                .unwrap_or_default();
            if catalog.channel_hidden(ch)
                || cards::is_radio_channel(&group, &catalog.channel_name(ch)) != radio
            {
                return false;
            }
            if only_playable
                && let Some(url) = catalog.stream_url(ch)
                && health_snap
                    .lookup(&url)
                    .is_some_and(|e| e.status == HealthStatus::Dead)
            {
                return false;
            }
            true
        };
        let mut rows: Vec<usize> = if q.trim().is_empty() {
            (0..store.list_len())
                .filter_map(|row| store.list_channel(row))
                .filter(|&ch| visible(ch))
                .collect()
        } else {
            index
                .with(|index| {
                    index.search_channels(
                        &q,
                        &BTreeSet::new(),
                        ChannelSearchOptions {
                            favorites_first: false,
                            limit: catalog.channel_count(),
                        },
                    )
                })
                .into_iter()
                .map(|hit| hit.channel)
                .filter(|&ch| visible(ch))
                .collect()
        };
        // Multi-dimensional smart ranking: 4K/1080p quality + measured speed + favorites + locale language + logo/EPG richness.
        // Preserves exact recency order in Recently Watched and search relevance during active search.
        let preserve_order = !q.trim().is_empty()
            || store.list_entry() == iptv_presentation::lists::RECENT;
        if !preserve_order && !health_snap.running {
            let prefer_zh = tr("LIVE") == "直播";
            let now = store.focus_now_untracked();
            let mut keyed: Vec<(usize, (u8, i32, u32, usize))> = rows
                .into_iter()
                .enumerate()
                .map(|(pos, ch)| {
                    let name = catalog.channel_name(ch);
                    let group = catalog
                        .channel_group_label(ch)
                        .map(crate::kit::listing_labels::group)
                        .unwrap_or_default();
                    let lang = crate::kit::listing_labels::detect_channel_language(&group, &name);
                    let has_logo = catalog
                        .channel_logo(ch)
                        .is_some_and(|u| !u.is_empty());
                    let has_live_epg = !matches!(
                        catalog.listing(ch, catalog.program_at(ch, now)),
                        None | Some(iptv_core::guide::Listing::Gap)
                    );
                    let favorite = (store.hooks().favorites_contains)(ch);
                    let url = catalog.stream_url(ch);
                    let health = url.as_deref().and_then(|u| health_snap.lookup(u));
                    let key = smart_channel_rank_key(RankSignals {
                        name: &name,
                        group: &group,
                        lang,
                        has_logo,
                        has_live_epg,
                        favorite,
                        health,
                        prefer_zh,
                        original_pos: pos,
                    });
                    (ch, key)
                })
                .collect();
            keyed.sort_by_key(|(_, key)| *key);
            rows = keyed.into_iter().map(|(ch, _)| ch).collect();
        }
        rows
    });
    let tune = move |ch: usize| {
        (store.hooks().forgo_preview)();
        // Search spans categories. Adopt All before resolving the row by identity.
        if !(0..store.list_len()).any(|row| store.list_channel(row) == Some(ch)) {
            (store.hooks().activate_entry)(iptv_presentation::lists::ALL);
        }
        if let Some(row) = (0..store.list_len()).find(|&row| store.list_channel(row) == Some(ch)) {
            store.command(GuideCommand::Tap {
                row,
                minute: store.focus_now_untracked(),
                view: (store.hooks().list_view)(),
            });
            (store.hooks().tune_channel)(ch);
        }
    };
    // Keep root container transparent so the native libmpv video surface behind the UI
    // shines cleanly through the preview cutout (`guide/panels.rs::backdrop` paints the strips around it).
    view()
        .test_id("desktop-live-tv")
        .flex_1()
        .min_h(px(0.0))
        .flex_row()
        .child(cards::floating_dock(store, kit, touch, mode, light_mode))
        .child(
            when(
                move || mode.get() == BrowseMode::Discover,
                move || {
                    let session = super::discover::DiscoverSession::new();
                    let on_play = move || (store.hooks().tune_channel)(usize::MAX);
                    let stage_hooks = super::discover::DiscoverStageHooks {
                        is_discover_playing: Rc::new(move || {
                            (store.hooks().has_active_playback)()
                                && (store.hooks().playing_channel)().is_none()
                        }),
                        paused: Rc::new(move || (store.hooks().paused)()),
                        play_pause: Rc::new(move || {
                            (store.hooks().player_action)(
                                iptv_presentation::play_bar::Control::PlayPause,
                            );
                        }),
                        mute: Rc::new(move || {
                            (store.hooks().player_action)(
                                iptv_presentation::play_bar::Control::Mute,
                            );
                        }),
                    };
                    view()
                        .flex_1()
                        .min_w(px(0.0))
                        .min_h(px(0.0))
                        .flex_row()
                        .child(super::discover::column(
                            on_play,
                            kit,
                            touch,
                            session,
                            light_mode,
                        ))
                        .child(split_divider(kit, light_mode))
                        .child(super::discover::stage(
                            move || crate::guide::header::preview_stage(store, kit, touch),
                            stage_hooks,
                            on_play,
                            move || (store.hooks().tap_rail)(usize::MAX),
                            kit,
                            touch,
                            session,
                            light_mode,
                        ))
                },
            )
            .otherwise(move || {
                let alive_probe = Rc::clone(&alive_probe);
                view()
                    .flex_1()
                    .min_w(px(0.0))
                    .min_h(px(0.0))
                    .flex_row()
                    .child(
                        view()
                            .w(move || {
                                px(layout::desktop_columns(crate::kit::viewport::size().width.0).1)
                            })
                            .flex_shrink_0()
                            .min_h(px(0.0))
                            .bg(move || rgb(pal().panel))
                            .child(
                                view()
                                    .px(px(14.0))
                                    .pt(px(if crate::host::MACOS && !cfg!(feature = "test-support") {
                                        18.0
                                    } else {
                                        16.0
                                    }))
                                    .pb(px(10.0))
                                    .gap(px(9.0))
                                    .child(
                                        view()
                                            .flex_row()
                                            .items_center()
                                            .gap(px(6.0))
                                            .window_drag(true)
                                            .child(
                                                text(move || {
                                                    if mode.get() == BrowseMode::RadioStage {
                                                        tr("Zap Radio")
                                                    } else {
                                                        tr("Live TV")
                                                    }
                                                })
                                                .font_family(EDITORIAL_SANS)
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_size(px(16.0))
                                                .text_color(move || rgb(pal().text_primary)),
                                            )
                                            .child(
                                                text(move || {
                                                    channels.with(Vec::len).to_string()
                                                })
                                                .font_family(EDITORIAL_SANS)
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_size(px(11.0))
                                                .text_color(move || rgb(pal().text_secondary)),
                                            )
                                            .child(view().flex_1())
                                            // Aligned 28px live progress or real 6x6 dot summary capsule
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
                                                                health.with(|h| {
                                                                    format!("{}/{}", h.done, h.total)
                                                                })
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
                                                    health.with(|h| {
                                                        !h.running && (h.fast + h.slow + h.dead > 0)
                                                    })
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
                                                                        health.with(|h| {
                                                                            (h.fast + h.slow)
                                                                                .to_string()
                                                                        })
                                                                    })
                                                                    .font_family(EDITORIAL_SANS)
                                                                    .font_weight(FontWeight::SEMIBOLD)
                                                                    .text_size(px(10.5))
                                                                    .text_color(rgb(RADIO_GREEN)),
                                                                ),
                                                        )
                                                        .child(when(
                                                            move || health.with(|h| h.dead > 0),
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
                                                                            health.with(|h| {
                                                                                h.dead.to_string()
                                                                            })
                                                                        })
                                                                        .font_family(EDITORIAL_SANS)
                                                                        .font_weight(
                                                                            FontWeight::SEMIBOLD,
                                                                        )
                                                                        .text_size(px(10.5))
                                                                        .text_color(rgb(RECORDING)),
                                                                    )
                                                            },
                                                        ))
                                                },
                                            ))
                                            // Icon-only Playable filter toggle (borderless)
                                            .child(when(
                                                move || health.with(|h| h.dead > 0),
                                                move || {
                                                    let active = move || playable_only.get();
                                                    view()
                                                        .test_id("channel-health-playable-filter")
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
                                                        .hover(|s| {
                                                            s.bg(tint(RADIO_GREEN, 0x22))
                                                        })
                                                        .on_press(move || {
                                                            touch.notify();
                                                            playable_only
                                                                .set(!playable_only.get_untracked());
                                                        })
                                                        .child(
                                                            image(move || {
                                                                check_circle_icon_svg(active())
                                                            })
                                                            .w(px(14.0))
                                                            .h(px(14.0)),
                                                        )
                                                },
                                            ))
                                            // Icon-only Health Probe button (borderless)
                                            .child(
                                                view()
                                                    .test_id("channel-health-probe-btn")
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
                                                            health.set(
                                                                crate::host::health_probe_snapshot(),
                                                            );
                                                        } else {
                                                            let catalog = (store.hooks().catalog)();
                                                            let urls: Vec<String> = channels
                                                                .get_untracked()
                                                                .into_iter()
                                                                .filter_map(|ch| {
                                                                    catalog.stream_url(ch)
                                                                })
                                                                .collect();
                                                            crate::host::start_health_probe(urls);
                                                            health.set(
                                                                crate::host::health_probe_snapshot(),
                                                            );
                                                            poll_health(
                                                                Rc::clone(&alive_probe),
                                                                health,
                                                                scroll_y,
                                                                sort_tick,
                                                                sort_banner,
                                                            );
                                                        }
                                                    })
                                                    .child(
                                                        image(move || {
                                                            activity_icon_svg(
                                                                health.with(|h| h.running),
                                                            )
                                                        })
                                                        .w(px(14.0))
                                                        .h(px(14.0)),
                                                    ),
                                            ),
                                    )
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
                                            .child(
                                                image(cards::search_icon_svg)
                                                    .w(px(14.0))
                                                    .h(px(14.0)),
                                            )
                                            .child(
                                                input()
                                                    .test_id("channel-search-field")
                                                    .element_ref(&field)
                                                    .flex_1()
                                                    .min_w(px(0.0))
                                                    .h_full()
                                                    .font_family(EDITORIAL_SANS)
                                                    .text_size(px(12.5))
                                                    .text_color(move || rgb(pal().text_primary))
                                                    .label(move || {
                                                        tr("Channel, number or program")
                                                    })
                                                    .placeholder(move || {
                                                        tr("Channel, number or program")
                                                    })
                                                    .value(move || query.get())
                                                    .auto_capitalize(AutoCapitalize::None)
                                                    .auto_correct(false)
                                                    .return_key_type(ReturnKeyType::Search)
                                                    .submit_behavior(SubmitBehavior::Submit)
                                                    .on_focus(move || editing.set(true))
                                                    .on_blur(move || editing.set(false))
                                                    .on_change(move |value: &str| {
                                                        query.set(value.to_owned())
                                                    })
                                                    .on_submit(move |_: &str| {
                                                        if let Some(ch) = channels
                                                            .with(|rows| rows.first().copied())
                                                        {
                                                            tune(ch);
                                                        }
                                                    }),
                                            )
                                            .child(when(
                                                move || !query.with(String::is_empty),
                                                move || {
                                                    view()
                                                        .role(AccessibilityRole::Button)
                                                        .accessible(true)
                                                        .label(move || tr("Clear"))
                                                        .cursor(Cursor::Pointer)
                                                        .w(px(24.0))
                                                        .h(px(24.0))
                                                        .items_center()
                                                        .justify_center()
                                                        .on_press(move || {
                                                            query.set(String::new());
                                                            field.focus();
                                                        })
                                                        .child(
                                                            text("×")
                                                                .text_size(px(16.0))
                                                                .text_color(move || {
                                                                    rgb(pal().text_secondary)
                                                                }),
                                                        )
                                                },
                                            )),
                                    ),
                            )
                            .child(categories(store, kit, touch, mode, query, cat_open, light_mode))
                .child(
                    list(
                        move || channels.with(Vec::len),
                        move |at| {
                            let channel =
                                move || channels.with(|rows| rows.get(at.index()).copied());
                            let name = move || {
                                channel()
                                    .map(|ch| (store.hooks().catalog)().channel_name(ch))
                                    .unwrap_or_default()
                            };
                            let group_raw = move || {
                                channel()
                                    .and_then(|ch| (store.hooks().catalog)().channel_group_label(ch))
                                    .map(crate::kit::listing_labels::group)
                                    .unwrap_or_default()
                            };
                            let logo = move || {
                                channel()
                                    .and_then(|ch| (store.hooks().catalog)().channel_logo(ch))
                                    .unwrap_or_else(super::channel::no_logo)
                            };
                            let resolved_logo =
                                std::rc::Rc::new(crate::kit::content_image::source(logo));
                            let resolved_for_mono = std::rc::Rc::clone(&resolved_logo);
                            let resolved_for_img = std::rc::Rc::clone(&resolved_logo);
                            let no_logo_loaded = move || {
                                !crate::kit::content_image::is_loaded(&resolved_for_mono())
                            };
                            let has_logo = move || {
                                crate::kit::content_image::is_loaded(&resolved_for_img())
                            };
                            let lang_code = move || {
                                crate::kit::listing_labels::detect_channel_language(
                                    &group_raw(),
                                    &name(),
                                )
                            };
                            let lang_badge =
                                move || crate::kit::listing_labels::language_badge(lang_code());
                            let is_4k = move || name().contains("4K");
                            let playing = move || {
                                channel().is_some()
                                    && channel() == (store.hooks().playing_channel)()
                            };
                            let probe_entry = move || -> Option<ChannelHealthEntry> {
                                let ch = channel()?;
                                let url = (store.hooks().catalog)().stream_url(ch)?;
                                let entry = health.with(|h| h.lookup(&url).cloned())?;
                                if playing() && entry.status == HealthStatus::Dead {
                                    return None;
                                }
                                Some(entry)
                            };
                            let is_dead = move || {
                                probe_entry().is_some_and(|e| e.status == HealthStatus::Dead)
                            };
                            view()
                                .test_id("desktop-channel-row")
                                .role(AccessibilityRole::Button)
                                .accessible(true)
                                .label(name)
                                .accessibility_state(move || AccessibilityState {
                                    selected: playing(),
                                    ..Default::default()
                                })
                                .cursor(Cursor::Pointer)
                                .h(px(56.0))
                                .mx(px(8.0))
                                .px(px(10.0))
                                .gap(px(10.0))
                                .flex_row()
                                .items_center()
                                .rounded(px(9.0))
                                .opacity(move || if is_dead() && !playing() { 0.44_f32 } else { 1.0 })
                                .bg(move || {
                                    let p = pal();
                                    if playing() {
                                        if p.light {
                                            tint(0x000000, 0x0E)
                                        } else {
                                            tint(0xFFFFFF, 0x14)
                                        }
                                    } else {
                                        rgba(0)
                                    }
                                })
                                .hover(|s| s.bg(tint(0x888888, 0x14)))
                                .on_press(move || {
                                    touch.notify();
                                    if let Some(ch) = channel() {
                                        tune(ch);
                                    }
                                })
                                .child(
                                    view()
                                        .w(px(36.0))
                                        .h(px(36.0))
                                        .flex_shrink_0()
                                        .rounded(px(8.5))
                                        .border(px(1.0))
                                        .border_color(move || {
                                            let p = pal();
                                            tint(p.border_rgb, p.border_alpha)
                                        })
                                        .bg(move || {
                                            let p = pal();
                                            if p.light {
                                                rgb(0xF4F4F5)
                                            } else {
                                                rgb(0x1C1C21)
                                            }
                                        })
                                        .items_center()
                                        .justify_center()
                                        .child(when(
                                            no_logo_loaded,
                                            move || {
                                                text(move || {
                                                    super::channel::monogram_text(&name())
                                                })
                                                .font_family(EDITORIAL_SANS)
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_size(px(11.5))
                                                .text_color(move || {
                                                    let p = pal();
                                                    rgb(if p.light { 0x3F3F46 } else { 0xD4D4D8 })
                                                })
                                            },
                                        ))
                                        .child(when(has_logo, move || {
                                            let src = std::rc::Rc::clone(&resolved_logo);
                                            image(move || src())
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
                                        .gap(px(2.5))
                                        .child(
                                            text(name)
                                                .number_of_lines(1)
                                                .text_overflow(nsh_core::EllipsizeMode::Tail)
                                                .font_family(EDITORIAL_SANS)
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_size(px(13.0))
                                                .text_color(move || rgb(pal().text_primary)),
                                        )
                                        .child(
                                            text(move || {
                                                if playing() {
                                                    return format!("● {}", tr("Now playing"));
                                                }
                                                let grp = cards::short_group_label(&group_raw());
                                                if !grp.is_empty() {
                                                    grp
                                                } else {
                                                    let Some(ch) = channel() else {
                                                        return String::new();
                                                    };
                                                    (store.hooks().catalog)()
                                                        .channel_number(ch)
                                                        .to_string()
                                                }
                                            })
                                            .number_of_lines(1)
                                            .text_overflow(nsh_core::EllipsizeMode::Tail)
                                            .font_family(EDITORIAL_SANS)
                                            .text_size(px(11.0))
                                            .text_color(move || {
                                                let p = pal();
                                                if playing() {
                                                    rgb(p.accent_green)
                                                } else {
                                                    rgb(p.text_secondary)
                                                }
                                            }),
                                        ),
                                )
                                .child(
                                    view()
                                        .flex_row()
                                        .items_center()
                                        .gap(px(5.0))
                                        .flex_shrink_0()
                                        .child(when(
                                            move || probe_entry().is_some(),
                                            move || {
                                                view()
                                                    .flex_row()
                                                    .items_center()
                                                    .gap(px(4.0))
                                                    .px(px(4.0))
                                                    .py(px(1.5))
                                                    .child(
                                                        view()
                                                            .w(px(5.5))
                                                            .h(px(5.5))
                                                            .rounded(px(2.75))
                                                            .bg(move || {
                                                                let p = pal();
                                                                match probe_entry()
                                                                    .map(|e| e.status)
                                                                {
                                                                    Some(HealthStatus::Fast) => {
                                                                        rgb(p.accent_green)
                                                                    }
                                                                    Some(HealthStatus::Slow) => {
                                                                        rgb(p.accent_gold)
                                                                    }
                                                                    _ => rgb(RECORDING),
                                                                }
                                                            }),
                                                    )
                                                    .child(when(
                                                        move || {
                                                            probe_entry().is_some_and(|e| {
                                                                e.status != HealthStatus::Dead
                                                            })
                                                        },
                                                        move || {
                                                            text(move || match probe_entry() {
                                                                Some(e)
                                                                    if e.status
                                                                        == HealthStatus::Fast =>
                                                                {
                                                                    format!("{}ms", e.latency_ms)
                                                                }
                                                                Some(e)
                                                                    if e.status
                                                                        == HealthStatus::Slow =>
                                                                {
                                                                    format!(
                                                                        "{:.1}s",
                                                                        e.latency_ms as f32
                                                                            / 1000.0
                                                                    )
                                                                }
                                                                _ => String::new(),
                                                            })
                                                            .font_family(EDITORIAL_SANS)
                                                            .font_weight(FontWeight::MEDIUM)
                                                            .text_size(px(10.0))
                                                            .text_color(move || {
                                                                rgb(pal().text_secondary)
                                                            })
                                                        },
                                                    ))
                                            },
                                        ))
                                        .child(when(is_4k, move || {
                                            view()
                                                .px(px(5.0))
                                                .py(px(1.5))
                                                .rounded(px(4.0))
                                                .bg(move || rgb(pal().focused_bg))
                                                .child(
                                                    text("4K")
                                                        .font_family(EDITORIAL_SANS)
                                                        .font_weight(FontWeight::BOLD)
                                                        .text_size(px(9.0))
                                                        .text_color(move || {
                                                            rgb(pal().focused_text)
                                                        }),
                                                )
                                        }))
                                        .child(
                                            view()
                                                .px(px(5.5))
                                                .py(px(1.5))
                                                .rounded(px(4.0))
                                                .bg(move || {
                                                    let p = pal();
                                                    tint(p.resting_rgb, p.resting_alpha)
                                                })
                                                .child(
                                                    text(lang_badge)
                                                        .font_family(EDITORIAL_SANS)
                                                        .font_weight(FontWeight::MEDIUM)
                                                        .text_size(px(9.5))
                                                        .text_color(move || {
                                                            rgb(pal().text_secondary)
                                                        }),
                                                ),
                                        ),
                                )
                        },
                    )
                    .estimated_item_size(px(56.0))
                    .on_scroll(move |ev: &ScrollEvent| scroll_y.set(ev.offset.y.0))
                    .flex_1()
                    .min_h(px(0.0)),
                )
                .child(when(
                    move || sort_banner.get(),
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
                                    .rounded(px(crate::theme::RADIUS_PILL))
                                    .bg(move || tint(pal().accent_cyan, 0x26))
                                    .hover(|s| s.bg(tint(ZAP_CYAN, 0x38)))
                                    .on_press(move || {
                                        touch.notify();
                                        sort_tick.set(sort_tick.get_untracked().wrapping_add(1));
                                        sort_banner.set(false);
                                    })
                                    .child(
                                        text(move || {
                                            format!("↓ {}", tr("Sort unavailable to bottom"))
                                        })
                                        .font_family(EDITORIAL_SANS)
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_size(px(11.0))
                                        .text_color(move || rgb(pal().accent_cyan)),
                                    ),
                            )
                    },
                ))
                .child(when(
                    move || channels.with(Vec::is_empty),
                    move || {
                        view()
                            .test_id("channel-search-empty")
                            .p(px(20.0))
                            .gap(px(10.0))
                            .child(
                                text(move || tr("Nothing found"))
                                    .font_family(EDITORIAL_SANS)
                                    .text_size(px(16.0))
                                    .text_color(move || rgb(pal().text_primary)),
                            )
                            .child(
                                text(move || tr("Edit the query or choose Clear"))
                                    .font_family(EDITORIAL_SANS)
                                    .text_size(px(12.0))
                                    .text_color(move || rgb(pal().text_secondary)),
                            )
                    },
                )),
        )
        .child(split_divider(kit, light_mode))
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .child(
                    when(
                        move || mode.get() != BrowseMode::RadioStage,
                        move || crate::guide::header::desktop_header(store, kit, touch, light_mode),
                    )
                    .otherwise(move || super::radio_stage::stage(store, kit, touch, light_mode)),
                )
                // Contextual Live TV actions (borderless, zero overlap with header channel row)
                .child(when(
                    move || {
                        mode.get() == BrowseMode::LiveTv || mode.get() == BrowseMode::Schedule
                    },
                    move || {
                        let is_fav = move || {
                            (store.hooks().playing_channel)()
                                .is_some_and(|ch| (store.hooks().favorites_contains)(ch))
                        };
                        let sched_open = move || mode.get() == BrowseMode::Schedule;
                        view()
                            .absolute()
                            .right(px(24.0))
                            .top(move || {
                                px(layout::desktop_preview(
                                    crate::kit::viewport::size().width.0,
                                    crate::kit::viewport::size().height.0,
                                )
                                .3 + 30.0)
                            })
                            .flex_row()
                            .items_center()
                            .gap(px(6.0))
                            .child(when(
                                move || (store.hooks().playing_channel)().is_some(),
                                move || {
                                    view()
                                        .role(AccessibilityRole::Button)
                                        .accessible(true)
                                        .label(move || tr("Favorites").to_owned())
                                        .cursor(Cursor::Pointer)
                                        .h(px(28.0))
                                        .px(px(10.0))
                                        .rounded(px(8.0))
                                        .items_center()
                                        .justify_center()
                                        .bg(move || {
                                            if is_fav() {
                                                tint(ZAP_GOLD, 0x24)
                                            } else {
                                                let p = pal();
                                                tint(p.resting_rgb, p.resting_alpha)
                                            }
                                        })
                                        .hover(|s| s.bg(tint(ZAP_GOLD, 0x22)))
                                        .on_press(move || {
                                            touch.notify();
                                            (store.hooks().player_action)(
                                                iptv_presentation::play_bar::Control::Favorite,
                                            );
                                        })
                                        .child(
                                            text(move || {
                                                if is_fav() {
                                                    format!("★ {}", tr("Favorites"))
                                                } else {
                                                    format!("☆ {}", tr("Favorites"))
                                                }
                                            })
                                            .font_family(EDITORIAL_SANS)
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_size(px(11.5))
                                            .text_color(move || {
                                                if is_fav() {
                                                    rgb(pal().accent_gold)
                                                } else {
                                                    rgb(pal().text_secondary)
                                                }
                                            }),
                                        )
                                },
                            ))
                            .child(
                                view()
                                    .test_id("live-tv-schedule-toggle")
                                    .role(AccessibilityRole::Button)
                                    .accessible(true)
                                    .label(move || tr("Schedule").to_owned())
                                    .cursor(Cursor::Pointer)
                                    .h(px(28.0))
                                    .px(px(10.0))
                                    .rounded(px(8.0))
                                    .items_center()
                                    .justify_center()
                                    .bg(move || {
                                        let p = pal();
                                        if sched_open() {
                                            tint(p.accent_cyan, 0x26)
                                        } else {
                                            tint(p.resting_rgb, p.resting_alpha)
                                        }
                                    })
                                    .hover(|s| s.bg(tint(ZAP_CYAN, 0x22)))
                                    .on_press(move || {
                                        touch.notify();
                                        if mode.get_untracked() == BrowseMode::Schedule {
                                            mode.set(BrowseMode::LiveTv);
                                        } else {
                                            mode.set(BrowseMode::Schedule);
                                        }
                                    })
                                    .child(
                                        text(move || tr("Schedule"))
                                            .font_family(EDITORIAL_SANS)
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_size(px(11.5))
                                            .text_color(move || {
                                                let p = pal();
                                                if sched_open() {
                                                    rgb(p.accent_cyan)
                                                } else {
                                                    rgb(p.text_secondary)
                                                }
                                            }),
                                    ),
                            )
                    },
                ))
                .child(when(
                    move || mode.get() == BrowseMode::Schedule,
                    move || {
                        view()
                            .absolute()
                            .left(px(0.0))
                            .right(px(0.0))
                            .bottom(px(0.0))
                            .top(move || {
                                px(layout::desktop_preview(
                                    crate::kit::viewport::size().width.0,
                                    crate::kit::viewport::size().height.0,
                                )
                                .3 + 74.0)
                            })
                            .bg(move || rgb(pal().window))
                            .child(render_schedule())
                    },
                )),
        )
            }),
        )
}

/// macOS-style Dropdown Category/Playlist Picker (zero horizontal scrolling, zero clipped names).
fn categories(
    store: GuideStore,
    kit: Kit,
    touch: TouchHook,
    mode: Signal<BrowseMode>,
    query: Signal<String>,
    open: Signal<bool>,
    light_mode: Signal<bool>,
) -> impl IntoElement {
    let pal = move || kit.with_theme(|t| t.desktop_palette(light_mode.get()));
    let active_label = move || {
        (store.hooks().guide_data)();
        let cur = store.list_entry();
        let catalog = (store.hooks().catalog)();
        let raw = crate::kit::listing_labels::entry_name(cur, &*catalog);
        cards::short_group_label(&raw)
    };
    view()
        .px(px(14.0))
        .pb(px(10.0))
        .gap(px(6.0))
        .border_b(px(1.0))
        .border_color(move || {
            let p = pal();
            tint(p.border_rgb, p.border_alpha)
        })
        .flex_shrink_0()
        .child(
            view()
                .test_id("desktop-category-dropdown")
                .role(AccessibilityRole::Button)
                .accessible(true)
                .label(active_label)
                .cursor(Cursor::Pointer)
                .h(px(32.0))
                .px(px(10.0))
                .rounded(px(8.0))
                .bg(move || {
                    let p = pal();
                    if open.get() {
                        tint(p.accent_cyan, 0x20)
                    } else {
                        rgb(p.input_bg)
                    }
                })
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .hover(|s| s.bg(tint(0xFFFFFF, 0x12)))
                .on_press(move || {
                    touch.notify();
                    open.set(!open.get_untracked());
                })
                .child(image(layers_icon_svg()).w(px(13.0)).h(px(13.0)))
                .child(
                    text(active_label)
                        .flex_1()
                        .number_of_lines(1)
                        .text_overflow(nsh_core::EllipsizeMode::Tail)
                        .font_family(EDITORIAL_SANS)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_size(px(12.0))
                        .text_color(move || rgb(pal().text_primary)),
                )
                .child(
                    text(move || if open.get() { "▴" } else { "▾" })
                        .font_family(EDITORIAL_SANS)
                        .text_size(px(11.0))
                        .text_color(move || rgb(pal().text_secondary)),
                ),
        )
        .child(when(
            move || open.get(),
            move || {
                scroll()
                    .max_h(px(260.0))
                    .rounded(px(9.0))
                    .border(px(1.0))
                    .border_color(move || {
                        let p = pal();
                        tint(p.border_rgb, p.border_alpha)
                    })
                    .bg(move || {
                        let p = pal();
                        if p.light {
                            rgb(p.card)
                        } else {
                            tint(p.card, 0xF5)
                        }
                    })
                    .child(dynamic(move || {
                        (store.hooks().guide_data)();
                        let entries = (store.hooks().visible_entries)();
                        let catalog = (store.hooks().catalog)();
                        view()
                            .p(px(4.0))
                            .gap(px(2.0))
                            .children((0..entries.len()).filter_map(move |at| {
                                let entry = entries.entry(at)?;
                                let label =
                                    crate::kit::listing_labels::entry_name(entry, &*catalog);
                                if entry == iptv_presentation::lists::FAVORITES
                                    || entry == iptv_presentation::lists::RECENT
                                    || (entry != iptv_presentation::lists::ALL
                                        && cards::is_radio_group_label(&label)
                                            != (mode.get() == BrowseMode::RadioStage))
                                {
                                    return None;
                                }
                                let selected = move || store.list_entry() == entry;
                                let display = cards::short_group_label(&label);
                                Some(
                                    view()
                                        .role(AccessibilityRole::Option)
                                        .accessible(true)
                                        .label(display.clone())
                                        .accessibility_state(move || AccessibilityState {
                                            selected: selected(),
                                            ..Default::default()
                                        })
                                        .cursor(Cursor::Pointer)
                                        .h(px(32.0))
                                        .px(px(10.0))
                                        .rounded(px(7.0))
                                        .flex_row()
                                        .items_center()
                                        .gap(px(8.0))
                                        .bg(move || {
                                            let p = pal();
                                            if selected() {
                                                if p.light {
                                                    tint(0x000000, 0x0E)
                                                } else {
                                                    tint(0xFFFFFF, 0x14)
                                                }
                                            } else {
                                                rgba(0)
                                            }
                                        })
                                        .hover(|s| s.bg(tint(0x888888, 0x14)))
                                        .on_press(move || {
                                            touch.notify();
                                            query.set(String::new());
                                            open.set(false);
                                            (store.hooks().activate_entry)(entry);
                                        })
                                        .child(
                                            text(display)
                                                .flex_1()
                                                .number_of_lines(1)
                                                .text_overflow(nsh_core::EllipsizeMode::Tail)
                                                .font_family(EDITORIAL_SANS)
                                                .font_weight(if selected() {
                                                    FontWeight::BOLD
                                                } else {
                                                    FontWeight::MEDIUM
                                                })
                                                .text_size(px(12.0))
                                                .text_color(move || rgb(pal().text_primary)),
                                        )
                                        .child(when(selected, move || {
                                            text("✓")
                                                .font_family(EDITORIAL_SANS)
                                                .font_weight(FontWeight::BOLD)
                                                .text_size(px(11.5))
                                                .text_color(move || rgb(pal().text_primary))
                                        })),
                                )
                            }))
                            // Low-frequency power-user playlist import tucked cleanly into the dropdown footer
                            .child(
                                view()
                                    .h(px(1.0))
                                    .mx(px(6.0))
                                    .my(px(4.0))
                                    .bg(move || {
                                        let p = pal();
                                        tint(p.border_rgb, p.border_alpha)
                                    }),
                            )
                            .child(
                                view()
                                    .test_id("dropdown-add-playlist")
                                    .role(AccessibilityRole::Button)
                                    .accessible(true)
                                    .label(move || tr("Add playlist").to_owned())
                                    .cursor(Cursor::Pointer)
                                    .h(px(32.0))
                                    .px(px(10.0))
                                    .rounded(px(7.0))
                                    .flex_row()
                                    .items_center()
                                    .gap(px(6.0))
                                    .hover(|s| s.bg(tint(0x888888, 0x14)))
                                    .on_press(move || {
                                        touch.notify();
                                        open.set(false);
                                        (store.hooks().tap_rail)(usize::MAX);
                                    })
                                    .child(
                                        text("+")
                                            .font_family(EDITORIAL_SANS)
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_size(px(13.0))
                                            .text_color(move || rgb(pal().text_secondary)),
                                    )
                                    .child(
                                        text(move || tr("Add playlist"))
                                            .font_family(EDITORIAL_SANS)
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_size(px(12.0))
                                            .text_color(move || rgb(pal().text_secondary)),
                                    ),
                            )
                    }))
            },
        ))
}

#[cfg(test)]
mod ranking_tests {
    use super::*;

    fn fast(ms: u32) -> ChannelHealthEntry {
        ChannelHealthEntry {
            status: HealthStatus::Fast,
            latency_ms: ms,
            checked_at_unix: 0,
            from_community: false,
            votes: 0,
        }
    }

    fn slow(ms: u32) -> ChannelHealthEntry {
        ChannelHealthEntry {
            status: HealthStatus::Slow,
            latency_ms: ms,
            checked_at_unix: 0,
            from_community: false,
            votes: 0,
        }
    }

    #[test]
    fn prefers_4k_fast_zh_flagship_over_alphabetical_foreign_channel() {
        let fast_ando = fast(128);
        let fast_hunan = fast(140);
        let slow_cctv = slow(3800);

        let ando_key = smart_channel_rank_key(RankSignals {
            name: "Ando TV",
            group: "International",
            lang: "en",
            has_logo: false,
            has_live_epg: false,
            favorite: false,
            health: Some(&fast_ando),
            prefer_zh: true,
            original_pos: 0,
        });
        let hunan_4k_key = smart_channel_rank_key(RankSignals {
            name: "湖南卫视 4K",
            group: "央视与卫视",
            lang: "zh",
            has_logo: true,
            has_live_epg: true,
            favorite: false,
            health: Some(&fast_hunan),
            prefer_zh: true,
            original_pos: 15,
        });
        let slow_cctv_key = smart_channel_rank_key(RankSignals {
            name: "CCTV-14",
            group: "央视与卫视",
            lang: "zh",
            has_logo: false,
            has_live_epg: false,
            favorite: false,
            health: Some(&slow_cctv),
            prefer_zh: true,
            original_pos: 2,
        });
        assert!(
            hunan_4k_key < ando_key,
            "4K fast Chinese flagship should rank above alphabetical foreign channel"
        );
        assert!(
            ando_key < slow_cctv_key,
            "verified fast channel should rank above slow 3.8s channel"
        );
    }
}
