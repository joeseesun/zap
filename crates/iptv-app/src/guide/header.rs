//! The guide's player and program details. Desktop details follow the playing
//! channel; the TV guide follows focus. The persistent video layer uses the
//! same rectangle through `panels::preview_rect`.

use crate::kit::i18n::{tr, trf};

use iptv_core::guide::Schedule;
use std::time::Duration;

use nsh_core::prelude::*;

use crate::guide::panels::{PREVIEW_MARGIN, PREVIEW_RADIUS};
use crate::host::{CaptionMode, CaptionSnapshot};
use crate::kit::facts::{Kit, TouchHook};
use crate::kit::fonts::{EDITORIAL_SANS, HEADER_BODY, HEADER_TIMES, SANS};
use crate::kit::layout::{COLUMN_GAP, DETAILS_GAP, MAX_TIMES_LINES, TIMES_GAP, TIMES_PROGRESS_W};
use crate::kit::scale::Scale;
use crate::stores::guide::GuideStore;
use crate::theme::{
    BRIGHT_TEXT, FOCUSED_CELL, FOCUSED_TEXT, GLASS_BG_ALPHA, GLASS_TOP_ALPHA, RECORDING,
    RESTING_ALPHA, SURFACE_BORDER_ALPHA, TEXT_SECONDARY_ALPHA, TS_HERO, ZAP_CRIMSON, ZAP_CYAN,
};
use crate::{ViewMode, clock, tint};
use iptv_core::guide::{Airing, Listing, Program};
use iptv_presentation::guide::Pane;

const WHITE: u32 = 0xFFFFFF;
/// The progress bar on the times line (at full size: it, the type and the
/// gaps scale with the grid, `scale.rs`).
const PROGRESS_H: f32 = 4.0;
/// Lines of description under the times.
const BODY_LINES: u32 = 4;
/// The opaque ring that rounds the video's corners in the preview.
const RING: f32 = 12.0;

fn secondary() -> Rgba {
    tint(WHITE, TEXT_SECONDARY_ALPHA)
}

/// The focused program: data version (a schedule swap re-renders even on
/// equal minutes), now, row, catalog channel, program. `None` on an
/// empty list.
type Focused = Option<(u64, i32, usize, usize, Program)>;

/// Its times, in our words.
fn span(p: Program) -> String {
    format!("{} – {}", clock(p.start), clock(p.end))
}

/// How far along it is, in our words.
fn left(now: i32, p: Program) -> String {
    let timing = iptv_presentation::player_info::ProgramTiming::in_guide(p, now);
    match timing.airing {
        Airing::Live => trf(
            "{minutes} min left",
            &[("minutes", timing.minutes_remaining.into())],
        ),
        Airing::Upcoming => trf(
            "in {minutes} min",
            &[("minutes", timing.minutes_remaining.into())],
        ),
        Airing::Ended => tr("ended").to_owned(),
    }
}

fn hero_ambient_svg() -> nsh_core::element::ImageSrc {
    nsh_core::element::ImageSrc::svg_markup(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1200 280" preserveAspectRatio="xMidYMid slice">
  <defs>
    <radialGradient id="hbg1" cx="18%" cy="42%" r="54%">
      <stop offset="0%" stop-color="#FF832B" stop-opacity="0.18"/>
      <stop offset="56%" stop-color="#D94808" stop-opacity="0.06"/>
      <stop offset="100%" stop-color="#0B0A0D" stop-opacity="0"/>
    </radialGradient>
    <radialGradient id="hbg2" cx="84%" cy="22%" r="48%">
      <stop offset="0%" stop-color="#FBBF24" stop-opacity="0.10"/>
      <stop offset="100%" stop-color="#0B0A0D" stop-opacity="0"/>
    </radialGradient>
    <linearGradient id="hfade" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0%" stop-color="#0B0A0D" stop-opacity="0"/>
      <stop offset="82%" stop-color="#0B0A0D" stop-opacity="0.18"/>
      <stop offset="100%" stop-color="#0B0A0D" stop-opacity="0.96"/>
    </linearGradient>
  </defs>
  <rect width="1200" height="280" fill="url(#hbg1)"/>
  <rect width="1200" height="280" fill="url(#hbg2)"/>
  <rect width="1200" height="280" fill="url(#hfade)"/>
</svg>"##,
    )
}

fn preview_vignette_svg() -> nsh_core::element::ImageSrc {
    nsh_core::element::ImageSrc::svg_markup(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100" preserveAspectRatio="none">
  <defs>
    <linearGradient id="pvig" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0%" stop-color="#07080B" stop-opacity="0"/>
      <stop offset="60%" stop-color="#07080B" stop-opacity="0.10"/>
      <stop offset="100%" stop-color="#07080B" stop-opacity="0.82"/>
    </linearGradient>
  </defs>
  <rect width="100" height="100" fill="url(#pvig)"/>
</svg>"##,
    )
}

fn preview(
    store: GuideStore,
    kit: Kit,
    touch: TouchHook,
    size: Scale,
    preview_caption: Signal<CaptionSnapshot>,
) -> impl IntoElement {
    // Transparent while something plays: the video layer sits under this
    // rectangle in guide mode. A tap opens full screen.
    let idle = move || !(store.hooks().has_active_playback)();
    let focused = move || kit.keys_shown() && store.focus_pane() == Pane::Preview;
    let controls = signal(true);
    let generation = stored(0u64);
    let show_controls = move || {
        controls.set(true);
        let next = generation.with(|g| {
            *g += 1;
            *g
        });
        let _task = set_timeout(Duration::from_secs(3), move || {
            if generation.with(|g| *g == next) {
                controls.set(false);
            }
        });
    };
    let caption_menu = signal(false);
    view()
        .test_id("guide-preview")
        .role(AccessibilityRole::Button)
        .label(move || tr("Back to the player"))
        .accessibility_state(move || AccessibilityState {
            selected: focused(),
            disabled: idle(),
            ..Default::default()
        })
        .border(px(2.0))
        .border_color(move || {
            if focused() {
                tint(kit.with_theme(|t| t.accent.light), 255)
            } else {
                tint(WHITE, SURFACE_BORDER_ALPHA)
            }
        })
        .w(move || px((store.hooks().guide_header)().preview.0))
        .h(move || px((store.hooks().guide_header)().preview.1))
        .rounded(px(PREVIEW_RADIUS))
        .overflow_hidden()
        .bg(move || {
            let cell = kit.with_theme(|t| t.guide().cell);
            if idle() {
                crate::guide::panels::grid_fill(store, cell)
            } else {
                tint(cell, 0)
            }
        })
        .items_center()
        .justify_center()
        .on_mouse_move(move |_: &MouseEvent| show_controls())
        .on_press(move |event: &PressEvent| {
            touch.notify();
            if !idle() {
                let hooks = store.hooks();
                if !crate::kit::layout::desktop_browse() || event.clicks == 2 {
                    (hooks.enter_fullscreen)();
                    (hooks.show_playing_panel)();
                    if crate::host::DESKTOP {
                        let window = nsh_core::element::desktop::current_window();
                        let already_full = window
                            .state()
                            .is_some_and(|s| s.mode == nsh_core::desktop::WindowMode::FullScreen);
                        if !already_full {
                            window.set_mode(nsh_core::desktop::WindowMode::FullScreen);
                        }
                    }
                } else if crate::kit::layout::desktop_browse() {
                    (hooks.player_action)(iptv_presentation::play_bar::Control::PlayPause);
                    show_controls();
                }
            }
        })
        .child(
            view()
                .absolute()
                .left(px(0.0))
                .right(px(0.0))
                .bottom(px(0.0))
                .h(percentage(0.42))
                .pointer_events(PointerEvents::None)
                .child(svg(preview_vignette_svg()).absolute().inset_0()),
        )
        .child(
            text(move || if idle() { tr("Nothing playing") } else { "" })
                .font_family(EDITORIAL_SANS)
                .text_size(move || size.text_px(HEADER_TIMES))
                .text_color(secondary()),
        )
        .child(when(
            move || !idle(),
            move || {
                crate::kit::captions::subtitle_text(
                    preview_caption,
                    caption_menu,
                    move || (store.hooks().guide_header)().preview.1,
                    move || {
                        if controls.get() || (store.hooks().paused)() {
                            64.0
                        } else {
                            20.0
                        }
                    },
                )
            },
        ))
        .child(when(
            move || !idle() && (controls.get() || caption_menu.get() || (store.hooks().paused)()),
            move || {
                use crate::kit::ui_kit::icons::{self, Icon};
                use iptv_presentation::play_bar::Control;
                view()
                    .test_id("preview-controls")
                    .absolute()
                    .left(px(14.0))
                    .right(px(14.0))
                    .bottom(px(10.0))
                    .h(px(40.0))
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .children(
                        [
                            Control::PlayPause,
                            Control::Volume,
                            Control::Tracks,
                            Control::More,
                            Control::Fullscreen,
                        ]
                        .map(move |control| {
                            let is_cc_active = move || {
                                control == Control::Tracks && caption_menu.get()
                            };
                            view()
                                .role(AccessibilityRole::Button)
                                .accessible(true)
                                .label(move || match control {
                                    Control::PlayPause if (store.hooks().paused)() => tr("Play"),
                                    Control::PlayPause => tr("Pause"),
                                    Control::Volume => tr("Volume"),
                                    Control::Tracks => tr("Bilingual captions"),
                                    Control::More => tr("More options"),
                                    _ => tr("Full screen"),
                                })
                                .cursor(Cursor::Pointer)
                                .w(px(36.0))
                                .h(px(36.0))
                                .rounded(px(7.0))
                                .items_center()
                                .justify_center()
                                .bg(move || {
                                    if is_cc_active() {
                                        tint(ZAP_CYAN, 0x38)
                                    } else {
                                        tint(0x000000, 0x99)
                                    }
                                })
                                .hover(|s| s.bg(tint(0xFFFFFF, 0x30)))
                                .on_press(move || {
                                    show_controls();
                                    if control == Control::Tracks {
                                        caption_menu.set(!caption_menu.get_untracked());
                                    } else {
                                        caption_menu.set(false);
                                        if control == Control::Fullscreen {
                                            (store.hooks().enter_fullscreen)();
                                            if crate::host::DESKTOP {
                                                let window =
                                                    nsh_core::element::desktop::current_window();
                                                let already_full = window.state().is_some_and(|s| {
                                                    s.mode == nsh_core::desktop::WindowMode::FullScreen
                                                });
                                                if !already_full {
                                                    window.set_mode(
                                                        nsh_core::desktop::WindowMode::FullScreen,
                                                    );
                                                }
                                            }
                                        } else {
                                            (store.hooks().player_action)(control);
                                        }
                                    }
                                })
                                .child(
                                    svg(move || {
                                        icons::src(match control {
                                            Control::PlayPause if (store.hooks().paused)() => {
                                                Icon::Play
                                            }
                                            Control::PlayPause => Icon::Pause,
                                            Control::Volume => Icon::Volume,
                                            Control::Tracks => Icon::Subtitles,
                                            Control::More => Icon::More,
                                            _ => Icon::FullScreen,
                                        })
                                    })
                                    .w(px(20.0))
                                    .h(px(20.0))
                                    .text_color(move || {
                                        rgb(if is_cc_active() {
                                            ZAP_CYAN
                                        } else {
                                            BRIGHT_TEXT
                                        })
                                    }),
                                )
                        }),
                    )
            },
        ))
}

/// Rounds the video's corners: a ring of the window color whose inner edge
/// is the preview's rounded rectangle (guide mode only).
fn preview_ring(store: GuideStore, kit: Kit) -> impl IntoElement {
    view()
        .absolute()
        .left(px(PREVIEW_MARGIN - RING))
        .top(px(PREVIEW_MARGIN - RING))
        .w(move || px((store.hooks().guide_header)().preview.0 + 2.0 * RING))
        .h(move || px((store.hooks().guide_header)().preview.1 + 2.0 * RING))
        .border(px(RING))
        .rounded(px(PREVIEW_RADIUS + RING))
        .border_color(move || rgb(kit.with_theme(|t| t.background.window)))
        .opacity(move || {
            let shown =
                (store.hooks().mode)() == ViewMode::Guide && (store.hooks().has_active_playback)();
            if shown { 1.0_f32 } else { 0.0 }
        })
        .pointer_events(PointerEvents::None)
}

/// Keys closer together than this are a held key: the description waits
/// for them to pause.
const SETTLE: Duration = Duration::from_millis(160);

/// The focused program as the description shows it: at once after a
/// pause, blank while keys repeat (a held key moves the focus 15–20 times a
/// second, and laying out four lines of description each time costs a TV
/// box more than the rest of the move), then the program the keys
/// stopped on.
fn settled(store: GuideStore, program: Memo<Focused>) -> Signal<Focused> {
    let shown = signal(program.get_untracked());
    let last = stored(None::<u64>);
    let generation = stored(0_u32);
    effect(move || {
        let p = program.get();
        let now = (store.hooks().now_ms)();
        let held = last
            .with(|l| l.replace(now))
            .is_some_and(|t| now.saturating_sub(t) < SETTLE.as_millis() as u64);
        let g = generation.with(|g| {
            *g += 1;
            *g
        });
        if !held {
            shown.set(p);
            return;
        }
        if shown.with_untracked(Option::is_some) {
            shown.set(None);
        }
        let _task = set_timeout(SETTLE, move || {
            if generation.with(|now| *now == g) {
                shown.set(program.get_untracked());
            }
        });
    });
    shown
}

/// Clean channel name and `{playlist} · {group}` source line for catalog index `channel`.
fn channel_labels(
    catalog: &dyn Schedule,
    channel: usize,
    single_playlist: Option<&str>,
) -> (String, String) {
    if channel >= catalog.channel_count() {
        return (String::new(), String::new());
    }
    let playlist = catalog.channel_playlist(channel).or(single_playlist);
    let group = catalog
        .channel_group_label(channel)
        .map(crate::kit::listing_labels::group);
    let source = match (playlist.filter(|name| !name.is_empty()), group) {
        (Some(playlist), Some(group)) if !group.is_empty() => format!("{playlist} · {group}"),
        (Some(playlist), _) => playlist.to_owned(),
        (None, group) => group.unwrap_or_default(),
    };
    (catalog.channel_name(channel), source)
}

fn details(
    store: GuideStore,
    kit: Kit,
    touch: TouchHook,
    program: Memo<Focused>,
    size: Scale,
    preview_caption: Signal<CaptionSnapshot>,
    light_mode: Option<Signal<bool>>,
) -> impl IntoElement {
    let is_light = move || light_mode.is_some_and(|s| s.get());
    let pal = move || kit.with_theme(|t| t.desktop_palette(is_light()));
    let settled = settled(store, program);
    // Read once per focused program (a stored guide reads it from disk).
    let description = computed(move || {
        (store.hooks().guide_pages)();
        settled.with(|p| {
            let (_, _, _, ch, p) = (*p)?;
            let catalog = (store.hooks().catalog)();
            program_description(&*catalog, ch, p)
        })
    });
    let favorite = move || {
        program
            .with(|p| p.map(|p| p.3))
            .is_some_and(|ch| (store.hooks().favorites_contains)(ch))
    };
    let live =
        move || program.with(|p| p.is_some_and(|(_, now, _, _, p)| p.airing(now) == Airing::Live));
    let single_playlist = computed(move || {
        (store.hooks().library_version)();
        (store.hooks().single_playlist_name)()
    });
    let channel = computed(move || program.with(|p| p.map(|p| p.3)));
    let labels = computed(move || {
        (store.hooks().data_version)();
        channel.get().map_or_else(
            || (String::new(), String::new()),
            |channel| {
                single_playlist.with(|playlist| {
                    channel_labels(&*(store.hooks().catalog)(), channel, playlist.as_deref())
                })
            },
        )
    });
    let menu_label = computed(|| tr("More options").to_owned());
    let open_program_menu = move || {
        if program.with(Option::is_some) && !(store.hooks().inline_order_open)() {
            touch.notify();
            // The program on screen, not a groups column step still owed.
            let hooks = store.hooks();
            (hooks.forgo_preview)();
            (hooks.open_menu)();
        }
    };
    let desktop_editorial = crate::host::DESKTOP && idiom() != nsh_core::platform::Idiom::Tv;
    view()
        .test_id("guide-header-details")
        .flex_1()
        // A compact header gives it less room than its lines want: clip them
        // (the header grows for the channel, title and times).
        .overflow_hidden()
        .justify_start()
        .px(move || size.px(if desktop_editorial { 12.0 } else { 22.0 }))
        .py(move || size.px(if desktop_editorial { 8.0 } else { 16.0 }))
        .rounded(px(14.0))
        .border(px(if desktop_editorial { 0.0 } else { 1.0 }))
        .border_color(tint(WHITE, GLASS_TOP_ALPHA))
        .bg(move || {
            if desktop_editorial {
                tint(0x07080B, 0x00)
            } else {
                tint(kit.with_theme(|t| t.background.panel), GLASS_BG_ALPHA)
            }
        })
        .gap(move || size.px(DETAILS_GAP + 4.0))
        .child(
            view()
                .flex_row()
                .items_center()
                .pr(px(if desktop_editorial { 172.0 } else { 0.0 }))
                .gap(move || size.px(10.0))
                .child(when(live, move || {
                    view()
                        .px(px(8.0))
                        .py(px(2.0))
                        .rounded(px(5.0))
                        .bg(rgb(RECORDING))
                        .child(
                            text(tr("LIVE"))
                                .font_family(SANS)
                                .font_weight(FontWeight::BOLD)
                                .text_size(px(11.0))
                                .text_color(rgb(WHITE)),
                        )
                }))
                .child(
                    text(move || {
                        labels.with(|labels| {
                            if desktop_editorial && !labels.1.is_empty() {
                                let short = labels
                                    .1
                                    .rsplit(" · ")
                                    .next()
                                    .unwrap_or(&labels.1)
                                    .trim();
                                if short.is_empty() || short == labels.0 {
                                    labels.0.clone()
                                } else {
                                    format!("{}  ·  {short}", labels.0)
                                }
                            } else {
                                labels.0.clone()
                            }
                        })
                    })
                    .test_id("guide-header-channel")
                    .flex_1()
                    .min_w(px(0.0))
                    .number_of_lines(1)
                    .font_family(SANS)
                    .font_weight(FontWeight::BOLD)
                    .text_size(move || size.text_px(HEADER_TIMES))
                    .text_color(move || {
                        if is_light() {
                            rgb(pal().text_secondary)
                        } else {
                            tint(WHITE, TEXT_SECONDARY_ALPHA)
                        }
                    }),
                )
                .child(when(
                    move || !desktop_editorial && labels.with(|labels| !labels.1.is_empty()),
                    move || {
                        view()
                            .px(px(10.0))
                            .py(px(3.0))
                            .rounded(px(999.0))
                            .bg(tint(WHITE, RESTING_ALPHA))
                            .border(px(1.0))
                            .border_color(tint(WHITE, SURFACE_BORDER_ALPHA))
                            .child(
                                text(move || labels.with(|labels| labels.1.clone()))
                                    .test_id("guide-header-source")
                                    .max_w(px(260.0))
                                    .number_of_lines(1)
                                    .font_family(SANS)
                                    .text_size(px(12.0))
                                    .text_color(tint(WHITE, TEXT_SECONDARY_ALPHA)),
                            )
                    },
                ))
                .child(when(
                    move || !desktop_editorial,
                    move || {
                        text(move || if favorite() { "★" } else { "" })
                            .test_id("guide-header-favorite")
                            .flex_shrink_0()
                            .text_size(move || size.text_px(HEADER_TIMES))
                            .text_color(move || rgb(kit.with_theme(|t| t.accent.light)))
                    },
                )),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(move || size.px(TIMES_GAP))
                .child(dynamic(move || {
                    let menu_label = menu_label.get();
                    text(move || {
                        program.with(|p| {
                            p.map_or_else(String::new, |(_, _, _, ch, p)| {
                                let catalog = (store.hooks().catalog)();
                                match catalog.listing(ch, p) {
                                    Some(Listing::Gap) => catalog.channel_name(ch),
                                    other => crate::kit::listing_labels::listing(other),
                                }
                            })
                        })
                    })
                    .test_id("guide-header-program")
                    .on_long_press(open_program_menu)
                    .on_context_menu(move |_: &nsh_core::ContextMenuEvent| open_program_menu())
                    .accessibility_actions(vec![nsh_core::AccessibilityActionDef {
                        name: "longpress".into(),
                        label: Some(menu_label.into()),
                    }])
                    .on_accessibility_action(move |action: &str| {
                        if action == "longpress" {
                            open_program_menu();
                        }
                    })
                    .accessibility_elements_hidden(move || program.with(Option::is_none))
                    .flex_1()
                    .min_w(px(0.0))
                    .number_of_lines(1)
                    .font_family(EDITORIAL_SANS)
                    .font_weight(FontWeight::BOLD)
                    .text_size(move || {
                        size.text_px(if desktop_editorial { 31.0 } else { TS_HERO })
                    })
                    .text_color(move || rgb(pal().text_primary))
                })),
        )
        .child(when(
            move || {
                cfg!(feature = "test-support")
                    || program.with(|p| {
                        p.is_some_and(|(_, _, _, ch, p)| {
                            !matches!(
                                (store.hooks().catalog)().listing(ch, p),
                                Some(Listing::Gap) | None
                            )
                        })
                    })
            },
            move || {
                // Times, progress and minutes left wrap in compact windows (hidden on EPG-less live streams).
                view()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap(move || size.px(TIMES_GAP))
                    .child(
                        text(move || program.with(|p| p.map(|p| span(p.4)).unwrap_or_default()))
                            .max_w(percentage(1.0))
                            .number_of_lines(MAX_TIMES_LINES)
                            .font_family(SANS)
                            .text_size(move || size.text_px(HEADER_TIMES))
                            .text_color(move || rgb(pal().text_primary)),
                    )
                    .child(
                        view()
                            .w(move || {
                                px(if live() {
                                    size.of(TIMES_PROGRESS_W)
                                } else {
                                    0.0
                                })
                            })
                            .h(move || size.px(PROGRESS_H))
                            .rounded(move || size.px(PROGRESS_H / 2.0))
                            .bg(move || {
                                if is_light() {
                                    tint(0x000000, 0x16)
                                } else {
                                    tint(WHITE, RESTING_ALPHA * 3)
                                }
                            })
                            .child(
                                view()
                                    .h_full()
                                    .rounded(move || size.px(PROGRESS_H / 2.0))
                                    .w(move || {
                                        let done = program.with(|p| {
                                            p.map_or(0.0, |(_, now, _, _, p)| {
                                                iptv_presentation::player_info::ProgramTiming::in_guide(
                                                    p, now,
                                                )
                                                .progress
                                            })
                                        });
                                        px(if live() {
                                            size.of(TIMES_PROGRESS_W) * done
                                        } else {
                                            0.0
                                        })
                                    })
                                    .bg(move || rgb(pal().accent_cyan)),
                            ),
                    )
                    .child(
                        text(move || {
                            program
                                .with(|p| p.map(|(_, now, _, _, p)| left(now, p)).unwrap_or_default())
                        })
                        .max_w(percentage(1.0))
                        .number_of_lines(MAX_TIMES_LINES)
                        .font_family(SANS)
                        .text_size(move || size.text_px(HEADER_TIMES))
                        .text_color(move || {
                            if is_light() {
                                rgb(pal().text_secondary)
                            } else {
                                secondary()
                            }
                        }),
                    )
            },
        ))
        .child(
            text(move || {
                description.get().filter(|d| !d.trim().is_empty()).unwrap_or_default()
            })
            .number_of_lines(if desktop_editorial { 2 } else { BODY_LINES })
            .font_family(EDITORIAL_SANS)
            .text_size(move || size.text_px(if desktop_editorial { 14.5 } else { HEADER_BODY }))
            .text_color(move || {
                if is_light() {
                    rgb(pal().text_secondary)
                } else {
                    secondary()
                }
            }),
        )
        .child(when(
            move || {
                !crate::kit::layout::desktop_browse()
                    && crate::host::DESKTOP
                    && idiom() != nsh_core::platform::Idiom::Tv
            },
            move || {
                let cap_on = move || preview_caption.with(|s| s.enabled);
                let cap_mode_text = move || {
                    preview_caption.with(|s| {
                        if s.source_lang == "zh" {
                            tr("Single language")
                        } else {
                            match s.mode {
                                CaptionMode::Bilingual => tr("Bilingual"),
                                CaptionMode::ChineseOnly => tr("Chinese only"),
                                CaptionMode::OriginalOnly => tr("Original only"),
                            }
                        }
                    })
                };
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(10.0))
                    .pt(px(4.0))
                    .child(
                        view()
                            .role(AccessibilityRole::Button)
                            .accessible(true)
                            .label(move || tr("Watch fullscreen").to_owned())
                            .cursor(Cursor::Pointer)
                            .px(px(16.0))
                            .py(px(8.0))
                            .rounded(px(999.0))
                            .border(px(1.0))
                            .border_color(tint(WHITE, 0x00))
                            .bg(rgb(FOCUSED_CELL))
                            .hover(|s| s.bg(rgb(WHITE)))
                            .on_press(move || {
                                touch.notify();
                                let hooks = store.hooks();
                                if (hooks.has_active_playback)() {
                                    (hooks.enter_fullscreen)();
                                    (hooks.show_playing_panel)();
                                } else {
                                    (hooks.watch_focused)();
                                }
                            })
                            .child(
                                text(move || format!("▶  {}", tr("Watch fullscreen")))
                                    .font_family(EDITORIAL_SANS)
                                    .font_weight(FontWeight::BOLD)
                                    .text_size(px(13.0))
                                    .text_color(rgb(FOCUSED_TEXT)),
                            ),
                    )
                    .child(
                        view()
                            .test_id("hero-bilingual-captions")
                            .role(AccessibilityRole::Button)
                            .accessible(true)
                            .label(move || tr("Bilingual captions").to_owned())
                            .cursor(Cursor::Pointer)
                            .px(px(14.0))
                            .py(px(8.0))
                            .rounded(px(999.0))
                            .bg(move || {
                                if cap_on() {
                                    rgb(if crate::kit::layout::app_icon_crimson() {
                                        ZAP_CRIMSON
                                    } else {
                                        ZAP_CYAN
                                    })
                                } else {
                                    tint(WHITE, RESTING_ALPHA)
                                }
                            })
                            .hover(|s| s.opacity(0.88))
                            .on_press(move || {
                                touch.notify();
                                crate::host::toggle_captions();
                                preview_caption.set(crate::host::caption_snapshot());
                            })
                            .child(
                                text(move || tr("Bilingual captions"))
                                    .font_family(EDITORIAL_SANS)
                                    .font_weight(FontWeight::BOLD)
                                    .text_size(px(13.0))
                                    .text_color(rgb(BRIGHT_TEXT)),
                            ),
                    )
                    .child(when(cap_on, move || {
                        view()
                            .role(AccessibilityRole::Button)
                            .accessible(true)
                            .label(move || cap_mode_text().to_owned())
                            .cursor(Cursor::Pointer)
                            .px(px(12.0))
                            .py(px(8.0))
                            .rounded(px(999.0))
                            .border(px(1.0))
                            .border_color(tint(WHITE, SURFACE_BORDER_ALPHA))
                            .bg(tint(WHITE, RESTING_ALPHA))
                            .hover(|s| s.border_color(tint(WHITE, 0x48)))
                            .on_press(move || {
                                touch.notify();
                                crate::host::cycle_caption_mode();
                                preview_caption.set(crate::host::caption_snapshot());
                            })
                            .child(
                                text(cap_mode_text)
                                    .font_family(EDITORIAL_SANS)
                                    .text_size(px(12.5))
                                    .text_color(tint(WHITE, TEXT_SECONDARY_ALPHA)),
                            )
                    }))
            },
        ))
}

/// The key stats line, in development only ([`debug_overlay`]).
fn key_stats(store: GuideStore) -> Option<Text> {
    debug_overlay().then(|| {
        text(move || {
            let s = (store.hooks().key_stats)();
            format!("keys {} · {} µs (max {})", s.keys, s.last_us, s.max_us)
        })
        .absolute()
        .bottom(px(PREVIEW_MARGIN))
        .right(px(PREVIEW_MARGIN))
        .pointer_events(PointerEvents::None)
        .opacity(move || {
            if (store.hooks().inline_order_open)() {
                0.0_f32
            } else {
                1.0_f32
            }
        })
        .text_size(px(11.0))
        .text_color(tint(WHITE, 0x60))
    })
}

/// The key-timing line in the header is for development: debug builds, or
/// `IPTV_RS_DEBUG_OVERLAY` set (not empty, not `0`). The log line in
/// `input.rs` stays in every build (`tools/perf-android.sh` reads it).
pub fn debug_overlay() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        overlay_wanted(
            cfg!(debug_assertions),
            std::env::var("IPTV_RS_DEBUG_OVERLAY").ok().as_deref(),
        )
    })
}

fn overlay_wanted(debug_build: bool, env: Option<&str>) -> bool {
    debug_build || env.is_some_and(|v| !v.is_empty() && v != "0")
}

/// Pixel-aligned live video/audio viewport shared by Discover preview stage (reuses the exact
/// `desktop_preview` rectangle, hover controls, double-click fullscreen, and live bilingual subtitles).
pub(crate) fn preview_stage(store: GuideStore, kit: Kit, touch: TouchHook) -> impl IntoElement {
    let size = Scale::new();
    let alive = std::rc::Rc::new(std::cell::Cell::new(true));
    let cleanup_alive = std::rc::Rc::clone(&alive);
    cleanup(move || cleanup_alive.set(false));
    let preview_caption = signal(crate::host::caption_snapshot());
    if crate::host::DESKTOP {
        fn poll_preview(alive: std::rc::Rc<std::cell::Cell<bool>>, snap: Signal<CaptionSnapshot>) {
            let _t = set_timeout(Duration::from_millis(300), move || {
                if !alive.get() {
                    return;
                }
                let next = crate::host::caption_snapshot();
                if snap.with_untracked(|cur| *cur != next) {
                    snap.set(next);
                }
                poll_preview(alive, snap);
            });
        }
        poll_preview(std::rc::Rc::clone(&alive), preview_caption);
    }
    preview(store, kit, touch, size, preview_caption)
}

pub(crate) fn header(store: GuideStore, kit: Kit, touch: TouchHook) -> impl IntoElement {
    header_with_theme(store, kit, touch, None)
}

pub(crate) fn desktop_header(
    store: GuideStore,
    kit: Kit,
    touch: TouchHook,
    light_mode: Signal<bool>,
) -> impl IntoElement {
    header_with_theme(store, kit, touch, Some(light_mode))
}

fn header_with_theme(
    store: GuideStore,
    kit: Kit,
    touch: TouchHook,
    light_mode: Option<Signal<bool>>,
) -> impl IntoElement {
    let size = Scale::new();
    let program = computed(move || {
        let version = (store.hooks().guide_data)();
        let view = (store.hooks().list_view)();
        let f = store.focus();
        if crate::kit::layout::desktop_browse()
            && let Some(ch) = (store.hooks().playing_channel)()
        {
            let catalog = (store.hooks().catalog)();
            return Some((version, f.now, f.channel, ch, catalog.program_at(ch, f.now)));
        }
        let p = f.program(&view);
        view.channel(f.channel)
            .map(|ch| (version, f.now, f.channel, ch, p))
    });
    // A compact portrait window stacks the program under a preview as wide
    // as the window (`GuideHeader::stacked`); the player under the preview
    // is resized with it, as for any other arrangement.
    let stacked = computed(move || (store.hooks().guide_header)().stacked());
    let alive = std::rc::Rc::new(std::cell::Cell::new(true));
    let cleanup_alive = std::rc::Rc::clone(&alive);
    cleanup(move || cleanup_alive.set(false));
    let preview_caption = signal(crate::host::caption_snapshot());
    if crate::host::DESKTOP {
        fn poll_preview(alive: std::rc::Rc<std::cell::Cell<bool>>, snap: Signal<CaptionSnapshot>) {
            let _t = set_timeout(Duration::from_millis(300), move || {
                if !alive.get() {
                    return;
                }
                let next = crate::host::caption_snapshot();
                if snap.with_untracked(|cur| *cur != next) {
                    snap.set(next);
                }
                poll_preview(alive, snap);
            });
        }
        poll_preview(std::rc::Rc::clone(&alive), preview_caption);
    }
    when(crate::kit::layout::desktop_browse, move || {
        view()
            .test_id("guide-header")
            .flex_1()
            .min_w(px(0.0))
            .p(px(24.0))
            .gap(px(16.0))
            .child(preview(store, kit, touch, size, preview_caption))
            .child(details(
                store,
                kit,
                touch,
                program,
                size,
                preview_caption,
                light_mode,
            ))
    })
    .otherwise(move || {
        view()
            .test_id("guide-header")
            .pt_safe_area()
            .accessibility_elements_hidden(move || (store.hooks().guide_order_open)())
            .pointer_events(move || (store.hooks().guide_chrome_pointer_events)())
            .border_b(px(1.0))
            .border_color(tint(WHITE, SURFACE_BORDER_ALPHA))
            .bg(move || (store.hooks().surface_bg)(kit.with_theme(|t| t.background.window)))
            .child(
                view()
                    .h(move || px((store.hooks().guide_header)().height))
                    .p(px(PREVIEW_MARGIN))
                    .child(
                        when(stacked, move || {
                            view()
                                .flex_1()
                                .min_h(px(0.0))
                                .gap(move || px((store.hooks().guide_header)().stack_gap))
                                .child(preview(store, kit, touch, size, preview_caption))
                                .child(details(
                                    store,
                                    kit,
                                    touch,
                                    program,
                                    size,
                                    preview_caption,
                                    None,
                                ))
                        })
                        .otherwise(move || {
                            view()
                                .flex_1()
                                .min_h(px(0.0))
                                .flex_row()
                                .gap(move || size.px(COLUMN_GAP))
                                .child(preview(store, kit, touch, size, preview_caption))
                                .child(details(
                                    store,
                                    kit,
                                    touch,
                                    program,
                                    size,
                                    preview_caption,
                                    None,
                                ))
                        }),
                    )
                    .children(key_stats(store))
                    .child(preview_ring(store, kit))
                    .child(when(
                        move || corner_back_shown(store, kit),
                        move || corner_back(store, kit, touch),
                    )),
            )
    })
    .into_element()
}

/// Whether the guide's ‹ shows: on pointer and touch devices, until the rail
/// (the top of the chain) is open. Hidden in Desktop mode where the labeled navigation
/// sidebar provides direct 1-click access without blocking the live video preview.
fn corner_back_shown(store: GuideStore, kit: Kit) -> bool {
    if !cfg!(feature = "test-support") && crate::kit::layout::desktop_browse() {
        return false;
    }
    kit.back_controls()
        && (store.hooks().mode)() != ViewMode::Fullscreen
        && store.focus().layout_pane() != Pane::Rail
}

/// The corner ‹'s distance from the header's left edge: 20 points into
/// the preview, plus the part of a leading inset `inset` that overlaps the
/// preview, kept inside a preview `preview_w` wide.
fn corner_back_left(inset: f32, preview_w: f32) -> f32 {
    let wanted = 20.0 + (inset - PREVIEW_MARGIN).max(0.0);
    let last = PREVIEW_MARGIN + preview_w - crate::kit::ui_kit::TOUCH;
    wanted.min(last.max(PREVIEW_MARGIN))
}

/// A pointer or touch route to the left columns, over the preview where
/// the full-screen player keeps its ‹: one step of the chain a remote's
/// Back and Left walk, the guide to its groups, the groups to the rail
/// with its names (Search, Settings).
fn corner_back(store: GuideStore, kit: Kit, touch: TouchHook) -> impl IntoElement {
    let groups = move || store.focus().layout_pane() == Pane::Guide;
    view()
        .test_id("guide-corner-back")
        .absolute()
        // The player's ‹ is 20 and 16 points in from the safe area: the
        // header is below the top inset (no ancestor pads the sides), and
        // the part of the leading one over the preview (an iPad window's
        // controls) moves the ‹ along it clear of them, never past the
        // preview's right edge.
        .left(move || {
            px(corner_back_left(
                safe_area().left.0,
                (store.hooks().guide_header)().preview.0,
            ))
        })
        .top(px(16.0))
        .child(crate::kit::ui_kit::round_back(
            crate::kit::ui_kit::TOUCH,
            0.0,
            move || crate::tint(kit.with_theme(|t| t.background.panel), 0xE0),
            move || {
                if groups() { tr("Groups") } else { tr("Menu") }
            },
            move || {
                touch.notify();
                if groups() {
                    (store.hooks().open_groups)();
                } else {
                    (store.hooks().open_rail)();
                }
            },
        ))
}

#[cfg(test)]
mod tests {
    use super::overlay_wanted;

    #[test]
    fn the_corner_back_clears_a_leading_inset_inside_the_preview() {
        use super::corner_back_left;
        // No inset, or one inside the preview's margin: where it always was.
        assert_eq!(corner_back_left(0.0, 300.0), 20.0);
        assert_eq!(corner_back_left(12.0, 300.0), 20.0);
        // An iPad window's controls: only the part over the preview counts.
        assert_eq!(corner_back_left(65.0, 300.0), 73.0);
        // A large inset beside a narrow preview: the ‹ stays inside it.
        assert_eq!(corner_back_left(120.0, 114.0), 12.0 + 114.0 - 48.0);
    }

    #[test]
    fn the_key_timing_line_is_for_development_only() {
        assert!(!overlay_wanted(false, None), "release builds hide it");
        assert!(!overlay_wanted(false, Some("")));
        assert!(!overlay_wanted(false, Some("0")));
        assert!(overlay_wanted(false, Some("1")), "unless asked for");
        assert!(overlay_wanted(true, None), "debug builds show it");
    }
}

/// Description lookup shared by the header and selected-program Details.
pub(crate) fn program_description(
    schedule: &dyn iptv_core::guide::Schedule,
    channel: usize,
    program: Program,
) -> Option<String> {
    if let Some(combined) = schedule
        .as_any()
        .and_then(|schedule| schedule.downcast_ref::<iptv_guide::combined::CombinedSchedule>())
    {
        combined.description(channel, program)
    } else {
        schedule
            .as_any()
            .and_then(|schedule| schedule.downcast_ref::<iptv_guide::EpgSchedule>())
            .and_then(|schedule| schedule.description(channel, program))
    }
}

#[cfg(test)]
mod description_regressions {
    use super::program_description;
    use iptv_core::guide::Schedule;
    use iptv_epg::{
        ChannelKey, EpgRef, FeedId, GuideStore, MatchKind, ProgramData, SourceBuilder, StoreOptions,
    };
    use iptv_guide::{
        EpgSchedule, GuideChannel,
        combined::{CombinedSchedule, SourceSchedule},
    };
    use std::rc::Rc;

    fn schedule(now: i64, description: Option<&str>) -> EpgSchedule {
        let key = ChannelKey::new("synthetic-shared-key");
        let mut builder = SourceBuilder::new(
            FeedId(1),
            0,
            StoreOptions {
                store_descriptions: true,
                ..Default::default()
            },
            now,
        );
        builder.push_data(
            "synthetic-epg",
            &ProgramData {
                start: 1_800_000_000 - 1800,
                stop: Some(1_800_000_000 + 1800),
                title: "Synthetic selected program",
                desc: description,
                ..Default::default()
            },
        );
        let mut store = GuideStore::new();
        store.replace_source(builder.finish());
        store.set_matches(std::collections::HashMap::from([(
            key.clone(),
            vec![EpgRef {
                source: FeedId(1),
                epg_id: "synthetic-epg".into(),
                kind: MatchKind::TvgId,
            }],
        )]));
        EpgSchedule::new(
            vec![(
                "Synthetic group".into(),
                vec![GuideChannel {
                    key,
                    name: "Synthetic channel".into(),
                    number: 1,
                    catchup_days: 0,
                }],
            )],
            store,
            now,
        )
    }
    #[test]
    fn descriptions_follow_selected_source_program_and_empty_data() {
        let now = 1_800_000_000;
        let first = Rc::new(schedule(now, Some("Synthetic amber description")));
        let second = Rc::new(schedule(now + 3600, Some("Synthetic birch description")));
        let selected = first.program_at(0, 0);
        assert_eq!(
            program_description(&*first, 0, selected).as_deref(),
            Some("Synthetic amber description")
        );
        let combined = CombinedSchedule::new(
            vec![
                SourceSchedule {
                    id: 1,
                    name: "Synthetic first".into(),
                    schedule: first,
                },
                SourceSchedule {
                    id: 2,
                    name: "Synthetic second".into(),
                    schedule: second,
                },
            ],
            now,
        );
        for (channel, expected) in [
            (0, "Synthetic amber description"),
            (1, "Synthetic birch description"),
        ] {
            assert_eq!(
                program_description(&combined, channel, combined.program_at(channel, 0)).as_deref(),
                Some(expected)
            );
        }
        let empty = schedule(now, None);
        assert_eq!(program_description(&empty, 0, empty.program_at(0, 0)), None);
        assert_eq!(program_description(&empty, 9, selected), None);
    }

    #[test]
    fn channel_labels_keep_channel_name_clean_and_format_playlist_separately() {
        let now = 1_800_000_000;
        let first = Rc::new(schedule(now, None));
        let second = Rc::new(schedule(now, None));
        assert_eq!(
            super::channel_labels(&*first, 0, Some("Single playlist")),
            (
                "Synthetic channel".to_owned(),
                "Single playlist · Synthetic group".to_owned()
            )
        );
        assert_eq!(
            super::channel_labels(&*first, 0, Some("")),
            ("Synthetic channel".to_owned(), "Synthetic group".to_owned())
        );
        let ungrouped = EpgSchedule::new(
            vec![(
                String::new(),
                vec![GuideChannel {
                    key: ChannelKey::new("synthetic-ungrouped"),
                    name: "Synthetic ungrouped".into(),
                    number: 1,
                    catchup_days: 0,
                }],
            )],
            GuideStore::new(),
            now,
        );
        assert_eq!(
            super::channel_labels(&ungrouped, 0, Some("Single playlist")),
            (
                "Synthetic ungrouped".to_owned(),
                "Single playlist".to_owned()
            )
        );
        let combined = CombinedSchedule::new(
            vec![
                SourceSchedule {
                    id: 1,
                    name: "Synthetic first".into(),
                    schedule: first,
                },
                SourceSchedule {
                    id: 2,
                    name: "Synthetic second".into(),
                    schedule: second,
                },
            ],
            now,
        );
        assert_eq!(
            super::channel_labels(&combined, 0, None),
            (
                "Synthetic channel".to_owned(),
                "Synthetic first · Synthetic group".to_owned()
            )
        );
        assert_eq!(
            super::channel_labels(&combined, 1, None),
            (
                "Synthetic channel".to_owned(),
                "Synthetic second · Synthetic group".to_owned()
            )
        );
        let collapsed = combined.with_collapsed_sources([1]);
        assert_eq!(
            super::channel_labels(&collapsed, 0, None),
            (
                "Synthetic channel".to_owned(),
                "Synthetic first · Synthetic group".to_owned()
            )
        );
        assert_eq!(
            super::channel_labels(&collapsed, 9, None),
            (String::new(), String::new())
        );
    }
}
